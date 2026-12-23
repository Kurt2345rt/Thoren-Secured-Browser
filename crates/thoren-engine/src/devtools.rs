//! The developer tools protocol, without opening the developer tools: screenshots, running scripts
//! for a result, network limits, cookies and more go through it.

use crate::view::{self, ViewState};
use crate::{Error, Result};
use cef::{rc::Rc as _, *};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) type Done = Box<dyn FnOnce(std::result::Result<String, String>)>;
/// Parameters (JSON) and the session it came from ("" for the page itself).
type Listen = Rc<dyn Fn(&str, &str)>;

/// One view's calls waiting for an answer, and what it listens to.
#[derive(Default)]
pub(crate) struct Calls {
    next: Cell<i32>,
    waiting: RefCell<HashMap<i32, Done>>,
    listeners: RefCell<Vec<(String, Listen)>>,
    registration: RefCell<Option<Registration>>,
}

impl Calls {
    pub fn idle(&self) -> bool {
        self.waiting.borrow().is_empty()
    }

    pub fn on_event(&self, method: &str, handler: Listen) {
        self.listeners.borrow_mut().push((method.to_string(), handler));
    }

    pub fn forget(&self) {
        self.waiting.borrow_mut().clear();
        self.listeners.borrow_mut().clear();
        self.registration.borrow_mut().take();
    }
}

pub(crate) fn watch(view: &ViewState) {
    if let Some(host) = view.host() {
        let mut observer = Observer::new(view.id);
        *view.calls.registration.borrow_mut() = host.add_dev_tools_message_observer(Some(&mut observer));
    }
}

pub(crate) fn call(view: &ViewState, session: &str, method: &str, params: &str, done: Done) -> Result<()> {
    let host = view.host().ok_or(Error::Closed)?;
    let id = view.calls.next.get() + 1;
    view.calls.next.set(id);
    let params = if params.trim().is_empty() { "{}" } else { params };
    let method = serde_json::Value::String(method.to_string());
    let session = if session.is_empty() { String::new() } else { format!(",\"sessionId\":{}", serde_json::Value::String(session.to_string())) };
    let message = format!("{{\"id\":{id},\"method\":{method},\"params\":{params}{session}}}");
    view.calls.waiting.borrow_mut().insert(id, done);
    if host.send_dev_tools_message(Some(message.as_bytes())) == 0 {
        let done = view.calls.waiting.borrow_mut().remove(&id);
        if let Some(done) = done {
            done(Err("the engine refused the call".into()));
        }
    }
    Ok(())
}

fn part(message: &serde_json::Value, key: &str) -> String {
    message.get(key).map(|v| v.to_string()).unwrap_or_else(|| "{}".into())
}

wrap_dev_tools_message_observer! {
    struct Observer {
        id: u32,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_message(&self, _browser: Option<&mut Browser>, message: Option<&[u8]>) -> ::std::os::raw::c_int {
            let (Some(view), Some(Ok(message))) = (view::state(self.id), message.map(serde_json::from_slice::<serde_json::Value>)) else { return 1 };
            if let Some(id) = message.get("id").and_then(serde_json::Value::as_i64) {
                let done = view.calls.waiting.borrow_mut().remove(&(id as i32));
                if let Some(done) = done {
                    done(if message.get("error").is_some() { Err(part(&message, "error")) } else { Ok(part(&message, "result")) });
                }
                return 1;
            }
            let method = message.get("method").and_then(serde_json::Value::as_str).unwrap_or_default();
            let handlers: Vec<Listen> = view.calls.listeners.borrow().iter().filter(|(m, _)| m == method).map(|(_, h)| h.clone()).collect();
            if !handlers.is_empty() {
                let params = part(&message, "params");
                let session = message.get("sessionId").and_then(serde_json::Value::as_str).unwrap_or_default();
                for handler in handlers {
                    handler(&params, session);
                }
            }
            1
        }
    }
}
