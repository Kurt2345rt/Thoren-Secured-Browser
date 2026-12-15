//! The companion on websites: it stands in a bottom corner of the page in front, cut to its own
//! outline, says hi, gives tips and points at the toolbar; right-click it for options. Off unless
//! turned on, and never in private tabs, kids windows or on Thoren's own pages. It only reads the
//! companion; it never changes it.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use wry::{WebView, WebViewExtWindows};

use crate::{bring_to_front, family, pages, rect, shields, App, Ev, NEWTAB};

/// The size of the view when it is only the companion, in logical pixels.
const SMALL: f64 = 110.0;
/// How far it stays from the edges of the page.
const GAP: f64 = 10.0;
/// No more pieces than this in its outline (each is a rectangle in device pixels).
const MAX_PIECES: usize = 3000;

#[derive(Default)]
pub struct Pal {
    view: Option<WebView>,
    ready: bool,
    size: (f64, f64),
    /// Its outline: rectangles x, y, w, h in device pixels inside the view, and the talk card (x, y, w, h, radius).
    pieces: Vec<i32>,
    card: Option<[i32; 5]>,
    /// Shown only once the page has said what shape it is.
    shaped: bool,
    /// Hidden for a while from its menu.
    snooze: Option<Instant>,
    /// The site it was last told about.
    host: String,
}

/// The sites it was asked to stay away from, from the saved setting.
fn hidden_sites(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|s| !s.is_empty())
}

/// Whole numbers from a list in a message, at most `max` of them.
fn ints(v: &Value, max: usize) -> Vec<i32> {
    v.as_array().map(|a| a.iter().take(max).map(|n| n.as_f64().unwrap_or(0.0).round().clamp(-10_000.0, 10_000.0) as i32).collect()).unwrap_or_default()
}

/// Cuts the view to the companion's outline plus the card, so the page shows through everywhere else
/// and clicks there go to the page.
fn cut_to_shape(view: &WebView, pieces: &[i32], card: Option<[i32; 5]>) {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HGDIOBJ, RGN_OR};
    unsafe {
        let mut h = windows::Win32::Foundation::HWND::default();
        if view.controller().ParentWindow(&mut h).is_err() || h.is_invalid() {
            return;
        }
        let all = CreateRectRgn(0, 0, 0, 0);
        for p in pieces.chunks_exact(4) {
            let piece = CreateRectRgn(p[0], p[1], p[0] + p[2], p[1] + p[3]);
            CombineRgn(Some(all), Some(all), Some(piece), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(piece.0));
        }
        if let Some([x, y, w, ch, r]) = card {
            if w > 0 && ch > 0 {
                let c = CreateRoundRectRgn(x, y, x + w + 1, y + ch + 1, r * 2, r * 2);
                CombineRgn(Some(all), Some(all), Some(c), RGN_OR);
                let _ = DeleteObject(HGDIOBJ(c.0));
            }
        }
        // The window owns the region from now on.
        SetWindowRgn(h, Some(all), true);
    }
}

impl App {
    /// The site in front, when the companion should be on it right now.
    fn pal_site(&self) -> Option<String> {
        let s = &self.settings;
        if !s.b("companion_overlay") || !s.b("newtab_companion") || family::window_is_kid() || self.private_window {
            return None;
        }
        if self.pal.snooze.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        // A video in full screen: only when asked to stay.
        if self.page_full.is_some() && s.b("companion_overlay_fs") {
            return None;
        }
        let t = self.active_tab()?;
        if t.private || !(t.url.starts_with("https://") || t.url.starts_with("http://")) || pages::is_internal(&t.url) {
            return None;
        }
        let host = shields::host_of(&t.url);
        if host.is_empty() || hidden_sites(s.s("companion_overlay_hidden")).any(|h| h == host) {
            return None;
        }
        Some(host)
    }

    /// Makes, shows or hides the companion for the page in front. Called whenever the state changes.
    pub(crate) fn pal_update(&mut self) {
        if self.pal.snooze.is_some_and(|t| Instant::now() >= t) {
            self.pal.snooze = None;
        }
        let site = self.pal_site();
        if site.is_some() && self.pal.view.is_none() {
            if let Ok(v) = self.ui_view("https://thoren.pal/", rect(0.0, 0.0, SMALL, SMALL), Ev::Pal, (30, 34, 48, 255)) {
                let _ = v.set_visible(false);
                self.pal.view = Some(v);
                self.pal.size = (SMALL, SMALL);
                self.pal.ready = false;
                self.pal.shaped = false;
            }
        }
        match site {
            Some(h) if h != self.pal.host => {
                self.pal.host = h;
                self.pal_tell();
            }
            None => self.pal.host.clear(),
            _ => {}
        }
        self.layout_pal();
    }

    /// Puts it in the bottom corner of the page, cut to its outline.
    pub(crate) fn layout_pal(&self) {
        let Some(v) = &self.pal.view else { return };
        let show = self.pal.shaped && self.pal_site().is_some();
        if show {
            let (x, y, w, h) = self.content_area();
            let (pw, ph) = self.pal.size;
            let left = self.settings.b("companion_overlay_left");
            let px = if left { x + GAP } else { x + w - pw - GAP };
            let _ = v.set_bounds(rect(px, y + h - ph - GAP, pw, ph));
            cut_to_shape(v, &self.pal.pieces, self.pal.card);
            bring_to_front(v);
        }
        let _ = v.set_visible(show);
    }

    /// A click on the page lifts the page's view above everything; put the companion back on top.
    pub(crate) fn raise_pal(&self) {
        if let Some(v) = &self.pal.view {
            if self.pal.shaped && self.pal_site().is_some() {
                bring_to_front(v);
            }
        }
    }

    /// Tells it the site in front and how much Thoren blocked there.
    pub(crate) fn pal_tell(&self) {
        let Some(v) = &self.pal.view else { return };
        if !self.pal.ready || self.pal.host.is_empty() {
            return;
        }
        let blocked = self.active_tab().map(|t| t.stats.blocked.load(Ordering::Relaxed)).unwrap_or(0);
        let s = json!({"host": self.pal.host, "blocked": blocked, "fs": self.settings.b("companion_overlay_fs"), "left": self.settings.b("companion_overlay_left")});
        let _ = v.evaluate_script(&format!("window.palSite && palSite({s})"));
    }

    pub(crate) fn on_pal(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        match v["cmd"].as_str().unwrap_or("") {
            "pal-ready" => {
                self.pal.ready = true;
                self.pal_tell();
            }
            // Its size and outline: sent when it opens or closes its card, a step at a time while it slides.
            "pal-shape" => {
                let n = |k: &str| v[k].as_f64().unwrap_or(SMALL);
                self.pal.size = (n("w").clamp(40.0, 380.0), n("h").clamp(40.0, 560.0));
                let mut pieces = ints(&v["pieces"], MAX_PIECES * 4);
                pieces.truncate(pieces.len() / 4 * 4);
                self.pal.pieces = pieces;
                let c = ints(&v["card"], 5);
                self.pal.card = (c.len() == 5).then(|| [c[0], c[1], c[2], c[3], c[4]]);
                self.pal.shaped = true;
                self.layout_pal();
            }
            "pal-open" => self.open_tab(NEWTAB, false),
            "pal-side" => {
                let left = !self.settings.b("companion_overlay_left");
                self.change_setting("companion_overlay_left", &json!(left));
                self.layout_pal();
                self.pal_tell();
            }
            "pal-snooze" => {
                self.pal.snooze = Some(Instant::now() + Duration::from_secs(3600));
                self.pal_update();
            }
            "pal-hide-site" => {
                let host = self.pal.host.clone();
                if !host.is_empty() {
                    let mut list: Vec<String> = hidden_sites(self.settings.s("companion_overlay_hidden")).map(String::from).collect();
                    if !list.contains(&host) {
                        list.push(host);
                    }
                    // Keep the newest sites when the list gets long.
                    while list.join(",").len() > 1900 {
                        list.remove(0);
                    }
                    self.change_setting("companion_overlay_hidden", &json!(list.join(",")));
                }
                self.pal_update();
            }
            "pal-fs" => {
                self.change_setting("companion_overlay_fs", &json!(v["on"].as_bool().unwrap_or(true)));
                self.pal_update();
            }
            "pal-off" => {
                self.change_setting("companion_overlay", &json!(false));
                self.pal_update();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hidden_sites, ints};
    use serde_json::json;

    #[test]
    fn hidden_site_list_skips_blanks() {
        assert_eq!(hidden_sites(" a.com, ,b.org,").collect::<Vec<_>>(), vec!["a.com", "b.org"]);
        assert_eq!(hidden_sites("").count(), 0);
    }

    #[test]
    fn outline_numbers_are_whole_and_limited() {
        assert_eq!(ints(&json!([1.4, 2.6, "x", 99999]), 10), vec![1, 3, 0, 10_000]);
        assert_eq!(ints(&json!([1, 2, 3]), 2), vec![1, 2]);
        assert!(ints(&json!("nope"), 4).is_empty());
    }
}
