//! What WebView2 tells a view: pages loading, requests, downloads, permissions, menus, keys.
//! Everything here arrives on the main thread.

use super::view::{state, KeyPress, View, ViewState};
use super::download;
use crate::{
    Crash, Filtered, LoadError, LoadResult, MenuMedia, MenuRow, MenuTarget, Navigation, PermissionAsk, PermissionKind, PermissionResponse,
    ResourceKind, Verdict,
};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::Shell::SHCreateMemStream;

/// Reads a text the engine hands out.
macro_rules! text {
    ($object:expr, $method:ident) => {{
        let mut value = PWSTR::null();
        #[allow(unused_unsafe)]
        let ok = unsafe { $object.$method(&mut value) }.is_ok();
        if ok {
            take_pwstr(value)
        } else {
            String::new()
        }
    }};
}

macro_rules! flag {
    ($object:expr, $method:ident) => {{
        let mut value = BOOL::default();
        #[allow(unused_unsafe)]
        let _ = unsafe { $object.$method(&mut value) };
        value.as_bool()
    }};
}

fn view_of(id: u32) -> Option<(Rc<ViewState>, View)> {
    let state = state(id)?;
    Some((state.clone(), View::of(state)))
}

fn web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

pub(crate) fn captured(id: u32, video: bool, audio: bool) {
    let Some((state, view)) = view_of(id) else { return };
    let handlers = state.hooks.borrow().capture.clone();
    for handler in handlers {
        handler(&view, video, audio);
    }
}

pub(crate) fn kind_of(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> ResourceKind {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => ResourceKind::Document,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => ResourceKind::Stylesheet,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => ResourceKind::Image,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => ResourceKind::Media,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => ResourceKind::Font,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => ResourceKind::Script,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => ResourceKind::Xhr,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => ResourceKind::Ping,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => ResourceKind::CspReport,
        _ => ResourceKind::Other,
    }
}

/// Chromium's number and name for why a page did not load.
fn load_error(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> LoadError {
    let (code, name) = match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT => (-200, "ERR_CERT_COMMON_NAME_INVALID"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED => (-201, "ERR_CERT_DATE_INVALID"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS => (-117, "ERR_BAD_SSL_CLIENT_AUTH_CERT"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => (-206, "ERR_CERT_REVOKED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => (-207, "ERR_CERT_INVALID"),
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => (-109, "ERR_ADDRESS_UNREACHABLE"),
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => (-7, "ERR_TIMED_OUT"),
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => (-320, "ERR_INVALID_RESPONSE"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED => (-103, "ERR_CONNECTION_ABORTED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => (-101, "ERR_CONNECTION_RESET"),
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => (-106, "ERR_INTERNET_DISCONNECTED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT => (-102, "ERR_CONNECTION_REFUSED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => (-105, "ERR_NAME_NOT_RESOLVED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED => (LoadError::ABORTED, "ERR_ABORTED"),
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => (-310, "ERR_TOO_MANY_REDIRECTS"),
        _ => (-2, "ERR_FAILED"),
    };
    LoadError { code, name: name.to_string() }
}

/// WebView2 keeps the empty page it starts with in the history, so Back on a tab's first website
/// would go to a blank page. Thoren's own Chromium has no such entry.
fn drop_first_blank(view: &Rc<ViewState>) {
    let handle = View::of(view.clone());
    let again = handle.clone();
    let _ = handle.devtools("Page.getNavigationHistory", "{}", move |result| {
        let Some(history) = result.ok().and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok()) else { return };
        if history["currentIndex"].as_i64() == Some(1) && history["entries"][0]["url"].as_str() == Some("about:blank") {
            let _ = again.devtools("Page.resetNavigationHistory", "{}", |_| {});
        }
    });
}

/// Every check is asked, so each can keep its own count; any one of them can stop it.
fn may_navigate(state: &Rc<ViewState>, navigation: &Navigation) -> bool {
    let handlers = state.hooks.borrow().navigation.clone();
    let view = View::of(state.clone());
    handlers.iter().fold(true, |ok, handler| handler(&view, navigation) && ok)
}

fn navigation_events(view: &Rc<ViewState>) -> windows::core::Result<()> {
    let core = &view.core;
    let id = view.id;
    let mut token = 0i64;
    let starting = NavigationStartingEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2NavigationStartingEventArgs>| {
        let (Some(view), Some(args)) = (state(id), args) else { return Ok(()) };
        let url = text!(args, Uri);
        if url == "about:blank" {
            return Ok(());
        }
        view.blank.set(false);
        if view.handlers.navigation.as_ref().is_some_and(|allow| !allow(url.clone())) {
            unsafe { args.SetCancel(true)? };
            return Ok(());
        }
        let redirected = flag!(args, IsRedirected);
        if !redirected {
            view.navigation.set(view.navigation.get() + 1);
        }
        let mut history = false;
        if let Ok(more) = args.cast::<ICoreWebView2NavigationStartingEventArgs3>() {
            let mut kind = COREWEBVIEW2_NAVIGATION_KIND::default();
            unsafe { more.NavigationKind(&mut kind)? };
            history = kind != COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT;
        }
        let navigation = Navigation { id: view.navigation.get(), url, redirected, history, user_gesture: flag!(args, IsUserInitiated) };
        if !may_navigate(&view, &navigation) {
            unsafe { args.SetCancel(true)? };
        }
        Ok(())
    }));
    let completed = NavigationCompletedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, args: Option<ICoreWebView2NavigationCompletedEventArgs>| {
        let (Some(view), Some(core), Some(args)) = (state(id), core, args) else { return Ok(()) };
        if view.blank.get() {
            return Ok(());
        }
        let url = text!(core, Source);
        if url == "about:blank" {
            return Ok(());
        }
        if !view.tidied.replace(true) {
            drop_first_blank(&view);
        }
        let mut status = 0i32;
        if let Ok(more) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
            let _ = unsafe { more.HttpStatusCode(&mut status) };
        }
        let mut error = None;
        // A page the server answered with its own error page did load.
        if !flag!(args, IsSuccess) && status == 0 {
            let mut why = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            unsafe { args.WebErrorStatus(&mut why)? };
            error = Some(load_error(why));
        }
        let result = LoadResult { navigation: view.navigation.get(), url, error, http_status: status };
        let handlers = view.hooks.borrow().load.clone();
        let handle = View::of(view);
        for handler in handlers {
            handler(&handle, &result);
        }
        Ok(())
    }));
    let source = SourceChangedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, _| {
        let (Some(view), Some(core)) = (state(id), core) else { return Ok(()) };
        let url = text!(core, Source);
        if view.blank.get() || url == "about:blank" {
            return Ok(());
        }
        let handlers = view.hooks.borrow().address.clone();
        let handle = View::of(view);
        for handler in handlers {
            handler(&handle, &url);
        }
        Ok(())
    }));
    // Ad frames are stopped before they load.
    let frames = NavigationStartingEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, args: Option<ICoreWebView2NavigationStartingEventArgs>| {
        let (Some(view), Some(core), Some(args)) = (state(id), core, args) else { return Ok(()) };
        let url = text!(args, Uri);
        let Some(filter) = view.filter.borrow().clone() else { return Ok(()) };
        if !web(&url) {
            return Ok(());
        }
        let mut asked = Filtered { url, page: text!(core, Source), kind: ResourceKind::Subframe, prefetch: false, popup: false, headers: Vec::new() };
        if !matches!(filter(&mut asked), Verdict::Allow) {
            unsafe { args.SetCancel(true)? };
        }
        Ok(())
    }));
    unsafe {
        core.add_NavigationStarting(&starting, &mut token)?;
        core.add_NavigationCompleted(&completed, &mut token)?;
        core.add_SourceChanged(&source, &mut token)?;
        core.add_FrameNavigationStarting(&frames, &mut token)?;
    }
    Ok(())
}

fn request_events(view: &Rc<ViewState>) -> windows::core::Result<()> {
    let core = &view.core;
    let id = view.id;
    let env = view.env.clone();
    let requested = WebResourceRequestedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, args: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
        let (Some(view), Some(core), Some(args)) = (state(id), core, args) else { return Ok(()) };
        let Some(filter) = view.filter.borrow().clone() else { return Ok(()) };
        let request = unsafe { args.Request()? };
        let url = text!(request, Uri);
        // Thoren's own pages are served by the program itself.
        if !web(&url) || url.starts_with("https://thoren.") {
            return Ok(());
        }
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        unsafe { args.ResourceContext(&mut context)? };
        let headers = unsafe { request.Headers()? };
        let prefetch = ["Sec-Purpose", "Purpose"].iter().any(|h| flag_header(&headers, h));
        let mut asked = Filtered { url, page: text!(core, Source), kind: kind_of(context), prefetch, popup: false, headers: Vec::new() };
        let verdict = filter(&mut asked);
        for (name, value) in &asked.headers {
            let _ = unsafe { headers.SetHeader(&HSTRING::from(name.as_str()), &HSTRING::from(value.as_str())) };
        }
        let answer = |body: Option<&[u8]>, status: i32, reason: &str, headers: &str| -> windows::core::Result<()> {
            let stream = body.and_then(|b| unsafe { SHCreateMemStream(Some(b)) });
            let response = unsafe { env.CreateWebResourceResponse(stream.as_ref(), status, &HSTRING::from(reason), &HSTRING::from(headers))? };
            unsafe { args.SetResponse(&response) }
        };
        match verdict {
            Verdict::Allow => {}
            Verdict::Replace { mime, body } => answer(Some(&body), 200, "OK", &format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: *"))?,
            Verdict::Block => answer(None, 403, "Blocked by Thoren Shields", "")?,
            Verdict::BlockAndRun(script) => {
                answer(None, 403, "Blocked by Thoren Shields", "")?;
                let _ = unsafe { core.ExecuteScript(&HSTRING::from(script.as_str()), None) };
            }
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        // The newer filter also sees requests from frames (where most ads load) and service workers.
        match core.cast::<ICoreWebView2_22>() {
            Ok(newer) => newer.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
            Err(_) => core.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }
        core.add_WebResourceRequested(&requested, &mut token)?;
    }
    Ok(())
}

/// Whether a request's header says it is fetched ahead of a click.
fn flag_header(headers: &ICoreWebView2HttpRequestHeaders, name: &str) -> bool {
    let mut value = PWSTR::null();
    if unsafe { headers.GetHeader(&HSTRING::from(name), &mut value) }.is_err() {
        return false;
    }
    take_pwstr(value).contains("prefetch")
}

pub(crate) fn downloads_folder() -> PathBuf {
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

/// A file name for an address: its last part, with nothing that could leave the folder.
pub(crate) fn file_name_of(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = if url.starts_with("data:") { "" } else { path.rsplit('/').next().unwrap_or("") };
    let clean: String = last.chars().filter(|c| c.is_alphanumeric() || " ._-()".contains(*c)).take(120).collect();
    let clean = clean.trim_matches([' ', '.']).to_string();
    if clean.is_empty() {
        "download".to_string()
    } else {
        clean
    }
}

fn download_events(view: &Rc<ViewState>) -> windows::core::Result<()> {
    let core: ICoreWebView2_4 = view.core.cast()?;
    let id = view.id;
    let starting = DownloadStartingEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2DownloadStartingEventArgs>| {
        let (Some(view), Some(args)) = (state(id), args) else { return Ok(()) };
        let operation = unsafe { args.DownloadOperation()? };
        let url = text!(operation, Uri);
        let mut path = PathBuf::from(text!(args, ResultFilePath));
        let allowed = match &view.handlers.download {
            Some(handler) => handler.try_borrow_mut().is_ok_and(|mut handler| handler(url.clone(), &mut path, false)),
            None => true,
        };
        unsafe {
            // Thoren shows its own list; the engine's bubble stays closed.
            args.SetHandled(true)?;
            if !allowed {
                return args.SetCancel(true);
            }
            args.SetResultFilePath(&HSTRING::from(path.as_os_str()))?;
        }
        let started = download::follow(url, path, operation);
        let handlers = view.hooks.borrow().download.clone();
        let handle = View::of(view);
        for handler in handlers {
            handler(&handle, &started);
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { core.add_DownloadStarting(&starting, &mut token) }
}

fn permission_kind(kind: COREWEBVIEW2_PERMISSION_KIND) -> PermissionKind {
    match kind {
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => PermissionKind::Microphone,
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => PermissionKind::Camera,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => PermissionKind::Geolocation,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => PermissionKind::Notifications,
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => PermissionKind::Sensors,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => PermissionKind::ClipboardRead,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => PermissionKind::AutomaticDownloads,
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => PermissionKind::FileSystemAccess,
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => PermissionKind::Autoplay,
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => PermissionKind::LocalFonts,
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => PermissionKind::Midi,
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => PermissionKind::WindowManagement,
        _ => PermissionKind::Other,
    }
}

fn permission_events(view: &Rc<ViewState>) -> windows::core::Result<()> {
    let id = view.id;
    let requested = PermissionRequestedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2PermissionRequestedEventArgs>| {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let (Some(view), Some(args)) = (state(id), args) else { return Ok(()) };
        // Thoren keeps the answers itself: none stays in the engine's profile.
        if let Ok(more) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
            let _ = unsafe { more.SetSavesInProfile(false) };
        }
        let mut raw = COREWEBVIEW2_PERMISSION_KIND::default();
        unsafe { args.PermissionKind(&mut raw)? };
        let kind = permission_kind(raw);
        let decided = view.handlers.permission.as_ref().map_or(PermissionResponse::Default, |handler| handler(kind));
        match decided {
            PermissionResponse::Allow => unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)? },
            PermissionResponse::Deny => unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)? },
            PermissionResponse::Default => {
                let handlers = view.hooks.borrow().permission.clone();
                if handlers.is_empty() {
                    return Ok(());
                }
                let ask = PermissionAsk { id: NEXT.fetch_add(1, Ordering::Relaxed), origin: text!(args, Uri), kinds: vec![kind] };
                let deferral = unsafe { args.GetDeferral()? };
                view.asks.borrow_mut().insert(ask.id, (args.clone(), deferral));
                let handle = View::of(view);
                for handler in handlers {
                    handler(&handle, &ask);
                }
            }
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { view.core.add_PermissionRequested(&requested, &mut token) }
}

fn menu_events(view: &Rc<ViewState>) -> windows::core::Result<()> {
    let core: ICoreWebView2_11 = view.core.cast()?;
    let env: ICoreWebView2Environment9 = view.env.cast()?;
    let id = view.id;
    let requested = ContextMenuRequestedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, args: Option<ICoreWebView2ContextMenuRequestedEventArgs>| {
        let (Some(view), Some(core), Some(args)) = (state(id), core, args) else { return Ok(()) };
        let Some(handler) = view.hooks.borrow().menu.last().cloned() else { return Ok(()) };
        let target = unsafe { args.ContextMenuTarget()? };
        let mut media = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
        unsafe { target.Kind(&mut media)? };
        let mut at = POINT::default();
        unsafe { args.Location(&mut at)? };
        let described = MenuTarget {
            page: text!(core, Source),
            frame: text!(target, FrameUri),
            link: if flag!(target, HasLinkUri) { text!(target, LinkUri) } else { String::new() },
            selection: if flag!(target, HasSelection) { text!(target, SelectionText) } else { String::new() },
            editable: flag!(target, IsEditable),
            media: match media {
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => MenuMedia::Image,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => MenuMedia::Video,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => MenuMedia::Audio,
                _ => MenuMedia::None,
            },
            source: if flag!(target, HasSourceUri) { text!(target, SourceUri) } else { String::new() },
            title: if flag!(target, HasLinkText) { text!(target, LinkText) } else { String::new() },
            x: at.x,
            y: at.y,
        };
        let rows = handler(&View::of(view.clone()), &described);
        let items = unsafe { args.MenuItems()? };
        let mut count = 0u32;
        unsafe { items.Count(&mut count)? };
        for i in (0..count).rev() {
            unsafe { items.RemoveValueAtIndex(i)? };
        }
        let mut place = 0u32;
        for row in rows {
            let item = match row {
                MenuRow::Line => unsafe { env.CreateContextMenuItem(&HSTRING::new(), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR)? },
                MenuRow::Item { label, enabled, action } => {
                    let item = unsafe { env.CreateContextMenuItem(&HSTRING::from(label.as_str()), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)? };
                    unsafe { item.SetIsEnabled(enabled)? };
                    let chosen = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                        action();
                        Ok(())
                    }));
                    let mut token = 0i64;
                    unsafe { item.add_CustomItemSelected(&chosen, &mut token)? };
                    item
                }
            };
            unsafe { items.InsertValueAtIndex(place, &item)? };
            place += 1;
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe { core.add_ContextMenuRequested(&requested, &mut token) }
}

fn window_events(view: &Rc<ViewState>) -> windows::core::Result<()> {
    let id = view.id;
    let mut token = 0i64;
    let full = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, _| {
        let (Some((view, handle)), Some(core)) = (view_of(id), core) else { return Ok(()) };
        let on = flag!(core, ContainsFullScreenElement);
        let handlers = view.hooks.borrow().fullscreen.clone();
        for handler in handlers {
            handler(&handle, on);
        }
        Ok(())
    }));
    let close = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        let Some((view, handle)) = view_of(id) else { return Ok(()) };
        let handlers = view.hooks.borrow().close.clone();
        for handler in handlers {
            handler(&handle);
        }
        Ok(())
    }));
    let zoom = ZoomFactorChangedEventHandler::create(Box::new(move |controller: Option<ICoreWebView2Controller>, _| {
        let (Some((view, handle)), Some(controller)) = (view_of(id), controller) else { return Ok(()) };
        let mut factor = 1.0;
        unsafe { controller.ZoomFactor(&mut factor)? };
        let handlers = view.hooks.borrow().zoom.clone();
        for handler in handlers {
            handler(&handle, factor);
        }
        Ok(())
    }));
    let focus = FocusChangedEventHandler::create(Box::new(move |_, _| {
        let Some((view, handle)) = view_of(id) else { return Ok(()) };
        let handlers = view.hooks.borrow().focus.clone();
        for handler in handlers {
            handler(&handle);
        }
        Ok(())
    }));
    // Keys come from the engine itself, so a website cannot send them.
    let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2AcceleratorKeyPressedEventArgs>| {
        let (Some(view), Some(args)) = (state(id), args) else { return Ok(()) };
        let Some(handler) = view.keys.borrow().clone() else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        unsafe { args.KeyEventKind(&mut kind)? };
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
            return Ok(());
        }
        let mut key = 0u32;
        unsafe { args.VirtualKey(&mut key)? };
        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
        unsafe { args.PhysicalKeyStatus(&mut status)? };
        let down = |vk: u16| unsafe { GetKeyState(i32::from(vk)) } < 0;
        let press = KeyPress { key, ctrl: down(VK_CONTROL.0), shift: down(VK_SHIFT.0), alt: down(VK_MENU.0), repeat: status.WasKeyDown.as_bool() };
        if handler(&press) {
            unsafe { args.SetHandled(true)? };
        }
        Ok(())
    }));
    let failed = ProcessFailedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2ProcessFailedEventArgs>| {
        let (Some((view, handle)), Some(args)) = (view_of(id), args) else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe { args.ProcessFailedKind(&mut kind)? };
        // Only what takes the page with it; the engine replaces its other helpers by itself.
        if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED && kind != COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            return Ok(());
        }
        let mut crash = Crash::Crashed;
        if let Ok(more) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
            let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON::default();
            unsafe { more.Reason(&mut reason)? };
            if reason == COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY {
                crash = Crash::OutOfMemory;
            } else if reason == COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED {
                crash = Crash::Killed;
            }
        }
        let handlers = view.hooks.borrow().crash.clone();
        for handler in handlers {
            handler(&handle, crash);
        }
        Ok(())
    }));
    unsafe {
        view.core.add_ContainsFullScreenElementChanged(&full, &mut token)?;
        view.core.add_WindowCloseRequested(&close, &mut token)?;
        view.core.add_ProcessFailed(&failed, &mut token)?;
        view.controller.add_ZoomFactorChanged(&zoom, &mut token)?;
        view.controller.add_GotFocus(&focus, &mut token)?;
        view.controller.add_AcceleratorKeyPressed(&keys, &mut token)?;
    }
    Ok(())
}

/// Events only newer engines have: a PC with an old one goes without them.
fn page_events(view: &Rc<ViewState>) {
    let id = view.id;
    let mut token = 0i64;
    if let Ok(core) = view.core.cast::<ICoreWebView2_15>() {
        let changed = FaviconChangedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, _| {
            let (Some((view, handle)), Some(core)) = (view_of(id), core) else { return Ok(()) };
            let url = text!(core.cast::<ICoreWebView2_15>()?, FaviconUri);
            *view.favicon.borrow_mut() = url.clone();
            if url.is_empty() || view.blank.get() {
                return Ok(());
            }
            let handlers = view.hooks.borrow().favicon.clone();
            for handler in handlers {
                handler(&handle, &url);
            }
            Ok(())
        }));
        let _ = unsafe { core.add_FaviconChanged(&changed, &mut token) };
    }
    if let Ok(core) = view.core.cast::<ICoreWebView2_12>() {
        let changed = StatusBarTextChangedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, _| {
            let (Some((view, handle)), Some(core)) = (view_of(id), core) else { return Ok(()) };
            let text = text!(core.cast::<ICoreWebView2_12>()?, StatusBarText);
            let handlers = view.hooks.borrow().status.clone();
            for handler in handlers {
                handler(&handle, &text);
            }
            Ok(())
        }));
        let _ = unsafe { core.add_StatusBarTextChanged(&changed, &mut token) };
    }
    if let Ok(core) = view.core.cast::<ICoreWebView2_18>() {
        let launching = LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2LaunchingExternalUriSchemeEventArgs>| {
            let (Some((view, handle)), Some(args)) = (view_of(id), args) else { return Ok(()) };
            // Nothing is opened unless the program does it.
            if !view.external.get() {
                return Ok(());
            }
            unsafe { args.SetCancel(true)? };
            let url = text!(args, Uri);
            let handlers = view.hooks.borrow().external.clone();
            for handler in handlers {
                handler(&handle, &url);
            }
            Ok(())
        }));
        let _ = unsafe { core.add_LaunchingExternalUriScheme(&launching, &mut token) };
    }
    if let Ok(core) = view.core.cast::<ICoreWebView2_4>() {
        let created = FrameCreatedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2FrameCreatedEventArgs>| {
            let Some(args) = args else { return Ok(()) };
            let frame: ICoreWebView2Frame2 = unsafe { args.Frame()?.cast()? };
            let heard = FrameWebMessageReceivedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2WebMessageReceivedEventArgs>| {
                let (Some(view), Some(args)) = (state(id), args) else { return Ok(()) };
                let body = text!(args, TryGetWebMessageAsString);
                // The frame's address as the engine knows it (a page cannot fake it).
                let uri = text!(args, Source).parse::<http::Uri>().unwrap_or_default();
                let handler = view.handlers.frame_ipc.borrow().clone();
                if let (Some(handler), Ok(request)) = (handler, http::Request::builder().uri(uri).body(body)) {
                    handler(request);
                }
                Ok(())
            }));
            let mut token = 0i64;
            unsafe { frame.add_WebMessageReceived(&heard, &mut token) }
        }));
        let _ = unsafe { core.add_FrameCreated(&created, &mut token) };
    }
}

pub(crate) fn attach(view: &Rc<ViewState>) {
    if let Ok(settings) = unsafe { view.core.Settings() } {
        unsafe {
            // Thoren shows link addresses and load errors itself.
            let _ = settings.SetIsStatusBarEnabled(false);
            let _ = settings.SetIsBuiltInErrorPageEnabled(false);
        }
        // Thoren has its own saved passwords and form filling.
        if let Ok(more) = settings.cast::<ICoreWebView2Settings4>() {
            unsafe {
                let _ = more.SetIsPasswordAutosaveEnabled(false);
                let _ = more.SetIsGeneralAutofillEnabled(false);
            }
        }
    }
    for (name, added) in [
        ("navigation", navigation_events(view)),
        ("requests", request_events(view)),
        ("downloads", download_events(view)),
        ("permissions", permission_events(view)),
        ("menus", menu_events(view)),
        ("window", window_events(view)),
    ] {
        if let Err(e) = added {
            if cfg!(debug_assertions) {
                eprintln!("view events not added ({name}): {e}");
            }
        }
    }
    page_events(view);
}

pub(crate) fn hear_devtools(view: &ViewState, method: &str) {
    let id = view.id;
    let name = method.to_string();
    let Ok(receiver) = (unsafe { view.core.GetDevToolsProtocolEventReceiver(&HSTRING::from(method)) }) else { return };
    let received = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2DevToolsProtocolEventReceivedEventArgs>| {
        let (Some(view), Some(args)) = (state(id), args) else { return Ok(()) };
        let params = text!(args, ParameterObjectAsJson);
        let session = args.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>().map(|a| text!(a, SessionId)).unwrap_or_default();
        View::heard(&view, &name, &params, &session);
        Ok(())
    }));
    let mut token = 0i64;
    let _ = unsafe { receiver.add_DevToolsProtocolEventReceived(&received, &mut token) };
}

pub(crate) fn suspend(core: &ICoreWebView2, suspended: bool) {
    if let Ok(memory) = core.cast::<ICoreWebView2_19>() {
        let level = if suspended { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        let _ = unsafe { memory.SetMemoryUsageTargetLevel(level) };
    }
    let Ok(sleep) = core.cast::<ICoreWebView2_3>() else { return };
    if suspended {
        let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { sleep.TrySuspend(&done) };
    } else {
        let _ = unsafe { sleep.Resume() };
    }
}

pub(crate) fn favicon_png(core: &ICoreWebView2, done: Box<dyn FnOnce(Option<Vec<u8>>)>) {
    let Ok(core) = core.cast::<ICoreWebView2_15>() else { return done(None) };
    let got = GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
        let mut bytes = Vec::new();
        if let (true, Some(stream)) = (result.is_ok(), stream) {
            let mut buffer = [0u8; 8192];
            while bytes.len() < 1 << 20 {
                let mut read = 0u32;
                let status = unsafe { stream.Read(buffer.as_mut_ptr().cast(), buffer.len() as u32, Some(&mut read)) };
                if status.is_err() || read == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..read as usize]);
            }
        }
        done(Some(bytes).filter(|b| !b.is_empty()));
        Ok(())
    }));
    let _ = unsafe { core.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &got) };
}

/// The bytes of something on the page, read the way the page would read it (cookies and all).
pub(crate) fn read_resource(view: &View, url: &str, done: Box<dyn FnOnce(Option<Vec<u8>>)>) {
    let script = format!(
        "fetch({}, {{ credentials: 'include' }}).then((r) => r.ok ? r.arrayBuffer() : Promise.reject()).then((b) => {{ const a = new Uint8Array(b); if (a.length > 104857600) return ''; let s = ''; for (let i = 0; i < a.length; i += 32768) s += String.fromCharCode.apply(null, a.subarray(i, i + 32768)); return btoa(s); }}).catch(() => '')",
        serde_json::Value::String(url.to_string())
    );
    let params = serde_json::json!({ "expression": script, "awaitPromise": true, "returnByValue": true }).to_string();
    let done = Rc::new(RefCell::new(Some(done)));
    let finish = done.clone();
    let asked = view.devtools("Runtime.evaluate", &params, move |result| {
        let text = result.ok().and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok()).and_then(|v| v.pointer("/result/value").and_then(|v| v.as_str().map(str::to_string)));
        let bytes = text.filter(|t| !t.is_empty()).and_then(|t| base64(&t));
        let done = finish.borrow_mut().take();
        if let Some(done) = done {
            done(bytes);
        }
    });
    if asked.is_err() {
        let done = done.borrow_mut().take();
        if let Some(done) = done {
            done(None);
        }
    }
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        held = (held << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

/// The processes drawing the page and its frames, matched by the page's frame number.
pub(crate) fn find_processes(view: &ViewState, into: Rc<RefCell<Vec<u32>>>) {
    let (Ok(env), Ok(core)) = (view.env.cast::<ICoreWebView2Environment13>(), view.core.cast::<ICoreWebView2_20>()) else { return };
    let mut main = 0u32;
    if unsafe { core.FrameId(&mut main) }.is_err() {
        return;
    }
    let got = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, list: Option<ICoreWebView2ProcessExtendedInfoCollection>| {
        let (true, Some(list)) = (result.is_ok(), list) else { return Ok(()) };
        let mut count = 0u32;
        unsafe { list.Count(&mut count)? };
        let mut found = Vec::new();
        for i in 0..count {
            let info = unsafe { list.GetValueAtIndex(i)? };
            let frames = unsafe { info.AssociatedFrameInfos()?.GetIterator()? };
            let mut ours = false;
            let mut more = flag!(frames, HasCurrent);
            while more && !ours {
                let mut frame = unsafe { frames.GetCurrent()? };
                // Up to the page the frame is in.
                loop {
                    let Ok(numbered) = frame.cast::<ICoreWebView2FrameInfo2>() else { break };
                    let mut number = 0u32;
                    unsafe { numbered.FrameId(&mut number)? };
                    if number == main {
                        ours = true;
                        break;
                    }
                    match unsafe { numbered.ParentFrameInfo() } {
                        Ok(parent) => frame = parent,
                        Err(_) => break,
                    }
                }
                let mut next = BOOL::default();
                unsafe { frames.MoveNext(&mut next)? };
                more = next.as_bool();
            }
            if ours {
                let mut pid = 0i32;
                unsafe { info.ProcessInfo()?.ProcessId(&mut pid)? };
                found.push(pid as u32);
            }
        }
        found.sort_unstable();
        found.dedup();
        *into.borrow_mut() = found;
        Ok(())
    }));
    let _ = unsafe { env.GetProcessExtendedInfos(&got) };
}

/// Adds the unpacked extensions, and takes out ones added before that are no longer asked for.
pub(crate) fn load_extensions(core: &ICoreWebView2, data_dir: &Path, folders: &[PathBuf]) {
    let Ok(profile) = core.cast::<ICoreWebView2_13>().and_then(|c| unsafe { c.Profile() }).and_then(|p| p.cast::<ICoreWebView2Profile7>()) else { return };
    let record = data_dir.join("edge-extensions.json");
    let before: Vec<String> = std::fs::read(&record).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let now = Rc::new(RefCell::new(HashSet::new()));
    let left = Rc::new(Cell::new(folders.len()));
    for folder in folders {
        let (now, left, record, before, profile_again) = (now.clone(), left.clone(), record.clone(), before.clone(), profile.clone());
        let added = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, extension: Option<ICoreWebView2BrowserExtension>| {
            if let (true, Some(extension)) = (result.is_ok(), extension) {
                now.borrow_mut().insert(text!(extension, Id));
            }
            left.set(left.get() - 1);
            if left.get() > 0 {
                return Ok(());
            }
            let kept: Vec<String> = now.borrow().iter().cloned().collect();
            let _ = std::fs::write(&record, serde_json::to_vec(&kept).unwrap_or_default());
            let gone: HashSet<String> = before.iter().filter(|id| !kept.contains(id)).cloned().collect();
            if gone.is_empty() {
                return Ok(());
            }
            let listed = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list: Option<ICoreWebView2BrowserExtensionList>| {
                let (true, Some(list)) = (result.is_ok(), list) else { return Ok(()) };
                let mut count = 0u32;
                unsafe { list.Count(&mut count)? };
                for i in 0..count {
                    let extension = unsafe { list.GetValueAtIndex(i)? };
                    if gone.contains(&text!(extension, Id)) {
                        let removed = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
                        unsafe { extension.Remove(&removed)? };
                    }
                }
                Ok(())
            }));
            unsafe { profile_again.GetBrowserExtensions(&listed) }
        }));
        let _ = unsafe { profile.AddBrowserExtension(&HSTRING::from(folder.as_os_str()), &added) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_name_stays_in_its_folder() {
        assert_eq!(file_name_of("https://a.example/p/photo.png?x=1"), "photo.png");
        assert_eq!(file_name_of("https://a.example/..%2F..%2Fevil"), "2F..2Fevil");
        assert_eq!(file_name_of("https://a.example/.."), "download");
        assert_eq!(file_name_of("data:image/png;base64,AAAA"), "download");
    }

    #[test]
    fn base64_reads_back() {
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64("aGk=").unwrap(), b"hi");
        assert!(base64("a*").is_none());
    }
}
