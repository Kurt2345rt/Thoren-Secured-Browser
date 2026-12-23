//! The part that runs inside a page's process: `window.ipc.postMessage` for the pages to talk to
//! the program, the scripts a view runs on every page before the page's own, and telling the program
//! which process draws each page and whether it is playing sound.

use cef::{rc::Rc as _, *};
use std::cell::RefCell;
use std::collections::HashMap;

pub(crate) const MESSAGE: &str = "thoren-ipc";
/// A frame has started (with its process id), played or stopped sound, or gone.
pub(crate) const FRAME: &str = "thoren-frame";
pub(crate) const SOUND: &str = "thoren-sound";
pub(crate) const GONE: &str = "thoren-gone";
/// The top page changed size, which is also how a change of zoom shows.
pub(crate) const RESIZED: &str = "thoren-resized";

/// Tells the program when the page's size changes (as it does when zoomed).
const WATCH_SIZE: &str = "(function (report) { addEventListener('resize', () => report(true)); })";

/// Tells the program when something audible starts or stops. It gets the reporting function as
/// an argument, so the page cannot call it.
const WATCH_SOUND: &str = r#"(function (report) {
  const playing = new Set();
  let last = false;
  const tell = () => { const now = playing.size > 0; if (now !== last) { last = now; report(now); } };
  const on = (m) => { if (m instanceof HTMLMediaElement && !m.muted && m.volume > 0) playing.add(m); else playing.delete(m); tell(); };
  addEventListener('playing', (e) => on(e.target), true);
  addEventListener('volumechange', (e) => { if (!e.target.paused) on(e.target); }, true);
  for (const kind of ['pause', 'ended', 'emptied']) addEventListener(kind, (e) => { if (playing.delete(e.target)) tell(); }, true);
})"#;

thread_local! {
    /// Per browser: the scripts, and whether each is for the top page only.
    static SCRIPTS: RefCell<HashMap<i32, Vec<(String, bool)>>> = RefCell::new(HashMap::new());
}

/// What a new view tells its page processes.
pub(crate) fn extra_info(scripts: &[(String, bool)]) -> Option<DictionaryValue> {
    let info = dictionary_value_create()?;
    let mut list = list_value_create()?;
    list.set_size(scripts.len() * 2);
    for (i, (script, main_only)) in scripts.iter().enumerate() {
        list.set_string(i * 2, Some(&CefString::from(script.as_str())));
        list.set_bool(i * 2 + 1, i32::from(*main_only));
    }
    info.set_list(Some(&CefString::from("scripts")), Some(&mut list));
    Some(info)
}

fn scripts_in(info: &DictionaryValue) -> Vec<(String, bool)> {
    let Some(list) = info.list(Some(&CefString::from("scripts"))) else { return Vec::new() };
    (0..list.size() / 2)
        .map(|i| (CefString::from(&list.string(i * 2)).to_string(), list.bool(i * 2 + 1) != 0))
        .collect()
}

pub(crate) fn handler() -> RenderProcessHandler {
    Pages::new()
}

fn send(frame: &Frame, name: &str, fill: impl FnOnce(&ListValue)) {
    let Some(mut message) = process_message_create(Some(&CefString::from(name))) else { return };
    if let Some(list) = message.argument_list() {
        fill(&list);
    }
    frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
}

wrap_render_process_handler! {
    struct Pages;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            let (Some(browser), Some(info)) = (browser, extra_info) else { return };
            let scripts = scripts_in(info);
            SCRIPTS.with_borrow_mut(|all| all.insert(browser.identifier(), scripts));
        }

        fn on_browser_destroyed(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                SCRIPTS.with_borrow_mut(|all| all.remove(&browser.identifier()));
            }
        }

        fn on_context_created(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(browser), Some(frame), Some(context)) = (browser, frame, context) else { return };
            let main = frame.is_main() != 0;
            send(frame, FRAME, |list| {
                list.set_int(0, std::process::id() as i32);
            });
            install_ipc(context);
            watch(context, WATCH_SOUND, SOUND);
            if main {
                watch(context, WATCH_SIZE, RESIZED);
            }
            let scripts = SCRIPTS.with_borrow(|all| all.get(&browser.identifier()).cloned()).unwrap_or_default();
            for (script, main_only) in scripts {
                if main || !main_only {
                    run(context, &script);
                }
            }
        }

        fn on_context_released(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _context: Option<&mut V8Context>) {
            if let Some(frame) = frame.filter(|f| f.is_valid() != 0) {
                send(frame, GONE, |_| {});
            }
        }
    }
}

/// Runs `script` and gives back its value.
fn run(context: &V8Context, script: &str) -> Option<V8Value> {
    if script.is_empty() {
        return None;
    }
    let mut result = None;
    let mut exception = None;
    context.eval(Some(&CefString::from(script)), Some(&CefString::from("thoren://script")), 0, Some(&mut result), Some(&mut exception));
    result
}

/// Runs one of the watchers, handing it a private function that sends `message` to the program.
fn watch(context: &V8Context, watcher: &str, message: &str) {
    let Some(watcher) = run(context, watcher) else { return };
    let mut reporter = Report::new(message.to_string());
    let Some(report) = v8_value_create_function(Some(&CefString::from("report")), Some(&mut reporter)) else { return };
    watcher.execute_function(None, Some(&[Some(report)]));
}

/// `window.ipc.postMessage(text)`, fixed so a page cannot replace it.
fn install_ipc(context: &V8Context) {
    let Some(global) = context.global() else { return };
    let mut poster = Poster::new();
    let name = CefString::from("postMessage");
    let Some(mut post) = v8_value_create_function(Some(&name), Some(&mut poster)) else { return };
    let Some(mut ipc) = v8_value_create_object(None, None) else { return };
    let fixed = V8Propertyattribute::from(
        sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_READONLY
            | sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_DONTENUM
            | sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_DONTDELETE,
    );
    ipc.set_value_bykey(Some(&name), Some(&mut post), fixed);
    global.set_value_bykey(Some(&CefString::from("ipc")), Some(&mut ipc), fixed);
    run(context, "Object.freeze(window.ipc)");
}

wrap_v8_handler! {
    struct Poster;

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            // Only text is passed on, as before.
            let Some(text) = arguments.and_then(|a| a.first()).and_then(|v| v.as_ref()).filter(|v| v.is_string() != 0) else { return 1 };
            let text = CefString::from(&text.string_value()).to_string();
            if let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) {
                send(&frame, MESSAGE, |list| {
                    list.set_string(0, Some(&CefString::from(text.as_str())));
                });
            }
            1
        }
    }
}

wrap_v8_handler! {
    struct Report {
        name: String,
    }

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(on) = arguments.and_then(|a| a.first()).and_then(|v| v.as_ref()) else { return 1 };
            let on = on.bool_value();
            if let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) {
                send(&frame, &self.name, |list| {
                    list.set_bool(0, on);
                });
            }
            1
        }
    }
}
