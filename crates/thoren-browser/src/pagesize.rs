//! The engine now and then goes on drawing a page at the size the window had before: the view is
//! right, and the page inside it stops short, leaving a dark band at the right and the bottom. The
//! page on screen is asked what size it is; when two answers running disagree with its view, the
//! view is resized by a hair and back, which makes the engine measure again.
//!
//! The shared new tab page was once seen drawn up over the toolbar, with its window where it
//! belonged. It is nudged the same way a moment after it goes to another tab or the sidebar stops.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use wry::WebViewExtWindows;

use crate::{rect, App, Ev};

/// The page's size in screen pixels, whatever its zoom, and the pixels one of its points covers.
const ASK: &str = "[innerWidth*devicePixelRatio,innerHeight*devicePixelRatio,devicePixelRatio]";

#[derive(Default)]
pub struct Watch {
    asked: Option<Instant>,
    /// How many answers running were wrong, for each tab.
    wrong: HashMap<u32, u8>,
    nudged: bool,
    /// The shared new tab page just went to a tab, or the sidebar just stopped: nudge it once.
    home_due: Option<Instant>,
}

impl Watch {
    pub(crate) fn home_moved(&mut self) {
        self.home_due = Some(Instant::now());
    }
}

/// True when a page's own size is not the size of its view. A page counts in whole points, so a
/// few pixels are nothing.
fn stale((w, h, dpr): (f64, f64, f64), view: (f64, f64)) -> bool {
    let slack = dpr * 2.0 + 2.0;
    w > 1.0 && h > 1.0 && ((w - view.0).abs() > slack || (h - view.1).abs() > slack)
}

impl App {
    /// True while something is sliding and the pages are on their way.
    fn sliding(&self) -> bool {
        self.drawer_anim.is_some() || self.gx.side_anim.is_some() || self.gx.rail_anim.is_some() || self.modes.slide.is_some() || self.modes.col_slide.is_some()
    }

    /// Asked on every tick of the clock; the pages are asked once a second.
    pub(crate) fn watch_page_sizes(&mut self) {
        // The hair is given back one tick after it was taken.
        if std::mem::take(&mut self.page_sizes.nudged) {
            self.layout();
            return;
        }
        if self.window.is_minimized() || self.sliding() {
            return;
        }
        if self.page_sizes.home_due.is_some_and(|t| t.elapsed() >= Duration::from_millis(200)) {
            self.page_sizes.home_due = None;
            self.nudge_home();
            return;
        }
        if self.page_sizes.asked.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.page_sizes.asked = Some(Instant::now());
        for t in self.tabs.iter().filter(|t| self.page_visible(t.id)) {
            let (proxy, id) = (self.proxy.clone(), t.id);
            let _ = t.view.evaluate_script_with_callback(ASK, move |reply| {
                let _ = proxy.send_event(Ev::PageSize(id, reply));
            });
        }
    }

    /// The new tab page is resized by a hair; the next tick gives the hair back.
    fn nudge_home(&mut self) {
        let Some(i) = self.tab_index(self.active).filter(|i| self.tabs[*i].view.is_home()) else { return };
        let (scale, area) = (self.window.scale_factor(), self.page_rect(self.active));
        let (at, size) = (area.position.to_logical::<f64>(scale), area.size.to_logical::<f64>(scale));
        let _ = self.tabs[i].view.set_bounds(rect(at.x, at.y, size.width, size.height - 1.0));
        self.page_sizes.nudged = true;
    }

    /// Windows does not tell the views that the window moved; a list that drops down in a page
    /// would open where the window used to be.
    pub(crate) fn window_moved(&self) {
        let own = [Some(&self.chrome), self.side_view(), self.column_view(), self.drawer.as_ref()];
        let pages = self.tabs.iter().filter(|t| self.page_visible(t.id)).filter_map(|t| t.view.shown());
        for view in own.into_iter().flatten().chain(pages) {
            unsafe {
                let _ = view.controller().NotifyParentWindowPositionChanged();
            }
        }
    }

    pub(crate) fn page_size_read(&mut self, id: u32, reply: &str) {
        let Ok([w, h, dpr]) = serde_json::from_str::<[f64; 3]>(reply) else { return };
        let Some(i) = self.tab_index(id).filter(|_| self.page_visible(id)) else { return };
        let scale = self.window.scale_factor();
        let area = self.page_rect(id);
        let view = area.size.to_physical::<f64>(scale);
        if !stale((w, h, dpr), (view.width, view.height)) {
            self.page_sizes.wrong.remove(&id);
            return;
        }
        let seen = self.page_sizes.wrong.entry(id).or_default();
        *seen = seen.saturating_add(1);
        // One odd answer can be a resize still on its way. After a few tries it is left alone.
        match *seen {
            2 | 4 => {
                let at = area.position.to_logical::<f64>(scale);
                let size = area.size.to_logical::<f64>(scale);
                let _ = self.tabs[i].view.set_bounds(rect(at.x, at.y, size.width, size.height - 1.0));
            }
            // A new size did not wake it: hiding it for a moment does.
            6 => {
                let _ = self.tabs[i].view.set_visible(false);
            }
            _ => return,
        }
        self.page_sizes.nudged = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_page_that_stops_short_counts() {
        assert!(!stale((1872.0, 995.0, 1.0), (1872.0, 995.0)));
        assert!(!stale((1875.0, 996.25, 1.25), (1872.0, 995.0))); // rounding, when zoomed
        assert!(stale((1808.0, 854.0, 1.0), (1872.0, 995.0))); // the window had grown
        assert!(stale((1872.0, 854.0, 1.0), (1872.0, 995.0)));
        assert!(!stale((0.0, 0.0, 1.0), (1872.0, 995.0))); // not drawn yet
    }
}
