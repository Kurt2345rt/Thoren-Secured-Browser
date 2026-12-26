//! Shared by the browser's setup and uninstall programs.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use slint::{Model, VecModel};

use crate::WizStep;

// A development build installs beside the installed Thoren, with names of its own. The official
// build (the "official" feature) takes its names, so it updates it: the same folder, program name,
// shortcuts, default-browser entry and data. Keep in step with thoren-browser's identity.rs.
pub const OFFICIAL: bool = cfg!(feature = "official");
#[allow(dead_code)] // the setup program only
pub const NAME: &str = if OFFICIAL { "Thoren Browser" } else { "Thoren Standalone" };
#[allow(dead_code)] // the uninstaller only
pub const DATA_FOLDER: &str = if OFFICIAL { "ThorenAntivirus" } else { "ThorenStandalone" };
pub const SELF_KEY: &str = if OFFICIAL { r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ThorenBrowser" } else { r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ThorenStandalone" };
pub const EXE: &str = if OFFICIAL { "ThorenBrowser.exe" } else { "thoren-browser.exe" };
pub const UNINSTALLER: &str = if OFFICIAL { "Uninstall Thoren Browser.exe" } else { "Uninstall Thoren Standalone.exe" };
/// What setup put in the folder, so only that is ever removed.
pub const LIST: &str = "installed-files.txt";
pub const NO_WINDOW: u32 = 0x0800_0000;

// What tells Windows this is a web browser: it can then be picked as the default, and Windows
// Recall honours its "do not save pictures of me".
pub const PAGE_KEY: &str = if OFFICIAL { r"Software\Classes\ThorenBrowserHTML" } else { r"Software\Classes\ThorenStandaloneHTML" };
pub const CLIENT_KEY: &str = if OFFICIAL { r"Software\Clients\StartMenuInternet\ThorenBrowser" } else { r"Software\Clients\StartMenuInternet\ThorenStandalone" };
/// Files Thoren can open, listed under "Open with". The default app for each stays the user's own.
pub const FILE_KEY: &str = if OFFICIAL { r"Software\Classes\ThorenBrowserFile" } else { r"Software\Classes\ThorenStandaloneFile" };
pub const FILE_TYPES: &[&str] = &[
    ".pdf", ".htm", ".html", ".svg", ".mp4", ".m4v", ".webm", ".mkv", ".mov", ".mp3", ".wav", ".ogg", ".opus", ".flac", ".m4a", ".aac", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".avif",
];
pub const APPS_KEY: &str = r"Software\RegisteredApplications";
pub const APPS_VALUE: &str = if OFFICIAL { "ThorenBrowser" } else { "ThorenStandalone" };

/// Test builds only: a folder to install into for real without touching this PC. Registry entries
/// then go under a test key, and no shortcuts are made.
pub fn test_root() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| std::env::var_os("THOREN_TEST_ROOT").map(PathBuf::from)).flatten()
}

/// A registry path, moved under a test key in a test run.
pub fn key(path: &str) -> String {
    match test_root() {
        Some(_) => format!(r"Software\ThorenSetupTest\{}", path.strip_prefix(r"Software\").unwrap_or(path)),
        None => path.to_string(),
    }
}

/// Moving, minimising and rounded corners for a window that has no frame from Windows.
macro_rules! frameless {
    ($w:expr) => {{
        let weak = $w.as_weak();
        $w.global::<crate::Frame>().on_drag(move |dx, dy| {
            if let Some(w) = weak.upgrade() {
                let (window, scale) = (w.window(), w.window().scale_factor());
                let at = window.position();
                window.set_position(slint::PhysicalPosition::new(at.x + (dx * scale) as i32, at.y + (dy * scale) as i32));
            }
        });
        let weak = $w.as_weak();
        $w.global::<crate::Frame>().on_minimize(move || {
            if let Some(w) = weak.upgrade() {
                w.window().set_minimized(true);
            }
        });
    }};
}

/// Later loads too come only from Windows' folder, never from the folder setup runs from.
pub fn lock_dll_search() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetDefaultDllDirectories(flags: u32) -> i32;
        fn SetDllDirectoryW(path: *const u16) -> i32;
    }
    unsafe {
        SetDllDirectoryW([0u16].as_ptr());
        SetDefaultDllDirectories(0x800); // LOAD_LIBRARY_SEARCH_SYSTEM32
    }
}

/// Asks Windows 11 to round the corners of the window with this title.
pub fn round_corners(title: &'static str) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(window: isize, attribute: u32, value: *const u32, size: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    }
    slint::Timer::single_shot(std::time::Duration::from_millis(60), move || {
        let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
        // 33 is the corner preference, 2 is "round". Windows 10 refuses it and nothing changes.
        unsafe {
            let window = FindWindowW(std::ptr::null(), wide.as_ptr());
            if window != 0 {
                DwmSetWindowAttribute(window, 33, &2u32, 4);
            }
        }
    });
}

pub fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// Where a stand-alone install of this user lives, if there is one.
pub fn installed_dir() -> Option<PathBuf> {
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(key(SELF_KEY)).ok()?;
    let loc: String = k.get_value("InstallLocation").ok()?;
    Some(PathBuf::from(loc)).filter(|p| p.is_absolute())
}

/// Closes only the browser windows started from `dir`, not a copy installed somewhere else.
pub fn close_browser_in(dir: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let exe = dir.join(EXE).display().to_string().replace('\'', "''");
    let name = EXE.trim_end_matches(".exe");
    let script = format!("Get-Process {name} -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq '{exe}' }} | Stop-Process -Force");
    let _ = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]).creation_flags(NO_WINDOW).output();
}

/// Whether the browser is open from `dir`.
#[allow(dead_code)] // the setup program only
pub fn is_running(dir: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    let exe = dir.join(EXE).display().to_string().replace('\'', "''");
    let name = EXE.trim_end_matches(".exe");
    let script = format!("if (Get-Process {name} -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq '{exe}' }}) {{ 'open' }}");
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(NO_WINDOW)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("open"))
}

/// Free space on the drive `dir` is on (the folder need not exist yet).
#[allow(dead_code)] // the setup program only
pub fn free_bytes(dir: &Path) -> Option<u64> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }
    let existing = dir.ancestors().find(|a| a.is_dir())?;
    let wide: Vec<u16> = existing.to_string_lossy().encode_utf16().chain([0]).collect();
    let mut free = 0u64;
    (unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } != 0).then_some(free)
}

/// Development only: with THOREN_SNAPSHOT set, saves the window as a picture after a moment and
/// quits, so the pages can be checked without showing a window to anyone.
pub fn snapshot_on_request<T: slint::ComponentHandle + 'static>(w: &T) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Ok(path) = std::env::var("THOREN_SNAPSHOT") else { return };
    let weak = w.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
        if let Some(w) = weak.upgrade() {
            if let Ok(pixels) = w.window().take_snapshot() {
                let _ = std::fs::write(&path, bitmap(pixels.width(), pixels.height(), pixels.as_bytes()));
            }
        }
        let _ = slint::quit_event_loop();
    });
}

/// RGBA pixels as a .bmp file, top row first.
fn bitmap(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    out.extend((54 + rgba.len() as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend((width as i32).to_le_bytes());
    out.extend((-(height as i32)).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend([0u8; 24]);
    for p in rgba.chunks_exact(4) {
        out.extend([p[2], p[1], p[0], 255]);
    }
    out
}

/// The list of installed files: paths inside the folder, never anything that leads out of it.
pub fn read_list(dir: &Path) -> Vec<String> {
    let inside = |line: &&str| !line.is_empty() && Path::new(line).components().all(|c| matches!(c, Component::Normal(_)));
    std::fs::read_to_string(dir.join(LIST)).unwrap_or_default().lines().filter(inside).map(str::to_string).collect()
}

/// Removes these files from `dir`, then the folders that leaves empty. Returns those still there.
pub fn remove_files(dir: &Path, files: &[String]) -> Vec<String> {
    let mut left = Vec::new();
    let mut folders = std::collections::BTreeSet::new();
    for name in files {
        let file = dir.join(name);
        if std::fs::remove_file(&file).is_err() && file.exists() {
            left.push(name.clone());
        }
        folders.extend(Path::new(name).ancestors().skip(1).filter(|a| !a.as_os_str().is_empty()).map(Path::to_path_buf));
    }
    // Deepest first; one with something else in it stays.
    for folder in folders.iter().rev() {
        let _ = std::fs::remove_dir(dir.join(folder));
    }
    left
}

pub fn steps_model(texts: &[&str]) -> Rc<VecModel<WizStep>> {
    Rc::new(VecModel::from(texts.iter().map(|t| WizStep { text: (*t).into(), state: 0 }).collect::<Vec<_>>()))
}

/// Marks steps before `current` done, `current` running (or done when `finished`), the rest waiting.
pub fn mark(model: &VecModel<WizStep>, current: usize, finished: bool) {
    for i in 0..model.row_count() {
        let mut s = model.row_data(i).unwrap();
        let state = if i < current || (finished && i == current) { 2 } else if i == current { 1 } else { 0 };
        if s.state != state {
            s.state = state;
            model.set_row_data(i, s);
        }
    }
}
