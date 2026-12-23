//! Starting Thoren's own Chromium (the thoren-engine crate) for one profile.

use std::path::Path;

use crate::{shields, store::Settings};

/// The command-line switches Thoren reads itself (lib.rs, lobby.rs, multiwindow.rs). Any other
/// switch on the command line never reaches Chromium.
const OWN_SWITCHES: &[&str] = &["after", "from", "new-window", "private-window", "profile", "profiles", "replace", "restore", "tor-window", "uninstall"];

/// The engine keeps everything under `engine_dir`, and only one running copy of the program can
/// have it. Another copy started for it hands its arguments to `on_relaunch` and gets
/// `AlreadyRunning`.
pub fn start(engine_dir: &Path, settings: &Settings, on_relaunch: Option<Box<dyn Fn(Vec<String>)>>) -> thoren_engine::Result<()> {
    let mut preferences = Vec::new();
    if settings.b("block_3p_cookies") {
        // As in Brave: cookies set by other companies inside a page are refused.
        preferences.push(("profile.cookie_controls_mode".to_string(), 1.into()));
    }
    // Test builds only: lets test tools drive the pages.
    let debugging_port = if cfg!(debug_assertions) { std::env::var("THOREN_DEBUG_PORT").ok().and_then(|p| p.parse().ok()) } else { None };
    // Safe Browsing runs with the person's own Google key, which Chromium reads from here as it
    // starts (safebrowsing.rs). Not in a Tor window, which must not contact Google.
    let key = (!crate::tor::is_window()).then(crate::safebrowsing::key).flatten();
    if let Some(key) = &key {
        std::env::set_var("GOOGLE_API_KEY", key);
        preferences.push(("safebrowsing.enabled".to_string(), true.into()));
    }
    let mut switches = [shields::browser_switches(settings), crate::extensions::switches(settings)].concat();
    // Test builds only, since other switches on the command line never reach Chromium.
    if cfg!(debug_assertions) {
        switches.extend(std::env::var("THOREN_SWITCHES").iter().flat_map(|s| s.split_whitespace()).map(str::to_string));
    }
    // Read before the engine starts: what it remembers about sites and Thoren does not.
    let leftovers = crate::permits::engine_leftovers(&engine_dir.join("Default"));
    let started = thoren_engine::init(thoren_engine::Options {
        root_dir: engine_dir.to_path_buf(),
        profile_dir: engine_dir.join("Default"),
        switches,
        preferences,
        debugging_port,
        on_relaunch,
        own_switches: OWN_SWITCHES,
    });
    if started.is_ok() {
        thoren_engine::reset_permissions(&leftovers);
    }
    // "Preload pages". Always off in a Tor window (tor.rs), and in private views (the engine).
    thoren_engine::set_preload(settings.b("preload_links"));
    // Read by now. Programs opened from Thoren later (a downloaded file, say) must not get it.
    if key.is_some() {
        std::env::remove_var("GOOGLE_API_KEY");
    }
    started
}
