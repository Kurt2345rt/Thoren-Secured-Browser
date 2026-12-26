//! A view: one Chromium browser in a window of its own inside a program window.

use crate::{
    Edit, devtools, download, handlers, osr, protocol, renderer, runtime, window, Crash, Download, Error, Filtered, LoadResult, MenuRow, MenuTarget, PermissionAsk,
    Navigation, NewWindowFeatures, NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse, Rect, Result, Verdict, WebViewId,
};
use cef::{rc::Rc as _, *};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, SetParent};

type ProtocolFn = dyn Fn(WebViewId, http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>>;
type IpcFn = dyn Fn(http::Request<String>);
type NewWindowFn = dyn Fn(String, NewWindowFeatures) -> NewWindowResponse;
/// The address, the place it would be saved, and whether you are about to be asked where.
type DownloadFn = dyn FnMut(String, &mut PathBuf, bool) -> bool;
type KeyFn = dyn Fn(&KeyPress) -> bool;

/// A key pressed while a view has the keyboard. `key` is the Windows virtual key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub key: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub repeat: bool,
}

/// Where a set of views keeps its cookies and storage.
pub struct WebContext {
    dir: Option<PathBuf>,
}

impl WebContext {
    pub fn new(data_directory: Option<PathBuf>) -> WebContext {
        WebContext { dir: data_directory }
    }
}

/// What the program listens to, beyond the handlers given when the view was made.
#[derive(Default)]
pub(crate) struct Hooks {
    pub focus: Vec<Rc<dyn Fn(&View)>>,
    pub fullscreen: Vec<Rc<dyn Fn(&View, bool)>>,
    pub zoom: Vec<Rc<dyn Fn(&View, f64)>>,
    pub close: Vec<Rc<dyn Fn(&View)>>,
    pub navigation: Vec<Rc<dyn Fn(&View, &Navigation) -> bool>>,
    pub address: Vec<Rc<dyn Fn(&View, &str)>>,
    pub load: Vec<Rc<dyn Fn(&View, &LoadResult)>>,
    pub crash: Vec<Rc<dyn Fn(&View, Crash)>>,
    pub menu: Vec<Rc<dyn Fn(&View, &MenuTarget) -> Vec<MenuRow>>>,
    pub favicon: Vec<Rc<dyn Fn(&View, &str)>>,
    pub status: Vec<Rc<dyn Fn(&View, &str)>>,
    pub capture: Vec<Rc<dyn Fn(&View, bool, bool)>>,
    pub external: Vec<Rc<dyn Fn(&View, &str)>>,
    pub download: Vec<Rc<dyn Fn(&View, &Download)>>,
    pub permission: Vec<Rc<dyn Fn(&View, &PermissionAsk)>>,
}

/// The engine's way to answer a permission question, kept until the program decides.
pub(crate) enum Waiting {
    Media(MediaAccessCallback, u32),
    Prompt(PermissionPromptCallback),
}

impl Waiting {
    pub fn answer(self, allow: bool) {
        match self {
            Waiting::Media(callback, wanted) => callback.cont(if allow { wanted } else { 0 }),
            Waiting::Prompt(callback) => callback.cont(if allow { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY }),
        }
    }
}

#[derive(Default)]
pub(crate) struct Handlers {
    pub protocols: HashMap<String, Box<ProtocolFn>>,
    pub ipc: Option<Box<IpcFn>>,
    /// Messages from frames inside a page (not the page itself).
    pub frame_ipc: RefCell<Option<Rc<IpcFn>>>,
    pub navigation: Option<Box<dyn Fn(String) -> bool>>,
    pub new_window: Option<Box<NewWindowFn>>,
    pub title: Option<Box<dyn Fn(String)>>,
    pub load: Option<Box<dyn Fn(PageLoadEvent, String)>>,
    pub download: Option<RefCell<Box<DownloadFn>>>,
    pub permission: Option<Box<dyn Fn(PermissionKind) -> PermissionResponse>>,
}

pub(crate) struct ViewState {
    pub id: u32,
    pub name: String,
    /// The program window it is in: a tab moved to another window takes its view along.
    pub parent: Cell<HWND>,
    pub window: HWND,
    /// Covers its whole program window and follows its size.
    fill: bool,
    bounds: Cell<Rect>,
    pub handlers: Handlers,
    pub browser: RefCell<Option<Browser>>,
    /// Made without an address: the empty first page is not reported.
    pub blank: Cell<bool>,
    pub zoom_keys: bool,
    pub browser_keys: bool,
    pub devtools: bool,
    pub keys: RefCell<Option<Rc<KeyFn>>>,
    pub calls: devtools::Calls,
    pub hooks: RefCell<Hooks>,
    /// What the network thread needs of this view.
    pub net: Arc<protocol::Net>,
    /// The number of the page's latest navigation, and whether it has already failed.
    pub navigation: Cell<u64>,
    pub failed: Cell<bool>,
    pub favicon: RefCell<String>,
    /// Frames playing sound, and each frame's process.
    pub audible: RefCell<HashSet<String>>,
    pub processes: RefCell<HashMap<String, u32>>,
    /// The rows of the menu that is open.
    pub menu: RefCell<Vec<Option<Rc<dyn Fn()>>>>,
    /// The zoom level last known, to notice changes made with the mouse wheel.
    pub zoom: Cell<f64>,
    /// Permission questions the program has not answered yet.
    pub asks: RefCell<HashMap<u64, Waiting>>,
    /// Addresses being saved with "Save as", each with how to ask where it goes.
    pub saving: RefCell<HashMap<String, Box<dyn FnOnce(u64, PathBuf)>>>,
    /// Shown or hidden, as last asked.
    shown: Cell<bool>,
    private: bool,
    /// Drawn off-screen with its transparency (osr.rs), rather than by the engine into its window.
    pub surface: Option<osr::Surface>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<u32, Rc<ViewState>>> = RefCell::new(HashMap::new());
    static CONTEXTS: RefCell<HashMap<Option<PathBuf>, RequestContext>> = RefCell::new(HashMap::new());
    /// Views that were let go and whose browser has not finished closing, with their program window.
    static CLOSING: RefCell<HashMap<u32, HWND>> = RefCell::new(HashMap::new());
    /// Each program window's views that last had the keyboard, the latest first.
    static KEYBOARD: RefCell<HashMap<isize, Vec<u32>>> = RefCell::new(HashMap::new());
}

static NEXT: AtomicU32 = AtomicU32::new(1);

/// Added to views without zoom keys: swallows the wheel with Ctrl held (also what a touchpad pinch
/// sends) and pinching on a touch screen.
const NO_ZOOM: &str = "(() => { const stop = (e) => { if (e.ctrlKey) e.preventDefault(); }; addEventListener('wheel', stop, { passive: false, capture: true }); addEventListener('touchmove', (e) => { if (e.touches.length > 1) e.preventDefault(); }, { passive: false, capture: true }); })();";
/// Browsers the engine still has open, ours and pop-ups.
pub(crate) static LIVE: AtomicUsize = AtomicUsize::new(0);

/// The view with this number, while it is open.
pub(crate) fn state(id: u32) -> Option<Rc<ViewState>> {
    VIEWS.with_borrow(|v| v.get(&id).cloned())
}

fn all_states() -> Vec<Rc<ViewState>> {
    VIEWS.with_borrow(|v| v.values().cloned().collect())
}

pub(crate) fn close_all() {
    for view in all_states() {
        close(&view);
    }
    handlers::close_popups();
}

/// No developer tools call waits for an answer (a chain of them may delete cookies at the end).
pub(crate) fn idle() -> bool {
    all_states().iter().all(|v| v.calls.idle())
}

pub(crate) fn all_closed() -> bool {
    LIVE.load(Ordering::Acquire) == 0
}

pub(crate) fn forget_contexts() {
    CONTEXTS.with_borrow_mut(|c| c.clear());
    download::forget_all();
}

pub(crate) fn parent_changed(parent: HWND, resized: bool) {
    if !runtime::running() {
        return;
    }
    for view in all_states().into_iter().filter(|v| v.parent.get() == parent) {
        if resized && view.fill {
            let (width, height) = window::client_size(parent);
            let _ = window::place(view.window, (0, 0, width, height));
        }
        if let Some(host) = view.host() {
            host.notify_move_or_resize_started();
            if let Some(surface) = &view.surface {
                surface.follow_screen(view.window, &host);
            }
        }
    }
}

/// Screens were added or removed, or a refresh rate changed.
pub(crate) fn screens_changed(parent: HWND) {
    if !runtime::running() {
        return;
    }
    for view in all_states().into_iter().filter(|v| v.parent.get() == parent) {
        if let (Some(surface), Some(host)) = (&view.surface, view.host()) {
            surface.forget_screen();
            surface.follow_screen(view.window, &host);
        }
    }
}

/// A program window was switched to: the keyboard goes back to where it was in it, if that view
/// still shows.
pub(crate) fn refocus(parent: HWND) {
    if !runtime::running() {
        return;
    }
    let recent = KEYBOARD.with_borrow(|k| k.get(&(parent.0 as isize)).cloned().unwrap_or_default());
    let shown = recent.into_iter().filter_map(state).find(|v| v.parent.get() == parent && unsafe { IsWindowVisible(v.window) }.as_bool());
    if let Some(view) = shown {
        let _ = View { state: view }.focus();
    }
}

/// The view was given the keyboard.
pub(crate) fn focused(state: &Rc<ViewState>) {
    KEYBOARD.with_borrow_mut(|k| {
        let recent = k.entry(state.parent.get().0 as isize).or_default();
        recent.retain(|id| *id != state.id);
        recent.insert(0, state.id);
        recent.truncate(4);
    });
    let handlers = state.hooks(|h| &h.focus);
    let handle = View { state: state.clone() };
    for handler in handlers {
        handler(&handle);
    }
}

fn close(view: &ViewState) {
    VIEWS.with_borrow_mut(|v| v.remove(&view.id));
    view.calls.forget();
    *view.hooks.borrow_mut() = Hooks::default();
    view.menu.borrow_mut().clear();
    if let Some(surface) = &view.surface {
        surface.forget();
    }
    for (_, waiting) in view.asks.borrow_mut().drain() {
        waiting.answer(false);
    }
    window::show(view.window, false);
    match view.host() {
        // The engine asks to close (handlers.rs, do_close), then the window goes.
        Some(host) => {
            CLOSING.with_borrow_mut(|c| c.insert(view.id, view.parent.get()));
            host.close_browser(1);
        }
        None => window::destroy(view.window),
    }
    // The private session lasts only as long as something private is open.
    if view.private && !all_states().iter().any(|v| v.private) {
        CONTEXTS.with_borrow_mut(|c| c.remove(&None));
    }
}

/// The engine has finished closing this view's browser (handlers.rs).
pub(crate) fn closed(id: u32) {
    CLOSING.with_borrow_mut(|c| c.remove(&id));
}

/// Whether browsers of views let go in this program window are still closing. The window should not
/// be destroyed before they are done.
pub fn closing_in<W: HasWindowHandle>(window: &W) -> bool {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => {
            let window = HWND(h.hwnd.get() as *mut _);
            CLOSING.with_borrow(|c| c.values().any(|p| *p == window))
        }
        _ => false,
    }
}

impl ViewState {
    pub(crate) fn host(&self) -> Option<BrowserHost> {
        self.browser.borrow().as_ref().and_then(|b| b.host())
    }

    pub(crate) fn main_frame(&self) -> Option<Frame> {
        self.browser.borrow().as_ref().and_then(|b| b.main_frame())
    }

    /// A copy of one list of hooks, so a hook can add or close things while it runs.
    pub(crate) fn hooks<T: Clone>(&self, pick: impl FnOnce(&Hooks) -> &Vec<T>) -> Vec<T> {
        pick(&self.hooks.borrow()).clone()
    }
}

/// The store of one data folder. The profile's own is the engine's main one; `None` is private
/// browsing, kept in memory only and shared by every private view.
pub(crate) fn request_context(dir: Option<&Path>, private: bool) -> Option<RequestContext> {
    let key = if private { None } else { Some(dir.map_or_else(runtime::profile_dir, Path::to_path_buf)) };
    if let Some(found) = CONTEXTS.with_borrow(|c| c.get(&key).cloned()) {
        return Some(found);
    }
    if key.as_ref().is_some_and(|d| *d == runtime::profile_dir()) {
        // The engine's own store, through a second context that carries Thoren's watch on requests
        // no page makes (service workers). The global context cannot be given one.
        let mut global = request_context_get_global_context()?;
        let mut handler = ContextReady::new(Arc::default());
        let context = request_context_cef_create_context_shared(Some(&mut global), Some(&mut handler))?;
        CONTEXTS.with_borrow_mut(|c| c.insert(key, context.clone()));
        return Some(context);
    }
    let settings = RequestContextSettings {
        cache_path: key.as_ref().map(|d| CefString::from(d.to_string_lossy().as_ref())).unwrap_or_default(),
        ..Default::default()
    };
    let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut handler = ContextReady::new(ready.clone());
    let context = request_context_create_context(Some(&settings), Some(&mut handler))?;
    crate::pump::run_until(|| ready.load(Ordering::Acquire), Duration::from_secs(10));
    runtime::apply_preferences(&context, private);
    CONTEXTS.with_borrow_mut(|c| c.insert(key, context.clone()));
    Some(context)
}

/// The engine keeps each answer to a permission question by itself, for good, "allow" and "block"
/// alike. This makes it ask again about these sites, in every store open now, so that the program's
/// own memory is the only one.
pub fn reset_permissions(answers: &[(String, PermissionKind)]) {
    let open: Vec<RequestContext> = CONTEXTS.with_borrow(|c| c.values().cloned().collect());
    for context in request_context_get_global_context().into_iter().chain(open) {
        for (origin, kind) in answers {
            let Some(kind) = content_type(*kind) else { continue };
            let url = CefString::from(origin.as_str());
            context.set_content_setting(Some(&url), Some(&url), kind, ContentSettingValues::DEFAULT);
        }
    }
}

fn content_type(kind: PermissionKind) -> Option<ContentSettingTypes> {
    use ContentSettingTypes as T;
    use PermissionKind as K;
    Some(match kind {
        K::Camera => T::MEDIASTREAM_CAMERA,
        K::Microphone => T::MEDIASTREAM_MIC,
        K::Geolocation => T::GEOLOCATION,
        K::Notifications => T::NOTIFICATIONS,
        K::ClipboardRead => T::CLIPBOARD_READ_WRITE,
        K::Midi => T::MIDI_SYSEX,
        K::AutomaticDownloads => T::AUTOMATIC_DOWNLOADS,
        _ => return None,
    })
}

/// The stores made so far, private browsing's aside.
pub(crate) fn normal_contexts() -> Vec<RequestContext> {
    CONTEXTS.with_borrow(|c| c.iter().filter(|(key, _)| key.is_some()).map(|(_, context)| context.clone()).collect())
}

wrap_request_context_handler! {
    struct ContextReady {
        ready: Arc<std::sync::atomic::AtomicBool>,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, _request_context: Option<&mut RequestContext>) {
            self.ready.store(true, Ordering::Release);
        }

        fn resource_request_handler(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            // A page's own requests are its view's to judge (handlers.rs).
            if browser.is_some() {
                return None;
            }
            let url = CefString::from(&request?.url()).to_string();
            crate::protocol::background_handler(request_initiator.map(|i| i.to_string()).unwrap_or_default(), &url)
        }
    }
}

pub struct WebViewBuilder<'a> {
    context: Option<&'a mut WebContext>,
    url: Option<String>,
    bounds: Option<Rect>,
    visible: bool,
    focused: bool,
    incognito: bool,
    https: bool,
    background: Option<(u8, u8, u8, u8)>,
    zoom_keys: bool,
    browser_keys: bool,
    devtools: bool,
    see_through: bool,
    scripts: Vec<(String, bool)>,
    handlers: Handlers,
}

impl<'a> WebViewBuilder<'a> {
    pub fn new_with_web_context(context: &'a mut WebContext) -> WebViewBuilder<'a> {
        WebViewBuilder { context: Some(context), ..WebViewBuilder::new() }
    }

    pub fn new() -> WebViewBuilder<'a> {
        WebViewBuilder {
            context: None,
            url: None,
            bounds: None,
            visible: true,
            focused: true,
            incognito: false,
            https: false,
            background: None,
            zoom_keys: true,
            browser_keys: true,
            devtools: false,
            see_through: false,
            scripts: Vec::new(),
            handlers: Handlers::default(),
        }
    }

    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn with_bounds(mut self, bounds: Rect) -> Self {
        self.bounds = Some(bounds);
        self
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Clear parts of the page show what is behind the view. The page is then drawn off-screen,
    /// which suits the program's own screens, not websites.
    pub fn with_see_through(mut self, on: bool) -> Self {
        self.see_through = on;
        self
    }

    pub fn with_focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn with_incognito(mut self, incognito: bool) -> Self {
        self.incognito = incognito;
        self
    }

    /// Custom protocols are served over https (https://name.host/) instead of http.
    pub fn with_https_scheme(mut self, https: bool) -> Self {
        self.https = https;
        self
    }

    pub fn with_background_color(mut self, color: (u8, u8, u8, u8)) -> Self {
        self.background = Some(color);
        self
    }

    pub fn with_hotkeys_zoom(mut self, on: bool) -> Self {
        self.zoom_keys = on;
        self
    }

    /// The browser's usual keys (reload, back, print, developer tools).
    pub fn with_browser_accelerator_keys(mut self, on: bool) -> Self {
        self.browser_keys = on;
        self
    }

    pub fn with_devtools(mut self, on: bool) -> Self {
        self.devtools = on;
        self
    }

    /// The engine's switches are set once, for the whole program, at start (see `Options`).
    pub fn with_additional_browser_args(self, _switches: String) -> Self {
        self
    }

    /// Extensions are not part of this engine yet.
    pub fn with_browser_extensions_enabled(self, _on: bool) -> Self {
        self
    }

    pub fn with_initialization_script(self, script: impl Into<String>) -> Self {
        self.with_initialization_script_for_main_only(script, true)
    }

    pub fn with_initialization_script_for_main_only(mut self, script: impl Into<String>, main_only: bool) -> Self {
        let script = script.into();
        if !script.is_empty() {
            self.scripts.push((script, main_only));
        }
        self
    }

    pub fn with_custom_protocol(
        mut self,
        name: String,
        handler: impl Fn(WebViewId, http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> + 'static,
    ) -> Self {
        self.handlers.protocols.insert(name, Box::new(handler));
        self
    }

    pub fn with_ipc_handler(mut self, handler: impl Fn(http::Request<String>) + 'static) -> Self {
        self.handlers.ipc = Some(Box::new(handler));
        self
    }

    pub fn with_navigation_handler(mut self, handler: impl Fn(String) -> bool + 'static) -> Self {
        self.handlers.navigation = Some(Box::new(handler));
        self
    }

    pub fn with_new_window_req_handler(mut self, handler: impl Fn(String, NewWindowFeatures) -> NewWindowResponse + 'static) -> Self {
        self.handlers.new_window = Some(Box::new(handler));
        self
    }

    pub fn with_document_title_changed_handler(mut self, handler: impl Fn(String) + 'static) -> Self {
        self.handlers.title = Some(Box::new(handler));
        self
    }

    pub fn with_on_page_load_handler(mut self, handler: impl Fn(PageLoadEvent, String) + 'static) -> Self {
        self.handlers.load = Some(Box::new(handler));
        self
    }

    pub fn with_download_started_handler(mut self, handler: impl FnMut(String, &mut PathBuf, bool) -> bool + 'static) -> Self {
        self.handlers.download = Some(RefCell::new(Box::new(handler)));
        self
    }

    pub fn with_permission_handler(mut self, handler: impl Fn(PermissionKind) -> PermissionResponse + 'static) -> Self {
        self.handlers.permission = Some(Box::new(handler));
        self
    }

    /// A view that fills its window.
    pub fn build<W: HasWindowHandle>(self, window: &W) -> Result<WebView> {
        self.make(window, false)
    }

    /// A view at `with_bounds` inside the window.
    pub fn build_as_child<W: HasWindowHandle>(self, window: &W) -> Result<WebView> {
        self.make(window, true)
    }

    fn make<W: HasWindowHandle>(mut self, parent: &W, child: bool) -> Result<WebView> {
        // A view without zoom keys is part of the browser itself (toolbar, sidebar, menus): Ctrl with
        // the wheel, and pinching, must not resize it either.
        if !self.zoom_keys {
            self.scripts.push((NO_ZOOM.to_string(), false));
        }
        if !runtime::running() {
            return Err(Error::NotStarted);
        }
        let parent = match parent.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as *mut _),
            _ => return Err(Error::Browser),
        };
        let bounds = self.bounds.unwrap_or_default();
        let place = if child {
            window::pixels(parent, &bounds)
        } else {
            let (width, height) = window::client_size(parent);
            (0, 0, width, height)
        };
        let (r, g, b, a) = self.background.unwrap_or((255, 255, 255, 255));
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let see_through = self.see_through;
        let container = if see_through {
            osr::create_window(parent, place, self.visible, id)?
        } else {
            window::create(parent, place, self.visible, colorref(r, g, b))?
        };
        window::watch(parent);

        let dir = self.context.as_ref().and_then(|c| c.dir.clone());
        let protocols: Vec<String> = self.handlers.protocols.keys().cloned().collect();
        let url = self.url.as_deref().map(|u| address(u, &protocols, self.https));
        let prefixes: Vec<String> = protocols.iter().map(|p| format!("{}://{p}.", if self.https { "https" } else { "http" })).collect();
        let net = Arc::new(protocol::Net { prefixes, filter: RwLock::new(None), external: Default::default() });
        let state = Rc::new(ViewState {
            id,
            name: format!("view-{id}"),
            parent: Cell::new(parent),
            window: container,
            fill: !child,
            bounds: Cell::new(bounds),
            handlers: self.handlers,
            browser: RefCell::new(None),
            blank: Cell::new(url.is_none()),
            zoom_keys: self.zoom_keys,
            browser_keys: self.browser_keys,
            devtools: self.devtools,
            keys: RefCell::new(None),
            calls: Default::default(),
            hooks: Default::default(),
            net: net.clone(),
            navigation: Cell::new(0),
            failed: Cell::new(false),
            favicon: RefCell::default(),
            audible: RefCell::default(),
            processes: RefCell::default(),
            menu: RefCell::default(),
            asks: RefCell::default(),
            saving: RefCell::default(),
            shown: Cell::new(true),
            zoom: Cell::new(0.0),
            private: self.incognito,
            surface: see_through.then(osr::Surface::default),
        });
        // Registered first: the engine calls back while the browser is being made.
        VIEWS.with_borrow_mut(|v| v.insert(id, state.clone()));
        let mut client = handlers::client(id, container, net, see_through);
        let handle = sys::HWND(container.0 as *mut sys::HWND__);
        let info = if see_through {
            // The frames stay on the graphics card (picture.rs).
            WindowInfo { shared_texture_enabled: 1, ..Default::default() }.set_as_windowless(handle)
        } else {
            let (width, height) = window::client_size(container);
            WindowInfo { runtime_style: RuntimeStyle::ALLOY, ..Default::default() }.set_as_child(handle, &cef::Rect { x: 0, y: 0, width, height })
        };
        // A clear background makes an off-screen page paint its transparency.
        let settings = BrowserSettings {
            background_color: if see_through { 0 } else { argb(r, g, b, a) },
            // Off-screen views are corrected to their own screen as soon as they are made.
            windowless_frame_rate: window::frame_rate(container),
            ..Default::default()
        };
        let mut extra = renderer::extra_info(&self.scripts);
        let mut context = request_context(dir.as_deref(), self.incognito);
        let start = CefString::from(url.as_deref().unwrap_or("about:blank"));
        let had = unsafe { GetFocus() };
        let browser = browser_host_create_browser_sync(Some(&info), Some(&mut client), Some(&start), Some(&settings), extra.as_mut(), context.as_mut());
        // The engine gives a new browser the keyboard even when not asked to, which raises its
        // window over the others and takes typing away from where it was.
        if !self.focused && !had.is_invalid() && unsafe { GetFocus() } != had {
            unsafe {
                let _ = SetFocus(Some(had));
            }
        }
        let Some(browser) = browser else {
            VIEWS.with_borrow_mut(|v| v.remove(&id));
            window::destroy(container);
            return Err(Error::Browser);
        };
        *state.browser.borrow_mut() = Some(browser);
        if let (Some(surface), Some(host)) = (&state.surface, state.host()) {
            surface.follow_screen(container, &host);
        }
        devtools::watch(&state);
        let view = WebView { view: View { state } };
        if self.focused && self.visible {
            let _ = view.focus();
        }
        Ok(view)
    }
}

impl Default for WebViewBuilder<'_> {
    fn default() -> Self {
        WebViewBuilder::new()
    }
}

/// `name://host/path` of a custom protocol becomes `https://name.host/path`, as before.
fn address(url: &str, protocols: &[String], https: bool) -> String {
    for name in protocols {
        if let Some(rest) = url.strip_prefix(name.as_str()).and_then(|r| r.strip_prefix("://")) {
            return format!("{}://{name}.{rest}", if https { "https" } else { "http" });
        }
    }
    url.to_string()
}

fn colorref(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16
}

fn argb(r: u8, g: u8, b: u8, a: u8) -> u32 {
    u32::from(a) << 24 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

pub struct WebView {
    view: View,
}

/// A handle to a view: cheap to copy, and harmless once the view is closed. The view itself is
/// closed when its `WebView` is dropped.
#[derive(Clone)]
pub struct View {
    state: Rc<ViewState>,
}

impl std::ops::Deref for WebView {
    type Target = View;
    fn deref(&self) -> &View {
        &self.view
    }
}

impl WebView {
    pub fn handle(&self) -> View {
        self.view.clone()
    }
}

impl View {
    fn frame(&self) -> Result<Frame> {
        self.state.main_frame().ok_or(Error::Closed)
    }

    fn host(&self) -> Result<BrowserHost> {
        self.state.host().ok_or(Error::Closed)
    }

    pub(crate) fn of(state: Rc<ViewState>) -> View {
        View { state }
    }

    pub fn id(&self) -> WebViewId<'_> {
        &self.state.name
    }

    /// A number unique to the view.
    pub fn number(&self) -> u32 {
        self.state.id
    }

    pub fn is_private(&self) -> bool {
        self.state.private
    }

    /// The engine's own browser, for what this interface has no name for.
    pub fn browser(&self) -> Option<Browser> {
        self.state.browser.borrow().clone()
    }

    /// The window the view is in (moving or restacking it moves the view).
    pub fn window(&self) -> HWND {
        self.state.window
    }

    pub fn evaluate_script(&self, script: &str) -> Result<()> {
        self.frame()?.execute_java_script(Some(&CefString::from(script)), Some(&CefString::from("thoren://app")), 0);
        Ok(())
    }

    /// Runs `script` and hands back its value as JSON ("null" if it has none or fails).
    pub fn evaluate_script_with_callback(&self, script: &str, callback: impl FnOnce(String) + 'static) -> Result<()> {
        let params = serde_json::json!({ "expression": script, "returnByValue": true }).to_string();
        self.devtools("Runtime.evaluate", &params, move |result| {
            let value = result.ok().and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok());
            let text = value
                .filter(|v| v.get("exceptionDetails").is_none())
                .and_then(|v| v.pointer("/result/value").map(|v| v.to_string()))
                .unwrap_or_else(|| "null".into());
            callback(text);
        })
    }

    /// One call of the developer tools protocol; `done` gets the result or the error, as JSON.
    pub fn devtools(&self, method: &str, params: &str, done: impl FnOnce(std::result::Result<String, String>) + 'static) -> Result<()> {
        devtools::call(&self.state, "", method, params, Box::new(done))
    }

    /// The same, in a session of one of the page's frames or workers (see Target.setAutoAttach).
    pub fn devtools_in(&self, session: &str, method: &str, params: &str, done: impl FnOnce(std::result::Result<String, String>) + 'static) -> Result<()> {
        devtools::call(&self.state, session, method, params, Box::new(done))
    }

    /// Hears every developer tools event of this name (after enabling its domain), with its
    /// parameters and the session it came from ("" for the page itself).
    pub fn on_devtools_event(&self, method: &str, handler: impl Fn(&View, &str, &str) + 'static) {
        let id = self.state.id;
        self.state.calls.on_event(method, Rc::new(move |params: &str, session: &str| {
            if let Some(state) = state(id) {
                handler(&View { state }, params, session);
            }
        }));
    }

    /// Takes keys before the page does; return true if handled.
    pub fn on_key(&self, handler: impl Fn(&KeyPress) -> bool + 'static) {
        *self.state.keys.borrow_mut() = Some(Rc::new(handler));
    }

    /// The page asking to close itself (`window.close()`).
    pub fn on_close_request(&self, handler: impl Fn(&View) + 'static) {
        self.state.hooks.borrow_mut().close.push(Rc::new(handler));
    }

    /// The view was given the keyboard (by a click or by the program).
    pub fn on_focus(&self, handler: impl Fn(&View) + 'static) {
        self.state.hooks.borrow_mut().focus.push(Rc::new(handler));
    }

    /// A page took the whole screen, or gave it back.
    pub fn on_fullscreen(&self, handler: impl Fn(&View, bool) + 'static) {
        self.state.hooks.borrow_mut().fullscreen.push(Rc::new(handler));
    }

    /// The size was changed with the keyboard or the mouse.
    pub fn on_zoom(&self, handler: impl Fn(&View, f64) + 'static) {
        self.state.hooks.borrow_mut().zoom.push(Rc::new(handler));
    }

    /// Before the page goes somewhere; false stops it.
    pub fn on_navigation(&self, handler: impl Fn(&View, &Navigation) -> bool + 'static) {
        self.state.hooks.borrow_mut().navigation.push(Rc::new(handler));
    }

    /// The address shown has changed.
    pub fn on_address(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.hooks.borrow_mut().address.push(Rc::new(handler));
    }

    /// A page's load has ended, well or not.
    pub fn on_load_result(&self, handler: impl Fn(&View, &LoadResult) + 'static) {
        self.state.hooks.borrow_mut().load.push(Rc::new(handler));
    }

    pub fn on_crash(&self, handler: impl Fn(&View, Crash) + 'static) {
        self.state.hooks.borrow_mut().crash.push(Rc::new(handler));
    }

    /// Makes the right-click menu: the rows it shows replace the engine's.
    pub fn on_context_menu(&self, handler: impl Fn(&View, &MenuTarget) -> Vec<MenuRow> + 'static) {
        self.state.hooks.borrow_mut().menu.push(Rc::new(handler));
    }

    /// The page named its icon.
    pub fn on_favicon(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.hooks.borrow_mut().favicon.push(Rc::new(handler));
    }

    /// The page began or stopped using a camera, microphone or screen: (picture, sound).
    pub fn on_capture(&self, handler: impl Fn(&View, bool, bool) + 'static) {
        self.state.hooks.borrow_mut().capture.push(Rc::new(handler));
    }

    /// The address of the link under the mouse, or nothing when it moves off.
    pub fn on_status(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.hooks.borrow_mut().status.push(Rc::new(handler));
    }

    /// A link to another program (mailto:, tel:, steam: and the like). Nothing is opened unless the
    /// program does it.
    pub fn on_external_link(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.net.external.store(true, Ordering::Release);
        self.state.hooks.borrow_mut().external.push(Rc::new(handler));
    }

    /// A download from this view has started.
    pub fn on_download(&self, handler: impl Fn(&View, &Download) + 'static) {
        self.state.hooks.borrow_mut().download.push(Rc::new(handler));
    }

    /// A site asks for something the permission handler given at build time did not decide.
    pub fn on_permission(&self, handler: impl Fn(&View, &PermissionAsk) + 'static) {
        self.state.hooks.borrow_mut().permission.push(Rc::new(handler));
    }

    pub fn answer_permission(&self, id: u64, allow: bool) {
        let waiting = self.state.asks.borrow_mut().remove(&id);
        if let Some(waiting) = waiting {
            waiting.answer(allow);
        }
    }

    /// Asked about every request of the page and its frames, on the network thread.
    pub fn set_request_filter(&self, filter: impl Fn(&mut Filtered) -> Verdict + Send + Sync + 'static) {
        if let Ok(mut slot) = self.state.net.filter.write() {
            *slot = Some(Arc::new(filter));
        }
    }

    /// Switches JavaScript on or off for the site of `url`, from its next load on.
    pub fn set_site_scripts(&self, url: &str, allowed: bool) -> Result<()> {
        let context = self.host()?.request_context().ok_or(Error::Closed)?;
        let url = CefString::from(url);
        let value = if allowed { ContentSettingValues::DEFAULT } else { ContentSettingValues::BLOCK };
        context.set_content_setting(Some(&url), Some(&url), ContentSettingTypes::JAVASCRIPT, value);
        Ok(())
    }

    /// Hears `window.ipc.postMessage` from frames inside the page.
    pub fn on_frame_message(&self, handler: impl Fn(http::Request<String>) + 'static) {
        *self.state.handlers.frame_ipc.borrow_mut() = Some(Rc::new(handler));
    }

    pub fn load_url(&self, url: &str) -> Result<()> {
        let protocols: Vec<String> = self.state.handlers.protocols.keys().cloned().collect();
        let url = address(url, &protocols, true);
        if url != "about:blank" {
            self.state.blank.set(false);
        }
        self.frame()?.load_url(Some(&CefString::from(url.as_str())));
        Ok(())
    }

    pub fn url(&self) -> Result<String> {
        Ok(CefString::from(&self.frame()?.url()).to_string())
    }

    pub fn reload(&self) -> Result<()> {
        self.state.browser.borrow().as_ref().ok_or(Error::Closed)?.reload();
        Ok(())
    }

    pub fn go_back(&self) -> Result<()> {
        self.state.browser.borrow().as_ref().ok_or(Error::Closed)?.go_back();
        Ok(())
    }

    pub fn go_forward(&self) -> Result<()> {
        self.state.browser.borrow().as_ref().ok_or(Error::Closed)?.go_forward();
        Ok(())
    }

    pub fn can_go_back(&self) -> Result<bool> {
        Ok(self.state.browser.borrow().as_ref().ok_or(Error::Closed)?.can_go_back() != 0)
    }

    pub fn can_go_forward(&self) -> Result<bool> {
        Ok(self.state.browser.borrow().as_ref().ok_or(Error::Closed)?.can_go_forward() != 0)
    }

    pub fn set_bounds(&self, bounds: Rect) -> Result<()> {
        self.state.bounds.set(bounds);
        window::place(self.state.window, window::pixels(self.state.parent.get(), &bounds))
    }

    /// Moves the view into another program window, its page carrying on as it is.
    pub fn set_parent<W: HasWindowHandle>(&self, parent: &W) -> Result<()> {
        let parent = match parent.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as *mut _),
            _ => return Err(Error::Browser),
        };
        unsafe {
            SetParent(self.state.window, Some(parent))?;
        }
        self.state.parent.set(parent);
        window::watch(parent);
        window::raise(self.state.window)?;
        self.set_bounds(self.state.bounds.get())?;
        if let Ok(host) = self.host() {
            host.notify_move_or_resize_started();
            // The other window can be on a screen with its own scaling and rate.
            if let Some(surface) = &self.state.surface {
                surface.follow_screen(self.state.window, &host);
                host.notify_screen_info_changed();
                host.was_resized();
            }
        }
        Ok(())
    }

    pub fn bounds(&self) -> Result<Rect> {
        Ok(self.state.bounds.get())
    }

    pub fn set_visible(&self, visible: bool) -> Result<()> {
        window::show(self.state.window, visible);
        // Off-screen pages must be told, so they stop painting while hidden. Only on a change:
        // showing a view already shown (the suggestions at every key) would repaint it all.
        if self.state.shown.replace(visible) == visible {
            return Ok(());
        }
        if let (Some(_), Ok(host)) = (&self.state.surface, self.host()) {
            host.was_hidden(i32::from(!visible));
            if visible {
                host.invalidate(PaintElementType::VIEW);
                // Once more a moment later: the first frame after showing can still be the old one.
                osr::repaint_later(self.state.id, 250);
            } else if let Some(surface) = &self.state.surface {
                surface.close_list();
            }
        }
        Ok(())
    }

    /// Takes a see-through view's picture off the screen, so that it comes back empty rather than
    /// flashing what it showed last. For pop-ups, when they close.
    pub fn forget_picture(&self) {
        if let Some(surface) = &self.state.surface {
            surface.forget_picture();
        }
    }

    /// Whether clear parts of the page show what is behind the view.
    pub fn is_see_through(&self) -> bool {
        self.state.surface.is_some()
    }

    pub fn focus(&self) -> Result<()> {
        unsafe {
            let _ = SetFocus(Some(self.state.window));
        }
        self.host()?.set_focus(1);
        Ok(())
    }

    pub fn focus_parent(&self) -> Result<()> {
        if let Ok(host) = self.host() {
            host.set_focus(0);
        }
        unsafe {
            let _ = SetFocus(Some(self.state.parent.get()));
        }
        Ok(())
    }

    /// 1.0 is normal size.
    pub fn zoom(&self, factor: f64) -> Result<()> {
        let level = factor.max(0.1).ln() / 1.2f64.ln();
        self.state.zoom.set(level);
        self.host()?.set_zoom_level(level);
        Ok(())
    }

    /// Fills behind the page until it draws; a see-through view has nothing to fill.
    pub fn set_background_color(&self, (r, g, b, _): (u8, u8, u8, u8)) -> Result<()> {
        if self.state.surface.is_none() {
            window::recolor(self.state.window, colorref(r, g, b));
        }
        Ok(())
    }

    pub fn open_devtools(&self) {
        if !self.state.devtools {
            return;
        }
        if let Ok(host) = self.host() {
            let info = WindowInfo::default().set_as_popup(sys::HWND(std::ptr::null_mut()), "Developer tools");
            let mut client = handlers::popup_client(String::new());
            host.show_dev_tools(Some(&info), Some(&mut client), Some(&BrowserSettings::default()), None);
        }
    }

    pub fn zoom_factor(&self) -> f64 {
        self.host().map_or(1.0, |h| 1.2f64.powf(h.zoom_level()))
    }

    pub fn set_muted(&self, muted: bool) -> Result<()> {
        self.host()?.set_audio_muted(i32::from(muted));
        Ok(())
    }

    /// Whether anything on the page is playing sound.
    pub fn playing_audio(&self) -> bool {
        !self.state.audible.borrow().is_empty()
    }

    /// The processes drawing the page and its frames.
    pub fn processes(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.state.processes.borrow().values().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Freezes the page (hidden pages only), or lets it carry on.
    pub fn set_suspended(&self, suspended: bool) -> Result<()> {
        let state = if suspended { "frozen" } else { "active" };
        self.devtools("Page.setWebLifecycleState", &format!("{{\"state\":\"{state}\"}}"), |_| {})
    }

    /// The address of the page's icon, when it has named one.
    pub fn favicon_url(&self) -> Option<String> {
        Some(self.state.favicon.borrow().clone()).filter(|u| !u.is_empty())
    }

    /// Fetches a picture the way the page would (cookies and all), as PNG.
    pub fn download_image(&self, url: &str, done: impl FnOnce(Option<Vec<u8>>) + 'static) -> Result<()> {
        let mut callback = handlers::image(Box::new(done));
        self.host()?.download_image(Some(&CefString::from(url)), 1, 0, 0, Some(&mut callback));
        Ok(())
    }

    /// Downloads an address as if its link were saved.
    pub fn start_download(&self, url: &str) -> Result<()> {
        self.host()?.start_download(Some(&CefString::from(url)));
        Ok(())
    }

    /// The same, but nothing is saved until the program says where: `ask` gets a ticket and the
    /// place the engine would use, and `answer_save` with that ticket carries on (or cancels).
    pub fn save_as(&self, url: &str, ask: impl FnOnce(u64, PathBuf) + 'static) -> Result<()> {
        self.state.saving.borrow_mut().insert(url.to_string(), Box::new(ask));
        self.start_download(url)
    }

    pub fn print_to_pdf(&self, path: &Path, done: impl FnOnce(bool) + 'static) -> Result<()> {
        let mut callback = handlers::printed(Box::new(done));
        let settings = PdfPrintSettings { print_background: 1, ..Default::default() };
        self.host()?.print_to_pdf(Some(&CefString::from(path.to_string_lossy().as_ref())), Some(&settings), Some(&mut callback));
        Ok(())
    }

    pub fn edit(&self, command: Edit) -> Result<()> {
        let browser = self.state.browser.borrow().clone().ok_or(Error::Closed)?;
        let frame = browser.focused_frame().ok_or(Error::Closed)?;
        match command {
            Edit::Undo => frame.undo(),
            Edit::Redo => frame.redo(),
            Edit::Cut => frame.cut(),
            Edit::Copy => frame.copy(),
            Edit::Paste => frame.paste(),
            Edit::SelectAll => frame.select_all(),
        }
        Ok(())
    }

    /// The developer tools, on what is at this point of the page.
    pub fn inspect_at(&self, x: i32, y: i32) {
        if !self.state.devtools {
            return;
        }
        if let Ok(host) = self.host() {
            let info = WindowInfo::default().set_as_popup(sys::HWND(std::ptr::null_mut()), "Developer tools");
            let mut client = handlers::popup_client(String::new());
            host.show_dev_tools(Some(&info), Some(&mut client), Some(&BrowserSettings::default()), Some(&Point { x, y }));
        }
    }

    pub fn print(&self) -> Result<()> {
        self.host()?.print();
        Ok(())
    }

    /// Cookies and cache of this view's profile.
    pub fn clear_all_browsing_data(&self) -> Result<()> {
        self.devtools("Network.clearBrowserCache", "{}", |_| {})?;
        self.devtools("Network.clearBrowserCookies", "{}", |_| {})
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        // After shutdown the engine is gone: nothing to close.
        if runtime::running() && state(self.view.state.id).is_some() {
            close(&self.view.state);
        }
    }
}
