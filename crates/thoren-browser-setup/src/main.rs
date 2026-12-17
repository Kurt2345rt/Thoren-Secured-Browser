//! ThorenBrowserSetup.exe: installs Thoren Browser on its own (for the current user, no administrator
//! rights).
//!
//! `--quiet [--dir=<folder>] [--launch]` installs without a window (the browser's own updates).

#![windows_subsystem = "windows"]

#[macro_use]
mod common;
mod previous;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use common::*;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

#[cfg(has_browser)]
static BROWSER: &[u8] = include_bytes!(env!("THOREN_BROWSER_BIN"));
#[cfg(not(has_browser))]
static BROWSER: &[u8] = &[];

#[cfg(has_uninstaller)]
static UNINSTALL: &[u8] = include_bytes!(env!("THOREN_UNINSTALL_BIN"));
#[cfg(not(has_uninstaller))]
static UNINSTALL: &[u8] = &[];

const STEPS: &[(u32, &str)] = &[
    (8, "Preparing"),
    (30, "Closing older versions"),
    (42, "Copying Thoren Browser"),
    (68, "Creating shortcuts"),
    (86, "Registering with Windows"),
];

fn default_dir() -> PathBuf {
    local_app_data().join("Programs").join("Thoren Browser")
}

/// The same words people read on GitHub and in the browser.
const TERMS: &str = include_str!("../../../TERMS.md");
const PRIVACY: &str = include_str!("../../../PRIVACY.md");

/// A Markdown page as plain text: headings lose their marks, the rest stays as written.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").lines().map(|l| l.trim_start_matches('#').trim_start()).collect::<Vec<_>>().join("\n")
}

/// Takes the program files out of the folder an upgrade moved away from. Only our two files, and
/// the folder only when nothing else is left in it.
fn leave_folder(old: &Path, new: &Path) {
    let same = |p: &Path| std::fs::canonicalize(p).ok();
    if same(old).is_none() || same(old) == same(new) {
        return;
    }
    close_browser_in(old);
    for name in [EXE, UNINSTALLER] {
        let _ = std::fs::remove_file(old.join(name));
    }
    let _ = std::fs::remove_dir(old);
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
    let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
    let script = format!(
        "$ErrorActionPreference='Stop';$w=New-Object -ComObject WScript.Shell;$t={exe};\
         function Mk($f){{$l=Join-Path $w.SpecialFolders($f) 'Thoren Browser.lnk';$s=$w.CreateShortcut($l);$s.TargetPath=$t;$s.WorkingDirectory={dir};$s.Description='Thoren Browser: private, secure browsing';$s.IconLocation=\"$t,0\";$s.Save();$l}};\
         Mk 'Programs';{desk}",
        exe = q(exe),
        dir = q(dir),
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
    let set = |key: String, name: &str, value: &str| -> std::io::Result<()> { root.create_subkey(key)?.0.set_value(name, &value) };
    let exe = exe.display().to_string();
    let icon = format!("{exe},0");
    set(PAGE_KEY.into(), "", "Thoren Browser page")?;
    set(PAGE_KEY.into(), "URL Protocol", "")?;
    set(format!(r"{PAGE_KEY}\DefaultIcon"), "", &icon)?;
    // After "--" the browser reads nothing as a switch, whatever the link contains.
    set(format!(r"{PAGE_KEY}\shell\open\command"), "", &format!("\"{exe}\" -- \"%1\""))?;
    set(CLIENT_KEY.into(), "", "Thoren Browser")?;
    set(format!(r"{CLIENT_KEY}\DefaultIcon"), "", &icon)?;
    set(format!(r"{CLIENT_KEY}\shell\open\command"), "", &format!("\"{exe}\""))?;
    let about = format!(r"{CLIENT_KEY}\Capabilities");
    set(about.clone(), "ApplicationName", "Thoren Browser")?;
    set(about.clone(), "ApplicationDescription", "Private, secure browsing")?;
    set(about.clone(), "ApplicationIcon", &icon)?;
    for scheme in ["http", "https"] {
        set(format!(r"{about}\URLAssociations"), scheme, "ThorenBrowserHTML")?;
    }
    set(format!(r"{about}\StartMenu"), "StartMenuInternet", APPS_VALUE)?;
    set(APPS_KEY.into(), APPS_VALUE, &about)
}

/// The entry in Windows Settings, Apps. Its Uninstall button opens the uninstall wizard.
fn register(dir: &Path, shortcuts: &str) -> std::io::Result<()> {
    let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(SELF_KEY)?;
    let uninstaller = dir.join(UNINSTALLER);
    k.set_value("DisplayName", &"Thoren Browser")?;
    k.set_value("DisplayVersion", &env!("THOREN_VERSION"))?;
    k.set_value("Publisher", &"Kurt Eronn Martin (Assisted by AI - Claude)")?;
    k.set_value("DisplayIcon", &dir.join(EXE).display().to_string())?;
    k.set_value("InstallLocation", &dir.display().to_string())?;
    k.set_value("UninstallString", &format!("\"{}\"", uninstaller.display()))?;
    k.set_value("QuietUninstallString", &format!("\"{}\" --quiet", uninstaller.display()))?;
    k.set_value("EstimatedSize", &(((BROWSER.len() + UNINSTALL.len()) / 1024) as u32))?;
    k.set_value("NoModify", &1u32)?;
    k.set_value("NoRepair", &1u32)?;
    k.set_value("Shortcuts", &shortcuts.to_string())?;
    // The browser works without this, so a failure does not fail the install.
    let _ = register_browser(&dir.join(EXE));
    Ok(())
}

/// An update keeps the desktop shortcut of a copy that has one.
fn had_desktop_shortcut() -> bool {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(SELF_KEY);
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

/// Returns the installed program.
fn install(o: &Options, p: &dyn Fn(u32, &str), note: &dyn Fn(&str)) -> Result<PathBuf, String> {
    // A development build only acts it out: it must never write over the copy on the maker's PC.
    if cfg!(debug_assertions) {
        if let Some(e) = check_dir(&o.dir) {
            return Err(e);
        }
        for &(pct, text) in STEPS.iter().chain(&[(100, "Done")]) {
            p(pct, text);
            std::thread::sleep(std::time::Duration::from_millis(900));
        }
        note("Preview: nothing was installed or changed.");
        return Ok(PathBuf::from(o.dir.trim()).join(EXE));
    }
    if BROWSER.is_empty() || UNINSTALL.is_empty() {
        return Err("This setup program is incomplete. Build it with build.ps1.".into());
    }
    if let Some(e) = check_dir(&o.dir) {
        return Err(e);
    }
    let dir = PathBuf::from(o.dir.trim().trim_end_matches(['\\', '/']));
    let before = installed_dir();
    p(30, "Closing older versions...");
    close_browser_in(&dir);
    p(42, "Copying Thoren Browser...");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    copy(&dir, EXE, BROWSER)?;
    copy(&dir, UNINSTALLER, UNINSTALL)?;
    p(68, "Creating shortcuts...");
    let shortcuts = make_shortcuts(&dir.join(EXE), &dir, o.desktop)?;
    p(86, "Registering with Windows...");
    register(&dir, &shortcuts).map_err(|e| format!("Could not register with Windows: {e}"))?;
    previous::remove(); // only now that the new one is in place
    if let Some(old) = before {
        leave_folder(&old, &dir);
    }
    p(100, "Done.");
    Ok(dir.join(EXE))
}

fn run_wizard() -> Result<(), slint::PlatformError> {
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
    let dir = previous.unwrap_or_else(default_dir).display().to_string();
    ws.set_dir_error(check_dir(&dir).unwrap_or_default().into());
    ws.set_install_dir(dir.into());
    let steps = steps_model(&STEPS.iter().map(|s| s.1).collect::<Vec<_>>());
    ws.set_steps(ModelRc::from(steps));

    let weak = w.as_weak();
    ws.on_validate(move |t| {
        if let Some(w) = weak.upgrade() {
            w.global::<WizardState>().set_dir_error(check_dir(&t).unwrap_or_default().into());
        }
    });

    let weak = w.as_weak();
    ws.on_browse(move || {
        if let Some(p) = rfd::FileDialog::new().set_title("Choose where to install Thoren Browser").pick_folder() {
            if let Some(w) = weak.upgrade() {
                let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                let target = if name.contains("thoren") { p } else { p.join("Thoren Browser") }.display().to_string();
                let ws = w.global::<WizardState>();
                ws.set_dir_error(check_dir(&target).unwrap_or_default().into());
                ws.set_install_dir(target.into());
            }
        }
    });

    let installed: std::sync::Arc<std::sync::Mutex<Option<PathBuf>>> = Default::default();
    let weak = w.as_weak();
    let result = installed.clone();
    ws.on_install(move || {
        let Some(w) = weak.upgrade() else { return };
        let ws = w.global::<WizardState>();
        let opts = Options { dir: ws.get_install_dir().to_string(), desktop: ws.get_desktop() };
        if let Some(e) = check_dir(&opts.dir) {
            ws.set_dir_error(e.into());
            return;
        }
        ws.set_step(3);
        ws.set_progress(0.0);
        ws.set_progress_text("Starting...".into());
        let (weak, result) = (weak.clone(), result.clone());
        std::thread::spawn(move || {
            let w2 = weak.clone();
            let progress = move |pct: u32, text: &str| {
                let text = text.to_string();
                let _ = w2.upgrade_in_event_loop(move |w| {
                    let ws = w.global::<WizardState>();
                    ws.set_progress(pct as f32 / 100.0);
                    ws.set_progress_text(text.into());
                    let current = STEPS.iter().rposition(|(t, _)| *t <= pct).unwrap_or(0);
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
            if w.global::<WizardState>().get_launch() && !cfg!(debug_assertions) {
                if let Some(exe) = installed.lock().unwrap().as_ref() {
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
        if let Some(n) = std::env::var("THOREN_STEP").ok().and_then(|v| v.parse().ok()) {
            ws.set_step(n);
        }
    }
    w.run()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--quiet") {
        let dir = args.iter().find_map(|a| a.strip_prefix("--dir=")).map(str::to_string);
        let dir = dir.unwrap_or_else(|| installed_dir().unwrap_or_else(default_dir).display().to_string());
        let ok = install(&Options { dir: dir.clone(), desktop: had_desktop_shortcut() }, &|_, _| {}, &|_| {}).is_ok();
        // Opens the browser again: the new one, or the old one if the update failed.
        if args.iter().any(|a| a == "--launch") {
            let _ = std::process::Command::new(Path::new(&dir).join(EXE)).spawn();
        }
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Err(e) = run_wizard() {
        rfd::MessageDialog::new().set_title("Thoren Browser Setup").set_description(format!("Setup could not open its window: {e}")).show();
    }
}
