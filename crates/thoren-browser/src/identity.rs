//! The names this build goes by. A development build keeps names of its own, so it sits beside the
//! installed Thoren and never touches it. The official build (the "official" feature, made by
//! `package.ps1 -Official`) takes that Thoren's names, folder and data: people updating from it keep
//! their bookmarks, passwords, settings, pinned taskbar icon and default-browser choice.

pub const OFFICIAL: bool = cfg!(feature = "official");

/// Under %LOCALAPPDATA%: everything of the browser's.
pub const DATA_FOLDER: &str = if OFFICIAL { "ThorenAntivirus" } else { "ThorenStandalone" };
/// The entry setup records in Windows' list of apps.
pub const SETUP_KEY: &str = if OFFICIAL { r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ThorenBrowser" } else { r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ThorenStandalone" };
/// What web links are registered to open with.
pub const PROG_ID: &str = if OFFICIAL { "ThorenBrowserHTML" } else { "ThorenStandaloneHTML" };
/// Its name in Windows' list of default apps.
pub const APPS_NAME: &str = if OFFICIAL { "ThorenBrowser" } else { "ThorenStandalone" };
/// The uninstaller setup puts beside the program.
pub const UNINSTALLER: &str = if OFFICIAL { "Uninstall Thoren Browser.exe" } else { "Uninstall Thoren Standalone.exe" };
/// The setup program a release carries. The official one is small (it downloads the browser), so
/// the WebView2 Thoren, which takes only small installers, can update to this one by itself.
pub const INSTALLER: &str = match (OFFICIAL, cfg!(feature = "edge")) {
    (true, false) => "ThorenBrowserSetup.exe",
    (true, true) => "ThorenBrowserSetup-Edge.exe",
    (false, false) => "ThorenStandaloneSetup.exe",
    (false, true) => "ThorenStandaloneSetup-Edge.exe",
};
/// Names of the locks and windows that keep one copy per profile.
pub const LOCKS: &str = if OFFICIAL { "ThorenBrowser" } else { "ThorenStandalone" };
