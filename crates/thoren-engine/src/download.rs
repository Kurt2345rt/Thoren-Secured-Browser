//! Downloads under way: their progress, and pausing and stopping them.

use cef::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    Complete,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Copy)]
enum Wish {
    Pause,
    Resume,
    Cancel,
}

struct Data {
    url: String,
    path: RefCell<PathBuf>,
    received: Cell<i64>,
    total: Cell<i64>,
    state: Cell<DownloadState>,
    paused: Cell<bool>,
    reason: Cell<i32>,
    callback: RefCell<Option<DownloadItemCallback>>,
    /// Asked before the engine gave a way to do it.
    wish: Cell<Option<Wish>>,
}

/// One download; cheap to copy, and it keeps reporting after its tab is closed.
#[derive(Clone)]
pub struct Download(Rc<Data>);

/// Carries a held download on to where it goes, or with None cancels it.
type Answer = Box<dyn FnOnce(Option<PathBuf>)>;

thread_local! {
    static ACTIVE: RefCell<HashMap<u32, Download>> = RefCell::new(HashMap::new());
    /// Downloads waiting to be told where to go, by ticket.
    static WAITING: RefCell<HashMap<u64, Answer>> = RefCell::new(HashMap::new());
}

/// Keeps `answer` until `answer_save` is given the ticket this returns.
pub(crate) fn wait(answer: Answer) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
    WAITING.with_borrow_mut(|w| w.insert(ticket, answer));
    ticket
}

/// Says where a download started with `View::save_as` goes. None cancels it, and nothing is saved.
pub fn answer_save(ticket: u64, to: Option<PathBuf>) {
    if let Some(answer) = WAITING.with_borrow_mut(|w| w.remove(&ticket)) {
        answer(to);
    }
}

pub(crate) fn start(id: u32, url: String, path: PathBuf) -> Download {
    let download = Download(Rc::new(Data {
        url,
        path: RefCell::new(path),
        received: Cell::new(0),
        total: Cell::new(0),
        state: Cell::new(DownloadState::Running),
        paused: Cell::new(false),
        reason: Cell::new(0),
        callback: RefCell::new(None),
        wish: Cell::new(None),
    }));
    ACTIVE.with_borrow_mut(|a| a.insert(id, download.clone()));
    download
}

pub(crate) fn update(item: &DownloadItem, callback: Option<&DownloadItemCallback>) {
    let id = item.id();
    let Some(download) = ACTIVE.with_borrow(|a| a.get(&id).cloned()) else { return };
    let data = &download.0;
    data.received.set(item.received_bytes());
    data.total.set(item.total_bytes());
    data.reason.set(item.interrupt_reason().get_raw());
    let path = CefString::from(&item.full_path()).to_string();
    if !path.is_empty() {
        *data.path.borrow_mut() = PathBuf::from(path);
    }
    let state = if item.is_complete() != 0 {
        DownloadState::Complete
    } else if item.is_canceled() != 0 {
        DownloadState::Cancelled
    } else if item.is_interrupted() != 0 {
        DownloadState::Interrupted
    } else {
        DownloadState::Running
    };
    data.state.set(state);
    if let Some(callback) = callback {
        *data.callback.borrow_mut() = Some(callback.clone());
        if let Some(wish) = data.wish.take() {
            download.act(wish);
        }
    }
    if matches!(state, DownloadState::Complete | DownloadState::Cancelled) {
        data.callback.borrow_mut().take();
        ACTIVE.with_borrow_mut(|a| a.remove(&id));
    }
}

pub(crate) fn forget_all() {
    ACTIVE.with_borrow_mut(|a| a.clear());
    WAITING.with_borrow_mut(|w| w.clear());
}

impl Download {
    pub fn url(&self) -> &str {
        &self.0.url
    }

    /// Where the file is being written.
    pub fn path(&self) -> PathBuf {
        self.0.path.borrow().clone()
    }

    pub fn received(&self) -> i64 {
        self.0.received.get()
    }

    /// 0 when the server did not say.
    pub fn total(&self) -> i64 {
        self.0.total.get()
    }

    pub fn state(&self) -> DownloadState {
        self.0.state.get()
    }

    pub fn paused(&self) -> bool {
        self.0.paused.get()
    }

    /// Chromium's download interrupt reason (0: none).
    pub fn reason(&self) -> i32 {
        self.0.reason.get()
    }

    pub fn pause(&self) {
        self.0.paused.set(true);
        self.act(Wish::Pause);
    }

    pub fn resume(&self) {
        self.0.paused.set(false);
        self.act(Wish::Resume);
    }

    pub fn cancel(&self) {
        self.act(Wish::Cancel);
    }

    fn act(&self, wish: Wish) {
        let callback = self.0.callback.borrow().clone();
        match (callback, wish) {
            (Some(c), Wish::Pause) => c.pause(),
            (Some(c), Wish::Resume) => c.resume(),
            (Some(c), Wish::Cancel) => c.cancel(),
            (None, wish) => self.0.wish.set(Some(wish)),
        }
    }
}
