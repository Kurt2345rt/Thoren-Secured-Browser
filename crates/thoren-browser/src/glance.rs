//! Glance: Alt+click a link to look at it on top of the page you are on. It is a real tab, so
//! Shields and every safety check apply to it, drawn smaller over the page it came from. Leaving
//! it (clicking the page around it, another tab, Ctrl+W or "Close") puts it away; "Keep as tab"
//! keeps it.

use thoren_engine::Rect;

use crate::{pages, rect, store, windows_host, App};

/// Where the glance sits inside the page area: a margin all round, so the page shows behind.
fn inset(x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
    let (mx, my) = ((w * 0.09).clamp(20.0, 220.0), (h * 0.05).clamp(12.0, 60.0));
    (x + mx, y + my, (w - 2.0 * mx).max(1.0), (h - 2.0 * my).max(1.0))
}

impl App {
    /// The glance and the page behind it, while the glance is the tab in front.
    pub(crate) fn glance_shown(&self) -> Option<(u32, u32)> {
        self.modes.glance.filter(|(g, _)| *g == self.active)
    }

    pub(crate) fn glance_rect(&self) -> Rect {
        let (x, y, w, h) = self.content_area();
        let (x, y, w, h) = inset(x, y, w, h);
        rect(x, y, w, h)
    }

    /// A page asked for a glance. A page can send that by itself, so Alt has to be held down.
    pub(crate) fn open_glance(&mut self, from: u32, url: &str) {
        if from != self.active || !windows_host::alt_held() || !store::is_web_url(url) || pages::is_internal(url) || self.glance_shown().is_some() {
            return;
        }
        let Some(private) = self.tab_index(from).map(|i| self.tabs[i].private) else { return };
        let id = crate::next_tab_id();
        self.open_tab_from(url, private, false, false, Some(from));
        if self.tab_index(id).is_some() {
            self.modes.glance = Some((id, from));
            self.select(id);
            self.layout();
        }
    }

    /// Another tab came to the front: a glance left behind is closed.
    pub(crate) fn drop_glance(&mut self, now: u32) {
        let Some((glance, _)) = self.modes.glance else { return };
        if now != glance {
            self.modes.glance = None;
            self.close_tab(glance);
            self.layout();
        }
    }

    pub(crate) fn close_glance(&mut self) {
        if let Some((_, opener)) = self.glance_shown() {
            self.select(opener);
        }
    }

    pub(crate) fn keep_glance(&mut self) {
        if self.modes.glance.take().is_some() {
            self.layout();
            self.push_state();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_glance_leaves_the_page_showing_around_it() {
        let (x, y, w, h) = super::inset(48.0, 90.0, 1200.0, 800.0);
        assert!(x > 48.0 && y > 90.0 && x + w < 1248.0 && y + h < 890.0);
    }
}
