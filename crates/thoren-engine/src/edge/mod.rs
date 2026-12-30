//! The Edge edition's engine: WebView2, which comes with Windows and is kept up to date by it. The
//! same interface as Thoren's own Chromium (view.rs and its neighbours), so the browser does not
//! care which one it runs on.
//!
//! Everything here runs on the program's main thread.

mod download;
mod hooks;
mod instance;
mod popups;
mod view;

pub use download::{answer_save, Download, DownloadState};
pub use view::{closing_in, reset_permissions, KeyPress, View, WebContext, WebView, WebViewBuilder};

use crate::{Error, Filtered, Result, Verdict};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Download reasons (Chromium's numbers) that mean "held back as unsafe": virus, blocked, failed check.
pub(crate) const UNSAFE_REASONS: [i32; 3] = [7, 11, 12];

/// The same settings as for Thoren's own Chromium.
pub struct Options {
    pub root_dir: PathBuf,
    pub profile_dir: PathBuf,
    pub switches: Vec<String>,
    pub preferences: Vec<(String, serde_json::Value)>,
    pub debugging_port: Option<u16>,
    pub on_relaunch: Option<Box<dyn Fn(Vec<String>)>>,
    pub own_switches: &'static [&'static str],
}

/// What every view is made with.
#[derive(Default, Clone)]
pub(crate) struct Setup {
    /// The folder WebView2 keeps the profile in (it makes "EBWebView" inside it).
    pub data_dir: PathBuf,
    /// One text for every view: views sharing a folder must be started the same way.
    pub arguments: String,
    /// Unpacked extensions to load.
    pub extensions: Vec<PathBuf>,
}

thread_local! {
    static SETUP: RefCell<Option<Setup>> = const { RefCell::new(None) };
}

pub(crate) fn setup() -> Option<Setup> {
    SETUP.with_borrow(Clone::clone)
}

/// The folder WebView2 is given for a data folder. It puts "EBWebView" inside by itself, so a path
/// already ending in that (the Edge edition's engine folder) is given as its parent.
pub(crate) fn user_data_folder(dir: &Path) -> PathBuf {
    match dir.file_name() {
        Some(name) if name.eq_ignore_ascii_case("EBWebView") => dir.parent().map_or_else(|| dir.to_path_buf(), Path::to_path_buf),
        _ => dir.to_path_buf(),
    }
}

/// Features of the engine Thoren does not use (the same list WebView2 programs usually switch off).
/// SmartScreen stays on.
const FEATURES_OFF: &str = "msWebOOUI,msPdfOOUI";

/// The switches as the one line WebView2 takes. A value with spaces is quoted, or the engine would
/// cut it apart (Tor's name-lookup rule is such a value). Both feature lists are merged, because a
/// switch given twice only counts once.
pub(crate) fn argument_line(switches: &[String], preferences: &[(String, serde_json::Value)], port: Option<u16>) -> (String, Vec<PathBuf>) {
    let (mut on, mut off) = (Vec::new(), vec![FEATURES_OFF.to_string()]);
    let mut extensions = Vec::new();
    let mut line = Vec::new();
    for switch in switches {
        if let Some(list) = switch.strip_prefix("--enable-features=") {
            on.push(list.to_string());
        } else if let Some(list) = switch.strip_prefix("--disable-features=") {
            off.push(list.to_string());
        } else if let Some(folders) = switch.strip_prefix("--load-extension=") {
            extensions.extend(folders.split(',').filter(|f| !f.is_empty()).map(PathBuf::from));
        } else if switch.starts_with("--disable-extensions-except=") {
            // WebView2 only ever has the ones added to it.
        } else {
            match switch.split_once('=') {
                Some((name, value)) if value.contains(' ') => line.push(format!("{name}=\"{value}\"")),
                _ => line.push(switch.clone()),
            }
        }
    }
    // Third-party cookies are a setting of Thoren's own engine; here they are a switch.
    if preferences.iter().any(|(name, value)| name == "profile.cookie_controls_mode" && value.as_i64() == Some(1)) {
        line.push("--test-third-party-cookie-phaseout".to_string());
    }
    if let Some(port) = port {
        line.push(format!("--remote-debugging-port={port}"));
    }
    line.push(format!("--disable-features={}", off.join(",")));
    if !on.is_empty() {
        line.push(format!("--enable-features={}", on.join(",")));
    }
    (line.join(" "), extensions)
}

/// Checks the engine is there, and that no other copy of Thoren already has this folder.
pub fn init(mut options: Options) -> Result<()> {
    if setup().is_some() {
        return Err(Error::NotStarted);
    }
    let mut version = windows::core::PWSTR::null();
    let found = unsafe { webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString(windows::core::PCWSTR::null(), &mut version) };
    let version = webview2_com::take_pwstr(version);
    if found.is_err() || version.is_empty() {
        return Err(Error::NoEngine);
    }
    let data_dir = user_data_folder(&options.root_dir);
    if !instance::claim(&data_dir, options.on_relaunch.take()) {
        return Err(Error::AlreadyRunning);
    }
    let _ = std::fs::create_dir_all(&data_dir);
    let (arguments, extensions) = argument_line(&options.switches, &options.preferences, options.debugging_port);
    SETUP.with_borrow_mut(|s| *s = Some(Setup { data_dir, arguments, extensions }));
    Ok(())
}

/// WebView2 runs its own helper processes.
pub fn run_helper_process() -> Option<i32> {
    None
}

/// WebView2 sandboxes pages by itself.
pub fn use_sandbox(_sandbox_info: *mut u8) {}

/// The engine has no such setting here; pages are only fetched ahead by the script Thoren adds when
/// "Preload pages" is on.
pub fn set_preload(_on: bool) {}

/// For pop-up windows, which have no view of their own here (popups.rs). Service workers' requests
/// reach each view's filter already (hooks.rs).
pub fn set_background_filter(filter: impl Fn(&mut Filtered) -> Verdict + Send + Sync + 'static) {
    popups::set_filter(std::sync::Arc::new(filter));
}

pub fn shutdown() {
    popups::close_all();
    view::close_all();
    instance::release();
    SETUP.with_borrow_mut(|s| *s = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_become_one_line() {
        let switches = [
            "--no-pings".to_string(),
            "--enable-features=ParallelDownloading".into(),
            "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1".into(),
            "--disable-features=Other".into(),
            r"--load-extension=C:\a b\one,C:\two".into(),
            r"--disable-extensions-except=C:\a b\one,C:\two".into(),
        ];
        let preferences = [("profile.cookie_controls_mode".to_string(), serde_json::json!(1))];
        let (line, extensions) = argument_line(&switches, &preferences, Some(9333));
        assert_eq!(
            line,
            "--no-pings --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1\" --test-third-party-cookie-phaseout --remote-debugging-port=9333 --disable-features=msWebOOUI,msPdfOOUI,Other --enable-features=ParallelDownloading"
        );
        assert_eq!(extensions, [PathBuf::from(r"C:\a b\one"), PathBuf::from(r"C:\two")]);
    }

    #[test]
    fn the_engine_folder_is_not_doubled() {
        assert_eq!(user_data_folder(Path::new(r"C:\x\Browser\EBWebView")), PathBuf::from(r"C:\x\Browser"));
        assert_eq!(user_data_folder(Path::new(r"C:\x\Lobby")), PathBuf::from(r"C:\x\Lobby"));
    }
}
