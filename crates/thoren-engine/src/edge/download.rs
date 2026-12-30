//! Downloads under way: their progress, and pausing and stopping them.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, BytesReceivedChangedEventHandler, StateChangedEventHandler};
use windows::core::{Interface, PWSTR};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    Complete,
    Cancelled,
    Interrupted,
}

struct Data {
    url: String,
    path: RefCell<PathBuf>,
    received: Cell<i64>,
    total: Cell<i64>,
    state: Cell<DownloadState>,
    paused: Cell<bool>,
    reason: Cell<i32>,
    op: RefCell<Option<ICoreWebView2DownloadOperation>>,
}

/// One download; cheap to copy, and it keeps reporting after its tab is closed.
#[derive(Clone)]
pub struct Download(Rc<Data>);

type Answer = Box<dyn FnOnce(Option<PathBuf>)>;

thread_local! {
    /// Downloads waiting to be told where to go, by ticket.
    static WAITING: RefCell<HashMap<u64, Answer>> = RefCell::new(HashMap::new());
}

pub(crate) fn wait(answer: Answer) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
    WAITING.with_borrow_mut(|w| w.insert(ticket, answer));
    ticket
}

/// Says where a download started with `View::save_as` goes. None cancels it, and nothing is saved.
pub fn answer_save(ticket: u64, to: Option<PathBuf>) {
    let answer = WAITING.with_borrow_mut(|w| w.remove(&ticket));
    if let Some(answer) = answer {
        answer(to);
    }
}

pub(crate) fn forget_all() {
    WAITING.with_borrow_mut(|w| w.clear());
}

fn data(url: String, path: PathBuf) -> Download {
    Download(Rc::new(Data {
        url,
        path: RefCell::new(path),
        received: Cell::new(0),
        total: Cell::new(0),
        state: Cell::new(DownloadState::Running),
        paused: Cell::new(false),
        reason: Cell::new(0),
        op: RefCell::new(None),
    }))
}

/// A file Thoren wrote itself (Save as): already whole.
pub(crate) fn finished(url: String, path: PathBuf, size: i64) -> Download {
    let download = data(url, path);
    download.0.received.set(size);
    download.0.total.set(size);
    download.0.state.set(DownloadState::Complete);
    download
}

/// Chromium's number for why the engine stopped it.
fn reason_of(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> i32 {
    match reason {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE => 0,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS => 7,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY => 11,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => 12,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => 40,
        _ => 1,
    }
}

/// Follows a download the engine started.
pub(crate) fn follow(url: String, path: PathBuf, op: ICoreWebView2DownloadOperation) -> Download {
    let download = data(url, path);
    *download.0.op.borrow_mut() = Some(op.clone());
    download.read(&op);
    // The engine's events hold the download; it lets go when it ends.
    let (bytes, state) = (download.clone(), download.clone());
    unsafe {
        let mut token = 0i64;
        let changed = BytesReceivedChangedEventHandler::create(Box::new(move |op: Option<ICoreWebView2DownloadOperation>, _| {
            if let Some(op) = op {
                bytes.read(&op);
            }
            Ok(())
        }));
        let _ = op.add_BytesReceivedChanged(&changed, &mut token);
        let changed = StateChangedEventHandler::create(Box::new(move |op: Option<ICoreWebView2DownloadOperation>, _| {
            if let Some(op) = op {
                state.read(&op);
            }
            Ok(())
        }));
        let _ = op.add_StateChanged(&changed, &mut token);
    }
    download
}

impl Download {
    fn read(&self, op: &ICoreWebView2DownloadOperation) {
        let d = &self.0;
        unsafe {
            let mut n = 0i64;
            if op.BytesReceived(&mut n).is_ok() {
                d.received.set(n);
            }
            let mut n = 0i64;
            if op.TotalBytesToReceive(&mut n).is_ok() {
                d.total.set(n.max(0));
            }
            let mut path = PWSTR::null();
            if op.ResultFilePath(&mut path).is_ok() {
                let path = take_pwstr(path);
                if !path.is_empty() {
                    *d.path.borrow_mut() = PathBuf::from(path);
                }
            }
            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            if op.InterruptReason(&mut reason).is_ok() {
                d.reason.set(reason_of(reason));
            }
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            if op.State(&mut state).is_ok() {
                d.state.set(match state {
                    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => DownloadState::Complete,
                    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if d.reason.get() == 40 => DownloadState::Cancelled,
                    // Paused downloads are "interrupted" to the engine, and still ours to resume.
                    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if d.paused.get() => DownloadState::Running,
                    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => DownloadState::Interrupted,
                    _ => DownloadState::Running,
                });
            }
        }
    }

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

    fn op(&self) -> Option<ICoreWebView2DownloadOperation> {
        self.0.op.borrow().as_ref().and_then(|op| op.cast().ok())
    }

    pub fn pause(&self) {
        self.0.paused.set(true);
        if let Some(op) = self.op() {
            let _ = unsafe { op.Pause() };
        }
    }

    pub fn resume(&self) {
        self.0.paused.set(false);
        if let Some(op) = self.op() {
            let _ = unsafe { op.Resume() };
        }
    }

    pub fn cancel(&self) {
        self.0.paused.set(false);
        if let Some(op) = self.op() {
            let _ = unsafe { op.Cancel() };
        }
    }
}
