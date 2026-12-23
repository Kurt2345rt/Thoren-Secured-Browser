//! The gaming sidebar: a slim strip of icons, and next to it one panel at a time. A panel is
//! either drawn by the sidebar page (limiters, tabs, cleaner...) or is a messaging or social site
//! in a view of its own, with the same protections as a tab, so the page in front is never left.
//!
//! In multitask mode the page makes room for an open panel and both stay in use. In overlay mode
//! the panel floats over the page and closes when you go back to the page.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use thoren_engine::{WebView};

use crate::{bring_to_front, history, item, item_x, pages, rect, sep, shields, store, wallpaper, windows_host, App, Ev, Tab};

/// id, name, address
const APPS: &[(&str, &str, &str)] = &[
    ("messenger", "Messenger", "https://www.facebook.com/messages/"),
    ("whatsapp", "WhatsApp", "https://web.whatsapp.com/"),
    ("discord", "Discord", "https://discord.com/app"),
    ("telegram", "Telegram", "https://web.telegram.org/"),
    ("facebook", "Facebook", "https://www.facebook.com/"),
    ("instagram", "Instagram", "https://www.instagram.com/"),
    ("x", "X", "https://x.com/"),
    ("twitch", "Twitch", "https://www.twitch.tv/"),
    ("youtube", "YouTube", "https://www.youtube.com/"),
    ("spotify", "Spotify", "https://open.spotify.com/"),
    ("tiktok", "TikTok", "https://www.tiktok.com/"),
    ("reddit", "Reddit", "https://www.reddit.com/"),
    ("steam", "Steam", "https://store.steampowered.com/"),
];
/// Panels the sidebar page draws itself.
const PANELS: &[&str] = &["home", "control", "tabs", "cleaner", "themes", "notes", "ambient", "keys", "setup"];
/// The panels of the sidebar when it is on without gaming mode: the rest are about games.
const PLAIN_PANELS: &[&str] = &["home", "tabs", "cleaner", "notes", "setup"];
/// The settings the sidebar may change.
const KEYS: &[&str] = &["gx_perf", "gx_perf_fps", "gx_perf_res", "gx_auto_tune", "gx_cpu_on", "gx_cpu", "gx_ram_on", "gx_ram", "gx_net_on", "gx_net_down", "gx_net_up", "gx_only_away", "gx_auto", "gx_mute", "gx_background", "gx_apps", "gx_mode", "gx_apps_place", "gx_icon_size", "gx_tab_cap", "gx_keys", "gx_keys_sound", "gx_keys_volume", "gx_clicks", "gx_boost"];
/// The typing sounds offered in the sidebar (the same as on the Settings page).
const SOUNDS: &[(&str, &str)] = &[("soft", "Soft"), ("clicky", "Clicky"), ("thock", "Thock"), ("blue", "Blue switch"), ("typewriter", "Typewriter"), ("bubble", "Bubble"), ("wood", "Wood"), ("arcade", "Arcade"), ("cream", "Cream"), ("linear", "Linear"), ("glass", "Glass"), ("marble", "Marble"), ("droplet", "Droplet"), ("kalimba", "Kalimba"), ("bamboo", "Bamboo")];
/// Width of the icon strip, height of a panel's title row, and the edge that resizes an app panel.
const RAIL: f64 = 48.0;
/// The same as a wide list with names.
const WIDE: f64 = 212.0;
const FLOAT: f64 = 62.0;
/// The floating card opened wide: the list with names, with the same room around it.
const FLOAT_WIDE: f64 = WIDE + 16.0;
/// How long the sidebar takes to slide from one width to another, in seconds.
const RAIL_SLIDE: f64 = 0.26;
/// What stays visible of a hidden strip.
const TUCK: f64 = 6.0;
const HEADER: f64 = 44.0;
const HANDLE: f64 = 5.0;
/// Apps are drawn a little smaller, so their desktop layouts fit a narrow panel.
const APP_ZOOM: f64 = 0.8;
const NOTES_MAX: usize = 100_000;

#[derive(Default)]
pub(super) struct Side {
    view: Option<WebView>,
    /// Where the sidebar is heading and where it is: 0 hidden, 1 the icon strip alone, 2 the strip
    /// with a panel.
    to: f64,
    at: f64,
    /// A panel is open, and which one (kept after closing, to open it again).
    pub open: bool,
    pub(super) panel: String,
    /// Apps opened so far. They keep running when their panel is closed.
    pub apps: Vec<(String, Tab)>,
    /// The last unread number each app showed, and when.
    unread: HashMap<u32, (u32, Instant)>,
    /// An app has the keyboard.
    in_app: bool,
    pub mute_all: bool,
    was_on: bool,
    /// Auto-hide: the pointer is on the strip, so it should be out.
    peek: bool,
    /// How far the strip is tucked away (0 fully out, 1 only its edge), and the slide in progress.
    hidden: f64,
    slide: Option<(Instant, f64, f64)>,
    /// Switching tabs from the sidebar gives the tab the keyboard; that must not close the panel.
    hold: Option<Instant>,
}

fn app_of(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    APPS.iter().find(|(a, _, _)| *a == id).copied()
}

/// A website the user added is named by this followed by its address.
const OWN: &str = "site:";

/// Whether a panel is a website rather than one the sidebar draws.
fn is_app(id: &str) -> bool {
    id.starts_with(OWN) || app_of(id).is_some()
}

/// Chat sites put the number of unread messages in front of their title: "(3) WhatsApp".
fn unread_in(title: &str) -> u32 {
    title.strip_prefix('(').and_then(|rest| rest.split_once(')')).and_then(|(n, _)| n.trim_end_matches('+').parse().ok()).unwrap_or(0)
}

/// Whether `id` is in a comma separated list of apps.
fn listed(list: &str, id: &str) -> bool {
    list.split(',').any(|a| a == id)
}

/// Bytes in a folder, not following links out of it.
fn folder_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => folder_size(&e.path()),
            Ok(m) if m.is_file() => m.len(),
            _ => 0,
        })
        .sum()
}

fn cache_folders() -> [PathBuf; 3] {
    let profile = store::browser_dir().join("Profile").join("EBWebView").join("Default");
    [profile.join("Cache"), profile.join("Code Cache"), profile.join("Service Worker").join("CacheStorage")]
}

/// The old single note, kept as the first of the list when the list is first made.
fn old_notes_file() -> PathBuf {
    store::browser_dir().join("notes.txt")
}

fn notes_file() -> PathBuf {
    store::browser_dir().join("notes.json")
}

/// Most notes kept, and the most all of them may hold together.
const NOTES_COUNT: usize = 200;
const NOTES_TOTAL: usize = 1_000_000;

/// The notes a panel sent, cleaned: only ids, texts and times, within the limits. None if it is not a list.
fn clean_notes(list: &str, current: u64) -> Option<Value> {
    let Value::Array(items) = serde_json::from_str::<Value>(list).ok()? else { return None };
    let mut total = 0usize;
    let mut kept: Vec<Value> = Vec::new();
    for v in items.iter().take(NOTES_COUNT) {
        let (Some(id), Some(text)) = (v.get("id").and_then(Value::as_u64), v.get("text").and_then(Value::as_str)) else { continue };
        let length = text.chars().count();
        if length > NOTES_MAX || kept.iter().any(|k| k["id"] == id) {
            continue;
        }
        total += length;
        if total > NOTES_TOTAL {
            break;
        }
        kept.push(json!({"id": id, "text": text, "at": v.get("at").and_then(Value::as_u64).unwrap_or(0)}));
    }
    let current = if kept.iter().any(|k| k["id"] == current) { current } else { kept.first().and_then(|k| k["id"].as_u64()).unwrap_or(0) };
    Some(json!({"notes": kept, "current": current}))
}

/// The saved notes. The single note of the earlier versions becomes the first one.
fn load_notes() -> Value {
    if let Some(v) = std::fs::read_to_string(notes_file()).ok().and_then(|raw| serde_json::from_str::<Value>(&raw).ok()).filter(|v| v["notes"].is_array()) {
        return v;
    }
    let old = std::fs::read_to_string(old_notes_file()).unwrap_or_default();
    if old.trim().is_empty() {
        json!({"notes": [], "current": 0})
    } else {
        json!({"notes": [{"id": 1, "text": old, "at": 0}], "current": 1})
    }
}

impl App {
    // ------------------------------------------------------------------ size and movement

    /// Whether a panel may be opened now: apps always, the panels about games only in gaming mode.
    fn panel_ok(&self, name: &str) -> bool {
        self.find_app(name).is_some() || (PANELS.contains(&name) && (self.gaming_on() || PLAIN_PANELS.contains(&name)))
    }

    fn floating(&self) -> bool {
        self.settings.s("gx_mode") == "overlay"
    }

    /// (id, name, address) of a website on the strip: one of ours or one the user added.
    fn find_app(&self, id: &str) -> Option<(String, String, String)> {
        match id.strip_prefix(OWN) {
            Some(url) => self.settings.side_sites.iter().find(|s| s.url == url).map(|s| (id.to_string(), s.title.clone(), s.url.clone())),
            None => app_of(id).filter(|_| listed(self.settings.s("gx_apps"), id)).map(|(id, name, url)| (id.to_string(), name.to_string(), url.to_string())),
        }
    }

    /// How wide the strip is for the style picked.
    fn rail_full(&self) -> f64 {
        match self.settings.s("side_style") {
            "labels" => 76.0,
            "names" | "grid" => WIDE,
            "float" => if self.settings.b("side_float_wide") { FLOAT_WIDE } else { FLOAT },
            _ => RAIL,
        }
    }

    /// How wide the strip is. While it slides, pages are already where they will end up.
    pub(crate) fn rail_w(&self) -> f64 {
        self.rail_full()
    }

    /// Another style was picked: the strip slides to its new width from `from`. The slide is drawn
    /// by the sidebar's own page, as smoothly as the screen can show it; Windows moves the views
    /// only once, to a sidebar view wide enough for both widths until the slide is over.
    pub(crate) fn slide_rail(&mut self, from: f64) {
        let to = self.rail_full();
        // Not with a panel open, between the floating card and a flat strip, while the strip is
        // tucked away, or while the whole sidebar is still coming in or going out.
        let floating = self.settings.s("side_style") == "float";
        let was_floating = from == FLOAT || from == FLOAT_WIDE;
        let plain = !self.gx.side.open && self.gx.side_anim.is_none() && floating == was_floating && !(self.tucked() && self.gx.side.hidden > 0.0);
        if !self.settings.b("animations") || !self.side_shown() || !plain || (to - from).abs() <= 1.0 {
            return;
        }
        self.gx.rail_slides += 1;
        self.gx.rail_anim = Some((Instant::now(), from));
        // The new tab page is moved and resized once; its content glides there with the strip.
        // On the right the page's left edge stays where it is.
        let moved = if self.side_right() { 0.0 } else { (to - from) * self.window.scale_factor() };
        if let Some(t) = self.active_tab().filter(|t| t.view.is_home()) {
            let _ = t.view.evaluate_script(&format!("window.__ntGlide && __ntGlide({moved},{})", RAIL_SLIDE * 1000.0));
        }
        self.layout();
        self.push_side();
    }

    pub(crate) fn step_rail(&mut self) {
        let Some((since, _)) = self.gx.rail_anim else { return };
        // A little longer than the slide, so the view narrows only after the page has finished.
        if since.elapsed().as_secs_f64() >= RAIL_SLIDE + 0.09 {
            self.gx.rail_anim = None;
            self.layout();
            self.page_sizes.home_moved();
        }
    }

    fn panel_w(&self) -> f64 {
        let w = self.size().0;
        if is_app(&self.gx.side.panel) {
            (self.settings.n("gx_panel_width") as f64).min(w - self.rail_w() - 200.0).max(300.0)
        } else if w < 1000.0 {
            264.0
        } else {
            292.0
        }
    }

    fn side_shown(&self) -> bool {
        !self.fullscreen && (self.gx.side.to > 0.0 || self.gx.side.at > 0.001)
    }

    /// Auto-hide is on and no panel is open: the strip waits at the edge and slides out when the
    /// pointer reaches it, moving the page over.
    fn tucked(&self) -> bool {
        self.settings.b("gx_autohide") && !self.gx.side.open && (self.gx.side.at - 1.0).abs() < 0.001
    }

    /// How wide the sidebar is right now (or will leave pages the most room, while resting() asks).
    fn side_width(&self) -> f64 {
        if self.tucked() {
            return self.rail_w() - (self.rail_w() - TUCK) * self.hidden_now();
        }
        self.side_width_at(self.at_now())
    }

    /// Where the sidebar is in its slide in or out, or a panel's opening or closing.
    fn at_now(&self) -> f64 {
        match self.gx.side_anim {
            Some((_, from, to)) if self.at_rest.get() => from.min(to),
            _ => self.gx.side.at,
        }
    }

    /// How far the strip is tucked away.
    fn hidden_now(&self) -> f64 {
        match self.gx.side.slide {
            // The more of it is tucked away, the more room pages have.
            Some((_, from, to)) if self.at_rest.get() => from.max(to),
            _ => self.gx.side.hidden,
        }
    }

    /// The strip is sliding out from the edge or back.
    pub(crate) fn strip_sliding(&self) -> bool {
        self.gx.side.slide.is_some()
    }

    /// How wide the sidebar is at a point of its slide: 1 is the strip, 2 the strip and a panel.
    fn side_width_at(&self, at: f64) -> f64 {
        let width = self.rail_w() * at.min(1.0) + self.panel_w() * (at - 1.0).max(0.0);
        // In a narrow window a docked panel steps aside while the right-hand panel is open.
        let crowded = !self.floating() && self.drawer_shown() && self.size().0 - self.rail_w() - self.panel_w() - self.drawer_w() < 360.0;
        if crowded { width.min(self.rail_w()) } else { width }
    }

    /// How far the page starts from the left edge: a floating panel does not move it past the icon
    /// strip.
    pub(crate) fn left_w(&self) -> f64 {
        if self.side_right() { 0.0 } else { self.taken_w() }
    }

    /// The sidebar is on the right edge of the window rather than the left.
    pub(crate) fn side_right(&self) -> bool {
        self.settings.b("side_right")
    }

    /// How far the pages stop short of the right edge because of the sidebar.
    pub(crate) fn right_w(&self) -> f64 {
        if self.side_right() { self.taken_w() } else { 0.0 }
    }

    /// The room the sidebar takes from the pages, whichever edge it is on.
    fn taken_w(&self) -> f64 {
        if !self.side_shown() {
            0.0
        } else if self.tucked() {
            self.side_width()
        } else if self.floating() {
            self.side_width().min(self.rail_w())
        } else {
            self.side_width()
        }
    }

    /// A sidebar that is switched off lets go of its page, and with it a process and its memory.
    pub(crate) fn release_side(&mut self) {
        let s = &self.gx.side;
        if s.view.is_some() && s.to == 0.0 && s.at == 0.0 && self.gx.side_anim.is_none() && s.apps.is_empty() {
            self.gx.side.view = None;
        }
    }

    pub(crate) fn side_view(&self) -> Option<&thoren_engine::WebView> {
        self.gx.side.view.as_ref()
    }

    fn ensure_side(&mut self) {
        if self.gx.side.view.is_some() {
            return;
        }
        let (w, h) = self.size();
        // Clear behind, so what is under the view shows where the strip does not reach as it slides.
        let (r, g, b, _) = self.frame_bg();
        if let Ok(v) = self.ui_view("https://thoren.gaming/", rect(-w, h, 10.0, 10.0), Ev::Side, (r, g, b, 0)) {
            let _ = v.set_visible(false);
            windows_host::watch_focus(&v, self.proxy.clone());
            self.gx.side.view = Some(v);
        }
    }

    /// The sidebar's view, made again, with the old one over it until it has drawn.
    pub(crate) fn remake_side(&mut self, now: std::time::Instant) {
        let Some(old) = self.gx.side.view.take() else { return };
        self.ensure_side();
        if let Some(new) = &self.gx.side.view {
            crate::under(new, &old);
        }
        self.layout_side();
        self.push_side();
        self.retiring.push((crate::Retired::View(old), now));
    }

    /// Slides the sidebar to where the switch and the open panel say it should be.
    pub(super) fn sync_side(&mut self) {
        // Gaming mode went off but the sidebar stays: a panel about games closes.
        if self.gx.side.open && !self.panel_ok(&self.gx.side.panel) {
            self.gx.side.open = false;
        }
        let to = if !self.side_active() { 0.0 } else if self.gx.side.open { 2.0 } else { 1.0 };
        if self.gx.side.to == to {
            return;
        }
        self.gx.side.to = to;
        if to > 0.0 {
            self.ensure_side();
        }
        if self.settings.b("animations") {
            // The slide starts as the toggle animation leaves, so it can be seen.
            let wait = self.gx.splash_ends.map(|t| t.saturating_duration_since(Instant::now()).saturating_sub(Duration::from_millis(260))).unwrap_or_default();
            self.gx.side_anim = Some((Instant::now() + wait, self.gx.side.at, to));
            self.glide_home(300);
        } else {
            self.gx.side_anim = None;
            self.gx.side.at = to;
        }
        self.layout();
        // The slide's clock starts once the pages are ready (winmodes, SETTLE).
        if let Some(anim) = &mut self.gx.side_anim {
            anim.0 = anim.0.max(Instant::now() + crate::winmodes::SETTLE);
        }
        self.push_side();
    }

    pub(crate) fn layout_side(&self) {
        let Some(v) = &self.gx.side.view else { return };
        let shown = self.side_shown();
        let (_, h) = self.size();
        let (e, top, bottom) = (self.edge(), self.page_top(), self.page_bottom());
        let (right, win_w) = (self.side_right(), self.size().0);
        // From the left, past the full-height tab sidebar when there is one.
        let left = e + self.side_room();
        let rail = self.rail_w();
        let w = if shown { self.side_width() } else { 0.0 };
        if shown {
            // Wider than the strip, the panel is uncovered.
            let sliding = self.gx.rail_anim.map_or(0.0, |(_, from)| from);
            let shows = w.max(rail).max(sliding);
            // While the sidebar or a panel slides, its view is wide enough for both ends of the slide
            // and cut to what shows, so its page lays itself out once rather than at every frame.
            let wide = self.gx.side_anim.map_or(shows, |(_, from, to)| shows.max(self.side_width_at(from)).max(self.side_width_at(to)));
            // Narrower than the strip, it hangs out past its own edge of the window.
            let x = if right { win_w - e + (rail - w).max(0.0) - wide } else { left - (rail - w).max(0.0) };
            let tall = h - 2.0 * e - top - bottom;
            let scale = self.window.scale_factor();
            // Cut before it grows, and uncut after it shrinks: never all of it for a frame.
            if wide > shows + 0.5 {
                crate::clip_view(v, if right { wide - shows } else { 0.0 }, shows, tall, 0.0, scale);
                let _ = v.set_bounds(rect(x, e + top, wide, tall));
            } else {
                let _ = v.set_bounds(rect(x, e + top, wide, tall));
                crate::round_corners(v, wide, tall, 0.0, scale);
            }
        }
        let _ = v.set_visible(shown);
        if shown {
            bring_to_front(v);
        }
        // The open app covers its panel, below the title row.
        for (id, t) in &self.gx.side.apps {
            let width = w - rail - HANDLE;
            let show = shown && self.gx.side.open && self.gx.side.panel == *id && self.gx.side.at >= 1.999 && width > 100.0;
            if show {
                let x = if right { win_w - e - w + HANDLE } else { left + rail };
                let _ = t.view.set_bounds(rect(x, e + top + HEADER, width, h - 2.0 * e - top - bottom - HEADER));
            }
            let _ = t.view.set_visible(show);
            if show {
                if let Some(view) = t.view.get() {
                    bring_to_front(view);
                }
            }
        }
        // A menu or card that is open stays above the strip, also while the strip slides.
        if shown && self.mode != crate::Mode::None {
            if let Some(o) = &self.overlay {
                bring_to_front(o);
            }
        }
    }

    pub(crate) fn step_side(&mut self) {
        let Some((start, from, to)) = self.gx.side_anim else { return };
        let p = (crate::winmodes::since(start).as_secs_f64() / 0.3).min(1.0);
        let ease = crate::winmodes::ease(p);
        self.gx.side.at = from + (to - from) * ease;
        if p >= 1.0 {
            self.gx.side_anim = None;
            self.gx.side.at = to;
            self.glide_home(180);
            self.layout();
        } else if p > 0.0 {
            self.move_pages();
            self.layout_column();
            self.layout_side();
            self.raise_column();
        }
    }

    /// Auto-hide: starts the strip sliding when it should be somewhere else. Asked on every turn
    /// of the event loop; true while it is moving.
    pub(crate) fn tuck(&mut self) -> bool {
        if !self.tucked() {
            self.gx.side.hidden = 0.0;
            self.gx.side.slide = None;
            return false;
        }
        // The strip also stays out while its own right-click menu is open.
        let to = if self.gx.side.peek || self.popup == "sidemenu" { 0.0 } else { 1.0 };
        if self.gx.side.slide.map_or(self.gx.side.hidden, |(_, _, to)| to) != to {
            if self.settings.b("animations") {
                self.gx.side.slide = Some((Instant::now(), self.gx.side.hidden, to));
                self.glide_home(220);
                // Pages are sized for the slide first; its clock starts once they are.
                self.move_pages();
                if let Some(slide) = &mut self.gx.side.slide {
                    slide.0 = Instant::now() + crate::winmodes::SETTLE;
                }
            } else {
                self.gx.side.slide = None;
                self.gx.side.hidden = to;
                self.layout();
            }
            self.push_side();
        }
        self.gx.side.slide.is_some()
    }

    pub(crate) fn step_tuck(&mut self) {
        let Some((start, from, to)) = self.gx.side.slide else { return };
        let p = (crate::winmodes::since(start).as_secs_f64() / 0.22).min(1.0);
        self.gx.side.hidden = from + (to - from) * crate::winmodes::ease(p);
        if p >= 1.0 {
            self.gx.side.slide = None;
            self.gx.side.hidden = to;
            self.glide_home(180);
            self.layout();
        } else {
            self.move_pages();
            self.layout_column();
            self.layout_side();
            self.raise_column();
        }
    }

    // ------------------------------------------------------------------ opening and closing

    /// Called when gaming mode goes on or off.
    pub(super) fn side_switched(&mut self, on: bool) {
        if on == self.gx.side.was_on {
            return;
        }
        self.gx.side.was_on = on;
        if on {
            // Sites added before icons were kept, or while their site was out of reach.
            self.grab_missing_icons();
            // A docked panel comes back where it was left.
            let last = self.settings.s("gx_panel").to_string();
            if !self.floating() && !last.is_empty() && (self.panel_ok(&last) || is_app(&last)) {
                self.gx.side.panel = last;
                self.gx.side.open = true;
            }
        } else {
            let apps: Vec<Tab> = self.gx.side.apps.drain(..).map(|(_, t)| t).collect();
            for t in apps {
                self.nav.tabs.forget(t.id);
                self.retire(t);
            }
            self.gx.side.open = false;
            self.gx.side.in_app = false;
            self.gx.side.mute_all = false;
            self.gx.side.peek = false;
            self.gx.side.unread.clear();
        }
    }

    fn remember_panel(&mut self) {
        let keep = if self.gx.side.open { self.gx.side.panel.clone() } else { String::new() };
        let keep = if is_app(&keep) || keep == "setup" { String::new() } else { keep };
        if self.settings.s("gx_panel") != keep && self.settings.set_any("gx_panel", &json!(keep)) {
            self.settings.save();
        }
    }

    /// After a panel opened, closed or changed.
    fn panel_changed(&mut self) {
        self.remember_panel();
        self.sync_side();
        self.layout();
        self.apply_gaming();
        self.push_state();
        self.push_side();
    }

    pub(crate) fn side_panel_open(&self) -> bool {
        self.side_active() && self.gx.side.open
    }

    /// Opens a panel, or closes it when it is the one already open.
    pub(super) fn open_panel(&mut self, name: &str) {
        let app = self.find_app(name);
        if !self.side_active() || !self.panel_ok(name) {
            return;
        }
        if self.gx.side.open && self.gx.side.panel == name {
            self.close_panel();
            return;
        }
        self.gx.side.panel = name.to_string();
        self.gx.side.open = true;
        self.gx.side.in_app = false;
        if let Some((id, _, url)) = app {
            if !self.gx.side.apps.iter().any(|(a, _)| *a == id) {
                let page = crate::take_tab_id();
                let private = self.private_window;
                let (w, h) = self.size();
                if let Some(t) = self.build_page(page, &url, private, rect(-w, h, 10.0, 10.0), APP_ZOOM, None) {
                    if id.starts_with(OWN) {
                        if let Some(view) = t.view.get() {
                            self.watch_app_icon(view, &url);
                        }
                    }
                    self.gx.side.apps.push((id, t));
                }
            }
        }
        if name == "cleaner" {
            self.measure_cache();
        }
        self.panel_changed();
        if let Some((_, t)) = self.gx.side.apps.iter().find(|(a, _)| *a == name) {
            let _ = t.view.focus();
        }
    }

    fn close_panel(&mut self) {
        if !self.gx.side.open {
            return;
        }
        let typing = self.gx.side.in_app;
        self.gx.side.open = false;
        self.gx.side.in_app = false;
        self.panel_changed();
        if typing {
            self.focus_content();
        }
    }

    pub(crate) fn toggle_side_panel(&mut self) {
        if self.gx.side.open {
            self.close_panel();
        } else {
            let last = self.gx.side.panel.clone();
            let gone = is_app(&last) && self.find_app(&last).is_none();
            let first = if self.gaming_on() { "control" } else { "tabs" };
            let last = if last.is_empty() || gone || !(is_app(&last) || self.panel_ok(&last)) { first.to_string() } else { last };
            self.open_panel(&last);
        }
    }

    /// Ctrl+W while typing in an app closes its panel, not the tab behind it.
    pub(crate) fn close_focused_panel(&mut self) -> bool {
        let typing = self.gx.side.open && self.gx.side.in_app;
        if typing {
            self.close_panel();
        }
        typing
    }

    /// The keyboard moved to one of the browser's own bars.
    pub(crate) fn left_app(&mut self) {
        self.gx.side.in_app = false;
    }

    /// For the moment after the browser itself moves the keyboard to a page (changing tabs), so that
    /// is not taken for a click on the page.
    pub(crate) fn keep_side_panel(&mut self) {
        self.gx.side.hold = Some(Instant::now());
    }

    pub(crate) fn page_focused(&mut self, id: u32) {
        let app = self.side_app(id).is_some();
        self.gx.side.in_app = app;
        let held = self.gx.side.hold.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if !app && !held && id == self.active && self.floating() {
            self.close_panel();
        }
    }

    // ------------------------------------------------------------------ the apps

    pub(crate) fn side_app(&self, id: u32) -> Option<&Tab> {
        self.gx.side.apps.iter().map(|(_, t)| t).find(|t| t.id == id)
    }

    /// Takes the sidebar's apps away, for a window that is closing.
    pub(crate) fn take_side_apps(&mut self) -> Vec<Tab> {
        std::mem::take(&mut self.gx.side.apps).into_iter().map(|(_, t)| t).collect()
    }

    pub(crate) fn side_apps(&self) -> impl Iterator<Item = &Tab> {
        self.gx.side.apps.iter().map(|(_, t)| t)
    }

    /// An app went to another page.
    pub(crate) fn side_app_changed(&mut self, id: u32) {
        let Some((_, t)) = self.gx.side.apps.iter_mut().find(|(_, t)| t.id == id) else { return };
        if let Some(u) = t.view.url() {
            t.url = u;
        }
        t.can_back = t.view.can_go_back().unwrap_or(false);
        self.push_side();
    }

    /// A new title: it may carry the number of unread messages.
    pub(crate) fn side_app_titled(&mut self, id: u32, title: String) {
        let Some((_, t)) = self.gx.side.apps.iter_mut().find(|(_, t)| t.id == id) else { return };
        t.title = title;
        let n = unread_in(&t.title);
        if n > 0 {
            self.gx.side.unread.insert(id, (n, Instant::now()));
        }
        self.side_app_changed(id);
    }

    /// Some sites blink between a title with the number and one without it, so a number stays for a
    /// few seconds after it was last seen.
    fn unread_of(&self, t: &Tab) -> u32 {
        let seen = self.gx.side.unread.get(&t.id).filter(|(_, at)| at.elapsed() < Duration::from_secs(5)).map(|(n, _)| *n);
        Some(unread_in(&t.title)).filter(|n| *n > 0).or(seen).unwrap_or(0)
    }

    fn toggle_app_mute(&mut self, id: &str) {
        if let Some((_, t)) = self.gx.side.apps.iter_mut().find(|(a, _)| a == id) {
            t.muted = !t.muted;
            self.apply_gaming();
            self.push_side();
        }
    }

    /// Stops an app altogether: its sound and notifications end with it.
    pub(crate) fn unload_app(&mut self, id: u32) {
        let Some(i) = self.gx.side.apps.iter().position(|(_, t)| t.id == id) else { return };
        let (name, t) = self.gx.side.apps.remove(i);
        self.gx.side.unread.remove(&id);
        self.nav.tabs.forget(id);
        self.retire(t);
        if self.gx.side.panel == name {
            self.close_panel();
        }
        self.push_side();
    }

    fn open_app(&self) -> Option<&Tab> {
        self.gx.side.apps.iter().find(|(a, _)| *a == self.gx.side.panel).map(|(_, t)| t)
    }

    // ------------------------------------------------------------------ the user's own websites

    /// Adds one and tells the sidebar's add box how it went. Only while gaming mode is on.
    fn add_own_site(&mut self, title: &str, address: &str) {
        if !self.side_active() {
            return;
        }
        let problem = match self.settings.add_side_site(title, address) {
            Ok(()) => {
                self.settings.save();
                if let Some(url) = self.settings.side_sites.last().map(|s| s.url.clone()) {
                    self.icon_for_new_site(&url);
                }
                ""
            }
            Err(why) => why,
        };
        self.push_side();
        self.side_theme(&format!("window.__siteAdded && __siteAdded({})", json!(problem)));
    }

    /// The page in front, if it is one that can go on the strip.
    fn page_to_add(&self) -> Option<(String, String)> {
        self.active_tab().filter(|t| store::is_web_url(&t.url) && !pages::is_internal(&t.url)).map(|t| (t.title.clone(), t.url.clone()))
    }

    fn add_current_page(&mut self) {
        if let Some((title, url)) = self.page_to_add() {
            self.add_own_site(&title, &url);
        }
    }

    fn remove_own_site(&mut self, url: &str) {
        if self.side_active() {
            self.settings.remove_side_site(url);
            self.settings.save();
            self.forget_icon(url);
            self.drop_hidden_apps();
            self.push_side();
        }
    }

    // ------------------------------------------------------------------ which apps are on the strip

    /// Puts an app on the strip or takes it off. Only while gaming mode is on.
    pub(crate) fn toggle_side_app(&mut self, id: &str) {
        if !self.side_active() || app_of(id).is_none() {
            return;
        }
        let chosen = self.settings.s("gx_apps");
        // Keeps the order you set: a new app goes last, a removed one just leaves.
        let mut list: Vec<&str> = chosen.split(',').filter(|a| !a.is_empty() && *a != id).collect();
        if !listed(chosen, id) {
            list.push(id);
        }
        let list = list.join(",");
        self.side_choice("gx_apps", &json!(list));
    }

    /// A choice made in the strip's menu: saved and shown at once, without redoing every setting
    /// (which made the open menu and the pages flicker with each tick).
    fn side_choice(&mut self, key: &str, value: &Value) {
        let from = self.rail_w();
        if self.settings.set_any(key, value) {
            if matches!(key, "side_style" | "side_float_wide") {
                self.slide_rail(from);
            }
            self.drop_hidden_apps();
            self.refresh_pages(); // saves, lays out, and lets an open new tab or Settings page follow
            self.push_side();
        }
    }

    /// An app taken off the strip stops too: nothing would be left to close it with.
    pub(crate) fn drop_hidden_apps(&mut self) {
        let gone: Vec<u32> = self.gx.side.apps.iter().filter(|(a, _)| self.find_app(a).is_none()).map(|(_, t)| t.id).collect();
        for id in gone {
            self.unload_app(id);
        }
    }

    /// Right-click on the strip: on an app, what to do with it; anywhere else, which apps to show.
    fn side_menu(&mut self, app: &str, x: f64, y: f64) {
        if !self.side_active() {
            return;
        }
        let chosen = self.settings.s("gx_apps");
        let choices: Vec<Value> = APPS.iter().map(|(id, name, _)| json!({"act": "gx-show", "arg": id, "label": name, "check": listed(chosen, id), "keep": true})).collect();
        let mut items = match self.find_app(app) {
            Some((id, name, _)) => {
                let running = self.gx.side.apps.iter().find(|(a, _)| *a == id).map(|(_, t)| t);
                let mute = if running.is_some_and(|t| t.muted) { "Unmute" } else { "Mute" };
                vec![
                    json!({"head": name}),
                    item("gx-totab", &id, "Open in a tab", ""),
                    item_x("gx-mute", &id, mute, "", false, running.is_none()),
                    item_x("gx-unload", &id, "Close app", "", false, running.is_none()),
                    item("gx-show", &id, "Remove from sidebar", ""),
                    sep(),
                    json!({"label": "Choose apps", "sub": choices}),
                ]
            }
            None => {
                let mut items = vec![item_x("gx-addpage", "", "Add this page to the sidebar", "", false, self.page_to_add().is_none()), sep(), json!({"head": "Show in sidebar"})];
                items.extend(choices);
                items.push(sep());
                items
            }
        };
        let radio = |act: &str, key: &str, choices: &[(&str, &str)]| -> Vec<Value> {
            choices.iter().map(|(value, label)| json!({"act": act, "arg": value, "label": label, "check": self.settings.s(key) == *value, "keep": true, "one": true})).collect()
        };
        items.push(json!({"label": "Icon position", "sub": radio("gx-place", "gx_apps_place", &[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")])}));
        items.push(json!({"label": "Icon size", "sub": radio("gx-size", "gx_icon_size", &[("small", "Small"), ("medium", "Medium"), ("large", "Large")])}));
        items.push(json!({"label": "Panel mode", "sub":radio("gx-mode", "gx_mode", &[("multitask", "Multitask (side by side)"), ("overlay", "Overlay (over the page)")])}));
        if self.gaming_on() {
            items.push(item("settings", "gaming", "Gaming settings", ""));
        }
        items.push(item("gx-hide", "", "Hide sidebar", ""));
        let (e, top) = (self.edge(), self.top_h());
        // Beside the strip of icons, never over it.
        let at = if self.side_right() {
            // Beside the strip on its page side, growing towards the middle of the window.
            let win_w = self.size().0;
            let view_x = win_w - e - self.side_width().max(self.rail_w());
            (view_x + x - 244.0).min(win_w - e - self.rail_w() - 248.0)
        } else {
            e + self.side_room() + x.max(self.rail_w() + 4.0)
        };
        self.show_menu(items, at, e + top + y);
        self.opened("sidemenu");
    }

    /// Panel mode, icon position and icon size. Only while gaming mode is on.
    fn set_side_option(&mut self, key: &str, value: &str) {
        if self.side_active() {
            self.side_choice(key, &json!(value));
        }
    }

    /// A tick in the right-click menu: the choice is made and the menu stays for the next one.
    pub(crate) fn side_menu_tick(&mut self, act: &str, arg: &str) {
        match act {
            "gx-show" => self.toggle_side_app(arg),
            "gx-place" => self.set_side_option("gx_apps_place", arg),
            "gx-size" => self.set_side_option("gx_icon_size", arg),
            "gx-mode" => self.set_side_option("gx_mode", arg),
            _ => {}
        }
    }

    pub(crate) fn side_menu_action(&mut self, act: &str, arg: &str) {
        match act {
            "gx-place" => self.set_side_option("gx_apps_place", arg),
            "gx-size" => self.set_side_option("gx_icon_size", arg),
            "gx-mode" => self.set_side_option("gx_mode", arg),
            "gx-addpage" => self.add_current_page(),
            "gx-hide" => {
                if self.gaming_on() {
                    self.change_setting("gx_side_hidden", &json!(true));
                } else {
                    self.change_setting("side_on", &json!(false));
                }
            }
            "gx-sidebar" => {
                if self.gaming_on() {
                    let hide = !self.settings.b("gx_side_hidden");
                    self.change_setting("gx_side_hidden", &json!(hide));
                } else {
                    let on = !self.settings.b("side_on");
                    self.change_setting("side_on", &json!(on));
                }
            }
            "gx-limits" => {
                if !(self.gx.side.open && self.gx.side.panel == "control") {
                    self.open_panel("control");
                }
            }
            "gx-nocap" if self.gaming_on() => {
                self.change_setting("gx_tab_cap", &json!(false));
                self.push_side();
            }
            _ => self.side_app_action(act, arg),
        }
        // The keyboard goes back to where it was. Giving it to the page would close a floating panel.
        if !self.gx.side.open {
            self.focus_content();
        } else if let Some(t) = self.open_app() {
            let _ = t.view.focus();
        } else if let Some(v) = &self.gx.side.view {
            let _ = v.focus();
        }
    }

    fn side_app_action(&mut self, act: &str, id: &str) {
        // A ticked entry in "Choose apps" is on the strip; an unticked one is only known by id.
        let found = self.find_app(id);
        if act == "gx-show" {
            match (id.strip_prefix(OWN), &found) {
                (Some(url), _) => self.remove_own_site(url),
                _ => self.toggle_side_app(id),
            }
            return;
        }
        let Some((id, _, home)) = found else { return };
        let running = self.gx.side.apps.iter().find(|(a, _)| *a == id).map(|(_, t)| (t.id, t.url.clone()));
        match act {
            "gx-mute" => self.toggle_app_mute(&id),
            "gx-unload" => {
                if let Some((page, _)) = running {
                    self.unload_app(page);
                }
            }
            "gx-totab" => {
                let url = running.map(|(_, url)| url).filter(|u| store::is_web_url(u) && !pages::is_internal(u)).unwrap_or(home);
                self.close_panel();
                self.open_tab(&url, false);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ what the sidebar asks for

    pub(crate) fn side_theme(&self, js: &str) {
        if let Some(v) = &self.gx.side.view {
            let _ = v.evaluate_script(js);
        }
    }

    pub(crate) fn on_side(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = v.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
        match s("cmd").as_str() {
            "ready" => {
                self.request_frames();
                self.push_side();
                self.send_notes();
            }
            "press" => self.dismiss_menu(),
            "peek" => {
                let on = v.get("on").and_then(Value::as_bool).unwrap_or(false);
                // The slide itself starts in `tuck`.
                if self.gx.side.peek != on {
                    self.gx.side.peek = on;
                    self.push_side();
                }
            }
            "menu" => {
                let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                self.side_menu(&s("app"), f("x"), f("y"));
            }
            // The button at the foot of the strip: gaming mode off, or in plain browsing the sidebar itself.
            "off" if !self.gaming_on() => self.change_setting("side_on", &json!(false)),
            "off" | "toggle" => self.toggle_gaming(),
            "panel" => self.open_panel(&s("name")),
            // The arrow at the top: icons only, or with names.
            "wide" if self.settings.s("side_style") == "float" => {
                // The floating dock stays floating: it opens wider, with names, and closes again.
                let open = !self.settings.b("side_float_wide");
                self.side_choice("side_float_wide", &json!(open));
            }
            "wide" => {
                // The arrow goes between the wide and the narrow style last used.
                let (now, other) = (self.settings.s("side_style").to_string(), self.settings.s("side_swap").to_string());
                let wide = |style: &str| matches!(style, "names" | "grid");
                let to = if wide(&other) != wide(&now) { other } else if wide(&now) { "icons".into() } else { "names".into() };
                self.settings.set_any("side_swap", &json!(now));
                self.side_choice("side_style", &json!(to));
            }
            // The Home panel's search box: an address or words, as in the address bar.
            "home-go" => {
                let target = self.suggestion_for(&s("text"));
                if !target.is_empty() {
                    self.open_tab(&target, false);
                }
            }
            "toggle-panel" => self.toggle_side_panel(),
            "close-panel" => self.close_panel(),
            "mode" => {
                let mode = if self.floating() { "multitask" } else { "overlay" };
                self.set_side_option("gx_mode", mode);
                self.remember_panel();
            }
            // Dragging the edge of an app panel; saved when the drag ends.
            "width" => {
                if let Some(w) = v.get("w") {
                    if self.settings.set_any("gx_panel_width", w) {
                        self.layout();
                        self.push_side();
                    }
                }
            }
            "width-done" => self.settings.save(),
            "app-back" => {
                if let Some(t) = self.open_app() {
                    let _ = t.view.go_back();
                }
            }
            "app-reload" => {
                if let Some(t) = self.open_app() {
                    let _ = t.view.reload();
                }
            }
            "app-tab" => {
                if let Some(url) = self.open_app().map(|t| t.url.clone()).filter(|u| store::is_web_url(u) && !pages::is_internal(u)) {
                    self.close_panel();
                    self.open_tab(&url, false);
                }
            }
            "app-unload" => {
                if let Some(page) = self.open_app().map(|t| t.id) {
                    self.unload_app(page);
                }
            }
            "set" => {
                let key = s("key");
                if let (true, Some(value)) = (KEYS.contains(&key.as_str()), v.get("value")) {
                    self.change_setting(&key, value);
                    if key == "gx_background" {
                        self.refresh_pages();
                    }
                    // Choosing a sound or a volume lets you hear it.
                    if key.starts_with("gx_keys") {
                        self.typed(0);
                    } else if key == "gx_clicks" {
                        self.typed(super::keys::CLICK);
                    }
                    self.push_side();
                }
            }
            // A picture from this PC, added to the gaming backgrounds.
            "picture" => match wallpaper::choose() {
                Ok(true) => {
                    let list = self.settings.s("gx_background").to_string();
                    let list = if list.is_empty() { "image".to_string() } else { format!("{list},image") };
                    self.change_setting("gx_background", &json!(list));
                    self.refresh_pages();
                    self.push_side();
                }
                Ok(false) => {}
                Err(e) => {
                    rfd::MessageDialog::new().set_title("Thoren Browser").set_description(e).show();
                }
            },
            "preview" => self.handle_key("newtab"),
            "site-add" => self.add_own_site("", &s("text")),
            "site-add-page" => self.add_current_page(),
            "site-remove" => self.remove_own_site(&s("url")),
            "site-move" => {
                let (url, dir) = (s("url"), v.get("dir").and_then(Value::as_i64).unwrap_or(0));
                if let Some(i) = self.settings.side_sites.iter().position(|x| x.url == url) {
                    let j = i as i64 + dir.signum();
                    if j >= 0 && (j as usize) < self.settings.side_sites.len() {
                        self.settings.side_sites.swap(i, j as usize);
                        self.settings.save();
                        self.push_side();
                    }
                }
            }
            "boost" => {
                let ids: Vec<u32> = self.tabs.iter().map(|t| t.id).collect();
                for id in ids {
                    self.sleep_tab(id);
                }
                self.push_side();
            }
            "sleep" => {
                self.sleep_tab(id);
                self.push_side();
            }
            "select" => self.select(id),
            // Closing the last tab would close the browser; the sidebar never does that.
            "close" if self.tabs.len() > 1 => {
                self.close_tab(id);
                self.push_side();
            }
            "clean" => self.clean(&v),
            "notes" => {
                let current = v.get("current").and_then(Value::as_u64).unwrap_or(0);
                if let Some(clean) = clean_notes(&s("list"), current) {
                    let _ = std::fs::create_dir_all(store::browser_dir());
                    let _ = thoren_core::fileio::write_atomic(&notes_file(), clean.to_string().as_bytes());
                }
            }
            // Closes Thoren, asking first when Settings says to.
            "quit" => self.ask_close(),
            "snapshot" => self.screenshot(),
            "popout" => self.pop_out_video(),
            "arcade" => {
                if self.floating() {
                    self.close_panel();
                }
                self.open_arcade();
            }
            "mute-all" => {
                self.gx.side.mute_all = !self.gx.side.mute_all;
                self.apply_gaming();
                self.push_side();
            }
            // A docked panel stays beside the page that opens.
            "history" => {
                if self.floating() {
                    self.close_panel();
                }
                self.open_history();
            }
            "downloads" => self.set_drawer(Some("downloads".into())),
            "settings" => {
                if self.floating() {
                    self.close_panel();
                }
                self.open_settings("");
            }
            _ => {}
        }
    }

    fn send_notes(&self) {
        self.side_theme(&format!("window.__notes && __notes({})", load_notes()));
    }

    // ------------------------------------------------------------------ the cleaner

    fn measure_cache(&self) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let bytes = cache_folders().iter().map(|d| folder_size(d)).sum();
            let _ = proxy.send_event(Ev::CacheSize(bytes));
        });
    }

    pub(crate) fn cache_size(&self, bytes: u64) {
        self.side_theme(&format!("window.__cache && __cache({bytes})"));
    }

    pub(crate) fn cleaned(&mut self, ok: bool) {
        self.side_theme(&format!("window.__cleaned && __cleaned({ok})"));
        self.measure_cache();
        self.last_state.clear();
        self.push_state();
    }

    /// Removes what was ticked, and only that.
    fn clean(&mut self, v: &Value) {
        let want = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let (cache, cookies) = (want("cache"), want("cookies"));
        // The sites visited, noted before the history goes: their saved data is cleared by name.
        let origins: std::collections::BTreeSet<String> = if cookies {
            history::all()
                .into_iter()
                .map(|v| v.url)
                .chain(self.tabs.iter().map(|t| t.url.clone()))
                .filter_map(|u| url::Url::parse(&u).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| u.origin().ascii_serialization()))
                .collect()
        } else {
            Default::default()
        };
        if want("history") {
            self.clear_recent();
            history::clear();
            self.closed.clear();
            // The other windows forget their recently closed tabs too.
            self.requests.push(crate::multiwindow::Request::Forget);
        }
        if want("downloads") {
            self.downloads.borrow_mut().retain(|d| matches!(d.state, "downloading" | "scanning"));
        }
        if !cache && !cookies {
            if want("history") || want("downloads") {
                self.cleaned(true);
            }
            return;
        }
        // The sidebar's own view shares the profile the tabs use.
        let Some(view) = self.gx.side.view.as_ref().map(|v| v.handle()) else { return self.cleaned(false) };
        let mut calls: Vec<(&str, String)> = Vec::new();
        if cache {
            calls.push(("Network.clearBrowserCache", "{}".into()));
        }
        if cookies {
            calls.push(("Network.clearBrowserCookies", "{}".into()));
            for origin in &origins {
                calls.push(("Storage.clearDataForOrigin", json!({"origin": origin, "storageTypes": "all"}).to_string()));
            }
        }
        // The engine answers in order: the last answer ends it.
        let Some((method, params)) = calls.pop() else { return };
        for (method, params) in calls {
            let _ = view.devtools(method, &params, |_| {});
        }
        let proxy = self.proxy.clone();
        let asked = view.devtools(method, &params, move |result| {
            let _ = proxy.send_event(Ev::Cleaned(result.is_ok()));
        });
        if asked.is_err() {
            self.cleaned(false);
        }
    }

    // ------------------------------------------------------------------ what the sidebar shows

    pub(crate) fn push_side(&mut self) {
        if self.gx.side.view.is_none() || self.gx.side.to == 0.0 {
            return;
        }
        let usage = self.tab_usage();
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .filter(|t| !pages::is_internal(&t.url))
            .map(|t| {
                let (cpu, memory) = usage.get(&t.id).copied().unwrap_or_default();
                let title = if t.title.is_empty() { shields::host_of(&t.url) } else { t.title.clone() };
                json!({"id": t.id, "title": title, "active": t.id == self.active, "asleep": t.asleep, "audio": super::playing_audio(t), "cpu": cpu, "memory": memory})
            })
            .collect();
        let all = self.settings.to_json();
        let settings: serde_json::Map<String, Value> = KEYS.iter().map(|k| (k.to_string(), all[*k].clone())).collect();
        let side = &self.gx.side;
        let loaded: Vec<&str> = side.apps.iter().map(|(a, _)| a.as_str()).collect();
        let app = self.find_app(&side.panel).map(|(id, name, _)| {
            let page = side.apps.iter().find(|(a, _)| *a == id).map(|(_, t)| t);
            json!({"name": name, "canBack": page.is_some_and(|t| t.can_back)})
        });
        let unread: serde_json::Map<String, Value> = side.apps.iter().map(|(a, t)| (a.clone(), json!(self.unread_of(t)))).collect();
        let muted: Vec<&str> = side.apps.iter().filter(|(_, t)| t.muted).map(|(a, _)| a.as_str()).collect();
        let sites: Vec<Value> = self.settings.side_sites.iter().map(|s| json!({"id": format!("{OWN}{}", s.url), "title": s.title, "url": s.url, "icon": crate::icons::address(&s.url)})).collect();
        let data = json!({
            "sounds": SOUNDS, "unread": unread, "muted": muted, "sites": sites, "canAddPage": self.page_to_add().is_some(), "style": self.settings.s("side_style"), "floatWide": self.settings.b("side_float_wide"), "motion": self.settings.b("animations"),
            "right": self.side_right(),
            "slide": self.gx.rail_anim.map(|(_, from)| json!({"id": self.gx.rail_slides, "from": from, "to": self.rail_full(), "ms": (RAIL_SLIDE * 1000.0) as u32})),
            "open": side.open, "tucked": self.tucked() && !side.peek, "panel": side.panel, "app": app, "width": self.panel_w(),
            "loaded": loaded, "muteAll": side.mute_all, "wallpaper": wallpaper::version(),
            "gaming": self.gaming_on(), "auto": self.gx.game.is_some(), "limiting": self.limiting(), "canCap": crate::limits::can_cap(),
            "cpu": self.gx.cpu, "memory": self.gx.memory, "totalMemory": crate::limits::total_memory(), "speed": self.gx.speed,
            "outsiders": self.gx.outsiders, "canShot": self.active_tab().is_some_and(|t| !pages::is_internal(&t.url)), "tabs": tabs, "duck": !self.audio_ids.is_empty(), "settings": settings,
            // What auto tune is doing right now, and the processor limit really in force.
            "eased": if !self.settings.b("gx_auto_tune") || !self.limiting() { "" } else if self.gx.media { "playing" } else if self.gx.tune.raised() { "busy" } else { "" },
            "cap": self.gx.cap.flatten(),
            "tabCap": self.tab_cap().map(|(cap, why)| json!({"cap": cap, "open": self.tabs_counted(), "why": why})),
        });
        if let Some(v) = &self.gx.side.view {
            let _ = v.evaluate_script(&format!("window.__gx && __gx({data})"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_kept_within_their_limits() {
        let list = r#"[{"id":1,"text":"one","at":5},{"id":1,"text":"same id again"},{"id":"x","text":"no id"},{"id":2,"text":"two"},{"id":3}]"#;
        let clean = clean_notes(list, 2).unwrap();
        assert_eq!(clean["notes"].as_array().unwrap().len(), 2, "a repeated id, a bad id and a note without text are dropped");
        assert_eq!(clean["current"], 2);
        // A current note that is gone falls back to the first.
        assert_eq!(clean_notes(list, 99).unwrap()["current"], 1);
        assert!(clean_notes("nonsense", 1).is_none());
        let long = format!(r#"[{{"id":1,"text":"{}"}}]"#, "a".repeat(NOTES_MAX + 1));
        assert_eq!(clean_notes(&long, 1).unwrap()["notes"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn unread_numbers_are_read_from_titles() {
        assert_eq!(unread_in("(3) WhatsApp"), 3);
        assert_eq!(unread_in("(99+) Discord | #general"), 99);
        for none in ["WhatsApp", "Messenger (2)", "() X", "(new) Reddit", "(2", ""] {
            assert_eq!(unread_in(none), 0, "{none}");
        }
    }

    #[test]
    fn every_app_has_an_address_and_a_setting() {
        assert_eq!(APPS.iter().map(|a| a.0).collect::<Vec<_>>(), store::GAMING_APPS);
        for (id, name, url) in APPS {
            assert!(url.starts_with("https://") && !name.is_empty(), "{id}");
            assert!(!PANELS.contains(id), "{id} is also a panel name");
        }
    }
}
