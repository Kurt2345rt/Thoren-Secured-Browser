//! The companion on websites: it stands in a bottom corner of the page in front, cut to its own
//! outline, says hi, gives tips and points at the toolbar; right-click it for options. Off unless
//! turned on, and never in private tabs, kids windows or on Thoren's own pages. It only reads the
//! companion; it never changes it.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use crate::Mode;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW};
use windows::core::{Interface, HSTRING};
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
    /// Where it is while dragged or while it flies to a corner (logical pixels, top left).
    free: Option<(f64, f64)>,
    /// Where the drag started from, and where the mouse pointer was then.
    from: Option<(f64, f64)>,
    pointer: Option<(f64, f64)>,
    /// The flight into a corner: when it began, from where, to where.
    snap: Option<(Instant, (f64, f64), (f64, f64))>,
    /// A new tab page that should open the companion panel once it has loaded.
    open_panel: Option<u32>,
    /// Since when nobody could see it (pal_idle).
    away: Option<Instant>,
}

/// How long it may stay made while nobody can see it.
const AWAY: Duration = Duration::from_secs(60);

/// How long the pull into a corner takes, in seconds.
const SNAP: f64 = 0.42;

/// Past the target a little and back, like a magnet catching it.
fn magnet(p: f64) -> f64 {
    let (p, back) = (p.clamp(0.0, 1.0) - 1.0, 1.70158);
    1.0 + (back + 1.0) * p * p * p + back * p * p
}

/// The corner nearest to the middle of the companion: (left, top).
fn nearest_corner(at: (f64, f64), size: (f64, f64), area: (f64, f64, f64, f64)) -> (bool, bool) {
    let (x, y, w, h) = area;
    (at.0 + size.0 / 2.0 < x + w / 2.0, at.1 + size.1 / 2.0 < y + h / 2.0)
}

/// The top left of a view of `size` sitting in a corner of the page.
fn corner(left: bool, top: bool, size: (f64, f64), area: (f64, f64, f64, f64)) -> (f64, f64) {
    let ((x, y, w, h), (pw, ph)) = (area, size);
    (if left { x + GAP } else { x + w - pw - GAP }, if top { y + GAP } else { y + h - ph - GAP })
}

/// Kept on the page.
fn inside(at: (f64, f64), size: (f64, f64), area: (f64, f64, f64, f64)) -> (f64, f64) {
    let (x, y, w, h) = area;
    (at.0.clamp(x, (x + w - size.0).max(x)), at.1.clamp(y, (y + h - size.1).max(y)))
}

/// Opens the companion panel on a new tab page, waiting a moment for the page to be ready.
const SHOW_PANEL: &str = "(function go(n){if(window.companion&&companion.show)companion.show();else if(n<25)setTimeout(function(){go(n+1)},200)})(0)";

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
        // Switched off in Settings: its page and its process go away, they are not just hidden.
        if (!self.settings.b("companion_overlay") || !self.settings.b("newtab_companion")) && self.pal.view.is_some() {
            self.drop_pal();
        }
        if site.is_some() && self.pal.view.is_none() {
            if let Ok(v) = self.ui_view("https://thoren.pal/", rect(0.0, 0.0, SMALL, SMALL), Ev::Pal, (30, 34, 48, 255)) {
                let _ = v.set_visible(false);
                // It is a small page: the engine may keep it lean.
                unsafe {
                    if let Ok(w19) = v.webview().cast::<ICoreWebView2_19>() {
                        let _ = w19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
                    }
                }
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

    /// Its page and its process go away, they are not just hidden.
    fn drop_pal(&mut self) {
        self.pal.view = None;
        self.pal.ready = false;
        self.pal.shaped = false;
        self.pal.host.clear();
        self.pal.away = None;
    }

    /// Called about once a second. A companion nobody can see (the page in front is not one it
    /// goes to, it is snoozed, or the window is minimized) is taken away after a minute and made
    /// again when it is needed, so it does not sit in memory for nothing.
    pub(crate) fn pal_idle(&mut self) {
        if self.pal.view.is_none() {
            self.pal.away = None;
            return;
        }
        let seen = self.pal_site().is_some() && !self.window.is_minimized();
        if seen || self.pal.snap.is_some() || self.pal.from.is_some() {
            self.pal.away = None;
        } else if self.pal.away.get_or_insert_with(Instant::now).elapsed() > AWAY {
            self.drop_pal();
        }
    }

    /// Where the mouse pointer is on the screen, in logical pixels.
    fn pointer(&self) -> Option<(f64, f64)> {
        let mut at = windows::Win32::Foundation::POINT::default();
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at).ok()? };
        let scale = self.window.scale_factor();
        Some((at.x as f64 / scale, at.y as f64 / scale))
    }

    /// The corner it lives in: (left, top).
    fn pal_corner(&self) -> (bool, bool) {
        (self.settings.b("companion_overlay_left"), self.settings.b("companion_overlay_top"))
    }

    /// Whether it is flying to a corner right now (the main loop then steps it).
    pub(crate) fn pal_flying(&self) -> bool {
        self.pal.snap.is_some()
    }

    pub(crate) fn step_pal(&mut self) {
        let Some((start, from, to)) = self.pal.snap else { return };
        let p = start.elapsed().as_secs_f64() / SNAP;
        if p >= 1.0 {
            self.pal.snap = None;
            self.pal.free = None;
            self.layout_pal();
            if let Some(v) = &self.pal.view {
                let _ = v.evaluate_script("window.palSnapped && palSnapped()");
            }
            return;
        }
        let e = magnet(p);
        self.pal.free = Some((from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e));
        self.layout_pal();
    }

    /// Puts it in its corner of the page (or where you are dragging it), cut to its outline.
    pub(crate) fn layout_pal(&self) {
        let Some(v) = &self.pal.view else { return };
        let show = self.pal.shaped && self.pal_site().is_some() && !self.pal_covered();
        if show {
            let area = self.content_area();
            let (pw, ph) = self.pal.size;
            let (left, top) = self.pal_corner();
            let (px, py) = match self.pal.free {
                Some(at) => inside(at, self.pal.size, area),
                None => corner(left, top, self.pal.size, area),
            };
            let _ = v.set_bounds(rect(px, py, pw, ph));
            cut_to_shape(v, &self.pal.pieces, self.pal.card);
            bring_to_front(v);
        }
        let _ = v.set_visible(show);
    }

    /// A panel or menu of the browser is open: it would be hidden behind the companion.
    fn pal_covered(&self) -> bool {
        !matches!(self.mode, Mode::None | Mode::Tip | Mode::LinkTip | Mode::Notice)
    }

    /// A click on the page lifts the page's view above everything; put the companion back on top.
    pub(crate) fn raise_pal(&self) {
        if let Some(v) = &self.pal.view {
            if self.pal.shaped && self.pal_site().is_some() && !self.pal_covered() {
                bring_to_front(v);
            }
        }
    }

    /// You clicked somewhere else: its card closes.
    pub(crate) fn pal_away(&self) {
        if let (Some(v), Some(_)) = (&self.pal.view, self.pal.card) {
            let _ = v.evaluate_script("window.palAway && palAway()");
        }
    }

    /// The window came to the front or left it: it only makes sounds when the browser is in front.
    pub(crate) fn pal_focus(&self, on: bool) {
        if let Some(v) = &self.pal.view {
            let _ = v.evaluate_script(&format!("window.palFocus && palFocus({on})"));
        }
    }

    /// Lets the page play its talking sound without being clicked first.
    fn pal_unlock(&self) {
        let Some(v) = &self.pal.view else { return };
        let args = json!({"expression": "window.palUnlock && palUnlock()", "userGesture": true}).to_string();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            let _ = v.webview().CallDevToolsProtocolMethod(&HSTRING::from("Runtime.evaluate"), &HSTRING::from(args), &done);
        }
    }

    /// "Open the companion": the new tab page you already have, or a new one, on the panel.
    fn open_companion(&mut self) {
        match self.tabs.iter().find(|t| !t.private && t.url.starts_with(NEWTAB)).map(|t| t.id) {
            Some(id) => {
                self.select(id);
                self.tab_script(id, SHOW_PANEL);
            }
            None => {
                self.open_tab(NEWTAB, false);
                let id = self.active;
                self.pal.open_panel = Some(id);
                self.tab_script(id, SHOW_PANEL);
            }
        }
    }

    pub(crate) fn pal_page_loaded(&mut self, id: u32) {
        if self.pal.open_panel == Some(id) {
            self.pal.open_panel = None;
            self.tab_script(id, SHOW_PANEL);
        }
    }

    /// Tells it the site in front and how much Thoren blocked there.
    pub(crate) fn pal_tell(&self) {
        let Some(v) = &self.pal.view else { return };
        if !self.pal.ready || self.pal.host.is_empty() {
            return;
        }
        let blocked = self.active_tab().map(|t| t.stats.blocked.load(Ordering::Relaxed)).unwrap_or(0);
        let (left, top) = self.pal_corner();
        let s = json!({"host": self.pal.host, "blocked": blocked, "fs": self.settings.b("companion_overlay_fs"), "left": left, "top": top, "active": self.window.is_focused()});
        let _ = v.evaluate_script(&format!("window.palSite && palSite({s})"));
    }

    pub(crate) fn on_pal(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        match v["cmd"].as_str().unwrap_or("") {
            "pal-ready" => {
                self.pal.ready = true;
                self.pal_unlock();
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
            "pal-open" => self.open_companion(),
            // Fed, bathed or muted from the card.
            "companion-save" if !family::window_is_kid() => {
                crate::store::save_companion(v["data"].as_str().unwrap_or(""));
            }
            // Dragged: it follows the pointer, by how far the pointer moved on the screen.
            "pal-grab" => {
                let (left, top) = self.pal_corner();
                let at = self.pal.free.unwrap_or_else(|| corner(left, top, self.pal.size, self.content_area()));
                (self.pal.snap, self.pal.from, self.pal.free) = (None, Some(at), Some(at));
                self.pal.pointer = self.pointer();
            }
            "pal-drag" => {
                let (Some(from), Some(began), Some(now)) = (self.pal.from, self.pal.pointer, self.pointer()) else { return };
                let moved = (now.0 - began.0, now.1 - began.1);
                // A screen test has no real mouse to move, so it says how far itself.
                #[cfg(debug_assertions)]
                let moved = if std::env::var_os("THOREN_PAL_SCRIPTED").is_some() { (v["dx"].as_f64().unwrap_or(0.0), v["dy"].as_f64().unwrap_or(0.0)) } else { moved };
                self.pal.free = Some(inside((from.0 + moved.0, from.1 + moved.1), self.pal.size, self.content_area()));
                self.layout_pal();
            }
            // Let go: the nearest corner pulls it in, and that corner is remembered.
            "pal-drop" => {
                self.pal.from = None;
                let Some(at) = self.pal.free else { return };
                let area = self.content_area();
                let (left, top) = nearest_corner(at, self.pal.size, area);
                if left != self.settings.b("companion_overlay_left") {
                    self.change_setting("companion_overlay_left", &json!(left));
                }
                if top != self.settings.b("companion_overlay_top") {
                    self.change_setting("companion_overlay_top", &json!(top));
                }
                self.pal.snap = Some((Instant::now(), at, corner(left, top, self.pal.size, area)));
                self.pal_tell();
                self.layout_pal();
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
    use super::{corner, hidden_sites, inside, ints, magnet, nearest_corner};
    use serde_json::json;

    #[test]
    fn hidden_site_list_skips_blanks() {
        assert_eq!(hidden_sites(" a.com, ,b.org,").collect::<Vec<_>>(), vec!["a.com", "b.org"]);
        assert_eq!(hidden_sites("").count(), 0);
    }

    #[test]
    fn let_go_it_is_pulled_into_the_nearest_corner() {
        let area = (0.0, 100.0, 1000.0, 700.0);
        let size = (110.0, 110.0);
        assert_eq!(nearest_corner((100.0, 150.0), size, area), (true, true));
        assert_eq!(nearest_corner((800.0, 150.0), size, area), (false, true));
        assert_eq!(nearest_corner((100.0, 600.0), size, area), (true, false));
        assert_eq!(nearest_corner((500.0, 500.0), size, area), (false, false));
        assert_eq!(corner(true, true, size, area), (10.0, 110.0));
        assert_eq!(corner(false, false, size, area), (880.0, 680.0));
        // Never dragged off the page.
        assert_eq!(inside((-50.0, 5000.0), size, area), (0.0, 690.0));
        // It starts where it is, goes past the corner a little and settles on it.
        assert!(magnet(0.0).abs() < 1e-9 && (magnet(1.0) - 1.0).abs() < 1e-9 && magnet(0.7) > 1.0);
    }

    #[test]
    fn outline_numbers_are_whole_and_limited() {
        assert_eq!(ints(&json!([1.4, 2.6, "x", 99999]), 10), vec![1, 3, 0, 10_000]);
        assert_eq!(ints(&json!([1, 2, 3]), 2), vec![1, 2]);
        assert!(ints(&json!("nope"), 4).is_empty());
    }
}
