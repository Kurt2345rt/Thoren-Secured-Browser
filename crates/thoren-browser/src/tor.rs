//! The Tor window: Thoren x Tor.
//!
//! A window of its own where every page goes through the Tor network. Sites see the address of a
//! Tor exit relay, not this PC's, and your internet provider sees only that you use Tor.
//!
//! Thoren does not carry Tor inside its installer (that would add 24 MB to every download and update).
//! A few seconds after a normal window opens, Thoren fetches the Tor Expert Bundle from the Tor Project
//! in the background, checks it against the fingerprint the Tor Project published for that exact file,
//! and keeps it in Thoren's own folder. Once a day it asks the Tor Project whether there is a newer one
//! and, if so, fetches and checks that too. Nothing runs until a Tor window is opened: that window
//! starts its own copy of `tor.exe`, which is stopped with the window. If the background fetch has not
//! happened (no connection yet, or the switch is off), the Tor window asks before fetching it itself.
//!
//! Everything fails closed: the engine is told to use the Tor port from the first moment, so until
//! Tor is ready a page simply does not load. It never falls back to a direct connection.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

/// The Tor Expert Bundle this version of Thoren installs, and the fingerprint (SHA-256) that the
/// Tor Project published in its signed list of checksums for exactly this file.
pub const VERSION: &str = "16.0.4";
const SHA256: &str = "a604c095282582fb7a466a47c945715f0ea148cbe8bbfe71a070970c702dbbd9";
/// Bigger than the file is; a download that grows past it is stopped.
const BIGGEST: u64 = 64 * 1024 * 1024;
/// The unpacked bundle may not be bigger than this.
const BIGGEST_UNPACKED: usize = 160 * 1024 * 1024;

static WINDOW: AtomicBool = AtomicBool::new(false);
static PORT: AtomicU16 = AtomicU16::new(0);
static CONTROL: AtomicU16 = AtomicU16::new(0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// Tor is not on this PC yet and nothing has been asked.
    Needs,
    Downloading,
    Starting,
    Ready,
    Failed,
}

struct Live {
    phase: Phase,
    percent: u8,
    note: String,
    child: Option<Child>,
}

static LIVE: Mutex<Live> = Mutex::new(Live { phase: Phase::Needs, percent: 0, note: String::new(), child: None });

fn live() -> std::sync::MutexGuard<'static, Live> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether this process is a Tor window.
pub fn is_window() -> bool {
    WINDOW.load(Ordering::Relaxed)
}

/// Makes this process a Tor window. Picks the ports first: the engine is started with the proxy.
pub fn set_window() {
    WINDOW.store(true, Ordering::Relaxed);
    // Thoren's own helpers (updates, icons, safety lists) would reach servers from this PC directly.
    thoren_core::updater::OFFLINE.store(true, Ordering::Relaxed);
    PORT.store(free_port(), Ordering::Relaxed);
    CONTROL.store(free_port(), Ordering::Relaxed);
}

fn free_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0)).ok().and_then(|l| l.local_addr().ok()).map_or(9150, |a| a.port())
}

/// The folder Tor is kept in: shared by every profile.
fn bundle_dir_for(version: &str) -> PathBuf {
    crate::store::root_dir().join("tor").join(format!("bundle-{version}"))
}

fn bundle_dir() -> PathBuf {
    bundle_dir_for(&current_version())
}

/// A Tor version such as 16.0.4: three or four numbers, nothing else. It becomes part of a folder name.
fn numbers(v: &str) -> Option<Vec<u32>> {
    let parts = v.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>()?;
    ((3..=4).contains(&parts.len()) && v.len() <= 16 && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then_some(parts)
}

/// The copy in use: the newest one fetched, else the one this Thoren knows.
fn current_version() -> String {
    let kept = std::fs::read_to_string(crate::store::root_dir().join("tor").join("current.txt")).ok().map(|s| s.trim().to_string());
    match kept {
        Some(v) if numbers(&v).is_some() && bundle_dir_for(&v).join("installed.txt").is_file() => v,
        _ => VERSION.to_string(),
    }
}

fn exe() -> PathBuf {
    bundle_dir().join("tor").join("tor.exe")
}

/// Everything this window keeps while it runs: Tor's working files and the engine's profile.
pub fn session_dir() -> PathBuf {
    std::env::temp_dir().join(format!("thoren-tor-{}", std::process::id()))
}

pub fn installed() -> bool {
    exe().is_file() && bundle_dir().join("installed.txt").is_file()
}

/// Whether a program with this id is running.
fn running(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(h, &mut code).is_ok() && code == 259; // STILL_ACTIVE
        let _ = CloseHandle(h);
        alive
    }
}

/// Folders left by Tor windows that did not close properly. One whose window is still open is left alone.
pub fn sweep_old() {
    let Ok(list) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = name.strip_prefix("thoren-tor-").and_then(|p| p.parse::<u32>().ok()) else { continue };
        if pid != std::process::id() && !running(pid) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

// ---------------------------------------------------------------- what the window is told

/// What the engine is started with. Every request goes to the Tor port; a name is never looked up
/// on this PC; and WebRTC cannot find this PC's own address.
pub fn browser_args() -> Vec<String> {
    let port = PORT.load(Ordering::Relaxed);
    vec![
        format!("--proxy-server=socks5://127.0.0.1:{port}"),
        "--proxy-bypass-list=<-loopback>".into(),
        "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1".into(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
        "--disable-background-networking".into(),
    ]
}

/// Settings a Tor window decides for itself. They are not saved: the other windows keep what the
/// person chose. Anything here would reach a server from this PC without going through Tor, or
/// would leave a trace on it.
pub fn forced_bool(key: &str) -> Option<bool> {
    Some(match key {
        "extensions_on" | "thoren_ai" | "ai_web" | "newtab_widgets" | "newtab_companion" | "companion_overlay" | "search_suggestions" | "check_updates" | "auto_update" | "update_lists"
        | "save_history" | "save_passwords" | "translate_offer" | "webrtc_protect" | "preload_links" => false,
        "https_only" | "fingerprint" | "block_3p_cookies" | "send_gpc" | "clean_links" => true,
        _ => return None,
    })
}

pub fn forced_str(key: &str) -> Option<&'static str> {
    Some(match key {
        // Dark with a violet accent, so a Tor window is known at a glance.
        "theme" => "midnight",
        "accent" => "#a371e0",
        "search" => "google",
        "proxy_server" => "",
        "secure_dns" => "off",
        "startup" => "newtab",
        "home_page" => "",
        _ => return None,
    })
}

// ---------------------------------------------------------------- what the page shows

pub fn state_json() -> Value {
    if !is_window() {
        return json!({"on": false});
    }
    let l = live();
    let phase = match l.phase {
        Phase::Needs => "needs",
        Phase::Downloading => "downloading",
        Phase::Starting => "starting",
        Phase::Ready => "ready",
        Phase::Failed => "failed",
    };
    json!({"on": true, "phase": phase, "percent": l.percent, "note": l.note, "version": current_version(), "installed": installed()})
}

fn set(phase: Phase, percent: u8, note: &str, notify: &dyn Fn()) {
    {
        let mut l = live();
        if l.phase == Phase::Ready && phase == Phase::Starting {
            return;
        }
        (l.phase, l.percent, l.note) = (phase, percent, note.to_string());
    }
    notify();
}

pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// At the start of a Tor window: starts Tor when it is already here, else waits to be asked.
pub fn begin(notify: Notify) {
    if installed() {
        start(notify);
    } else {
        set(Phase::Needs, 0, "", &*notify);
    }
}

/// The person pressed "Download and start Tor".
pub fn install(notify: Notify) {
    {
        let l = live();
        if matches!(l.phase, Phase::Downloading | Phase::Starting | Phase::Ready) {
            return;
        }
    }
    if installed() {
        return start(notify);
    }
    set(Phase::Downloading, 0, "", &*notify);
    std::thread::spawn(move || match fetch_and_unpack(&notify) {
        Ok(()) => start(notify),
        Err(e) => set(Phase::Failed, 0, &e, &*notify),
    });
}

/// Starts Tor again after a failure.
pub fn retry(notify: Notify) {
    if live().phase == Phase::Failed {
        if installed() {
            start(notify);
        } else {
            install(notify);
        }
    }
}

/// Only one window downloads at a time: a lock file holds the id of the program that is doing it.
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn take_lock() -> Option<Lock> {
    let path = crate::store::root_dir().join("tor").join("fetching.lock");
    let _ = std::fs::create_dir_all(path.parent()?);
    for _ in 0..2 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                let _ = write!(f, "{}", std::process::id());
                return Some(Lock(path));
            }
            Err(_) => {
                // A lock left by a program that is gone is not a lock.
                let owner = std::fs::read_to_string(&path).ok().and_then(|s| s.trim().parse::<u32>().ok());
                if owner.is_some_and(running) {
                    return None;
                }
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    None
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).redirects(0).https_only(true).user_agent("ThorenBrowser").build()
}

/// The newest Tor version the Tor Project lists for Windows.
fn latest_version() -> Option<String> {
    let body = agent().get("https://aus1.torproject.org/torbrowser/update_3/release/download-windows-x86_64.json").call().ok()?.into_string().ok()?;
    let v: Value = serde_json::from_str(&body).ok()?;
    let version = v.get("version")?.as_str()?.to_string();
    numbers(&version).map(|_| version)
}

/// The fingerprint line for the Expert Bundle in the Tor Project's list of checksums.
fn pick_hash(list: &str, version: &str) -> Option<String> {
    let name = format!("tor-expert-bundle-windows-x86_64-{version}.tar.gz");
    list.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (hash, file) = (it.next()?, it.next()?);
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())).then(|| hash.to_ascii_lowercase())
    })
}

fn published_hash(version: &str) -> Option<String> {
    let body = agent().get(&format!("https://dist.torproject.org/torbrowser/{version}/sha256sums-signed-build.txt")).call().ok()?.into_string().ok()?;
    pick_hash(&body, version)
}

fn stamp_path() -> PathBuf {
    crate::store::root_dir().join("tor").join("checked.txt")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether a day has passed since Tor's version was last looked up.
fn due() -> bool {
    let last = std::fs::read_to_string(stamp_path()).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
    now_secs().saturating_sub(last) >= 24 * 60 * 60
}

/// Gets Tor if it is missing and brings it up to date if the Tor Project has a newer one. The caller
/// holds the lock. A version other than the one pinned in this Thoren is trusted on the fingerprint the
/// Tor Project publishes next to it, read over a secure connection to torproject.org.
fn refresh() {
    let quiet: Notify = Arc::new(|| {});
    let have = installed();
    let latest = latest_version();
    if latest.is_some() {
        let _ = std::fs::write(stamp_path(), now_secs().to_string());
    }
    // The wanted copy is the newest the Tor Project lists, but never older than the one pinned here.
    let mut target = match latest {
        Some(l) if numbers(&l) > numbers(VERSION) => l,
        _ => VERSION.to_string(),
    };
    if have && numbers(&target) <= numbers(&current_version()) {
        return;
    }
    let sha = if target == VERSION {
        SHA256.to_string()
    } else {
        match published_hash(&target) {
            Some(h) => h,
            // No fingerprint to check it against, so it is not used.
            None if have => return,
            None => {
                target = VERSION.to_string();
                SHA256.to_string()
            }
        }
    };
    let _ = download(&quiet, &target, &sha);
}
/// Quietly, a few seconds after a normal window opens: gets Tor ready (so a Tor window starts at once)
/// and keeps it up to date, checking once a day. Nothing runs: the files only sit in Thoren's folder until
/// a Tor window is opened, and Tor stops when that window closes.
pub fn prefetch() {
    if is_window() {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        if installed() && !due() {
            return;
        }
        let Some(_lock) = take_lock() else { return };
        // The window that held the lock may have finished the job.
        if installed() && !due() {
            return;
        }
        refresh();
    });
}
fn fetch_and_unpack(notify: &Notify) -> Result<(), String> {
    // Another window may be getting it already: wait for that one instead of downloading twice.
    let mut waited = 0;
    let _lock = loop {
        if installed() {
            return Ok(());
        }
        if let Some(l) = take_lock() {
            break l;
        }
        waited += 1;
        if waited > 240 {
            return Err("Tor is still being downloaded by another window. Try again in a minute.".into());
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    if installed() {
        return Ok(());
    }
    download(notify, VERSION, SHA256)
}

fn download(notify: &Notify, version: &str, sha256: &str) -> Result<(), String> {
    if numbers(version).is_none() {
        return Err("The Tor version was not understood.".into());
    }
    let url = format!("https://dist.torproject.org/torbrowser/{version}/tor-expert-bundle-windows-x86_64-{version}.tar.gz");
    let resp = agent().get(&url).call().map_err(|_| "Could not reach the Tor Project. Check your connection, then try again.".to_string())?;
    let total = resp.header("Content-Length").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    if total > BIGGEST {
        return Err("The download is bigger than expected, so it was stopped.".into());
    }
    let mut reader = resp.into_reader().take(BIGGEST + 1);
    let mut bytes = Vec::with_capacity(total as usize);
    let mut chunk = vec![0u8; 64 * 1024];
    let mut last = 0u8;
    loop {
        let n = reader.read(&mut chunk).map_err(|_| "The download was interrupted. Try again.".to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if bytes.len() as u64 > BIGGEST {
            return Err("The download is bigger than expected, so it was stopped.".into());
        }
        if total > 0 {
            let p = (bytes.len() as u64 * 100 / total).min(99) as u8;
            if p != last {
                last = p;
                set(Phase::Downloading, p, "", &**notify);
            }
        }
    }
    let fingerprint: String = thoren_core::scanner::hash_bytes(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if fingerprint != sha256 {
        return Err("The download does not match the fingerprint the Tor Project published, so it was not used.".into());
    }
    let dir = bundle_dir_for(version);
    let _ = std::fs::remove_dir_all(&dir);
    unpack(&bytes, &dir)?;
    if !dir.join("tor").join("tor.exe").is_file() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("The download did not contain Tor.".into());
    }
    std::fs::write(dir.join("installed.txt"), version).map_err(|_| "Could not save Tor on this PC.".to_string())?;
    // From now on this is the copy that a Tor window starts.
    if let Some(parent) = dir.parent() {
        let _ = std::fs::write(parent.join("current.txt"), version);
    }
    // An older copy is of no more use.
    if let Some(parent) = dir.parent() {
        for e in std::fs::read_dir(parent).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("bundle-") && e.path() != dir {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- the .tar.gz

/// Unpacks `tor/` and `data/` from a .tar.gz into `into`. Names are checked one by one: a name that
/// climbs out of the folder, or starts at a drive, is refused.
fn unpack(gz: &[u8], into: &Path) -> Result<usize, String> {
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(gz).take(BIGGEST_UNPACKED as u64 + 1).read_to_end(&mut tar).map_err(|_| "The download could not be opened.".to_string())?;
    if tar.len() > BIGGEST_UNPACKED {
        return Err("The download is bigger than expected, so it was stopped.".into());
    }
    let text = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).to_string();
    let octal = |b: &[u8]| usize::from_str_radix(text(b).trim(), 8).unwrap_or(0);
    let (mut at, mut files) = (0usize, 0usize);
    while at + 512 <= tar.len() {
        let head = &tar[at..at + 512];
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let (name, prefix) = (text(&head[0..100]), text(&head[345..500]));
        let size = octal(&head[124..136]);
        let kind = head[156];
        at += 512;
        if at + size > tar.len() {
            return Err("The download is damaged.".into());
        }
        let data = &tar[at..at + size];
        at += size.div_ceil(512) * 512;
        let full = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let rel = Path::new(&full);
        if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Err("The download has a file name that is not allowed.".into());
        }
        let first = rel.components().find_map(|c| if let Component::Normal(n) = c { n.to_str() } else { None }).unwrap_or("");
        if first != "tor" && first != "data" {
            continue;
        }
        let target = into.join(rel);
        match kind {
            b'5' => {
                let _ = std::fs::create_dir_all(&target);
            }
            b'0' | 0 => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|_| "Could not save Tor on this PC.".to_string())?;
                }
                std::fs::write(&target, data).map_err(|_| "Could not save Tor on this PC.".to_string())?;
                files += 1;
            }
            _ => {}
        }
    }
    Ok(files)
}

// ---------------------------------------------------------------- running Tor

/// Reads "Bootstrapped 45%" from a line Tor wrote.
fn progress(line: &str) -> Option<u8> {
    let rest = line.split("Bootstrapped ").nth(1)?;
    rest.split('%').next()?.trim().parse().ok()
}

fn start(notify: Notify) {
    set(Phase::Starting, 0, "", &*notify);
    let session = session_dir();
    let data = session.join("tor-data");
    let _ = std::fs::create_dir_all(&data);
    let bundle = bundle_dir();
    let mut cmd = Command::new(exe());
    cmd.args([
        "--SocksPort".to_string(),
        format!("127.0.0.1:{}", PORT.load(Ordering::Relaxed)),
        "--ControlPort".into(),
        format!("127.0.0.1:{}", CONTROL.load(Ordering::Relaxed)),
        "--CookieAuthentication".into(),
        "1".into(),
        "--DataDirectory".into(),
        data.to_string_lossy().to_string(),
        "--GeoIPFile".into(),
        bundle.join("data").join("geoip").to_string_lossy().to_string(),
        "--GeoIPv6File".into(),
        bundle.join("data").join("geoip6").to_string_lossy().to_string(),
        "--ClientOnly".into(),
        "1".into(),
        // Tor stops by itself if this window's process is gone.
        "--__OwningControllerProcess".into(),
        std::process::id().to_string(),
        "--Log".into(),
        "notice stdout".into(),
    ]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return set(Phase::Failed, 0, "Tor could not be started. Security software may have blocked it.", &*notify),
    };
    let Some(out) = child.stdout.take() else { return set(Phase::Failed, 0, "Tor could not be started.", &*notify) };
    live().child = Some(child);
    std::thread::spawn(move || {
        let mut trouble = false;
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(p) = progress(&line) {
                trouble = false;
                if p >= 100 {
                    set(Phase::Ready, 100, "", &*notify);
                } else {
                    set(Phase::Starting, p, "", &*notify);
                }
            } else if line.contains("Problem bootstrapping") && !trouble {
                trouble = true;
                let p = live().percent;
                set(Phase::Starting, p, "Tor is having trouble connecting. Your network may block Tor.", &*notify);
            }
        }
        // Tor ended: it was stopped with the window, or it failed.
        let ended_well = live().child.is_none();
        if !ended_well {
            set(Phase::Failed, 0, "Tor stopped. Press Try again.", &*notify);
        }
    });
}

/// Asks Tor for new paths, so the next sites cannot be linked with the ones before.
pub fn new_identity() -> bool {
    let port = CONTROL.load(Ordering::Relaxed);
    let Ok(cookie) = std::fs::read(session_dir().join("tor-data").join("control_auth_cookie")) else { return false };
    let hex: String = cookie.iter().map(|b| format!("{b:02x}")).collect();
    let Ok(mut s) = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    if s.write_all(format!("AUTHENTICATE {hex}\r\nSIGNAL NEWNYM\r\nQUIT\r\n").as_bytes()).is_err() {
        return false;
    }
    let mut answer = String::new();
    let _ = s.read_to_string(&mut answer);
    answer.matches("250 OK").count() >= 2
}

/// Stops Tor and removes everything this window kept.
pub fn stop() {
    let child = {
        let mut l = live();
        let c = l.child.take();
        l.phase = Phase::Failed;
        c
    };
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    }
    // The engine may still hold its files for a moment after this window goes. A helper removes the
    // folder once it lets go, so nothing of this window is left on the PC.
    let dir = session_dir();
    if std::fs::remove_dir_all(&dir).is_err() || dir.exists() {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("cmd.exe")
            .raw_arg(format!("/c ping -n 8 127.0.0.1 >nul & rd /s /q \"{}\"", dir.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};

    /// One file in the ustar format.
    fn entry(name: &str, kind: u8, data: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        let size = format!("{:011o}", data.len());
        h[124..135].copy_from_slice(size.as_bytes());
        h[156] = kind;
        let mut out = h;
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
        out
    }

    fn gz(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut e = GzEncoder::new(Vec::new(), Compression::fast());
        for p in parts {
            e.write_all(p).unwrap();
        }
        e.write_all(&[0u8; 1024]).unwrap();
        e.finish().unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("thoren-tor-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn tor_and_its_data_are_unpacked_and_the_docs_are_left() {
        let d = scratch("ok");
        let tar = gz(&[entry("tor/", b'5', b""), entry("tor/tor.exe", b'0', b"MZ-tor"), entry("data/geoip", b'0', b"1.0.0.0,1.0.0.255,AU"), entry("docs/tor.txt", b'0', b"docs")]);
        assert_eq!(unpack(&tar, &d).unwrap(), 2);
        assert_eq!(std::fs::read(d.join("tor").join("tor.exe")).unwrap(), b"MZ-tor");
        assert!(d.join("data").join("geoip").is_file());
        assert!(!d.join("docs").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_name_that_climbs_out_of_the_folder_is_refused() {
        let d = scratch("bad");
        for name in ["tor/../../evil.exe", "../evil.exe", "/evil.exe", "C:/evil.exe"] {
            let tar = gz(&[entry(name, b'0', b"x")]);
            assert!(unpack(&tar, &d).is_err(), "{name} was accepted");
        }
        assert!(!d.parent().unwrap().join("evil.exe").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_download_is_not_unpacked() {
        let d = scratch("cut");
        let mut tar = entry("tor/tor.exe", b'0', &[7u8; 2000]);
        tar.truncate(700);
        assert!(unpack(&gz(&[tar]), &d).is_err());
        assert!(unpack(b"not a gzip file", &d).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_plain_version_numbers_are_accepted() {
        assert_eq!(numbers("16.0.4"), Some(vec![16, 0, 4]));
        assert_eq!(numbers("16.0.4.1"), Some(vec![16, 0, 4, 1]));
        for bad in ["", "16", "16.0", "..\\1.2.3", "1.2.3/..", "a.b.c", "1.2.3-rc", "1..3", "1.2.3.4.5", "99999999999.1.1"] {
            assert_eq!(numbers(bad), None, "{bad}");
        }
        assert!(numbers("16.0.10") > numbers("16.0.4"));
    }

    #[test]
    fn the_published_fingerprint_is_read_for_the_expert_bundle_only() {
        let list = "aaaa  tor-browser-windows-x86_64-portable-16.0.5.exe\n".to_string() + &"b".repeat(64) + "  tor-expert-bundle-windows-x86_64-16.0.5.tar.gz\n" + &"c".repeat(64) + "  tor-expert-bundle-windows-i686-16.0.5.tar.gz\n";
        assert_eq!(pick_hash(&list, "16.0.5"), Some("b".repeat(64)));
        assert_eq!(pick_hash(&list, "16.0.6"), None);
        assert_eq!(pick_hash("short  tor-expert-bundle-windows-x86_64-16.0.5.tar.gz", "16.0.5"), None);
    }

    #[test]
    fn progress_is_read_from_tors_lines() {
        assert_eq!(progress("Dec 21 17:12:49.000 [notice] Bootstrapped 45% (requesting_descriptors): Asking for relay descriptors"), Some(45));
        assert_eq!(progress("Dec 21 17:12:53.000 [notice] Bootstrapped 100% (done): Done"), Some(100));
        assert_eq!(progress("Dec 21 17:11:34.129 [notice] Tor 0.4.9.18 running on Windows"), None);
    }

    #[test]
    fn a_tor_window_sends_nothing_from_this_pc_outside_tor() {
        // Everything that would call a server directly is switched off, and the safe ones are on.
        for key in ["extensions_on", "thoren_ai", "newtab_widgets", "search_suggestions", "check_updates", "update_lists", "save_history", "translate_offer", "webrtc_protect", "preload_links"] {
            assert_eq!(forced_bool(key), Some(false), "{key}");
        }
        for key in ["https_only", "fingerprint", "block_3p_cookies"] {
            assert_eq!(forced_bool(key), Some(true), "{key}");
        }
        assert_eq!(forced_str("proxy_server"), Some(""));
        assert_eq!(forced_str("search"), Some("google"));
        assert_eq!(forced_bool("animations"), None);
    }

    #[test]
    fn the_engine_is_told_to_use_the_tor_port_and_never_look_names_up_here() {
        PORT.store(19050, Ordering::Relaxed);
        let args = browser_args();
        assert!(args.contains(&"--proxy-server=socks5://127.0.0.1:19050".to_string()));
        assert!(args.iter().any(|a| a.starts_with("--host-resolver-rules=MAP * ~NOTFOUND")));
        assert!(args.iter().any(|a| a == "--force-webrtc-ip-handling-policy=disable_non_proxied_udp"));
    }

    #[test]
    fn a_window_that_is_open_is_told_from_one_that_is_gone() {
        assert!(running(std::process::id()));
        assert!(!running(4_294_967_000));
    }

    #[test]
    fn the_pinned_fingerprint_is_a_sha256() {
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(numbers(VERSION).is_some());
    }
}
