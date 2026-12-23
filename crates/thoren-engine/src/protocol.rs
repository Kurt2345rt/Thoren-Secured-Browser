//! Thoren's own pages (and any custom protocol): answered here instead of from the network.
//! Requests arrive on Chromium's network thread; the answer is made on the main thread, where the
//! program's handlers live.

use crate::{view, Filtered, ResourceKind, Verdict, View};
use cef::{rc::Rc as _, *};
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

type Filter = dyn Fn(&mut Filtered) -> Verdict + Send + Sync;

/// What the network thread needs to know of a view.
pub(crate) struct Net {
    /// Addresses of the view's custom protocols.
    pub prefixes: Vec<String>,
    pub filter: RwLock<Option<Arc<Filter>>>,
    /// Links to other programs are reported.
    pub external: AtomicBool,
}

fn web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// An address for another program rather than a page.
fn other_program(url: &str) -> bool {
    let scheme = url.split_once(':').map_or("", |(s, _)| s);
    !scheme.is_empty() && !["http", "https", "file", "data", "blob", "about", "javascript", "chrome", "devtools", "chrome-extension", "ws", "wss"].contains(&scheme)
}

/// The handler for one request, when it needs one.
pub(crate) fn handler(id: u32, net: &Arc<Net>, url: &str) -> Option<ResourceRequestHandler> {
    let own = net.prefixes.iter().any(|p| url.starts_with(p.as_str()));
    let filtered = web(url) && net.filter.read().is_ok_and(|f| f.is_some());
    let external = net.external.load(Ordering::Acquire) && other_program(url);
    (own || filtered || external).then(|| Resources::new(id, net.clone(), own, Arc::default()))
}

/// The filter for requests no page makes.
static BACKGROUND: RwLock<Option<Arc<Filter>>> = RwLock::new(None);

/// Asked about every request a site's background scripts (service workers) make, on the network
/// thread. `page` is then the address of the site that made it.
pub fn set_background_filter(filter: impl Fn(&mut Filtered) -> Verdict + Send + Sync + 'static) {
    if let Ok(mut slot) = BACKGROUND.write() {
        *slot = Some(Arc::new(filter));
    }
}

/// The handler for a request made by no page, when it needs one.
pub(crate) fn background_handler(from: String, url: &str) -> Option<ResourceRequestHandler> {
    (web(url) && BACKGROUND.read().is_ok_and(|f| f.is_some())).then(|| Background::new(from, false))
}

/// The same for a request of an allowed pop-up window, so ads and harmful sites are blocked there
/// too. `from` is the page in the window, or the one that opened it.
pub(crate) fn popup_handler(from: String, url: &str) -> Option<ResourceRequestHandler> {
    (web(url) && BACKGROUND.read().is_ok_and(|f| f.is_some())).then(|| Background::new(from, true))
}

/// Whether a pop-up window may go to `url`.
pub(crate) fn popup_may_open(url: &str, from: &str) -> bool {
    let Some(filter) = BACKGROUND.read().ok().and_then(|f| f.clone()) else { return true };
    !web(url) || matches!(filter(&mut Filtered { url: url.into(), page: from.into(), kind: ResourceKind::Document, prefetch: false, popup: true, headers: Vec::new() }), Verdict::Allow)
}

wrap_resource_request_handler! {
    struct Background {
        from: String,
        popup: bool,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let Some(filter) = BACKGROUND.read().ok().and_then(|f| f.clone()) else { return ReturnValue::CONTINUE };
            let url = CefString::from(&request.url()).to_string();
            if !web(&url) {
                return ReturnValue::CONTINUE;
            }
            let mut asked = Filtered { url, page: self.from.clone(), kind: kind(request), prefetch: prefetch(request), popup: self.popup, headers: Vec::new() };
            let verdict = filter(&mut asked);
            for (name, value) in &asked.headers {
                request.set_header_by_name(Some(&CefString::from(name.as_str())), Some(&CefString::from(value.as_str())), 1);
            }
            match verdict {
                Verdict::Allow => ReturnValue::CONTINUE,
                // There is no page to run a script in, and no stand-in is served here.
                Verdict::Block | Verdict::BlockAndRun(_) | Verdict::Replace { .. } => ReturnValue::CANCEL,
            }
        }
    }
}

/// The answer, filled on the main thread and read on the network thread.
#[derive(Default)]
struct Slot {
    status: u16,
    headers: Vec<(String, String)>,
    body: Cow<'static, [u8]>,
    sent: usize,
}

#[derive(Clone)]
struct Asked {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn read(request: &Request) -> Asked {
    let text = |s: CefStringUserfree| CefString::from(&s).to_string();
    let mut map = CefStringMultimap::new();
    request.header_map(Some(&mut map));
    let headers = map.into_iter().flat_map(|(name, values)| values.into_iter().map(move |v| (name.clone(), v))).collect();
    let mut body = Vec::new();
    if let Some(data) = request.post_data() {
        let mut elements = vec![None; data.element_count()];
        data.elements(Some(&mut elements));
        for element in elements.into_iter().flatten() {
            let size = element.bytes_count();
            let start = body.len();
            body.resize(start + size, 0);
            let got = element.bytes(size, body[start..].as_mut_ptr());
            body.truncate(start + got);
        }
    }
    Asked { method: text(request.method()), url: text(request.url()), headers, body }
}

fn kind(request: &Request) -> ResourceKind {
    let kind = request.resource_type();
    let is = |k: ResourceType| kind == k;
    if is(ResourceType::MAIN_FRAME) || is(ResourceType::NAVIGATION_PRELOAD_MAIN_FRAME) {
        ResourceKind::Document
    } else if is(ResourceType::SUB_FRAME) || is(ResourceType::NAVIGATION_PRELOAD_SUB_FRAME) {
        ResourceKind::Subframe
    } else if is(ResourceType::STYLESHEET) {
        ResourceKind::Stylesheet
    } else if is(ResourceType::SCRIPT) || is(ResourceType::WORKER) || is(ResourceType::SHARED_WORKER) || is(ResourceType::SERVICE_WORKER) {
        ResourceKind::Script
    } else if is(ResourceType::IMAGE) || is(ResourceType::FAVICON) {
        ResourceKind::Image
    } else if is(ResourceType::FONT_RESOURCE) {
        ResourceKind::Font
    } else if is(ResourceType::MEDIA) {
        ResourceKind::Media
    } else if is(ResourceType::XHR) {
        ResourceKind::Xhr
    } else if is(ResourceType::PING) {
        ResourceKind::Ping
    } else if is(ResourceType::CSP_REPORT) {
        ResourceKind::CspReport
    } else {
        ResourceKind::Other
    }
}

/// Chromium marks what it preloads. A page's own requests cannot carry a `Sec-` header of its choosing.
fn prefetch(request: &Request) -> bool {
    CefString::from(&request.header_by_name(Some(&CefString::from("Sec-Purpose")))).to_string().starts_with("prefetch")
}

wrap_resource_request_handler! {
    struct Resources {
        id: u32,
        net: Arc<Net>,
        own: bool,
        // Filled when this request gets a stand-in instead of the real answer.
        stand_in: Arc<Mutex<Slot>>,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let (false, Some(request)) = (self.own, request) else { return ReturnValue::CONTINUE };
            let Some(filter) = self.net.filter.read().ok().and_then(|f| f.clone()) else { return ReturnValue::CONTINUE };
            let url = CefString::from(&request.url()).to_string();
            if !web(&url) {
                return ReturnValue::CONTINUE;
            }
            let page = browser.and_then(|b| b.main_frame()).map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
            let mut asked = Filtered { url, page, kind: kind(request), prefetch: prefetch(request), popup: false, headers: Vec::new() };
            let verdict = filter(&mut asked);
            for (name, value) in &asked.headers {
                request.set_header_by_name(Some(&CefString::from(name.as_str())), Some(&CefString::from(value.as_str())), 1);
            }
            match verdict {
                Verdict::Allow => ReturnValue::CONTINUE,
                Verdict::Block => ReturnValue::CANCEL,
                Verdict::Replace { mime, body } => {
                    if let Ok(mut slot) = self.stand_in.lock() {
                        slot.status = 200;
                        slot.headers = vec![("Content-Type".into(), mime), ("Access-Control-Allow-Origin".into(), "*".into()), ("Cache-Control".into(), "no-store".into())];
                        slot.body = body.into();
                    }
                    ReturnValue::CONTINUE
                }
                Verdict::BlockAndRun(script) => {
                    let mut task = Run::new(self.id, script);
                    post_task(ThreadId::UI, Some(&mut task));
                    ReturnValue::CANCEL
                }
            }
        }

        fn resource_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>) -> Option<ResourceHandler> {
            if self.own {
                return Some(Served::new(self.id, Arc::new(Mutex::new(Slot::default()))));
            }
            self.stand_in.lock().is_ok_and(|s| s.status != 0).then(|| Served::new(self.id, self.stand_in.clone()))
        }

        fn on_protocol_execution(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            allow_os_execution: Option<&mut ::std::os::raw::c_int>,
        ) {
            if let Some(allow) = allow_os_execution {
                *allow = 0;
            }
            if let (true, Some(request)) = (self.net.external.load(Ordering::Acquire), request) {
                let mut task = External::new(self.id, CefString::from(&request.url()).to_string());
                post_task(ThreadId::UI, Some(&mut task));
            }
        }
    }
}

wrap_task! {
    struct Run {
        id: u32,
        script: String,
    }

    impl Task {
        fn execute(&self) {
            if let Some(view) = view::state(self.id) {
                let _ = View::of(view).evaluate_script(&self.script);
            }
        }
    }
}

wrap_task! {
    struct External {
        id: u32,
        url: String,
    }

    impl Task {
        fn execute(&self) {
            let Some(view) = view::state(self.id) else { return };
            let handlers = view.hooks(|h| &h.external);
            let handle = View::of(view);
            for handler in handlers {
                handler(&handle, &self.url);
            }
        }
    }
}

wrap_resource_handler! {
    struct Served {
        id: u32,
        slot: Arc<Mutex<Slot>>,
    }

    impl ResourceHandler {
        fn open(&self, request: Option<&mut Request>, handle_request: Option<&mut ::std::os::raw::c_int>, callback: Option<&mut Callback>) -> ::std::os::raw::c_int {
            let (Some(request), Some(handle_request), Some(callback)) = (request, handle_request, callback) else { return 0 };
            // A stand-in is ready already.
            if self.slot.lock().is_ok_and(|s| s.status != 0) {
                *handle_request = 1;
                return 1;
            }
            let mut task = Answer::new(self.id, read(request), self.slot.clone(), callback.clone());
            // Answered later, from the main thread.
            *handle_request = 0;
            post_task(ThreadId::UI, Some(&mut task));
            1
        }

        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            let Ok(slot) = self.slot.lock() else { return };
            if let Some(response) = response {
                response.set_status(i32::from(slot.status));
                for (name, value) in &slot.headers {
                    if name.eq_ignore_ascii_case("content-type") {
                        let mut parts = value.split(';');
                        response.set_mime_type(Some(&CefString::from(parts.next().unwrap_or("").trim())));
                        if let Some(charset) = parts.find_map(|p| p.trim().strip_prefix("charset=")) {
                            response.set_charset(Some(&CefString::from(charset)));
                        }
                    }
                    response.set_header_by_name(Some(&CefString::from(name.as_str())), Some(&CefString::from(value.as_str())), 1);
                }
            }
            if let Some(length) = response_length {
                *length = slot.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: ::std::os::raw::c_int,
            bytes_read: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Ok(mut slot), Some(bytes_read)) = (self.slot.lock(), bytes_read) else { return 0 };
            let count = (slot.body.len() - slot.sent).min(bytes_to_read.max(0) as usize);
            *bytes_read = count as i32;
            if count == 0 {
                return 0;
            }
            // `data_out` holds at least `bytes_to_read` bytes.
            unsafe { std::ptr::copy_nonoverlapping(slot.body[slot.sent..].as_ptr(), data_out, count) };
            slot.sent += count;
            1
        }

        fn skip(&self, bytes_to_skip: i64, bytes_skipped: Option<&mut i64>, _callback: Option<&mut ResourceSkipCallback>) -> ::std::os::raw::c_int {
            let (Ok(mut slot), Some(bytes_skipped)) = (self.slot.lock(), bytes_skipped) else { return 0 };
            let count = (slot.body.len() - slot.sent).min(bytes_to_skip.max(0) as usize);
            if count == 0 {
                *bytes_skipped = -2; // ERR_FAILED
                return 0;
            }
            slot.sent += count;
            *bytes_skipped = count as i64;
            1
        }
    }
}

wrap_task! {
    struct Answer {
        id: u32,
        asked: Asked,
        slot: Arc<Mutex<Slot>>,
        callback: Callback,
    }

    impl Task {
        fn execute(&self) {
            match answer(self.id, &self.asked) {
                Some(response) => {
                    if let Ok(mut slot) = self.slot.lock() {
                        let (head, body) = response.into_parts();
                        slot.status = head.status.as_u16();
                        slot.headers = head.headers.iter().filter_map(|(n, v)| Some((n.as_str().to_string(), v.to_str().ok()?.to_string()))).collect();
                        slot.body = body;
                    }
                    self.callback.cont();
                }
                None => self.callback.cancel(),
            }
        }
    }
}

fn answer(id: u32, asked: &Asked) -> Option<http::Response<Cow<'static, [u8]>>> {
    let view = view::state(id)?;
    // https://name.host/path is handed on as name://host/path, as the program wrote it.
    let (name, handler) = view.handlers.protocols.iter().find(|(name, _)| {
        ["https://", "http://"].iter().any(|s| asked.url.strip_prefix(s).and_then(|r| r.strip_prefix(name.as_str())).is_some_and(|r| r.starts_with('.')))
    })?;
    let rest = asked.url.split_once("://")?.1.strip_prefix(name.as_str())?.strip_prefix('.')?;
    let uri = format!("{name}://{rest}");
    let mut request = http::Request::builder().method(asked.method.as_str()).uri(uri);
    for (header, value) in &asked.headers {
        request = request.header(header.as_str(), value.as_str());
    }
    Some(handler(&view.name, request.body(asked.body.clone()).ok()?))
}
