//! The engine now and then goes on drawing a page at the size the window had before: the view is
//! right, and the page inside it stops short, leaving a dark band at the right and the bottom. The
//! page on screen is asked what size it is; when two answers running disagree with its view, the
//! view is resized by a hair and back, which makes the engine measure again.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::{rect, App, Ev};

/// The page's size in screen pixels, whatever its zoom, and the pixels one of its points covers.
const ASK: &str = "[innerWidth*devicePixelRatio,innerHeight*devicePixelRatio,devicePixelRatio]";

#[derive(Default)]
pub struct Watch {
    asked: Option<Instant>,
    /// How many answers running were wrong, for each tab.
    wrong: HashMap<u32, u8>,
    nudged: bool,
}

/// True when a page's own size is not the size of its view. A page counts in whole points, so a
/// few pixels are nothing.
fn stale((w, h, dpr): (f64, f64, f64), view: (f64, f64)) -> bool {
    let slack = dpr * 2.0 + 2.0;
    w > 1.0 && h > 1.0 && ((w - view.0).abs() > slack || (h - view.1).abs() > slack)
}

impl App {
    /// Asked on every tick of the clock; the pages are asked once a second.
    pub(crate) fn watch_page_sizes(&mut self) {
        // The hair is given back one tick after it was taken.
        if std::mem::take(&mut self.page_sizes.nudged) {
            self.layout();
            return;
        }
        if self.window.is_minimized() || self.drawer_anim.is_some() || self.page_sizes.asked.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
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
