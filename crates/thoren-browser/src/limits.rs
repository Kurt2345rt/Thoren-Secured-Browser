//! What gaming mode's limiters are made of: Windows and engine calls, without the interface.
//!
//! - Processor: every process of the browser is in one Windows job object, which can be given a
//!   hard CPU cap. The browser joins it before the engine starts, so the engine's processes are
//!   born inside it.
//! - Memory: read per process; the browser then puts background tabs to sleep (gaming.rs).
//! - Network: the engine's own throttling, for each tab with its frames and workers. Downloads do
//!   not pass through it, so they are paused and resumed to hold their speed.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::mem::{size_of, size_of_val};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use thoren_engine::{DownloadState, View};
use windows::core::{BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

// ---------------------------------------------------------------- the job (processor)

static JOB: AtomicIsize = AtomicIsize::new(0);

fn job() -> Option<HANDLE> {
    let h = JOB.load(Ordering::Relaxed);
    (h != 0).then_some(HANDLE(h as _))
}

/// Puts this process, and so everything the engine starts later, into the browser's job. All
/// windows of one profile share it. Must run before the first webview is created.
pub fn join_job() {
    let mut hasher = DefaultHasher::new();
    crate::store::browser_dir().hash(&mut hasher);
    let name = HSTRING::from(format!("Local\\ThorenBrowserLimits-{:016x}", hasher.finish()));
    unsafe {
        let Ok(h) = CreateJobObjectW(None, &name) else { return };
        // Programs the browser starts for the user are allowed to leave (see `spawn_outside`).
        breakaway(h, false);
        let me = GetCurrentProcess();
        let mut inside = BOOL::default();
        let _ = IsProcessInJob(me, Some(h), &mut inside);
        if inside.as_bool() || AssignProcessToJobObject(h, me).is_ok() {
            JOB.store(h.0 as isize, Ordering::Relaxed);
        } else {
            let _ = CloseHandle(h);
        }
    }
}

/// Which programs started from now on may leave the job: only those that ask to, or every one.
fn breakaway(job: HANDLE, every: bool) {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = if every { JOB_OBJECT_LIMIT_BREAKAWAY_OK | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK } else { JOB_OBJECT_LIMIT_BREAKAWAY_OK };
    unsafe {
        let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, size_of_val(&limits) as u32);
    }
}

/// Runs `launch`, which has Windows start a program for a link (a game's "Play", say), so that the
/// program is not part of the browser's job. Gaming mode then never sees it: it is not limited, and
/// Thoren never opens it, which a game's anti-cheat could take for tampering.
pub fn outside(launch: impl FnOnce()) {
    outside_of(job(), launch);
}

fn outside_of(job: Option<HANDLE>, launch: impl FnOnce()) {
    if let Some(job) = job {
        breakaway(job, true);
    }
    launch();
    if let Some(job) = job {
        breakaway(job, false);
    }
}

/// False when this PC would not let the browser limit itself.
pub fn can_cap() -> bool {
    job().is_some()
}

/// Holds all of the browser together to `percent` of the whole processor, or lifts the cap.
pub fn set_cpu(percent: Option<u32>) -> bool {
    let Some(job) = job() else { return false };
    let mut info = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
    if let Some(p) = percent {
        info.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
        info.Anonymous.CpuRate = p.clamp(1, 100) * 100;
    }
    unsafe { SetInformationJobObject(job, JobObjectCpuRateControlInformation, &info as *const _ as *const _, size_of_val(&info) as u32).is_ok() }
}

/// A program started for the user (a download, the antivirus) is not part of the browser and must
/// never be slowed by its limits.
pub fn spawn_outside(command: &mut Command) {
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    if command.creation_flags(CREATE_BREAKAWAY_FROM_JOB).spawn().is_err() {
        let _ = command.creation_flags(0).spawn();
    }
}

// ---------------------------------------------------------------- what the browser is using

/// The browser's processes.
pub fn processes() -> Vec<u32> {
    let Some(job) = job() else { return vec![std::process::id()] };
    // The list starts with two 32-bit counts, which fill the first slot, then one id per slot.
    let mut buffer = vec![0usize; 1025];
    unsafe {
        if QueryInformationJobObject(Some(job), JobObjectBasicProcessIdList, buffer.as_mut_ptr() as *mut _, (buffer.len() * size_of::<usize>()) as u32, None).is_err() {
            return vec![std::process::id()];
        }
        let list = &*(buffer.as_ptr() as *const JOBOBJECT_BASIC_PROCESS_ID_LIST);
        let count = (list.NumberOfProcessIdsInList as usize).min(buffer.len() - 1);
        buffer[1..=count].iter().map(|p| *p as u32).collect()
    }
}

/// Processor time used by the whole browser so far, in 100 ns units.
pub fn total_cpu_time() -> Option<u64> {
    let job = job()?;
    let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    unsafe { QueryInformationJobObject(Some(job), JobObjectBasicAccountingInformation, &mut info as *mut _ as *mut _, size_of_val(&info) as u32, None).ok()? };
    Some((info.TotalUserTime + info.TotalKernelTime) as u64)
}

pub struct Process {
    /// Private memory in use right now, in bytes (what Task Manager shows).
    pub memory: u64,
    /// Processor time so far, in 100 ns units.
    pub cpu_time: u64,
    /// File name of the program, lower case.
    pub name: String,
}

pub fn inspect(pid: u32) -> Option<Process> {
    unsafe {
        // The least Windows offers, enough for all of this: never the right to read its memory.
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&counters) as u32;
        let memory = if GetProcessMemoryInfo(h, &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size).is_ok() {
            counters.PrivateWorkingSetSize as u64
        } else {
            // Windows older than 11 22H2 only reports the whole working set.
            let mut basic = PROCESS_MEMORY_COUNTERS::default();
            let size = size_of_val(&basic) as u32;
            GetProcessMemoryInfo(h, &mut basic, size).map(|_| basic.WorkingSetSize as u64).unwrap_or(0)
        };
        let (mut made, mut exited, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let ticks = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let cpu_time = GetProcessTimes(h, &mut made, &mut exited, &mut kernel, &mut user).map(|_| ticks(kernel) + ticks(user)).unwrap_or(0);
        let mut path = [0u16; 520];
        let mut len = path.len() as u32;
        let name = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len)
            .map(|_| String::from_utf16_lossy(&path[..len as usize]).rsplit('\\').next().unwrap_or("").to_lowercase())
            .unwrap_or_default();
        let _ = CloseHandle(h);
        Some(Process { memory, cpu_time, name })
    }
}

/// The PC's memory in bytes, the most the memory limit can be.
pub fn total_memory() -> u64 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut status).map(|_| status.ullTotalPhys).unwrap_or(0) }
}

/// What one open tab is reckoned to need, and what the browser takes before any tab.
const TAB_MB: i64 = 200;
const BROWSER_MB: i64 = 500;
const TABS_PER_THREAD: i64 = 4;

/// How many tabs each limiter can carry: (by memory, by processor). `None` where that limiter is
/// off, or the processor is allowed all of itself.
pub fn tab_shares(ram_mb: Option<i64>, cpu_percent: Option<i64>, threads: i64) -> (Option<i64>, Option<i64>) {
    let keep = |n: i64| n.clamp(3, 50); // always room to work, never a number that means nothing
    let by_ram = ram_mb.map(|mb| keep((mb - BROWSER_MB) / TAB_MB));
    let by_cpu = cpu_percent.filter(|p| *p < 100).map(|p| keep((threads * p * TABS_PER_THREAD + 99) / 100));
    (by_ram, by_cpu)
}

/// True for the browser's own programs. Anything else in the job was started from a web page, and
/// a processor cap would slow it down too.
pub fn is_own_program(name: &str, browser_exe: &str) -> bool {
    name.is_empty() || name == browser_exe || name == "conhost.exe"
}

// ---------------------------------------------------------------- what the user is doing

/// The process whose window is in front.
pub fn front_process() -> u32 {
    let mut pid = 0u32;
    unsafe {
        let window = GetForegroundWindow();
        if !window.is_invalid() {
            GetWindowThreadProcessId(window, Some(&mut pid));
        }
    }
    pid
}

/// True while a program other than this browser is in front.
pub fn away() -> bool {
    let front = front_process();
    front != 0 && front != std::process::id() && !processes().contains(&front)
}

/// True while Windows says something has taken the whole screen (a game, usually).
pub fn full_screen_running() -> bool {
    matches!(unsafe { SHQueryUserNotificationState() }, Ok(QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_BUSY))
}

/// Whether a process is still there, going by Windows' list of them. Nothing is opened: it is asked
/// about the full-screen game.
pub fn is_running(pid: u32) -> bool {
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more && entry.th32ProcessID != pid {
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        more
    }
}

// ---------------------------------------------------------------- the network, per tab

fn call(view: &View, session: &str, method: &str, args: Value) {
    let _ = view.devtools_in(session, method, &args.to_string(), |_| {});
}

/// The speed one tab gets, in bytes per second (-1: no limit). Tabs in the background get a
/// quarter, so the page being read stays usable.
pub fn tab_speed(limited: bool, kb_per_second: i64, in_front: bool) -> i64 {
    if !limited || kb_per_second <= 0 {
        return -1;
    }
    let full = kb_per_second * 1024;
    if in_front { full } else { (full / 4).max(32 * 1024) }
}

/// What has been asked of the engine for one tab.
#[derive(Clone, Copy, PartialEq, Default)]
struct Asked {
    watching: bool,
    down: i64,
    up: i64,
}

#[derive(Default)]
pub struct TabNet {
    asked: Cell<Asked>,
    /// Frames from other sites and workers inside the tab, which are limited separately.
    sessions: RefCell<Vec<String>>,
}

fn ask_network(view: &View, session: &str, asked: Asked) {
    let conditions = json!({"offline": false, "latency": 0, "downloadThroughput": asked.down, "uploadThroughput": asked.up});
    if asked.watching {
        // No response bodies are kept for us: only their sizes are wanted.
        call(view, session, "Network.enable", json!({"maxTotalBufferSize": 0, "maxResourceBufferSize": 0}));
        call(view, session, "Network.emulateNetworkConditions", conditions);
    } else {
        call(view, session, "Network.emulateNetworkConditions", conditions);
        call(view, session, "Network.disable", json!({}));
    }
}

fn auto_attach(view: &View, session: &str, on: bool) {
    call(view, session, "Target.setAutoAttach", json!({"autoAttach": on, "waitForDebuggerOnStart": false, "flatten": true}));
}

impl TabNet {
    /// Listens to a new tab's engine. Nothing is sent until `set` turns watching on. `received`
    /// counts the bytes that arrive, for the speed meter.
    pub fn watch(view: &View, received: Rc<Cell<u64>>) -> Rc<TabNet> {
        let net = Rc::new(TabNet { asked: Cell::new(Asked { watching: false, down: -1, up: -1 }), sessions: RefCell::default() });
        let (attach, detach) = (net.clone(), net.clone());
        listen(view, "Target.attachedToTarget", move |view, v| {
            let Some(session) = v["sessionId"].as_str() else { return };
            attach.sessions.borrow_mut().push(session.to_string());
            ask_network(view, session, attach.asked.get());
            auto_attach(view, session, true); // frames inside this frame
        });
        listen(view, "Target.detachedFromTarget", move |_, v| {
            let gone = v["sessionId"].as_str().unwrap_or("");
            detach.sessions.borrow_mut().retain(|s| s != gone);
        });
        listen(view, "Network.dataReceived", move |_, v| {
            received.set(received.get() + v["encodedDataLength"].as_u64().unwrap_or(0));
        });
        net
    }

    pub fn set(&self, view: &View, watching: bool, down: i64, up: i64) {
        let new = Asked { watching, down, up };
        let old = self.asked.replace(new);
        if old == new {
            return;
        }
        ask_network(view, "", new);
        for session in self.sessions.borrow().iter() {
            ask_network(view, session, new);
        }
        if old.watching != watching {
            auto_attach(view, "", watching);
            if !watching {
                self.sessions.borrow_mut().clear();
            }
        }
    }
}

fn listen(view: &View, event: &str, then: impl FnMut(&View, Value) + 'static) {
    let then = RefCell::new(then);
    view.on_devtools_event(event, move |view, params, _session| {
        if let Ok(v) = serde_json::from_str::<Value>(params) {
            (then.borrow_mut())(view, v);
        }
    });
}

// ---------------------------------------------------------------- downloads

/// Holds a speed: bytes are earned as time passes and spent as they arrive, and while the account
/// is overdrawn the downloads wait.
#[derive(Default)]
pub struct Bucket {
    credit: f64,
}

impl Bucket {
    /// `arrived` bytes came in over the last `seconds`. True when downloads may carry on.
    pub fn allow(&mut self, bytes_per_second: f64, seconds: f64, arrived: f64) -> bool {
        // Little is saved up while idle, so a new download does not start with a burst.
        self.credit = (self.credit + bytes_per_second * seconds).min(bytes_per_second * 0.25) - arrived;
        self.credit >= 0.0
    }
}

pub struct Download {
    op: thoren_engine::Download,
    url: String,
    /// The tab or sidebar app that started it.
    page: u32,
    seen: i64,
    paused: bool,
    /// You pressed Pause, so the speed limiter must not start it again.
    held: bool,
    /// Since when it has had an error and no file.
    broken: Option<Instant>,
    /// Since when 100% of expected bytes arrived while waiting for WebView2's final state.
    at_full: Option<Instant>,
    /// The file has been seen on disk, and since when it has been gone again.
    landed: bool,
    vanished: Option<Instant>,
    /// When bytes last arrived.
    moved: Instant,
}

/// Is the engine still writing something in this folder?
fn has_part_file(folder: &Path) -> bool {
    // A folder that cannot be read says nothing, so nothing is blocked for it.
    std::fs::read_dir(folder).map_or(true, |all| all.flatten().any(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("crdownload"))))
}

/// A download that is over, for the downloads panel.
pub struct Finished {
    /// The tab or sidebar app that started it, so its own window hears of it (0: not known).
    pub page: u32,
    pub url: String,
    pub path: PathBuf,
    pub ok: bool,
    /// The engine says the antivirus or Windows refused the file.
    pub refused: bool,
}

#[derive(PartialEq)]
enum State {
    Running,
    Done,
    Failed,
}

impl Download {
    /// A paused download is still running.
    fn state(&self) -> State {
        match self.op.state() {
            DownloadState::Complete => State::Done,
            DownloadState::Cancelled => State::Failed,
            DownloadState::Interrupted if !self.op.paused() => State::Failed,
            _ => State::Running,
        }
    }

    /// The file was there and is gone while the engine still calls the download unfinished: the
    /// antivirus took it, and the engine never says so.
    fn taken(&mut self) -> bool {
        if self.path().exists() {
            (self.landed, self.vanished) = (true, None);
            return false;
        }
        if self.landed {
            return self.vanished.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3);
        }
        // Taken before it was ever seen. A download that is only slow keeps a part file beside it.
        let quiet = Duration::from_secs(if self.seen > 0 { 5 } else { 30 });
        self.moved.elapsed() > quiet && !self.path().parent().is_some_and(has_part_file)
    }

    /// True when the engine gives a reason that means the file was held back as unsafe.
    fn refused(&self) -> bool {
        use thoren_engine::cef::DownloadInterruptReason as Why;
        [Why::FILE_VIRUS_INFECTED, Why::FILE_BLOCKED, Why::FILE_SECURITY_CHECK_FAILED].iter().any(|w| w.get_raw() == self.op.reason())
    }

    /// After its last retry the engine can leave a download "in progress" for ever, carrying the
    /// error and with no file. Half a minute of that is a failure.
    fn abandoned(&mut self) -> bool {
        if self.op.reason() == 0 || self.op.paused() || self.path().exists() {
            self.broken = None;
            return false;
        }
        self.broken.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(30)
    }

    /// Where the file is being written.
    fn path(&self) -> PathBuf {
        self.op.path()
    }
}

/// The downloads in progress. The browser looks at them itself, to pace them and to know when they
/// are over: a "finished" notice from the engine can fail to arrive. Every window holds the same
/// ones (a clone shares them), so one speed limit covers them all.
#[derive(Default, Clone)]
pub struct Downloads {
    list: Rc<RefCell<Vec<Download>>>,
    /// The speed limit's account, and when it was last paced.
    pacing: Rc<RefCell<(Bucket, Option<Instant>)>>,
}

impl Downloads {
    pub fn watch(&self, view: &View, page: u32) {
        let list = self.list.clone();
        view.on_download(move |_, op| {
            list.borrow_mut().push(Download { url: op.url().to_string(), op: op.clone(), page, seen: 0, paused: false, held: false, broken: None, at_full: None, landed: false, vanished: None, moved: Instant::now() });
        });
    }

    pub fn running(&self) -> bool {
        !self.list.borrow().is_empty()
    }

    /// Whether this page has a download that is not over.
    pub fn busy(&self, page: u32) -> bool {
        self.list.borrow().iter().any(|d| d.page == page)
    }

    /// The engine retries a broken download by starting a new one, and says nothing more about the
    /// old one. An old one is one for the same address whose file is gone, or which the newest is
    /// now writing; it is forgotten. Returns the files of those that left an entry behind.
    /// `just_started` spares the newest, which has no file yet.
    pub fn drop_replaced(&self, url: &str, just_started: bool) -> Vec<PathBuf> {
        let mut list = self.list.borrow_mut();
        let newest = list.iter().rposition(|d| d.url == url).filter(|_| just_started);
        let kept = newest.map(|i| list[i].path());
        let mut gone = Vec::new();
        for i in (0..list.len()).rev() {
            if list[i].url != url || Some(i) == newest {
                continue;
            }
            let path = list[i].path();
            if Some(&path) == kept.as_ref() {
                list.remove(i);
            } else if !path.exists() {
                list.remove(i);
                gone.push(path);
            }
        }
        gone
    }

    /// Where each one is: its file, the bytes here, the bytes expected (0 when the site does not
    /// say), and whether you paused it.
    pub fn progress(&self) -> Vec<(PathBuf, u64, u64, bool)> {
        self.list
            .borrow()
            .iter()
            .map(|d| (d.path(), d.seen.max(0) as u64, d.op.total().max(0) as u64, d.held))
            .collect()
    }

    /// Your Pause and Resume. `pace` carries it out.
    pub fn hold(&self, path: &Path, held: bool) {
        for d in self.list.borrow_mut().iter_mut().filter(|d| d.path() == path) {
            d.held = held;
        }
    }

    /// Stops one for good and forgets it, so no "finished" follows.
    pub fn cancel(&self, path: &Path) -> bool {
        let mut list = self.list.borrow_mut();
        let Some(i) = list.iter().position(|d| d.path() == path) else { return false };
        list[i].op.cancel();
        list.remove(i);
        true
    }

    /// Drops a download that was already finalized so `pace` does not emit a duplicate `Finished`.
    pub fn forget(&self, path: &Path) {
        self.list.borrow_mut().retain(|d| d.path() != path);
    }

    /// Called often while something downloads. `limit` is in bytes per second. Returns the bytes
    /// that arrived since the last call, and the downloads that are over.
    pub fn pace(&self, limit: Option<f64>) -> (u64, Vec<Finished>) {
        let mut pacing = self.pacing.borrow_mut();
        let (bucket, paced) = &mut *pacing;
        let seconds = paced.replace(Instant::now()).map(|t| t.elapsed().as_secs_f64().min(1.0)).unwrap_or(0.0);
        let mut list = self.list.borrow_mut();
        let mut arrived = 0;
        for d in list.iter_mut() {
            let got = d.op.received().max(d.seen);
            arrived += (got - d.seen).max(0) as u64;
            if got != d.seen {
                d.moved = Instant::now();
            }
            d.seen = got;
        }
        let go = limit.is_none_or(|rate| bucket.allow(rate, seconds, arrived as f64));
        let mut finished = Vec::new();
        list.retain_mut(|d| {
            let mut state = d.state();
            let total = d.op.total();
            let at_100 = total > 0 && d.seen >= total && !d.held;
            if state == State::Running && at_100 {
                let since = *d.at_full.get_or_insert_with(Instant::now);
                let path = d.path();
                if since.elapsed() > Duration::from_secs(2)
                    && std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= total as u64)
                {
                    state = State::Done;
                }
            } else {
                d.at_full = None;
            }
            let refused = state != State::Done && (d.refused() || d.taken());
            if refused {
                state = State::Failed;
                d.op.cancel();
            }
            if state == State::Running && d.abandoned() {
                state = State::Failed;
                d.op.cancel();
            }
            if state != State::Running {
                if state == State::Failed {
                    thoren_core::log::write(format!("Thoren Browser: download stopped by the engine, reason {}", d.op.reason()));
                }
                finished.push(Finished { page: d.page, url: d.url.clone(), path: d.path(), ok: state == State::Done, refused });
                return false;
            }
            // Never pause an operation that has already received 100% of its bytes and is finalizing.
            let run = (go || at_100) && !d.held;
            if d.paused == run {
                if run {
                    d.op.resume();
                } else {
                    d.op.pause();
                }
                d.paused = !run;
            }
            true
        });
        (arrived, finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_limit_follows_the_limiters() {
        assert_eq!(tab_shares(Some(4096), Some(50), 12), (Some(17), Some(24)));
        assert_eq!(tab_shares(Some(2048), None, 12), (Some(7), None));
        assert_eq!(tab_shares(None, Some(25), 4), (None, Some(4)));
        assert_eq!(tab_shares(None, Some(100), 4), (None, None)); // all of the processor is no limit
        assert_eq!(tab_shares(Some(512), Some(5), 2), (Some(3), Some(3))); // never fewer than three
        assert_eq!(tab_shares(Some(131072), Some(90), 64), (Some(50), Some(50)));
    }

    #[test]
    fn background_tabs_get_a_smaller_share() {
        assert_eq!(tab_speed(false, 1000, true), -1);
        assert_eq!(tab_speed(true, 0, true), -1); // 0 means "no limit"
        assert_eq!(tab_speed(true, 1000, true), 1_024_000);
        assert_eq!(tab_speed(true, 1000, false), 256_000);
        assert_eq!(tab_speed(true, 64, false), 32 * 1024); // never starved completely
    }

    #[test]
    fn the_bucket_averages_out_to_the_limit() {
        // A fast server: 5 MB arrives in every 100 ms the download is allowed to run.
        let mut bucket = Bucket::default();
        let (mut got, mut running) = (0.0, true);
        for _ in 0..1000 {
            let arrived = if running { 5_000_000.0 } else { 0.0 };
            got += arrived;
            running = bucket.allow(2_000_000.0, 0.1, arrived);
        }
        let speed: f64 = got / 100.0;
        assert!((speed - 2_000_000.0).abs() < 100_000.0, "{speed}");
    }

    #[test]
    fn programs_opened_from_a_page_are_told_apart() {
        assert!(is_own_program("conhost.exe", "thorenbrowser.exe"));
        assert!(is_own_program("thorenbrowser.exe", "thorenbrowser.exe"));
        assert!(!is_own_program("steam.exe", "thorenbrowser.exe"));
    }

    /// The hidden `ping` programs this test process has started.
    fn pings() -> Vec<u32> {
        let mut found = Vec::new();
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(list, &mut entry).is_ok();
            while more {
                if entry.th32ParentProcessID == std::process::id() && String::from_utf16_lossy(&entry.szExeFile).to_ascii_lowercase().starts_with("ping.exe") {
                    found.push(entry.th32ProcessID);
                }
                more = Process32NextW(list, &mut entry).is_ok();
            }
            let _ = CloseHandle(list);
        }
        found
    }

    #[test]
    fn a_program_opened_for_a_link_is_not_part_of_the_job() {
        use windows::core::w;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
        // A job set up like the browser's, but the test's own.
        let job = unsafe { CreateJobObjectW(None, None).unwrap() };
        breakaway(job, false);
        unsafe { AssignProcessToJobObject(job, GetCurrentProcess()).unwrap() };
        let inside = |pid: u32| unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap();
            let mut inside = BOOL::default();
            IsProcessInJob(process, Some(job), &mut inside).unwrap();
            let _ = CloseHandle(process);
            inside.as_bool()
        };
        // Opened the way a link is (pagetools.rs).
        let open = || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let before = pings();
            ShellExecuteW(None, w!("open"), w!("ping.exe"), w!("-n 5 127.0.0.1"), None, SW_HIDE);
            pings().into_iter().find(|p| !before.contains(p)).expect("it started")
        };
        assert!(inside(open()), "left to itself, such a program is born inside");
        let mut opened = 0;
        outside_of(Some(job), || opened = open());
        assert!(!inside(opened));
        assert!(inside(open()), "and the job is shut again");
    }

    #[test]
    fn gaming_mode_needs_no_right_to_read_memory() {
        let me = inspect(std::process::id()).unwrap();
        assert!(me.memory > 0 && me.name.ends_with(".exe"));
        assert!(is_running(std::process::id()));
        assert!(!is_running(u32::MAX - 3));
    }
}
