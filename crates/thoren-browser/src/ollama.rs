//! Ollama, the free program that runs a model on this PC. Thoren runs it only while the AI is in
//! use: a question or a download starts it, it is closed seconds after the answer, and Windows
//! takes it down with Thoren however Thoren ends. Looking at the panel starts nothing.

use std::net::{SocketAddr, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;

use crate::brain;

/// Where Ollama answers. Any other address is a test's stand-in, and nothing is started for it.
const HOME: &str = "http://127.0.0.1:11434";
/// How long it stays after an answer, so that the next question of a chat is answered at once. It
/// goes sooner when the panel is closed, Thoren is left for something else or a game starts.
pub const LINGER: Duration = Duration::from_secs(120);

/// The Ollama that Thoren started.
struct Ours {
    job: isize,
    child: Child,
}

struct State {
    ours: Option<Ours>,
    /// Answers and downloads under way.
    busy: u32,
    until: Option<Instant>,
    /// The model last asked, to let go of when Ollama was already running by itself.
    used: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { ours: None, busy: 0, until: None, used: None });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The one Thoren fetched for itself first, else one installed on this PC.
fn program() -> Option<PathBuf> {
    if let Some(ours) = crate::engine::program() {
        return Some(ours);
    }
    let usual = std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Programs\\Ollama\\ollama.exe"));
    let on_path = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).map(|dir| dir.join("ollama.exe")).collect::<Vec<_>>());
    usual.into_iter().chain(on_path.into_iter().flatten()).find(|p| p.is_file())
}

/// Whether the program that runs the models is on this PC at all.
pub fn installed() -> bool {
    program().is_some()
}

/// Closes the one Thoren started, so that its files can be removed.
pub fn stop_ours() {
    stop(&mut state());
}

fn listening() -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], 11434)), Duration::from_millis(250)).is_ok()
}

/// The models on this PC, found without starting anything. None when Ollama is not installed.
pub fn models(base: &str) -> Option<Vec<String>> {
    if base != HOME || listening() {
        return brain::local_models(base);
    }
    program()?;
    let dir = std::env::var_os("OLLAMA_MODELS").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".ollama\\models")))?;
    Some(on_disk(&dir))
}

/// Ollama's list of what it has: a file for each tag, under its maker and name.
fn on_disk(dir: &Path) -> Vec<String> {
    let inside = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()));
    let mut found = Vec::new();
    for (maker, maker_dir) in inside(&dir.join("manifests").join("registry.ollama.ai")) {
        for (name, name_dir) in inside(&maker_dir) {
            for (tag, _) in inside(&name_dir).filter(|(_, p)| p.is_file()) {
                found.push(if maker == "library" { format!("{name}:{tag}") } else { format!("{maker}/{name}:{tag}") });
            }
        }
    }
    found.retain(|n| !n.contains("embed") && n.len() <= 80);
    found.sort();
    found.truncate(20);
    found
}

/// Held while a question is answered or a model downloaded.
pub struct InUse(());

impl Drop for InUse {
    fn drop(&mut self) {
        let mut state = state();
        state.busy = state.busy.saturating_sub(1);
        state.until = Some(Instant::now() + LINGER);
    }
}

/// Starts Ollama if it is installed and not running, and keeps it while the result is held.
/// `model` is the one about to be asked, or nothing for a download. Waits, so not for the window's
/// own thread.
pub fn begin(base: &str, model: &str) -> InUse {
    let started = {
        let mut state = state();
        state.busy += 1;
        if !model.is_empty() {
            state.used = Some(model.to_string());
        }
        base == HOME && !listening() && program().is_some_and(|p| start(&mut state, &p))
    };
    if started {
        for _ in 0..60 {
            if listening() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    InUse(())
}

fn start(state: &mut State, program: &Path) -> bool {
    const NO_WINDOW: u32 = 0x0800_0000;
    const BREAKAWAY: u32 = 0x0100_0000;
    stop(state);
    let mut command = Command::new(program);
    command.arg("serve").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Half the memory for what it keeps of the conversation, one model at a time, one question at a
    // time. A setting of the user's own wins.
    for (name, value) in [("OLLAMA_FLASH_ATTENTION", "1"), ("OLLAMA_KV_CACHE_TYPE", "q8_0"), ("OLLAMA_NUM_PARALLEL", "1"), ("OLLAMA_MAX_LOADED_MODELS", "1")] {
        if std::env::var_os(name).is_none() {
            command.env(name, value);
        }
    }
    // Outside the browser's own job: gaming mode's limits are for pages.
    let Ok(child) = command.creation_flags(NO_WINDOW | BREAKAWAY).spawn().or_else(|_| command.creation_flags(NO_WINDOW).spawn()) else { return false };
    let job = tie(&child);
    state.ours = Some(Ours { job, child });
    std::thread::spawn(watch);
    true
}

/// A job of its own, which Windows ends when the last handle to it goes: with Thoren, whether that
/// is closed or crashes. What Ollama starts to run the model is in it too.
fn tie(child: &Child) -> isize {
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else { return 0 };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, std::mem::size_of_val(&limits) as u32);
        let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle() as _));
        job.0 as isize
    }
}

fn stop(state: &mut State) {
    let Some(mut ours) = state.ours.take() else { return };
    if ours.job != 0 {
        unsafe {
            let job = HANDLE(ours.job as _);
            let _ = TerminateJobObject(job, 0);
            let _ = CloseHandle(job);
        }
    }
    let _ = ours.child.kill();
    let _ = ours.child.wait();
}

fn watch() {
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let mut state = state();
        if state.ours.is_none() {
            return;
        }
        if state.busy == 0 && state.until.is_some_and(|t| Instant::now() >= t) {
            return stop(&mut state);
        }
    }
}

/// The AI panel was closed: nothing is left to wait for.
pub fn panel_closed() {
    state().until = Some(Instant::now());
}

/// Nobody is chatting just now: it goes within this long, unless a question comes.
pub fn hurry(within: Duration) {
    let mut state = state();
    let soon = Instant::now() + within;
    if state.until.is_some_and(|t| t > soon) {
        state.until = Some(soon);
    }
}

/// An answer or a download is under way.
pub fn busy() -> bool {
    state().busy > 0
}

/// The AI was turned off, or something else answers now.
pub fn not_wanted() {
    state().until = Some(Instant::now());
}

/// Thoren is closing: nothing of the AI stays in memory.
pub fn quit() {
    let mut state = state();
    if state.ours.is_some() {
        return stop(&mut state);
    }
    // Ollama was running by itself: ask it to let go of the model.
    if let Some(model) = state.used.take() {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_millis(700)).redirects(0).build();
        let body = serde_json::json!({"model": model, "keep_alive": 0}).to_string();
        let _ = agent.post(&format!("{}/api/generate", brain::local_base())).set("content-type", "application/json").send_string(&body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_listed_without_starting_anything() {
        let dir = std::env::temp_dir().join(format!("thoren-ollama-{}", std::process::id()));
        for file in ["library/qwen3.5/9b", "library/nomic-embed-text/latest", "someone/chat/q4"] {
            let path = dir.join("manifests/registry.ollama.ai").join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "{}").unwrap();
        }
        assert_eq!(on_disk(&dir), ["qwen3.5:9b", "someone/chat:q4"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
