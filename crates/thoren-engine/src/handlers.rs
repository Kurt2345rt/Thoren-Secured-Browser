//! What the engine tells a view: its pages loading, new windows, downloads, permissions, keys and
//! messages. All of it arrives on the main thread, except requests (protocol.rs).

use crate::{
    download, osr, protocol, renderer, view, window, Crash, KeyPress, LoadError, LoadResult, MenuMedia, MenuRow, MenuTarget, Navigation, NewWindowFeatures,
    NewWindowResponse, PageLoadEvent, PermissionAsk, PermissionKind, PermissionResponse, View,
};
use cef::{rc::Rc as _, *};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Foundation::HWND;

pub(crate) fn client(id: u32, window: HWND, net: Arc<protocol::Net>, see_through: bool) -> Client {
    ViewClient::new(id, window.0 as isize, net, see_through)
}

/// The first of the engine's own menu numbers we may use.
const MENU_FIRST: i32 = 26500;

type ImageDone = Box<dyn FnOnce(Option<Vec<u8>>)>;
type PrintDone = Box<dyn FnOnce(bool)>;

pub(crate) fn image(done: ImageDone) -> DownloadImageCallback {
    Picture::new(Rc::new(RefCell::new(Some(done))))
}

pub(crate) fn printed(done: PrintDone) -> PdfPrintCallback {
    Printed::new(Rc::new(RefCell::new(Some(done))))
}

wrap_download_image_callback! {
    struct Picture {
        done: Rc<RefCell<Option<ImageDone>>>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let png = image.and_then(|image| {
                let (mut width, mut height) = (0, 0);
                let binary = image.as_png(1.0, 1, Some(&mut width), Some(&mut height))?;
                let mut bytes = vec![0; binary.size()];
                let got = binary.data(Some(&mut bytes), 0);
                bytes.truncate(got);
                Some(bytes).filter(|b| !b.is_empty())
            });
            if let Some(done) = self.done.borrow_mut().take() {
                done(png);
            }
        }
    }
}

wrap_pdf_print_callback! {
    struct Printed {
        done: Rc<RefCell<Option<PrintDone>>>,
    }

    impl PdfPrintCallback {
        fn on_pdf_print_finished(&self, _path: Option<&CefString>, ok: ::std::os::raw::c_int) {
            if let Some(done) = self.done.borrow_mut().take() {
                done(ok != 0);
            }
        }
    }
}

/// `from`: the address of the page that opened the window.
pub(crate) fn popup_client(from: String) -> Client {
    PopupClient::new(from)
}

thread_local! {
    /// Windows the engine opened itself (sign-in pop-ups, developer tools), so they can be closed.
    static POPUPS: RefCell<HashMap<i32, Browser>> = RefCell::new(HashMap::new());
}

pub(crate) fn close_popups() {
    let popups: Vec<Browser> = POPUPS.with_borrow(|p| p.values().cloned().collect());
    for popup in popups {
        if let Some(host) = popup.host() {
            host.close_browser(1);
        }
    }
}

fn ask_new_window(id: u32, url: String, features: NewWindowFeatures) -> NewWindowResponse {
    let Some(view) = view::state(id) else { return NewWindowResponse::Deny };
    view.handlers.new_window.as_ref().map_or(NewWindowResponse::Allow, |handler| handler(url, features))
}

fn text_of(value: &CefStringUserfree) -> String {
    CefString::from(value).to_string()
}

wrap_client! {
    struct ViewClient {
        id: u32,
        window: isize,
        net: Arc<protocol::Net>,
        see_through: bool,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(Life::new(self.id, self.window, self.see_through))
        }

        fn render_handler(&self) -> Option<RenderHandler> {
            self.see_through.then(|| osr::render_handler(self.id))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(Loading::new(self.id))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Display::new(self.id))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(Requests::new(self.id, self.net.clone()))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(Focus::new(self.id))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(Menus::new(self.id))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(Downloads::new(self.id))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(Permissions::new(self.id))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(Keys::new(self.id))
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let Some(message) = message else { return 0 };
            let name = text_of(&message.name());
            if ![renderer::MESSAGE, renderer::FRAME, renderer::SOUND, renderer::GONE, renderer::RESIZED].contains(&name.as_str()) {
                return 0;
            }
            let (Some(frame), Some(view)) = (frame, view::state(self.id)) else { return 1 };
            let arguments = message.argument_list();
            match name.as_str() {
                renderer::MESSAGE => {
                    let body = arguments.map(|l| text_of(&l.string(0))).unwrap_or_default();
                    // The address of the frame that sent it, as the engine knows it (a page cannot fake it).
                    let uri = text_of(&frame.url()).parse::<http::Uri>().unwrap_or_default();
                    let Ok(request) = http::Request::builder().uri(uri).body(body) else { return 1 };
                    if frame.is_main() != 0 {
                        if let Some(handler) = &view.handlers.ipc {
                            handler(request);
                        }
                    } else {
                        let handler = view.handlers.frame_ipc.borrow().clone();
                        if let Some(handler) = handler {
                            handler(request);
                        }
                    }
                }
                renderer::FRAME => {
                    let process = arguments.map_or(0, |l| l.int(0));
                    view.processes.borrow_mut().insert(text_of(&frame.identifier()), process as u32);
                    view.audible.borrow_mut().remove(&text_of(&frame.identifier()));
                }
                renderer::RESIZED => {
                    if let Some(level) = view.host().map(|h| h.zoom_level()) {
                        zoomed(&view, level);
                    }
                }
                renderer::SOUND => {
                    let on = arguments.is_some_and(|l| l.bool(0) != 0);
                    let id = text_of(&frame.identifier());
                    if on {
                        view.audible.borrow_mut().insert(id);
                    } else {
                        view.audible.borrow_mut().remove(&id);
                    }
                }
                _ => {
                    let id = text_of(&frame.identifier());
                    view.processes.borrow_mut().remove(&id);
                    view.audible.borrow_mut().remove(&id);
                }
            }
            1
        }
    }
}

wrap_life_span_handler! {
    struct Life {
        id: u32,
        window: isize,
        see_through: bool,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            view::LIVE.fetch_add(1, Ordering::AcqRel);
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            view::LIVE.fetch_sub(1, Ordering::AcqRel);
            // An off-screen page has no window of the engine's to take its window with it.
            if self.see_through {
                window::destroy(HWND(self.window as *mut _));
            }
            view::closed(self.id);
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            match view::state(self.id) {
                // The page asked to close itself: the program decides.
                Some(view) => {
                    let handlers = view.hooks(|h| &h.close);
                    let handle = View::of(view);
                    for handler in handlers {
                        handler(&handle);
                    }
                }
                // The view was dropped: its window goes, and the engine's with it. Returning 1 keeps
                // the engine from closing the whole program window instead. An off-screen page has
                // no engine window: the engine just goes on closing it.
                None if self.see_through => return 0,
                None => window::close_later(HWND(self.window as *mut _)),
            }
            1
        }

        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let url = target_url.map(|u| u.to_string()).unwrap_or_default();
            let features = popup_features
                .map(|f| NewWindowFeatures {
                    size: (f.width_set != 0 && f.height_set != 0).then(|| dpi::LogicalSize::new(f64::from(f.width), f64::from(f.height))),
                    position: (f.x_set != 0 && f.y_set != 0).then(|| dpi::LogicalPosition::new(f64::from(f.x), f64::from(f.y))),
                })
                .unwrap_or_default();
            match ask_new_window(self.id, url, features) {
                NewWindowResponse::Deny => 1,
                NewWindowResponse::Allow => {
                    if let Some(info) = window_info {
                        info.runtime_style = RuntimeStyle::ALLOY;
                    }
                    // Its own, so its title and loading are not taken for the opener's.
                    if let Some(client) = client {
                        let from = browser.and_then(|b| b.main_frame()).map(|f| text_of(&f.url())).unwrap_or_default();
                        *client = Some(popup_client(from));
                    }
                    0
                }
            }
        }
    }
}

// An allowed pop-up window has no tab, so it gets the same blocking here: its requests go through
// the block filter, and a page or further window it may not open is stopped.
wrap_client! {
    struct PopupClient {
        from: String,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PopupLife::new(self.from.clone()))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(PopupRequests::new(self.from.clone()))
        }
    }
}

wrap_request_handler! {
    struct PopupRequests {
        from: String,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return 0;
            }
            let Some(url) = request.map(|r| text_of(&r.url())) else { return 0 };
            if protocol::popup_may_open(&url, &self.from) {
                return 0;
            }
            // Nothing to show: the window goes too.
            if let Some(host) = browser.and_then(|b| b.host()) {
                host.close_browser(1);
            }
            1
        }

        fn resource_request_handler(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            let url = request.map(|r| text_of(&r.url()))?;
            let page = browser.and_then(|b| b.main_frame()).map(|f| text_of(&f.url())).filter(|u| u.starts_with("http")).unwrap_or_else(|| self.from.clone());
            protocol::popup_handler(page, &url)
        }
    }
}

wrap_life_span_handler! {
    struct PopupLife {
        from: String,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            // A window opening another window: allowed only where the lists have nothing against it.
            let url = target_url.map(|u| u.to_string()).unwrap_or_default();
            i32::from(!protocol::popup_may_open(&url, &self.from))
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            view::LIVE.fetch_add(1, Ordering::AcqRel);
            if let Some(browser) = browser {
                POPUPS.with_borrow_mut(|p| p.insert(browser.identifier(), browser.clone()));
            }
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            view::LIVE.fetch_sub(1, Ordering::AcqRel);
            if let Some(browser) = browser {
                POPUPS.with_borrow_mut(|p| p.remove(&browser.identifier()));
            }
        }
    }
}

wrap_load_handler! {
    struct Loading {
        id: u32,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            _can_go_back: ::std::os::raw::c_int,
            _can_go_forward: ::std::os::raw::c_int,
        ) {
            let Some(view) = view::state(self.id) else { return };
            let (false, Some(handler)) = (view.blank.get(), &view.handlers.load) else { return };
            let url = view.main_frame().map(|f| text_of(&f.url())).unwrap_or_default();
            handler(if is_loading != 0 { PageLoadEvent::Started } else { PageLoadEvent::Finished }, url);
        }

        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, http_status_code: ::std::os::raw::c_int) {
            let Some(frame) = frame.filter(|f| f.is_main() != 0) else { return };
            let Some(view) = view::state(self.id) else { return };
            if view.blank.get() || view.failed.get() {
                return;
            }
            let url = text_of(&frame.url());
            if url != "about:blank" {
                // The engine remembers zoom per site: the program hears what this page got.
                if let Some(host) = view.host() {
                    let level = host.zoom_level();
                    // A part of the browser itself zoomed before this was stopped goes back to size.
                    if !view.zoom_keys && level.abs() > 1e-6 {
                        host.set_zoom_level(0.0);
                    } else {
                        zoomed(&view, level);
                    }
                }
                report(view, LoadResult { navigation: 0, url, error: None, http_status: http_status_code });
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            let Some(view) = view::state(self.id) else { return };
            if view.blank.get() {
                return;
            }
            view.failed.set(true);
            let name = error_text.map(|t| t.to_string()).unwrap_or_default();
            let url = failed_url.map(|u| u.to_string()).unwrap_or_default();
            report(view, LoadResult { navigation: 0, url, error: Some(LoadError { code: error_code.get_raw(), name }), http_status: 0 });
        }
    }
}

fn report(view: Rc<view::ViewState>, mut result: LoadResult) {
    result.navigation = view.navigation.get();
    let handlers = view.hooks(|h| &h.load);
    let handle = View::of(view);
    for handler in handlers {
        handler(&handle, &result);
    }
}

wrap_display_handler! {
    struct Display {
        id: u32,
    }

    impl DisplayHandler {
        fn on_cursor_change(
            &self,
            _browser: Option<&mut Browser>,
            cursor: sys::HCURSOR,
            _type_: CursorType,
            _custom_cursor_info: Option<&CursorInfo>,
        ) -> ::std::os::raw::c_int {
            let Some(view) = view::state(self.id) else { return 0 };
            let Some(surface) = &view.surface else { return 0 };
            surface.set_cursor(cursor as isize);
            1
        }

        fn on_media_access_change(&self, _browser: Option<&mut Browser>, has_video_access: ::std::os::raw::c_int, has_audio_access: ::std::os::raw::c_int) {
            let Some(view) = view::state(self.id) else { return };
            let handlers = view.hooks(|h| &h.capture);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, has_video_access != 0, has_audio_access != 0);
            }
        }

        fn on_status_message(&self, _browser: Option<&mut Browser>, value: Option<&CefString>) {
            let Some(view) = view::state(self.id) else { return };
            let text = value.map(|v| v.to_string()).unwrap_or_default();
            let handlers = view.hooks(|h| &h.status);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, &text);
            }
        }

        fn on_tooltip(&self, _browser: Option<&mut Browser>, text: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let Some(view) = view::state(self.id) else { return 0 };
            let Some(surface) = &view.surface else { return 0 };
            surface.tooltip(view.window, &text.map(|t| t.to_string()).unwrap_or_default());
            1
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            let Some(view) = view::state(self.id) else { return };
            let title = title.map(|t| t.to_string()).unwrap_or_default();
            let (false, Some(handler)) = (view.blank.get() || title == "about:blank", &view.handlers.title) else { return };
            handler(title);
        }

        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return;
            }
            let Some(view) = view::state(self.id) else { return };
            let url = url.map(|u| u.to_string()).unwrap_or_default();
            if view.blank.get() || url == "about:blank" {
                return;
            }
            let handlers = view.hooks(|h| &h.address);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, &url);
            }
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            let Some(view) = view::state(self.id) else { return };
            let handlers = view.hooks(|h| &h.fullscreen);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, fullscreen != 0);
            }
        }

        fn on_favicon_urlchange(&self, _browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let Some(view) = view::state(self.id) else { return };
            let url = icon_urls.and_then(|list| std::mem::replace(list, CefStringList::new()).into_iter().next()).unwrap_or_default();
            *view.favicon.borrow_mut() = url.clone();
            if url.is_empty() || view.blank.get() {
                return;
            }
            let handlers = view.hooks(|h| &h.favicon);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, &url);
            }
        }
    }
}

wrap_focus_handler! {
    struct Focus {
        id: u32,
    }

    impl FocusHandler {
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> ::std::os::raw::c_int {
            // Loading a page never takes the keyboard by itself; the program gives it.
            i32::from(source == FocusSource::NAVIGATION)
        }

        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            // A see-through view reports from its own window (osr.rs).
            if let Some(view) = view::state(self.id).filter(|v| v.surface.is_none()) {
                view::focused(&view);
            }
        }
    }
}

fn target_of(params: &ContextMenuParams) -> MenuTarget {
    let media = params.media_type();
    MenuTarget {
        page: text_of(&params.page_url()),
        frame: text_of(&params.frame_url()),
        link: text_of(&params.link_url()),
        selection: text_of(&params.selection_text()),
        editable: params.is_editable() != 0,
        media: if media == ContextMenuMediaType::NONE {
            MenuMedia::None
        } else if media == ContextMenuMediaType::IMAGE {
            MenuMedia::Image
        } else if media == ContextMenuMediaType::VIDEO {
            MenuMedia::Video
        } else if media == ContextMenuMediaType::AUDIO {
            MenuMedia::Audio
        } else {
            MenuMedia::Other
        },
        source: text_of(&params.source_url()),
        title: text_of(&params.title_text()),
        x: params.xcoord(),
        y: params.ycoord(),
    }
}

wrap_context_menu_handler! {
    struct Menus {
        id: u32,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let (Some(params), Some(model), Some(view)) = (params, model, view::state(self.id)) else { return };
            let handlers = view.hooks(|h| &h.menu);
            let Some(handler) = handlers.last() else { return };
            let target = target_of(params);
            let rows = handler(&View::of(view.clone()), &target);
            model.clear();
            let mut actions = Vec::new();
            for row in rows {
                match row {
                    MenuRow::Line => {
                        model.add_separator();
                    }
                    MenuRow::Item { label, enabled, action } => {
                        let command = MENU_FIRST + actions.len() as i32;
                        model.add_item(command, Some(&CefString::from(label.as_str())));
                        if !enabled {
                            model.set_enabled(command, 0);
                        }
                        actions.push(Some(action));
                    }
                }
            }
            *view.menu.borrow_mut() = actions;
        }

        /// An off-screen page has no window for the engine to show a menu over: shown here.
        fn run_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(view) = view::state(self.id) else { return 0 };
            let (Some(surface), Some(model), Some(callback)) = (&view.surface, model, callback) else { return 0 };
            if model.count() == 0 {
                return 0;
            }
            surface.ask_menu(view.window, model, callback.clone());
            1
        }

        fn on_context_menu_command(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            let Some(view) = view::state(self.id) else { return 0 };
            let action = usize::try_from(command_id - MENU_FIRST).ok().and_then(|i| view.menu.borrow().get(i).cloned().flatten());
            match action {
                Some(action) => {
                    action();
                    1
                }
                None => 0,
            }
        }
    }
}

wrap_request_handler! {
    struct Requests {
        id: u32,
        net: Arc<protocol::Net>,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            user_gesture: ::std::os::raw::c_int,
            is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return 0;
            }
            let (Some(view), Some(request)) = (view::state(self.id), request) else { return 0 };
            let url = text_of(&request.url());
            if url == "about:blank" {
                return 0;
            }
            view.blank.set(false);
            if view.handlers.navigation.as_ref().is_some_and(|allow| !allow(url.clone())) {
                return 1;
            }
            let redirected = is_redirect != 0;
            if !redirected {
                view.navigation.set(view.navigation.get() + 1);
                view.audible.borrow_mut().clear();
            }
            view.failed.set(false);
            let transition = request.transition_type();
            let history = transition.get_raw() & TransitionType::FORWARD_BACK_FLAG.get_raw() != 0
                || transition.get_raw() & TransitionType::SOURCE_MASK.get_raw() == TransitionType::RELOAD.get_raw();
            let navigation = Navigation { id: view.navigation.get(), url, redirected, history, user_gesture: user_gesture != 0 };
            let handlers = view.hooks(|h| &h.navigation);
            let handle = View::of(view);
            // Every check is asked, so each can keep its own count; any one of them can stop it.
            let allowed = handlers.iter().fold(true, |ok, handler| handler(&handle, &navigation) && ok);
            i32::from(!allowed)
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            let Some(view) = view::state(self.id) else { return };
            view.audible.borrow_mut().clear();
            view.processes.borrow_mut().clear();
            let crash = if status == TerminationStatus::PROCESS_OOM {
                Crash::OutOfMemory
            } else if status == TerminationStatus::PROCESS_WAS_KILLED {
                Crash::Killed
            } else {
                Crash::Crashed
            };
            let handlers = view.hooks(|h| &h.crash);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, crash);
            }
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let url = target_url.map(|u| u.to_string()).unwrap_or_default();
            match ask_new_window(self.id, url, NewWindowFeatures::default()) {
                NewWindowResponse::Deny => 1,
                NewWindowResponse::Allow => 0,
            }
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            let url = request.map(|r| text_of(&r.url()))?;
            protocol::handler(self.id, &self.net, &url)
        }
    }
}

/// The Downloads folder, where a file goes unless the program says otherwise.
fn downloads_folder() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        match SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) {
            Ok(found) => {
                let path = found.to_string().unwrap_or_default();
                CoTaskMemFree(Some(found.0 as *const _));
                PathBuf::from(path)
            }
            Err(_) => std::env::temp_dir(),
        }
    }
}

wrap_download_handler! {
    struct Downloads {
        id: u32,
    }

    impl DownloadHandler {
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            // 0 cancels the download.
            let (Some(view), Some(item)) = (view::state(self.id), download_item) else { return 0 };
            let url = text_of(&item.url());
            // Chosen with "Save as": the address as it was asked for, before any redirect.
            let ask = {
                let mut saving = view.saving.borrow_mut();
                saving.remove(&text_of(&item.original_url())).or_else(|| saving.remove(&url))
            };
            let name = suggested_name.map(|s| s.to_string()).unwrap_or_default();
            // Only the file's own name: never a folder from the server.
            let name = std::path::Path::new(&name).file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "download".into());
            let mut path = downloads_folder().join(name);
            let allowed = match &view.handlers.download {
                Some(handler) => handler.try_borrow_mut().is_ok_and(|mut handler| handler(url.clone(), &mut path, ask.is_some())),
                None => true,
            };
            let (true, Some(callback)) = (allowed, callback) else { return 0 };
            let (id, callback) = (item.id(), callback.clone());
            let go = move |path: std::path::PathBuf| {
                callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), 0);
                let started = download::start(id, url, path);
                let handlers = view.hooks(|h| &h.download);
                let handle = View::of(view);
                for handler in handlers {
                    handler(&handle, &started);
                }
            };
            match ask {
                // Nothing is written until the program says where. With no answer the callback is
                // dropped, which cancels the download.
                Some(ask) => {
                    let ticket = download::wait(Box::new(move |to| {
                        if let Some(to) = to {
                            go(to);
                        }
                    }));
                    ask(ticket, path);
                }
                None => go(path),
            }
            1
        }

        fn on_download_updated(&self, _browser: Option<&mut Browser>, download_item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            if let Some(item) = download_item {
                download::update(item, callback.map(|c| &*c));
            }
        }
    }
}

/// Hands a question the handler left open to the program. False if nobody listens.
fn ask(id: u32, origin: String, kinds: Vec<PermissionKind>, waiting: impl FnOnce() -> view::Waiting) -> bool {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let Some(view) = view::state(id) else { return false };
    let handlers = view.hooks(|h| &h.permission);
    if handlers.is_empty() {
        return false;
    }
    let question = PermissionAsk { id: NEXT.fetch_add(1, Ordering::Relaxed), origin, kinds };
    view.asks.borrow_mut().insert(question.id, waiting());
    let handle = View::of(view);
    for handler in handlers {
        handler(&handle, &question);
    }
    true
}

/// Some(true) to allow everything asked, Some(false) to refuse, None to leave it to the engine.
fn decide(id: u32, asked: &[PermissionKind]) -> Option<bool> {
    let view = view::state(id)?;
    let handler = view.handlers.permission.as_ref()?;
    let answers: Vec<PermissionResponse> = asked.iter().map(|k| handler(*k)).collect();
    if answers.contains(&PermissionResponse::Deny) {
        Some(false)
    } else if !answers.is_empty() && answers.iter().all(|a| *a == PermissionResponse::Allow) {
        Some(true)
    } else {
        None
    }
}

fn kinds_of(asked: u32, table: &[(u32, PermissionKind)]) -> Vec<PermissionKind> {
    let mut kinds: Vec<PermissionKind> = table.iter().filter(|(bit, _)| asked & bit != 0).map(|(_, k)| *k).collect();
    let known = table.iter().fold(0, |all, (bit, _)| all | bit);
    if asked & !known != 0 {
        kinds.push(PermissionKind::Other);
    }
    kinds
}

wrap_permission_handler! {
    struct Permissions {
        id: u32,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            use PermissionKind as K;
            let kinds = kinds_of(requested_permissions, &[(1, K::Microphone), (2, K::Camera), (4, K::DisplayCapture), (8, K::DisplayCapture)]);
            let Some(callback) = callback else { return 0 };
            match decide(self.id, &kinds) {
                Some(allow) => callback.cont(if allow { requested_permissions } else { 0 }),
                None => {
                    let origin = requesting_origin.map(|o| o.to_string()).unwrap_or_default();
                    let callback = callback.clone();
                    if !ask(self.id, origin, kinds, || view::Waiting::Media(callback, requested_permissions)) {
                        return 0;
                    }
                }
            }
            1
        }

        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            use sys::cef_permission_request_types_t as P;
            use PermissionKind as K;
            let bit = |p: P| p as u32;
            let kinds = kinds_of(
                requested_permissions,
                &[
                    (bit(P::CEF_PERMISSION_TYPE_CAMERA_STREAM), K::Camera),
                    (bit(P::CEF_PERMISSION_TYPE_MIC_STREAM), K::Microphone),
                    (bit(P::CEF_PERMISSION_TYPE_GEOLOCATION), K::Geolocation),
                    (bit(P::CEF_PERMISSION_TYPE_NOTIFICATIONS), K::Notifications),
                    (bit(P::CEF_PERMISSION_TYPE_CLIPBOARD), K::ClipboardRead),
                    (bit(P::CEF_PERMISSION_TYPE_MIDI_SYSEX), K::Midi),
                    (bit(P::CEF_PERMISSION_TYPE_LOCAL_FONTS), K::LocalFonts),
                    (bit(P::CEF_PERMISSION_TYPE_WINDOW_MANAGEMENT), K::WindowManagement),
                    (bit(P::CEF_PERMISSION_TYPE_POINTER_LOCK), K::PointerLock),
                    (bit(P::CEF_PERMISSION_TYPE_MULTIPLE_DOWNLOADS), K::AutomaticDownloads),
                    (bit(P::CEF_PERMISSION_TYPE_FILE_SYSTEM_ACCESS), K::FileSystemAccess),
                ],
            );
            let Some(callback) = callback else { return 0 };
            match decide(self.id, &kinds) {
                Some(allow) => callback.cont(if allow { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY }),
                None => {
                    let origin = requesting_origin.map(|o| o.to_string()).unwrap_or_default();
                    let callback = callback.clone();
                    if !ask(self.id, origin, kinds, || view::Waiting::Prompt(callback)) {
                        return 0;
                    }
                }
            }
            1
        }
    }
}

const SHIFT: u32 = 1 << 1;
const CTRL: u32 = 1 << 2;
const ALT: u32 = 1 << 3;
const REPEAT: u32 = 1 << 13;

/// Tells the program about a new zoom level, however it was chosen.
fn zoomed(view: &Rc<view::ViewState>, level: f64) {
    if (level - view.zoom.replace(level)).abs() < 1e-6 {
        return;
    }
    let handlers = view.hooks(|h| &h.zoom);
    let handle = View::of(view.clone());
    for handler in handlers {
        handler(&handle, 1.2f64.powf(level));
    }
}

/// The usual browser keys, which the engine does not handle for a view on its own.
fn browser_key(view: &view::ViewState, press: &KeyPress) -> bool {
    let browser = view.browser.borrow().clone();
    let Some(browser) = browser else { return false };
    let Some(host) = browser.host() else { return false };
    let KeyPress { key, ctrl, shift, alt, .. } = *press;
    if view.zoom_keys && ctrl && !alt {
        let level = match key {
            0xBB | 0x6B => host.zoom_level() + 0.5,
            0xBD | 0x6D => host.zoom_level() - 0.5,
            0x30 | 0x60 => 0.0,
            _ => return browser_command(view, &browser, press),
        };
        host.set_zoom_level(level);
        if let Some(state) = view::state(view.id) {
            zoomed(&state, level);
        }
        return true;
    }
    let _ = shift;
    browser_command(view, &browser, press)
}

fn browser_command(view: &view::ViewState, browser: &Browser, press: &KeyPress) -> bool {
    if !view.browser_keys {
        return false;
    }
    let KeyPress { key, ctrl, shift, alt, .. } = *press;
    match (key, ctrl, shift, alt) {
        (0x74, false, false, false) | (0x52, true, false, false) => browser.reload(),
        (0x74, true, _, false) | (0x74, false, true, false) | (0x52, true, true, false) => browser.reload_ignore_cache(),
        (0x25, false, false, true) => browser.go_back(),
        (0x27, false, false, true) => browser.go_forward(),
        (0x50, true, false, false) => {
            if let Some(host) = browser.host() {
                host.print();
            }
        }
        (0x7B, false, false, false) | (0x49, true, true, false) if view.devtools => {
            if let Some(host) = browser.host() {
                let info = WindowInfo::default().set_as_popup(sys::HWND(std::ptr::null_mut()), "Developer tools");
                let mut client = popup_client(String::new());
                host.show_dev_tools(Some(&info), Some(&mut client), Some(&BrowserSettings::default()), None);
            }
        }
        _ => return false,
    }
    true
}

wrap_keyboard_handler! {
    struct Keys {
        id: u32,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let (Some(event), Some(view)) = (event, view::state(self.id)) else { return 0 };
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let press = KeyPress {
                key: event.windows_key_code as u32,
                ctrl: event.modifiers & CTRL != 0,
                shift: event.modifiers & SHIFT != 0,
                alt: event.modifiers & ALT != 0,
                repeat: event.modifiers & REPEAT != 0,
            };
            let handler = view.keys.borrow().clone();
            if handler.is_some_and(|h| h(&press)) {
                return 1;
            }
            i32::from(browser_key(&view, &press))
        }
    }
}
