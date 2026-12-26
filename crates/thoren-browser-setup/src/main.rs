//! ThorenStandaloneSetup.exe: installs Thoren Standalone (for the current user, no administrator
//! rights). The packaged browser is attached to the end of this program by package.ps1 -Setup:
//! [the folder as tar.gz] [its length, 8 bytes] [MAGIC].
//!
//! `--quiet [--dir=<folder>] [--launch]` installs without a window (the browser's own updates).

#![windows_subsystem = "windows"]

#[macro_use]
mod common;

use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};

use common::*;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

const MAGIC: &[u8; 8] = b"THRNSET1";

#[cfg(has_uninstaller)]
static UNINSTALL: &[u8] = include_bytes!(env!("THOREN_UNINSTALL_BIN"));
#[cfg(not(has_uninstaller))]
static UNINSTALL: &[u8] = &[];

/// The steps shown while installing, with the progress each starts at.
fn steps(downloading: bool) -> Vec<(u32, &'static str)> {
    let start: &[(u32, &str)] = if downloading {
        &[(0, "Preparing"), (4, "Downloading Thoren Browser"), (70, "Closing older versions"), (72, "Copying Thoren Browser")]
    } else {
        &[(0, "Preparing"), (4, "Closing older versions"), (8, "Copying Thoren Browser")]
    };
    start.iter().copied().chain([(90, "Creating shortcuts"), (95, "Registering with Windows")]).collect()
}

fn default_dir() -> PathBuf {
    local_app_data().join("Programs").join(NAME)
}

fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{} GB", bytes >> 30) } else { format!("{} MB", bytes >> 20) }
}

/// "Needs about 440 MB. 120 GB free on C:.", or why there is no room.
fn space(dir: &str) -> Result<String, String> {
    // Written in by package.ps1, which knows how big the browser is.
    let need: u64 = env!("THOREN_SIZE_MB").parse().unwrap_or(450);
    let path = Path::new(dir.trim());
    let drive = path.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    match free_bytes(path) {
        Some(free) if free >> 20 < need + 100 => Err(format!("Not enough room on {drive} It needs about {need} MB, and {} is free.", size_text(free))),
        Some(free) => Ok(format!("Needs about {need} MB. {} free on {drive}", size_text(free))),
        None => Ok(format!("Needs about {need} MB.")),
    }
}

/// Counts what has been read, so the copying shows how far it is.
struct Counted<'a, R> {
    inner: R,
    read: u64,
    total: u64,
    shown: u64,
    report: &'a dyn Fn(u64),
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        let percent = (self.read * 100 / self.total.max(1)).min(100);
        if percent > self.shown {
            self.shown = percent;
            (self.report)(percent);
        }
        Ok(n)
    }
}

/// The same words people read on GitHub and in the browser.
const TERMS: &str = include_str!("../../../TERMS.md");
const PRIVACY: &str = include_str!("../../../PRIVACY.md");

/// A Markdown page as plain text: headings lose their marks, the rest stays as written.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").lines().map(|l| l.trim_start_matches('#').trim_start()).collect::<Vec<_>>().join("\n")
}

/// Takes the program files out of the folder an upgrade moved away from. Only what setup put
/// there, and the folder only when nothing else is left in it.
fn leave_folder(old: &Path, new: &Path) {
    let same = |p: &Path| std::fs::canonicalize(p).ok();
    if same(old).is_none() || same(old) == same(new) {
        return;
    }
    close_browser_in(old);
    let mut files = read_list(old);
    files.push(LIST.to_string());
    remove_files(old, &files);
    let _ = std::fs::remove_dir(old);
}

/// The packaged browser attached to the program at `setup`, if it is complete.
fn payload(setup: &Path) -> Option<std::io::Take<std::fs::File>> {
    let mut file = std::fs::File::open(setup).ok()?;
    let end = file.seek(SeekFrom::End(-16)).ok()?;
    let mut tail = [0u8; 16];
    file.read_exact(&mut tail).ok()?;
    if &tail[8..] != MAGIC {
        return None;
    }
    let length = u64::from_le_bytes(tail[..8].try_into().ok()?);
    file.seek(SeekFrom::Start(end.checked_sub(length)?)).ok()?;
    Some(file.take(length))
}

/// Unpacks the browser into `dir`. Returns the files written, relative to it, and their size.
fn unpack(packed: impl Read, dir: &Path) -> Result<(Vec<String>, u64), String> {
    let damaged = |e: std::io::Error| format!("This setup program is damaged: {e}");
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(packed));
    let (mut files, mut size) = (Vec::new(), 0);
    for entry in archive.entries().map_err(damaged)? {
        let mut entry = entry.map_err(damaged)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let name: PathBuf = entry.path().map_err(damaged)?.components().filter(|c| matches!(c, Component::Normal(_))).collect();
        size += entry.size();
        let shown = name.display().to_string();
        if !entry.unpack_in(dir).map_err(|e| format!("Could not copy {shown}: {e}"))? {
            return Err(format!("This setup program is damaged: {shown}"));
        }
        files.push(shown);
    }
    Ok((files, size))
}

fn check_dir(dir: &str) -> Option<String> {
    let d = dir.trim();
    if d.is_empty() {
        return Some("Choose an installation folder.".into());
    }
    if !Path::new(d).is_absolute() || d.trim_end_matches(['\\', '/']).len() <= 3 {
        return Some("Enter a full folder path. A drive root cannot be used.".into());
    }
    if d.contains(['"', '%', '^', '!', '<', '>', '|', '&']) {
        return Some("The folder name cannot contain any of these characters: \" % ^ ! < > | &".into());
    }
    None
}

/// Makes the shortcuts and returns their paths (one per line).
fn make_shortcuts(exe: &Path, dir: &Path, desktop: bool) -> Result<String, String> {
    if test_root().is_some() {
        return Ok(String::new()); // a test run makes none
    }
    let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
    let script = format!(
        "$ErrorActionPreference='Stop';$w=New-Object -ComObject WScript.Shell;$t={exe};\
         function Mk($f){{$l=Join-Path $w.SpecialFolders($f) '{name}.lnk';$s=$w.CreateShortcut($l);$s.TargetPath=$t;$s.WorkingDirectory={dir};$s.Description='{name}: private, secure browsing';$s.IconLocation=\"$t,0\";$s.Save();$l}};\
         Mk 'Programs';{desk}",
        exe = q(exe),
        dir = q(dir),
        name = NAME,
        desk = if desktop { "Mk 'Desktop'" } else { "" }
    );
    let o = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| format!("Could not create shortcuts: {e}"))?;
    if !o.status.success() {
        return Err(format!("Could not create shortcuts: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Registers the browser for web addresses. It does not make itself the default: that is the
/// user's choice in Windows Settings.
fn register_browser(exe: &Path) -> std::io::Result<()> {
    let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let set = |path: String, name: &str, value: &str| -> std::io::Result<()> { root.create_subkey(key(&path))?.0.set_value(name, &value) };
    let exe = exe.display().to_string();
    let icon = format!("{exe},0");
    set(PAGE_KEY.into(), "", &format!("{NAME} page"))?;
    set(PAGE_KEY.into(), "URL Protocol", "")?;
    set(format!(r"{PAGE_KEY}\DefaultIcon"), "", &icon)?;
    // After "--" the browser reads nothing as a switch, whatever the link contains.
    set(format!(r"{PAGE_KEY}\shell\open\command"), "", &format!("\"{exe}\" -- \"%1\""))?;
    set(CLIENT_KEY.into(), "", NAME)?;
    set(format!(r"{CLIENT_KEY}\DefaultIcon"), "", &icon)?;
    set(format!(r"{CLIENT_KEY}\shell\open\command"), "", &format!("\"{exe}\""))?;
    let about = format!(r"{CLIENT_KEY}\Capabilities");
    set(about.clone(), "ApplicationName", NAME)?;
    set(about.clone(), "ApplicationDescription", "Private, secure browsing")?;
    set(about.clone(), "ApplicationIcon", &icon)?;
    for scheme in ["http", "https"] {
        set(format!(r"{about}\URLAssociations"), scheme, PAGE_KEY.rsplit('\\').next().unwrap_or_default())?;
    }
    set(format!(r"{about}\StartMenu"), "StartMenuInternet", APPS_VALUE)?;
    set(APPS_KEY.into(), APPS_VALUE, &about)?;
    // Thoren as one of the apps that open these files.
    let file_id = FILE_KEY.rsplit('\\').next().unwrap_or_default();
    set(FILE_KEY.into(), "", &format!("{NAME} file"))?;
    set(format!(r"{FILE_KEY}\DefaultIcon"), "", &icon)?;
    set(format!(r"{FILE_KEY}\shell\open\command"), "", &format!("\"{exe}\" -- \"%1\""))?;
    for ext in FILE_TYPES {
        set(format!(r"{about}\FileAssociations"), ext, file_id)?;
        set(format!(r"Software\Classes\{ext}\OpenWithProgids"), file_id, "")?;
    }
    Ok(())
}

/// The entry in Windows Settings, Apps. Its Uninstall button opens the uninstall wizard.
fn register(dir: &Path, shortcuts: &str, size: u64) -> std::io::Result<()> {
    let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(key(SELF_KEY))?;
    let uninstaller = dir.join(UNINSTALLER);
    k.set_value("DisplayName", &NAME)?;
    k.set_value("DisplayVersion", &env!("THOREN_VERSION"))?;
    k.set_value("Publisher", &"Kurt Eronn Martin (Assisted by AI - Claude)")?;
    k.set_value("DisplayIcon", &dir.join(EXE).display().to_string())?;
    k.set_value("InstallLocation", &dir.display().to_string())?;
    k.set_value("UninstallString", &format!("\"{}\"", uninstaller.display()))?;
    k.set_value("QuietUninstallString", &format!("\"{}\" --quiet", uninstaller.display()))?;
    k.set_value("EstimatedSize", &((size / 1024) as u32))?;
    k.set_value("NoModify", &1u32)?;
    k.set_value("NoRepair", &1u32)?;
    k.set_value("Shortcuts", &shortcuts.to_string())?;
    // The browser works without this, so a failure does not fail the install.
    let _ = register_browser(&dir.join(EXE));
    Ok(())
}

/// An update keeps the desktop shortcut of a copy that has one.
fn had_desktop_shortcut() -> bool {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(key(SELF_KEY));
    let shortcuts: String = key.and_then(|k| k.get_value("Shortcuts")).unwrap_or_default();
    shortcuts.lines().any(|path| !path.contains("Start Menu"))
}

struct Options {
    dir: String,
    desktop: bool,
}

fn copy(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let (target, tmp) = (dir.join(name), dir.join(format!("{name}.new")));
    let mut tries = 0;
    loop {
        match std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &target)) {
            Ok(()) => return Ok(()),
            Err(e) if tries >= 5 => return Err(format!("Could not copy {name}: {e}")),
            Err(_) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

/// Where the small setup program fetches the browser from, and what the file must be. Both are
/// written in by package.ps1; empty in the full installer, which carries the browser itself.
const PAYLOAD_URL: &str = env!("THOREN_PAYLOAD_URL");
const PAYLOAD_SHA256: &str = env!("THOREN_PAYLOAD_SHA256");

/// Whether this setup downloads the browser rather than carrying it.
fn downloads() -> bool {
    !PAYLOAD_SHA256.is_empty() && std::env::current_exe().ok().and_then(|exe| payload(&exe)).is_none()
}

/// A downloaded browser, held open so nothing can change it before it is unpacked.
struct Downloaded {
    file: std::fs::File,
    path: PathBuf,
}

impl Drop for Downloaded {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Fetches the browser and checks it is exactly the file this setup was made for.
fn download(url: &str, sha256: &str, progress: &dyn Fn(u64)) -> Result<Downloaded, String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let failed = |e: String| format!("Could not download Thoren Browser. Check your internet connection and try again. ({e})");
    // Only a test build may fetch from this PC over plain http.
    let https_only = !(cfg!(debug_assertions) && url.starts_with("http://127.0.0.1"));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(30))
        .timeout_read(std::time::Duration::from_secs(60))
        .redirects(5)
        .https_only(https_only)
        .user_agent(concat!("ThorenSetup/", env!("THOREN_VERSION")))
        .build();
    let answer = agent.get(url).call().map_err(|e| failed(e.to_string()))?;
    let total: u64 = answer.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("thoren-setup-{}.download", std::process::id()));
    // Others may read it, never write or delete it, while this program holds it.
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).share_mode(1).open(&path).map_err(|e| failed(e.to_string()))?;
    let mut into = Downloaded { file, path };
    let (mut from, mut hash, mut got, mut shown) = (answer.into_reader(), Sha256::new(), 0u64, 0u64);
    let mut piece = vec![0u8; 256 * 1024];
    loop {
        let n = from.read(&mut piece).map_err(|e| failed(e.to_string()))?;
        if n == 0 {
            break;
        }
        got += n as u64;
        // Far more than the browser could be: something else is being sent.
        if got > 1 << 30 {
            return Err(failed("the file is too large".into()));
        }
        hash.update(&piece[..n]);
        into.file.write_all(&piece[..n]).map_err(|e| failed(e.to_string()))?;
        let percent = (got * 100).checked_div(total).unwrap_or(0).min(100);
        if percent > shown {
            shown = percent;
            progress(percent);
        }
    }
    let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !found.eq_ignore_ascii_case(sha256) {
        return Err("The download does not match this setup program, so it was not used. Try again later, or get the newest setup from the Releases page.".into());
    }
    into.file.seek(SeekFrom::Start(0)).map_err(|e| failed(e.to_string()))?;
    Ok(into)
}

/// Returns the installed program.
fn install(o: &Options, p: &dyn Fn(u32, &str), note: &dyn Fn(&str)) -> Result<PathBuf, String> {
    // A development build only acts it out, unless pointed at a test folder: it must never write
    // over the copy on the maker's PC.
    if cfg!(debug_assertions) && test_root().is_none() {
        if let Some(e) = check_dir(&o.dir) {
            return Err(e);
        }
        for &(pct, text) in steps(downloads()).iter().chain(&[(100, "Done")]) {
            p(pct, text);
            std::thread::sleep(std::time::Duration::from_millis(900));
        }
        note("Preview: nothing was installed or changed.");
        return Ok(PathBuf::from(o.dir.trim()).join(EXE));
    }
    let incomplete = || "This setup program is incomplete. Build it with package.ps1 -Setup.".to_string();
    if UNINSTALL.is_empty() {
        return Err(incomplete());
    }
    if let Some(e) = check_dir(&o.dir) {
        return Err(e);
    }
    space(&o.dir)?;
    p(0, "Preparing...");
    // The browser is downloaded before anything on this PC is touched.
    let fetched = if downloads() {
        let url = std::env::var("THOREN_PAYLOAD_URL").ok().filter(|_| cfg!(debug_assertions)).unwrap_or_else(|| PAYLOAD_URL.to_string());
        let progress = |percent: u64| p(4 + (percent * 66 / 100) as u32, "Downloading Thoren Browser...");
        p(4, "Downloading Thoren Browser...");
        Some(download(&url, PAYLOAD_SHA256, &progress)?)
    } else {
        None
    };
    // Where the steps after the download start.
    let (closing, copying_from) = if fetched.is_some() { (70, 72) } else { (4, 8) };
    let dir = PathBuf::from(o.dir.trim().trim_end_matches(['\\', '/']));
    let before = installed_dir();
    p(closing, "Closing older versions...");
    close_browser_in(&dir);
    p(copying_from, "Copying Thoren Browser...");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let old = read_list(&dir);
    let copying = |percent: u64| p(copying_from + (percent * u64::from(90 - copying_from) / 100) as u32, "Copying Thoren Browser...");
    let (mut files, size) = match &fetched {
        Some(download) => {
            let file = download.file.try_clone().map_err(|e| format!("Could not read the download: {e}"))?;
            let total = file.metadata().map(|m| m.len()).unwrap_or(0);
            unpack(Counted { inner: file, read: 0, total, shown: 0, report: &copying }, &dir)?
        }
        None => {
            let packed = std::env::current_exe().ok().and_then(|exe| payload(&exe)).ok_or_else(incomplete)?;
            let total = packed.limit();
            unpack(Counted { inner: packed, read: 0, total, shown: 0, report: &copying }, &dir)?
        }
    };
    copy(&dir, UNINSTALLER, UNINSTALL)?;
    files.push(UNINSTALLER.to_string());
    // What an older version had and this one does not.
    let gone: Vec<String> = old.into_iter().filter(|f| !files.contains(f)).collect();
    remove_files(&dir, &gone);
    std::fs::write(dir.join(LIST), files.join("\n")).map_err(|e| format!("Could not finish the copy: {e}"))?;
    p(90, "Creating shortcuts...");
    let shortcuts = make_shortcuts(&dir.join(EXE), &dir, o.desktop)?;
    p(95, "Registering with Windows...");
    register(&dir, &shortcuts, size).map_err(|e| format!("Could not register with Windows: {e}"))?;
    if let Some(old) = before {
        leave_folder(&old, &dir);
    }
    p(100, "Done.");
    Ok(dir.join(EXE))
}

/// `update`: the folder of an installed copy to update at once, without asking: the browser closed
/// itself for it, and the download takes a while, so it shows what is happening.
fn run_wizard(update: Option<String>) -> Result<(), slint::PlatformError> {
    let w = BrowserSetupWindow::new()?;
    let legal = w.global::<Legal>();
    legal.set_terms(plain(TERMS).into());
    legal.set_privacy(plain(PRIVACY).into());
    frameless!(w);
    round_corners("Thoren Browser Setup");
    let ws = w.global::<WizardState>();
    ws.set_version(env!("THOREN_VERSION").into());
    let previous = installed_dir();
    ws.set_upgrade(previous.is_some());
    if let Some(old) = previous.clone() {
        let weak = w.as_weak();
        // Asking takes a second or two, so not on the window's thread.
        std::thread::spawn(move || {
            let open = is_running(&old);
            let _ = weak.upgrade_in_event_loop(move |w| w.global::<WizardState>().set_running(open));
        });
    }
    let dir = update.clone().unwrap_or_else(|| previous.unwrap_or_else(default_dir).display().to_string());
    show_folder(&ws, &dir);
    ws.set_install_dir(dir.into());
    let listed = steps(downloads());
    let steps = steps_model(&listed.iter().map(|s| s.1).collect::<Vec<_>>());
    ws.set_steps(ModelRc::from(steps.clone()));

    let weak = w.as_weak();
    ws.on_validate(move |t| {
        if let Some(w) = weak.upgrade() {
            show_folder(&w.global::<WizardState>(), &t);
        }
    });

    let weak = w.as_weak();
    ws.on_browse(move || {
        if let Some(p) = rfd::FileDialog::new().set_title("Choose where to install Thoren Browser").pick_folder() {
            if let Some(w) = weak.upgrade() {
                let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                let target = if name.contains("thoren") { p } else { p.join(NAME) }.display().to_string();
                let ws = w.global::<WizardState>();
                show_folder(&ws, &target);
                ws.set_install_dir(target.into());
            }
        }
    });

    let updating = update.is_some();
    let installed: std::sync::Arc<std::sync::Mutex<Option<PathBuf>>> = Default::default();
    let weak = w.as_weak();
    let result = installed.clone();
    ws.on_install(move || {
        let Some(w) = weak.upgrade() else { return };
        let ws = w.global::<WizardState>();
        let opts = Options { dir: ws.get_install_dir().to_string(), desktop: ws.get_desktop() };
        let listed = listed.clone();
        if let Some(e) = check_dir(&opts.dir) {
            ws.set_dir_error(e.into());
            return;
        }
        ws.set_step(3);
        ws.set_progress(0.0);
        ws.set_progress_text("Preparing...".into());
        let (weak, result) = (weak.clone(), result.clone());
        std::thread::spawn(move || {
            let w2 = weak.clone();
            let progress = move |pct: u32, text: &str| {
                let text = text.to_string();
                let listed = listed.clone();
                let _ = w2.upgrade_in_event_loop(move |w| {
                    let ws = w.global::<WizardState>();
                    ws.set_progress(pct as f32 / 100.0);
                    ws.set_progress_text(text.into());
                    let current = listed.iter().rposition(|(t, _)| *t <= pct).unwrap_or(0);
                    if let Some(m) = slint::Model::as_any(&ws.get_steps()).downcast_ref::<VecModel<WizStep>>() {
                        mark(m, current, pct >= 100);
                    }
                });
            };
            let notes = std::cell::RefCell::new(Vec::<SharedString>::new());
            let r = install(&opts, &progress, &|n| notes.borrow_mut().push(n.into()));
            let notes = notes.into_inner();
            let _ = weak.upgrade_in_event_loop(move |w| {
                let ws = w.global::<WizardState>();
                ws.set_notes(ModelRc::new(VecModel::from(notes)));
                match r {
                    Ok(exe) => {
                        ws.set_error(SharedString::default());
                        ws.set_install_path(exe.parent().map(|d| d.display().to_string()).unwrap_or_default().into());
                        *result.lock().unwrap() = Some(exe);
                        if updating {
                            ws.set_launch(true);
                            ws.invoke_finish();
                            return;
                        }
                    }
                    Err(e) => ws.set_error(e.into()),
                }
                ws.set_step(4);
            });
        });
    });

    let weak = w.as_weak();
    ws.on_finish(move || {
        if let Some(w) = weak.upgrade() {
            if !cfg!(debug_assertions) || test_root().is_some() {
                let ws = w.global::<WizardState>();
                let new = installed.lock().unwrap().clone().filter(|_| ws.get_launch());
                // An update that failed: the browser that closed for it opens again.
                let old = update.as_ref().filter(|_| !ws.get_error().is_empty()).map(|dir| Path::new(dir).join(EXE));
                if let Some(exe) = new.or(old) {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
            let _ = w.hide();
        }
        let _ = slint::quit_event_loop();
    });
    let weak = w.as_weak();
    ws.on_cancel(move || {
        if let Some(w) = weak.upgrade() {
            let _ = w.hide();
        }
        let _ = slint::quit_event_loop();
    });

    // Closing mid-install would leave a half-installed copy behind: keep the window open.
    let weak = w.as_weak();
    w.window().on_close_requested(move || {
        let busy = weak.upgrade().map(|w| w.global::<WizardState>().get_step() == 3).unwrap_or(false);
        if busy { slint::CloseRequestResponse::KeepWindowShown } else { slint::CloseRequestResponse::HideWindow }
    });

    // Development only: open on a given page, for screenshots.
    if cfg!(debug_assertions) {
        if std::env::var("THOREN_UPGRADE").is_ok() {
            ws.set_upgrade(true);
            ws.set_running(true);
        }
        if let Some(n) = std::env::var("THOREN_STEP").ok().and_then(|v| v.parse().ok()) {
            ws.set_step(n);
            if n >= 2 {
                legal.set_accepted(true);
            }
            if n == 3 {
                ws.set_progress(0.57);
                ws.set_progress_text("Copying Thoren Browser...".into());
                mark(&steps, 2, false);
            }
            if n == 4 {
                ws.set_install_path(default_dir().display().to_string().into());
            }
        }
    }
    if updating {
        ws.set_upgrade(true);
        ws.set_desktop(had_desktop_shortcut());
        let weak = w.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(300), move || {
            if let Some(w) = weak.upgrade() {
                w.global::<WizardState>().invoke_install();
            }
        });
    }
    snapshot_on_request(&w);
    w.run()
}

/// Shows whether the folder will do, and the room it needs.
fn show_folder(ws: &WizardState, dir: &str) {
    let room = space(dir);
    let error = check_dir(dir).or_else(|| room.clone().err());
    ws.set_dir_error(error.unwrap_or_default().into());
    ws.set_space(room.unwrap_or_default().into());
}

fn main() {
    lock_dll_search();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--quiet") {
        let dir = args.iter().find_map(|a| a.strip_prefix("--dir=")).map(str::to_string);
        let dir = dir.unwrap_or_else(|| installed_dir().unwrap_or_else(default_dir).display().to_string());
        // "Update now" with a download ahead: the browser has closed, so show the progress.
        if args.iter().any(|a| a == "--launch") && downloads() && run_wizard(Some(dir.clone())).is_ok() {
            return;
        }
        let ok = install(&Options { dir: dir.clone(), desktop: had_desktop_shortcut() }, &|_, _| {}, &|_| {}).is_ok();
        // Opens the browser again: the new one, or the old one if the update failed.
        if args.iter().any(|a| a == "--launch") {
            let _ = std::process::Command::new(Path::new(&dir).join(EXE)).spawn();
        }
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Err(e) = run_wizard(None) {
        rfd::MessageDialog::new().set_title("Thoren Browser Setup").set_description(format!("Setup could not open its window: {e}")).show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_says_how_far_it_is() {
        let seen = std::cell::RefCell::new(Vec::new());
        let report = |percent: u64| seen.borrow_mut().push(percent);
        let data = vec![7u8; 100_000];
        let mut counted = Counted { inner: &data[..], read: 0, total: data.len() as u64, shown: 0, report: &report };
        std::io::copy(&mut counted, &mut std::io::sink()).unwrap();
        let seen = seen.into_inner();
        assert_eq!(seen.last(), Some(&100));
        assert!(seen.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((size_text(3 << 30), size_text(440 << 20)), ("3 GB".to_string(), "440 MB".to_string()));
    }

    #[test]
    fn the_attached_browser_is_unpacked_and_only_it_is_removed() {
        let mut packed = Vec::new();
        {
            let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(&mut packed, flate2::Compression::fast()));
            for (name, body) in [("thoren-browser.exe", "program"), ("locales/en-US.pak", "words")] {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                tar.append_data(&mut header, name, body.as_bytes()).unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("thoren-setup-test-{}", std::process::id()));
        let into = dir.join("installed");
        std::fs::create_dir_all(&into).unwrap();
        // As package.ps1 puts it together.
        let setup = dir.join("setup.exe");
        let mut whole = b"MZ the setup program itself".to_vec();
        assert!(std::fs::write(&setup, &whole).is_ok() && payload(&setup).is_none());
        whole.extend(&packed);
        whole.extend((packed.len() as u64).to_le_bytes());
        whole.extend(MAGIC);
        std::fs::write(&setup, whole).unwrap();

        let (files, size) = unpack(payload(&setup).unwrap(), &into).unwrap();
        assert_eq!((files.len(), size), (2, 12));
        assert_eq!(std::fs::read_to_string(into.join("locales").join("en-US.pak")).unwrap(), "words");
        std::fs::write(into.join("mine.txt"), "kept").unwrap();
        std::fs::write(into.join(LIST), format!("{}\n..\\outside.txt", files.join("\n"))).unwrap();
        std::fs::write(dir.join("outside.txt"), "kept").unwrap();
        assert!(remove_files(&into, &read_list(&into)).is_empty());
        assert!(!into.join("locales").exists() && !into.join("thoren-browser.exe").exists());
        assert!(into.join("mine.txt").exists() && dir.join("outside.txt").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
