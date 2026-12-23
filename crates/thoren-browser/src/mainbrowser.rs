//! "Make Thoren your main browser?": a small card shown when Thoren is not the one that opens web
//! links, and a button for it in Settings. Windows only lets the person choose this, so the button
//! opens the page of Windows Settings where it is done. "Not now", or ignoring the card, keeps it
//! away for three days; "Don't ask again" for good.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::{family, App, Mode};

/// The name the setup program registers web pages under.
const OURS: &str = crate::identity::PROG_ID;
const AGAIN_AFTER_DAYS: u64 = 3;

/// Whether web links open in Thoren.
pub fn is_main() -> bool {
    let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    root.open_subkey(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice")
        .and_then(|key| key.get_value::<String, _>("ProgId"))
        .is_ok_and(|id| id == OURS)
}

pub fn open_windows_choice() {
    // Goes straight to Thoren's own entry where Windows knows it, else to the list of default apps.
    // Through "start", which hands a settings link to Settings; explorer.exe opened a folder for it.
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let page = format!("ms-settings:defaultapps?registeredAppUser={}", crate::identity::APPS_NAME);
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", &page]).creation_flags(NO_WINDOW).spawn();
}

/// `later` is the day, counted from 1970, before which it is not asked again.
fn due(later: &str, today: u64) -> bool {
    later.parse::<u64>().map_or(true, |day| today >= day)
}

fn today() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0)
}

impl App {
    /// Called on every tick; asks at most once a run, a few seconds after the window is up, and
    /// never over something else that is open.
    pub(crate) fn offer_main_browser(&mut self) {
        static START: OnceLock<Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        if DONE.load(Ordering::Relaxed) || START.get_or_init(Instant::now).elapsed() < Duration::from_secs(5) || self.mode != Mode::None {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        // Only a copy setup installed: Windows does not know any other as a browser to choose.
        if crate::updates::own_install().is_none() || !self.settings.b("default_ask") || !due(self.settings.s("default_later"), today()) || family::window_is_kid() || is_main() {
            return;
        }
        // Noted as it is shown, so closing or ignoring the card counts as "Not now".
        self.change_setting("default_later", &json!((today() + AGAIN_AFTER_DAYS).to_string()));
        self.ask_bar(
            "Make Thoren your main browser?",
            "Links from other apps will then open here, with ads and trackers blocked. Windows asks you to confirm it in its Settings.",
            &[("default-yes", "Set as default"), ("default-never", "Don't ask again"), ("close", "Not now")],
        );
    }

    pub(crate) fn main_browser_answer(&mut self, answer: &str) {
        self.hide_overlay(true);
        match answer {
            "default-yes" => open_windows_choice(),
            _ => self.change_setting("default_ask", &json!(false)),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_waits_after_not_now() {
        assert!(super::due("", 100));
        assert!(!super::due("114", 100));
        assert!(super::due("114", 114));
    }
}
