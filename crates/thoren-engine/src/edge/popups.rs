//! An allowed pop-up window (sign-in, payment, sharing): it has no tab to guard it, so it gets the
//! same blocking here as with Thoren's own Chromium. Its requests go through the block lists, and a
//! page or further window it may not open is stopped.

use crate::{Filtered, ResourceKind, Verdict};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, DocumentTitleChangedEventHandler, NavigationStartingEventHandler, WebResourceRequestedEventHandler, WindowCloseRequestedEventHandler};
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, LoadIconW, PostMessageW, RegisterClassW, SetWindowTextW, ShowWindow, CW_USEDEFAULT, IDC_ARROW, SW_SHOWNORMAL, WINDOW_EX_STYLE, WM_CLOSE,
    WM_DESTROY, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use wry::{WebViewBuilderExtWindows, WebViewExtWindows};

type Filter = dyn Fn(&mut Filtered) -> Verdict + Send + Sync;

/// The filter for requests no tab makes.
static BACKGROUND: RwLock<Option<Arc<Filter>>> = RwLock::new(None);

thread_local! {
    static OPEN: RefCell<HashMap<isize, wry::WebView>> = RefCell::new(HashMap::new());
}

pub(crate) fn set_filter(filter: Arc<Filter>) {
    if let Ok(mut slot) = BACKGROUND.write() {
        *slot = Some(filter);
    }
}

fn filter() -> Option<Arc<Filter>> {
    BACKGROUND.read().ok().and_then(|f| f.clone())
}

fn web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Whether a pop-up window may go to `url`.
pub(crate) fn may_open(url: &str, from: &str) -> bool {
    let Some(filter) = filter() else { return true };
    !web(url) || matches!(filter(&mut Filtered { url: url.into(), page: from.into(), kind: ResourceKind::Document, prefetch: false, popup: true, headers: Vec::new() }), Verdict::Allow)
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        let gone = OPEN.with_borrow_mut(|o| o.remove(&(window.0 as isize)));
        drop(gone);
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn window(size: Option<(f64, f64)>) -> Option<HWND> {
    const CLASS: PCWSTR = w!("ThorenEdgePopup");
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            // The program's own icon (build.rs gives it number 1).
            hIcon: LoadIconW(Some(module.into()), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let scale = f64::from(windows::Win32::UI::HiDpi::GetDpiForSystem().max(96)) / 96.0;
        let (width, height) = size.map_or((CW_USEDEFAULT, CW_USEDEFAULT), |(w, h)| (((w.clamp(300.0, 1600.0)) * scale) as i32 + 16, ((h.clamp(200.0, 1200.0)) * scale) as i32 + 39));
        CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("Thoren Browser"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, width, height, None, None, Some(module.into()), None).ok()
    }
}

struct Parent(HWND);
impl raw_window_handle::HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let handle = std::num::NonZeroIsize::new(self.0 .0 as isize).ok_or(raw_window_handle::HandleError::Unavailable)?;
        let raw = raw_window_handle::RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(handle));
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw) })
    }
}

/// What a pop-up is made from.
pub(crate) struct Ask {
    pub environment: ICoreWebView2Environment,
    /// The address of the page that opened it.
    pub from: String,
    pub size: Option<(f64, f64)>,
    pub private: bool,
    /// The same as every other view of this folder.
    pub arguments: String,
    pub extensions: bool,
}

/// Makes the window and hands back the empty page the engine is to load the pop-up into.
pub(crate) fn open(ask: Ask) -> Option<ICoreWebView2> {
    let window = window(ask.size)?;
    let from = ask.from.clone();
    let built = wry::WebViewBuilder::new()
        .with_environment(ask.environment)
        .with_incognito(ask.private)
        .with_additional_browser_args(ask.arguments)
        .with_browser_extensions_enabled(ask.extensions)
        // A window opening another window: only where the lists have nothing against it.
        .with_new_window_req_handler(move |url, _| if may_open(&url, &from) { wry::NewWindowResponse::Allow } else { wry::NewWindowResponse::Deny })
        .build(&Parent(window));
    let Ok(view) = built else {
        unsafe {
            let _ = DestroyWindow(window);
        }
        return None;
    };
    let core = view.webview();
    watch(&core, &view.environment(), window, ask.from);
    OPEN.with_borrow_mut(|o| o.insert(window.0 as isize, view));
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNORMAL);
    }
    Some(core)
}

fn watch(core: &ICoreWebView2, env: &ICoreWebView2Environment, window: HWND, from: String) {
    let at = window.0 as isize;
    let close = move || unsafe {
        let _ = PostMessageW(Some(HWND(at as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    };
    let mut token = 0i64;
    unsafe {
        let title = DocumentTitleChangedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, _| {
            let Some(core) = core else { return Ok(()) };
            let mut text = PWSTR::null();
            core.DocumentTitle(&mut text)?;
            let _ = SetWindowTextW(HWND(at as *mut _), &HSTRING::from(take_pwstr(text)));
            Ok(())
        }));
        let _ = core.add_DocumentTitleChanged(&title, &mut token);
        let asked = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            close();
            Ok(())
        }));
        let _ = core.add_WindowCloseRequested(&asked, &mut token);
        let opener = from.clone();
        let starting = NavigationStartingEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2NavigationStartingEventArgs>| {
            let Some(args) = args else { return Ok(()) };
            let mut url = PWSTR::null();
            args.Uri(&mut url)?;
            // Nothing to show: the window goes too.
            if !may_open(&take_pwstr(url), &opener) {
                args.SetCancel(true)?;
                close();
            }
            Ok(())
        }));
        let _ = core.add_NavigationStarting(&starting, &mut token);

        let env = env.clone();
        let requested = WebResourceRequestedEventHandler::create(Box::new(move |core: Option<ICoreWebView2>, args: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
            let (Some(core), Some(args), Some(filter)) = (core, args, filter()) else { return Ok(()) };
            let request = args.Request()?;
            let mut url = PWSTR::null();
            request.Uri(&mut url)?;
            let url = take_pwstr(url);
            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
            args.ResourceContext(&mut context)?;
            if !web(&url) || context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                return Ok(());
            }
            let mut source = PWSTR::null();
            core.Source(&mut source)?;
            let source = take_pwstr(source);
            let page = if web(&source) { source } else { from.clone() };
            let mut asked = Filtered { url, page, kind: super::hooks::kind_of(context), prefetch: false, popup: true, headers: Vec::new() };
            let verdict = filter(&mut asked);
            let headers = request.Headers()?;
            for (name, value) in &asked.headers {
                let _ = headers.SetHeader(&HSTRING::from(name.as_str()), &HSTRING::from(value.as_str()));
            }
            // There is no tab to run a script in, and no stand-in is served here.
            if !matches!(verdict, Verdict::Allow) {
                let none: Option<windows::Win32::System::Com::IStream> = SHCreateMemStream(None);
                let response = env.CreateWebResourceResponse(none.as_ref(), 403, &HSTRING::from("Blocked by Thoren Shields"), &HSTRING::new())?;
                args.SetResponse(&response)?;
            }
            Ok(())
        }));
        let added = match core.cast::<ICoreWebView2_22>() {
            Ok(newer) => newer.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL),
            Err(_) => core.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL),
        };
        if added.is_ok() {
            let _ = core.add_WebResourceRequested(&requested, &mut token);
        }
    }
}

pub(crate) fn close_all() {
    let windows: Vec<isize> = OPEN.with_borrow(|o| o.keys().copied().collect());
    for window in windows {
        unsafe {
            let _ = DestroyWindow(HWND(window as *mut _));
        }
    }
}
