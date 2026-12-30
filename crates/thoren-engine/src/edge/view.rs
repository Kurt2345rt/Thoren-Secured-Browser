//! A view: one WebView2 in a window of its own inside a program window. `wry` makes it and serves
//! Thoren's own pages; what else the browser needs to hear is added in hooks.rs.

use super::{download, hooks, popups, setup, Download};
use crate::{
    Edit, Error, Filtered, LoadResult, MenuRow, MenuTarget, Navigation, NewWindowFeatures, NewWindowResponse, PageLoadEvent, PermissionAsk, PermissionKind,
    PermissionResponse, Rect, Result, Verdict, Crash, WebViewId,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, AddScriptToExecuteOnDocumentCreatedCompletedHandler, CallDevToolsProtocolMethodCompletedHandler, ExecuteScriptCompletedHandler};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::HWND;
use wry::{WebViewBuilderExtWindows, WebViewExtWindows};

type ProtocolFn = dyn Fn(WebViewId, http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>>;
type IpcFn = dyn Fn(http::Request<String>);
type NewWindowFn = dyn Fn(String, NewWindowFeatures) -> NewWindowResponse;
type DownloadFn = dyn FnMut(String, &mut PathBuf, bool) -> bool;
type KeyFn = dyn Fn(&KeyPress) -> bool;
type Filter = dyn Fn(&mut Filtered) -> Verdict + Send + Sync;
/// Parameters (JSON) and the session it came from ("" for the page itself).
type Listen = Rc<dyn Fn(&str, &str)>;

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

#[derive(Default)]
pub(crate) struct Handlers {
    pub protocols: HashMap<String, Box<ProtocolFn>>,
    pub ipc: Option<Box<IpcFn>>,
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
    name: String,
    web: RefCell<Option<wry::WebView>>,
    pub core: ICoreWebView2,
    pub controller: ICoreWebView2Controller,
    pub env: ICoreWebView2Environment,
    /// The view's own window.
    window: HWND,
    pub parent: Cell<HWND>,
    bounds: Cell<Rect>,
    pub handlers: Rc<Handlers>,
    private: bool,
    see_through: bool,
    devtools: bool,
    shown: Cell<bool>,
    /// Made without an address: the empty first page is not reported.
    pub blank: Cell<bool>,
    /// The number of the page's latest navigation.
    pub navigation: Cell<u64>,
    /// Whether the starting blank page has been looked for (hooks.rs).
    pub tidied: Cell<bool>,
    pub hooks: RefCell<Hooks>,
    pub keys: RefCell<Option<Rc<KeyFn>>>,
    pub filter: RefCell<Option<Arc<Filter>>>,
    pub favicon: RefCell<String>,
    /// Permission questions the program has not answered yet.
    pub asks: RefCell<HashMap<u64, (ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral)>>,
    /// Links to other programs are reported.
    pub external: Cell<bool>,
    listeners: RefCell<Vec<(String, Listen)>>,
    /// The processes drawing the page, as last looked up.
    processes: Rc<RefCell<Vec<u32>>>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<u32, Rc<ViewState>>> = RefCell::new(HashMap::new());
    static CONTEXTS: RefCell<HashMap<PathBuf, wry::WebContext>> = RefCell::new(HashMap::new());
    /// Data folders whose extensions are already loaded.
    static EXTENDED: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
}

static NEXT: AtomicU32 = AtomicU32::new(1);

/// Added to views without zoom keys: swallows the wheel with Ctrl held and pinching.
const NO_ZOOM: &str = "(() => { const stop = (e) => { if (e.ctrlKey) e.preventDefault(); }; addEventListener('wheel', stop, { passive: false, capture: true }); addEventListener('touchmove', (e) => { if (e.touches.length > 1) e.preventDefault(); }, { passive: false, capture: true }); })();";

/// Frames get the same `window.ipc` as the page itself.
const FRAME_IPC: &str = "(() => { if (window.top === window || window.ipc || !(window.chrome && chrome.webview)) return; const send = chrome.webview.postMessage.bind(chrome.webview); Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: (s) => send(String(s)) }) }); })();";

/// The engine does not say when a page uses the camera or microphone, so the page's own calls are
/// watched and the count of live tracks is reported. Only the badge on the tab depends on it.
pub(crate) const CAPTURE_PREFIX: &str = "__thoren_capture:";
const CAPTURE: &str = "(() => { const devices = navigator.mediaDevices; if (window.top !== window || !devices || !(window.chrome && chrome.webview)) return; const send = chrome.webview.postMessage.bind(chrome.webview); const live = new Set(); let last = '00'; const tell = () => { for (const t of live) if (t.readyState === 'ended') live.delete(t); const now = ([...live].some((t) => t.kind === 'video') ? '1' : '0') + ([...live].some((t) => t.kind === 'audio') ? '1' : '0'); if (now !== last) { last = now; send('__thoren_capture:' + now); } }; for (const name of ['getUserMedia', 'getDisplayMedia']) { const real = devices[name] && devices[name].bind(devices); if (!real) continue; devices[name] = async (...a) => { const stream = await real(...a); for (const t of stream.getTracks()) { live.add(t); t.addEventListener('ended', tell); const stop = t.stop.bind(t); t.stop = () => { stop(); tell(); }; } tell(); return stream; }; } setInterval(tell, 2000); })();";

/// Lets wry hold a handler that must only ever run on this thread, which is where WebView2 calls it.
struct OnThread<T>(T, std::thread::ThreadId);
unsafe impl<T> Send for OnThread<T> {}
unsafe impl<T> Sync for OnThread<T> {}
impl<T> OnThread<T> {
    fn new(value: T) -> OnThread<T> {
        OnThread(value, std::thread::current().id())
    }
    fn get(&self) -> &T {
        assert_eq!(self.1, std::thread::current().id(), "a view's handler ran off the main thread");
        &self.0
    }
}

pub(crate) fn state(id: u32) -> Option<Rc<ViewState>> {
    VIEWS.with_borrow(|v| v.get(&id).cloned())
}

pub(crate) fn close_all() {
    let views: Vec<Rc<ViewState>> = VIEWS.with_borrow(|v| v.values().cloned().collect());
    for view in views {
        close(&view);
    }
    download::forget_all();
    CONTEXTS.with_borrow_mut(|c| c.clear());
}

fn close(view: &ViewState) {
    VIEWS.with_borrow_mut(|v| v.remove(&view.id));
    *view.hooks.borrow_mut() = Hooks::default();
    *view.filter.borrow_mut() = None;
    view.listeners.borrow_mut().clear();
    for (_, (args, deferral)) in view.asks.borrow_mut().drain() {
        unsafe {
            let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
            let _ = deferral.Complete();
        }
    }
    if let Ok(mut web) = view.web.try_borrow_mut() {
        web.take();
    }
}

/// WebView2 closes a view at once, so a program window never has to wait.
pub fn closing_in<W: HasWindowHandle>(_window: &W) -> bool {
    false
}

/// Nothing to reset: answers are never saved in the engine's profile (hooks.rs).
pub fn reset_permissions(_answers: &[(String, PermissionKind)]) {}

fn hwnd_of<W: HasWindowHandle>(window: &W) -> Result<HWND> {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => Ok(HWND(h.hwnd.get() as *mut _)),
        _ => Err(Error::Browser),
    }
}

fn wry_rect(rect: Rect) -> wry::Rect {
    wry::Rect { position: rect.position, size: rect.size }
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

    /// Clear parts of the page show what is behind the view.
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

    /// Set for every view by what was asked for at start.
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

    fn make<W: HasWindowHandle>(mut self, window: &W, child: bool) -> Result<WebView> {
        let Some(setup) = setup() else { return Err(Error::NotStarted) };
        let parent = hwnd_of(window)?;
        if !self.zoom_keys {
            self.scripts.push((NO_ZOOM.to_string(), false));
        }
        self.scripts.push((FRAME_IPC.to_string(), false));
        self.scripts.push((CAPTURE.to_string(), true));
        let bounds = self.bounds.unwrap_or_default();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = self.context.as_ref().and_then(|c| c.dir.clone()).map_or_else(|| setup.data_dir.clone(), |d| super::user_data_folder(&d));
        let _ = std::fs::create_dir_all(&dir);

        let handlers = Rc::new(std::mem::take(&mut self.handlers));
        // Taken out while the view is made: making it runs the message loop, which can make another.
        let mut context = CONTEXTS.with_borrow_mut(|c| c.remove(&dir)).unwrap_or_else(|| wry::WebContext::new(Some(dir.clone())));
        let built = {
            let mut builder = wry::WebViewBuilder::new_with_web_context(&mut context)
                .with_visible(self.visible)
                .with_focused(self.focused && self.visible)
                .with_incognito(self.incognito)
                .with_https_scheme(self.https)
                .with_hotkeys_zoom(self.zoom_keys)
                .with_browser_accelerator_keys(self.browser_keys)
                .with_devtools(self.devtools)
                .with_additional_browser_args(setup.arguments.clone())
                .with_browser_extensions_enabled(!setup.extensions.is_empty());
            if self.see_through {
                builder = builder.with_transparent(true).with_background_color((0, 0, 0, 0));
            } else if let Some(colour) = self.background {
                builder = builder.with_background_color(colour);
            }
            if child {
                builder = builder.with_bounds(wry_rect(bounds));
            }
            for (script, main_only) in &self.scripts {
                builder = builder.with_initialization_script_for_main_only(script.clone(), *main_only);
            }
            for name in handlers.protocols.keys() {
                let held = OnThread::new((handlers.clone(), name.clone()));
                builder = builder.with_custom_protocol(name.clone(), move |view, request| {
                    let (handlers, name) = held.get();
                    match handlers.protocols.get(name) {
                        Some(serve) => serve(view, request),
                        None => http::Response::new(Cow::Borrowed(&[][..])),
                    }
                });
            }
            let told = handlers.clone();
            builder = builder.with_ipc_handler(move |request: http::Request<String>| {
                if let Some(flags) = request.body().strip_prefix(CAPTURE_PREFIX) {
                    let flags = flags.as_bytes();
                    if flags.len() == 2 {
                        hooks::captured(id, flags[0] == b'1', flags[1] == b'1');
                    }
                    return;
                }
                if let Some(handler) = &told.ipc {
                    handler(request);
                }
            });
            let told = handlers.clone();
            builder = builder.with_document_title_changed_handler(move |title| {
                let Some(view) = state(id) else { return };
                let (false, Some(handler)) = (view.blank.get() || title == "about:blank", &told.title) else { return };
                handler(title);
            });
            let told = handlers.clone();
            builder = builder.with_on_page_load_handler(move |event, url| {
                let Some(view) = state(id) else { return };
                let (false, Some(handler)) = (view.blank.get(), &told.load) else { return };
                let event = match event {
                    wry::PageLoadEvent::Started => PageLoadEvent::Started,
                    wry::PageLoadEvent::Finished => PageLoadEvent::Finished,
                };
                handler(event, url);
            });
            let told = handlers.clone();
            let (private, arguments, extensions) = (self.incognito, setup.arguments.clone(), !setup.extensions.is_empty());
            builder = builder.with_new_window_req_handler(move |url, features| {
                let asked = NewWindowFeatures { size: features.size, position: features.position };
                if told.new_window.as_ref().map_or(NewWindowResponse::Allow, |h| h(url, asked)) == NewWindowResponse::Deny {
                    return wry::NewWindowResponse::Deny;
                }
                // Allowed: in a window of Thoren's own, so the block lists run in it too.
                let mut from = PWSTR::null();
                let from = if unsafe { features.opener.webview.Source(&mut from) }.is_ok() { take_pwstr(from) } else { String::new() };
                let size = features.size.map(|s| (s.width, s.height));
                let ask = popups::Ask { environment: features.opener.environment, from, size, private, arguments: arguments.clone(), extensions };
                match popups::open(ask) {
                    Some(webview) => wry::NewWindowResponse::Create { webview },
                    None => wry::NewWindowResponse::Deny,
                }
            });
            if child {
                builder.build_as_child(window)
            } else {
                builder.build(window)
            }
        };
        CONTEXTS.with_borrow_mut(|c| c.insert(dir.clone(), context));
        let web = built.map_err(|e| {
            if cfg!(debug_assertions) {
                eprintln!("view not made: {e}");
            }
            Error::Browser
        })?;

        let core = web.webview();
        let state = Rc::new(ViewState {
            id,
            name: format!("view-{id}"),
            window: web.hwnd(),
            controller: web.controller(),
            env: web.environment(),
            core,
            web: RefCell::new(Some(web)),
            parent: Cell::new(parent),
            bounds: Cell::new(bounds),
            handlers,
            private: self.incognito,
            see_through: self.see_through,
            devtools: self.devtools,
            shown: Cell::new(self.visible),
            blank: Cell::new(self.url.is_none()),
            navigation: Cell::new(0),
            tidied: Cell::new(false),
            hooks: Default::default(),
            keys: Default::default(),
            filter: Default::default(),
            favicon: Default::default(),
            asks: Default::default(),
            external: Cell::new(false),
            listeners: Default::default(),
            processes: Default::default(),
        });
        VIEWS.with_borrow_mut(|v| v.insert(id, state.clone()));
        hooks::attach(&state);
        if !setup.extensions.is_empty() && !self.incognito && EXTENDED.with_borrow_mut(|e| e.insert(dir.clone())) {
            hooks::load_extensions(&state.core, &dir, &setup.extensions);
        }
        let view = WebView { view: View { state } };
        // Loaded once everything is listening.
        if let Some(url) = &self.url {
            view.load_url(url)?;
        }
        Ok(view)
    }
}

impl Default for WebViewBuilder<'_> {
    fn default() -> Self {
        WebViewBuilder::new()
    }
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

impl Drop for WebView {
    fn drop(&mut self) {
        if state(self.view.state.id).is_some() {
            close(&self.view.state);
        }
    }
}

impl View {
    pub(crate) fn of(state: Rc<ViewState>) -> View {
        View { state }
    }

    /// Runs `f` on the view while it is open.
    fn web<T>(&self, f: impl FnOnce(&wry::WebView) -> wry::Result<T>) -> Result<T> {
        let web = self.state.web.try_borrow().map_err(|_| Error::Closed)?;
        let web = web.as_ref().ok_or(Error::Closed)?;
        f(web).map_err(|_| Error::Closed)
    }

    fn open(&self) -> Result<&ViewState> {
        if state(self.state.id).is_some() {
            Ok(&self.state)
        } else {
            Err(Error::Closed)
        }
    }

    pub fn id(&self) -> WebViewId<'_> {
        &self.state.name
    }

    pub fn number(&self) -> u32 {
        self.state.id
    }

    pub fn is_private(&self) -> bool {
        self.state.private
    }

    /// The window the view is in (moving or restacking it moves the view).
    pub fn window(&self) -> HWND {
        self.state.window
    }

    pub fn evaluate_script(&self, script: &str) -> Result<()> {
        self.web(|w| w.evaluate_script(script))
    }

    /// Runs `script` and hands back its value as JSON ("null" if it has none or fails).
    pub fn evaluate_script_with_callback(&self, script: &str, callback: impl FnOnce(String) + 'static) -> Result<()> {
        let view = self.open()?;
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |result, json: String| {
            callback(if result.is_ok() && !json.is_empty() { json } else { "null".into() });
            Ok(())
        }));
        unsafe { view.core.ExecuteScript(&HSTRING::from(script), &done) }.map_err(Error::Window)
    }

    pub fn devtools(&self, method: &str, params: &str, done: impl FnOnce(std::result::Result<String, String>) + 'static) -> Result<()> {
        self.devtools_in("", method, params, done)
    }

    /// One call of the developer tools protocol, in the page ("") or one of its sessions.
    pub fn devtools_in(&self, session: &str, method: &str, params: &str, done: impl FnOnce(std::result::Result<String, String>) + 'static) -> Result<()> {
        let view = self.open()?;
        // Scripts for the pages to come go in by WebView2's own call: the developer tools' one is
        // too late for the navigation it is added during, and the block lists' scripts must be first.
        if session.is_empty() && method.ends_with("ScriptToEvaluateOnNewDocument") {
            let asked: serde_json::Value = serde_json::from_str(params).unwrap_or_default();
            if method == "Page.addScriptToEvaluateOnNewDocument" {
                let source = asked["source"].as_str().unwrap_or_default();
                let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, id: String| {
                    done(match result {
                        Ok(()) => Ok(serde_json::json!({ "identifier": id }).to_string()),
                        Err(e) => Err(serde_json::json!({ "message": e.message() }).to_string()),
                    });
                    Ok(())
                }));
                return unsafe { view.core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(source), &added) }.map_err(Error::Window);
            }
            let id = asked["identifier"].as_str().unwrap_or_default();
            unsafe { view.core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id))? };
            done(Ok("{}".into()));
            return Ok(());
        }
        let params = HSTRING::from(if params.trim().is_empty() { "{}" } else { params });
        let method = HSTRING::from(method);
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json: String| {
            done(match result {
                Ok(()) => Ok(json),
                Err(e) => Err(serde_json::json!({ "message": e.message(), "detail": json }).to_string()),
            });
            Ok(())
        }));
        unsafe {
            if session.is_empty() {
                view.core.CallDevToolsProtocolMethod(&method, &params, &done)
            } else {
                view.core.cast::<ICoreWebView2_11>()?.CallDevToolsProtocolMethodForSession(&HSTRING::from(session), &method, &params, &done)
            }
        }
        .map_err(Error::Window)
    }

    /// Hears every developer tools event of this name (after enabling its domain).
    pub fn on_devtools_event(&self, method: &str, handler: impl Fn(&View, &str, &str) + 'static) {
        let id = self.state.id;
        let listen: Listen = Rc::new(move |params: &str, session: &str| {
            if let Some(state) = state(id) {
                handler(&View { state }, params, session);
            }
        });
        let fresh = !self.state.listeners.borrow().iter().any(|(m, _)| m == method);
        self.state.listeners.borrow_mut().push((method.to_string(), listen));
        if fresh {
            hooks::hear_devtools(&self.state, method);
        }
    }

    pub(crate) fn heard(state: &ViewState, method: &str, params: &str, session: &str) {
        let handlers: Vec<Listen> = state.listeners.borrow().iter().filter(|(m, _)| m == method).map(|(_, h)| h.clone()).collect();
        for handler in handlers {
            handler(params, session);
        }
    }

    pub fn on_key(&self, handler: impl Fn(&KeyPress) -> bool + 'static) {
        *self.state.keys.borrow_mut() = Some(Rc::new(handler));
    }

    pub fn on_close_request(&self, handler: impl Fn(&View) + 'static) {
        self.state.hooks.borrow_mut().close.push(Rc::new(handler));
    }

    pub fn on_focus(&self, handler: impl Fn(&View) + 'static) {
        self.state.hooks.borrow_mut().focus.push(Rc::new(handler));
    }

    pub fn on_fullscreen(&self, handler: impl Fn(&View, bool) + 'static) {
        self.state.hooks.borrow_mut().fullscreen.push(Rc::new(handler));
    }

    pub fn on_zoom(&self, handler: impl Fn(&View, f64) + 'static) {
        self.state.hooks.borrow_mut().zoom.push(Rc::new(handler));
    }

    pub fn on_navigation(&self, handler: impl Fn(&View, &Navigation) -> bool + 'static) {
        self.state.hooks.borrow_mut().navigation.push(Rc::new(handler));
    }

    pub fn on_address(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.hooks.borrow_mut().address.push(Rc::new(handler));
    }

    pub fn on_load_result(&self, handler: impl Fn(&View, &LoadResult) + 'static) {
        self.state.hooks.borrow_mut().load.push(Rc::new(handler));
    }

    pub fn on_crash(&self, handler: impl Fn(&View, Crash) + 'static) {
        self.state.hooks.borrow_mut().crash.push(Rc::new(handler));
    }

    pub fn on_context_menu(&self, handler: impl Fn(&View, &MenuTarget) -> Vec<MenuRow> + 'static) {
        self.state.hooks.borrow_mut().menu.push(Rc::new(handler));
    }

    pub fn on_favicon(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.hooks.borrow_mut().favicon.push(Rc::new(handler));
    }

    pub fn on_capture(&self, handler: impl Fn(&View, bool, bool) + 'static) {
        self.state.hooks.borrow_mut().capture.push(Rc::new(handler));
    }

    pub fn on_status(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.hooks.borrow_mut().status.push(Rc::new(handler));
    }

    pub fn on_external_link(&self, handler: impl Fn(&View, &str) + 'static) {
        self.state.external.set(true);
        self.state.hooks.borrow_mut().external.push(Rc::new(handler));
    }

    pub fn on_download(&self, handler: impl Fn(&View, &Download) + 'static) {
        self.state.hooks.borrow_mut().download.push(Rc::new(handler));
    }

    pub fn on_permission(&self, handler: impl Fn(&View, &PermissionAsk) + 'static) {
        self.state.hooks.borrow_mut().permission.push(Rc::new(handler));
    }

    pub fn answer_permission(&self, id: u64, allow: bool) {
        let waiting = self.state.asks.borrow_mut().remove(&id);
        if let Some((args, deferral)) = waiting {
            unsafe {
                let _ = args.SetState(if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY });
                let _ = deferral.Complete();
            }
        }
    }

    /// Asked about every request of the page, its frames and its service workers.
    pub fn set_request_filter(&self, filter: impl Fn(&mut Filtered) -> Verdict + Send + Sync + 'static) {
        *self.state.filter.borrow_mut() = Some(Arc::new(filter));
    }

    /// Switches JavaScript on or off, from this view's next page load on.
    pub fn set_site_scripts(&self, _url: &str, allowed: bool) -> Result<()> {
        let view = self.open()?;
        unsafe { view.core.Settings()?.SetIsScriptEnabled(allowed)? };
        Ok(())
    }

    pub fn on_frame_message(&self, handler: impl Fn(http::Request<String>) + 'static) {
        *self.state.handlers.frame_ipc.borrow_mut() = Some(Rc::new(handler));
    }

    pub fn load_url(&self, url: &str) -> Result<()> {
        if url != "about:blank" {
            self.state.blank.set(false);
        }
        self.web(|w| w.load_url(url))
    }

    pub fn url(&self) -> Result<String> {
        let view = self.open()?;
        let mut source = PWSTR::null();
        unsafe { view.core.Source(&mut source)? };
        Ok(take_pwstr(source))
    }

    pub fn reload(&self) -> Result<()> {
        unsafe { self.open()?.core.Reload()? };
        Ok(())
    }

    pub fn go_back(&self) -> Result<()> {
        unsafe { self.open()?.core.GoBack()? };
        Ok(())
    }

    pub fn go_forward(&self) -> Result<()> {
        unsafe { self.open()?.core.GoForward()? };
        Ok(())
    }

    pub fn can_go_back(&self) -> Result<bool> {
        let mut on = BOOL::default();
        unsafe { self.open()?.core.CanGoBack(&mut on)? };
        Ok(on.as_bool())
    }

    pub fn can_go_forward(&self) -> Result<bool> {
        let mut on = BOOL::default();
        unsafe { self.open()?.core.CanGoForward(&mut on)? };
        Ok(on.as_bool())
    }

    pub fn set_bounds(&self, bounds: Rect) -> Result<()> {
        self.state.bounds.set(bounds);
        self.web(|w| w.set_bounds(wry_rect(bounds)))
    }

    /// Moves the view into another program window, its page carrying on as it is.
    pub fn set_parent<W: HasWindowHandle>(&self, parent: &W) -> Result<()> {
        let parent = hwnd_of(parent)?;
        self.web(|w| w.reparent(parent.0 as isize))?;
        self.state.parent.set(parent);
        self.set_bounds(self.state.bounds.get())
    }

    pub fn bounds(&self) -> Result<Rect> {
        Ok(self.state.bounds.get())
    }

    pub fn set_visible(&self, visible: bool) -> Result<()> {
        if self.state.shown.replace(visible) == visible {
            return Ok(());
        }
        self.web(|w| w.set_visible(visible))
    }

    /// WebView2 keeps no picture to throw away.
    pub fn forget_picture(&self) {}

    pub fn is_see_through(&self) -> bool {
        self.state.see_through
    }

    pub fn focus(&self) -> Result<()> {
        self.web(|w| w.focus())
    }

    pub fn focus_parent(&self) -> Result<()> {
        self.web(|w| w.focus_parent())
    }

    /// 1.0 is normal size.
    pub fn zoom(&self, factor: f64) -> Result<()> {
        self.web(|w| w.zoom(factor.max(0.1)))
    }

    pub fn set_background_color(&self, colour: (u8, u8, u8, u8)) -> Result<()> {
        if self.state.see_through {
            return Ok(());
        }
        self.web(|w| w.set_background_color(colour))
    }

    pub fn open_devtools(&self) {
        if self.state.devtools {
            if let Ok(view) = self.open() {
                let _ = unsafe { view.core.OpenDevToolsWindow() };
            }
        }
    }

    pub fn zoom_factor(&self) -> f64 {
        let mut factor = 1.0;
        if let Ok(view) = self.open() {
            let _ = unsafe { view.controller.ZoomFactor(&mut factor) };
        }
        factor
    }

    pub fn set_muted(&self, muted: bool) -> Result<()> {
        unsafe { self.open()?.core.cast::<ICoreWebView2_8>()?.SetIsMuted(muted)? };
        Ok(())
    }

    pub fn playing_audio(&self) -> bool {
        let Ok(view) = self.open() else { return false };
        let mut on = BOOL::default();
        if let Ok(core) = view.core.cast::<ICoreWebView2_8>() {
            let _ = unsafe { core.IsDocumentPlayingAudio(&mut on) };
        }
        on.as_bool()
    }

    /// The processes drawing the page and its frames: as last looked up, and looked up again now.
    pub fn processes(&self) -> Vec<u32> {
        if let Ok(view) = self.open() {
            hooks::find_processes(view, self.state.processes.clone());
        }
        self.state.processes.borrow().clone()
    }

    /// Freezes the page (hidden pages only), or lets it carry on.
    pub fn set_suspended(&self, suspended: bool) -> Result<()> {
        hooks::suspend(&self.open()?.core, suspended);
        Ok(())
    }

    pub fn favicon_url(&self) -> Option<String> {
        Some(self.state.favicon.borrow().clone()).filter(|u| !u.is_empty())
    }

    /// The page's icon, as PNG. WebView2 only hands out the icon of the page being shown.
    pub fn download_image(&self, _url: &str, done: impl FnOnce(Option<Vec<u8>>) + 'static) -> Result<()> {
        hooks::favicon_png(&self.open()?.core, Box::new(done));
        Ok(())
    }

    /// Downloads an address as if its link were saved.
    pub fn start_download(&self, url: &str) -> Result<()> {
        let script = format!(
            "(() => {{ const a = document.createElement('a'); a.href = {}; a.download = ''; a.rel = 'noopener'; document.documentElement.appendChild(a); a.click(); a.remove(); }})()",
            serde_json::Value::String(url.to_string())
        );
        self.evaluate_script(&script)
    }

    /// The same, but nothing is saved until the program says where: `ask` gets a ticket and the
    /// suggested place, and `answer_save` with that ticket carries on (or cancels). The file is
    /// read with the page's own cookies and written by Thoren.
    pub fn save_as(&self, url: &str, ask: impl FnOnce(u64, PathBuf) + 'static) -> Result<()> {
        let id = self.state.id;
        let address = url.to_string();
        let got = move |bytes: Option<Vec<u8>>| {
            let Some(view) = state(id) else { return };
            let Some(bytes) = bytes else {
                // Not readable from here: the engine's own download takes it instead.
                let _ = View::of(view).start_download(&address);
                return;
            };
            let mut path = hooks::downloads_folder().join(hooks::file_name_of(&address));
            let allowed = match &view.handlers.download {
                Some(handler) => handler.try_borrow_mut().is_ok_and(|mut handler| handler(address.clone(), &mut path, true)),
                None => true,
            };
            if !allowed {
                return;
            }
            let ticket = download::wait(Box::new(move |to: Option<PathBuf>| {
                let Some(to) = to else { return };
                if std::fs::write(&to, &bytes).is_err() {
                    return;
                }
                let Some(view) = state(id) else { return };
                let done = download::finished(address, to, bytes.len() as i64);
                let handlers: Vec<_> = view.hooks.borrow().download.clone();
                let handle = View::of(view);
                for handler in handlers {
                    handler(&handle, &done);
                }
            }));
            ask(ticket, path);
        };
        hooks::read_resource(self, url, Box::new(got));
        Ok(())
    }

    pub fn print_to_pdf(&self, path: &Path, done: impl FnOnce(bool) + 'static) -> Result<()> {
        let view = self.open()?;
        let done = webview2_com::PrintToPdfCompletedHandler::create(Box::new(move |result, ok: bool| {
            done(result.is_ok() && ok);
            Ok(())
        }));
        unsafe { view.core.cast::<ICoreWebView2_7>()?.PrintToPdf(&HSTRING::from(path.as_os_str()), None, &done)? };
        Ok(())
    }

    /// The editing commands, on whatever in the page has the keyboard.
    pub fn edit(&self, command: Edit) -> Result<()> {
        let name = match command {
            Edit::Undo => "undo",
            Edit::Redo => "redo",
            Edit::Cut => "cut",
            Edit::Copy => "copy",
            Edit::Paste => "paste",
            Edit::SelectAll => "selectAll",
        };
        self.devtools("Input.dispatchKeyEvent", &serde_json::json!({ "type": "keyDown", "commands": [name] }).to_string(), |_| {})
    }

    pub fn inspect_at(&self, _x: i32, _y: i32) {
        self.open_devtools();
    }

    pub fn print(&self) -> Result<()> {
        self.web(|w| w.print())
    }

    pub fn clear_all_browsing_data(&self) -> Result<()> {
        self.web(|w| w.clear_all_browsing_data())
    }
}
