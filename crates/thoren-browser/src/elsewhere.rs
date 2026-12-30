//! "Open in Edge" for Netflix. Netflix only plays in browsers that carry Widevine's signature, which
//! Thoren does not have yet (it stops with error M7111-1957-205064), and Edge, which comes with
//! Windows, does. On Netflix a small card offers to open the same page there.

use std::{collections::HashSet, path::PathBuf, process::Command};

use crate::{family, shields, tor, App, Mode};

/// The cards one window has shown.
#[derive(Default)]
pub struct Offers {
    /// The card on screen now: its tab and the page it would open.
    pub showing: Option<(u32, String)>,
    /// Already offered on this visit: the tab, and whether it was for a video.
    asked: HashSet<(u32, bool)>,
}

/// Some for a page of Netflix, saying whether it is a video. The whole server name has to match, so
/// an address that only looks like Netflix's never counts.
fn netflix(url: &str) -> Option<bool> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    matches!(host, "www.netflix.com" | "netflix.com").then(|| path.starts_with("/watch/"))
}

fn edge() -> Option<PathBuf> {
    // Test builds only: a stand-in, so a test never opens a page in the real Edge.
    if cfg!(debug_assertions) {
        if let Some(stand_in) = std::env::var_os("THOREN_EDGE_PROGRAM") {
            return Some(stand_in.into());
        }
    }
    [thoren_core::paths::program_files_x86(), thoren_core::paths::program_files()].into_iter().map(|f| f.join(r"Microsoft\Edge\Application\msedge.exe")).find(|p| p.is_file())
}

impl App {
    /// Called as the window ticks: Netflix changes its address without loading a new page.
    pub(crate) fn edge_offer_tick(&mut self) {
        let Some(i) = self.tab_index(self.active) else { return };
        let (tab, url, private) = (self.tabs[i].id, self.tabs[i].url.clone(), self.tabs[i].private);
        let page = netflix(&url);
        if page.is_none() {
            self.edge_offers.asked.retain(|(t, _)| *t != tab);
        }
        // The card was about a page you are no longer looking at.
        if self.edge_offers.showing.as_ref().is_some_and(|(t, _)| *t != tab || page.is_none()) {
            return self.hide_overlay(false);
        }
        let Some(video) = page else { return };
        // Not from Tor (Edge would show who you are) and not for a kid (Edge has none of the rules).
        // The Edge edition plays Netflix itself.
        if cfg!(feature = "edge") || tor::is_window() || family::window_is_kid() || self.edge_offers.asked.contains(&(tab, video)) {
            return;
        }
        // Never in place of another question; it is tried again at the next tick.
        if !matches!(self.mode, Mode::None | Mode::LinkTip) || edge().is_none() {
            return;
        }
        self.edge_offers.asked.insert((tab, video));
        let how = if private { " It opens in an InPrivate window." } else { "" };
        self.ask_bar(
            "Netflix plays in Edge",
            &format!("Netflix doesn't allow Thoren to play its videos yet. You can watch in Microsoft Edge instead.{how}"),
            &[("edge-open", "Open in Edge"), ("edge-no", "Stay here")],
        );
        // Set after the card is up: putting up any pop-up forgets the card before it.
        self.edge_offers.showing = Some((tab, url));
    }

    pub(crate) fn edge_answer(&mut self, answer: &str) {
        let Some((tab, url)) = self.edge_offers.showing.take() else { return };
        self.hide_overlay(true);
        if answer != "edge-open" || netflix(&url).is_none() {
            return;
        }
        let private = self.tab_index(tab).is_some_and(|i| self.tabs[i].private);
        let started = edge().is_some_and(|program| {
            let mut command = Command::new(program);
            if private {
                command.arg("--inprivate");
            }
            command.arg(&url).spawn().is_ok()
        });
        if started {
            // The video would only fail here, so this page stops trying.
            if netflix(&url) == Some(true) {
                self.load_in(tab, "https://www.netflix.com/browse");
                self.edge_offers.asked.insert((tab, false));
            }
        } else {
            thoren_core::log::write(format!("Thoren Browser: could not open {} in Edge", shields::host_of(&url)));
            self.notice("warn", "Could not open Edge", "Open Microsoft Edge yourself and go to netflix.com there.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_netflix_itself_is_offered() {
        assert_eq!(netflix("https://www.netflix.com/ph-en/login"), Some(false));
        assert_eq!(netflix("https://netflix.com"), Some(false));
        assert_eq!(netflix("https://www.netflix.com/watch/81234567?trackId=1"), Some(true));
        for other in [
            "http://www.netflix.com/",
            "https://help.netflix.com/",
            "https://www.netflix.com.example.org/watch/1",
            "https://www.netflix.com@example.org/watch/1",
            "https://example.org/?next=https://www.netflix.com/watch/1",
            "https://netflix.co/",
        ] {
            assert_eq!(netflix(other), None, "{other}");
        }
    }
}
