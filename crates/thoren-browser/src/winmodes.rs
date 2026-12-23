//! Ways of arranging the window: tabs down the side, focus mode, two pages side by side, and a
//! name for the window.

use serde_json::{json, Value};
use tao::dpi::PhysicalPosition;
use tao::event::{ElementState, MouseButton};
use tao::window::CursorIcon;
use thoren_engine::{Rect, WebView};

use crate::{bring_to_front, rect, windows_host, App, Ev, Mode, NEWTAB};

/// The strip left at the top in focus mode. Pointing at it brings the toolbar back.
pub const FOCUS_H: f64 = 4.0;
thread_local! {
    /// When the screen showed the frame being stepped for.
    static FRAME: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn set_frame(at: Option<std::time::Instant>) {
    FRAME.set(at);
}

/// How long a slide had been going when the screen showed its last frame. Going by that, rather
/// than by the moment the step happens to run, keeps the steps even.
pub(crate) fn since(start: std::time::Instant) -> std::time::Duration {
    FRAME.get().unwrap_or_else(std::time::Instant::now).saturating_duration_since(start)
}

/// A slide's clock starts this long after its pages are set up, so that work does not make the
/// first step late and jump.
pub(crate) const SETTLE: std::time::Duration = std::time::Duration::from_millis(16);

/// How far a slide has got at this much of its time: cubic-bezier(.4, 0, .2, 1), which sets off
/// gently and slows into place.
pub(crate) fn ease(p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    let curve = |u: f64, a: f64, b: f64| 3.0 * (1.0 - u) * (1.0 - u) * u * a + 3.0 * (1.0 - u) * u * u * b + u * u * u;
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..30 {
        let middle = (low + high) / 2.0;
        if curve(middle, 0.4, 0.2) < p {
            low = middle;
        } else {
            high = middle;
        }
    }
    curve((low + high) / 2.0, 0.0, 1.0)
}

/// How long the toolbar and tab column take to slide in or out of focus mode, in seconds.
const SLIDE: f64 = 0.18;
/// How long the tab column takes to grow in when tabs are made vertical.
const COLUMN_OPEN: f64 = 0.34;
const COLUMN_SMALL_W: f64 = 52.0;
/// Between the two pages of split view. Dragging it changes their widths.
const GAP: f64 = 6.0;

/// Two tabs shown side by side.
pub struct Split {
    pub left: u32,
    pub right: u32,
    /// How much of the width the left page has.
    pub at: f64,
}

#[derive(Default)]
pub struct Modes {
    /// The tab list down the side, when tabs are vertical.
    column: Option<WebView>,
    pub focus: bool,
    /// The toolbar is showing in focus mode, with the page moved down to make room.
    pub peek: bool,
    /// How much of it is out: 0 is hidden, 1 is all of it.
    reveal: f64,
    pub(crate) slide: Option<(std::time::Instant, f64, f64)>,
    /// Where the pointer is: on the toolbar, on the tab column.
    over_bar: bool,
    over_column: bool,
    /// The tab column growing in when tabs are made vertical: how much of its width is still to come
    /// (1 just after it was asked for, 0 once it is all there), and the animation doing it.
    pub(crate) col_grow: f64,
    pub(crate) col_slide: Option<(std::time::Instant, f64)>,
    was_vertical: Option<bool>,
    pub name: String,    pub split: Option<Split>,
    /// A link being glanced at: its tab, and the page it came from.
    pub glance: Option<(u32, u32)>,
    /// The divider is being dragged, and where the pointer last was.
    dragging: bool,
    pointer: (f64, f64),
    over_divider: bool,
}

impl Modes {
    /// Takes the side tab list's view, to make it again.
    pub(crate) fn take_column(&mut self) -> Option<WebView> {
        self.column.take()
    }
}

/// The widths of the two pages of split view in a space this wide.
fn halves(width: f64, at: f64) -> (f64, f64) {
    let room = (width - GAP).max(2.0);
    let left = (room * at.clamp(0.2, 0.8)).round();
    (left, room - left)
}

impl App {
    pub(crate) fn vertical(&self) -> bool {
        self.settings.b("vertical_tabs")
    }

    /// The width of the tab column when it is all there, 0 when tabs are along the top.
    fn column_full_w(&self) -> f64 {
        let base = if !self.vertical() || self.fullscreen {
            0.0
        } else if self.settings.b("vertical_small") {
            COLUMN_SMALL_W
        } else {
            self.settings.n("vertical_width") as f64
        };
        base * (1.0 - self.grow_now())
    }

    /// Called whenever settings change: when tabs have just been made vertical the column grows in.
    pub(crate) fn note_vertical(&mut self) {
        let now = self.vertical();
        if now && self.modes.was_vertical == Some(false) && self.settings.b("animations") {
            self.modes.col_grow = 1.0;
            self.modes.col_slide = Some((std::time::Instant::now(), 1.0));
        } else if !now {
            (self.modes.col_grow, self.modes.col_slide) = (0.0, None);
        }
        self.modes.was_vertical = Some(now);
    }

    /// The full-height sidebar: the tab column reaches the top of the window, at the very left, and the
    /// toolbar starts beside it. The gaming sidebar, when shown, stands next to it under the toolbar.
    /// Not in focus mode or full screen, or with the column on the right.
    pub(crate) fn full_side(&self) -> bool {
        self.vertical() && self.settings.b("vertical_full") && !self.modes.focus && !self.fullscreen && !self.settings.b("vertical_right")
    }

    /// Where the tab column starts, below the window's own edge.
    fn column_top(&self) -> f64 {
        if self.full_side() {
            0.0
        } else {
            self.page_top()
        }
    }

    /// How far the toolbar has to start in, to clear the full-height sidebar.
    pub(crate) fn side_room(&self) -> f64 {
        if self.full_side() {
            self.column_w()
        } else {
            0.0
        }
    }

    /// Whether the tab column is on the right of the window.
    pub(crate) fn column_right(&self) -> bool {
        self.vertical() && self.settings.b("vertical_right")
    }

    /// Where the column starts, from the left of the pages area (without the window edge). `full`
    /// is its whole width, `width` how much of it shows. It slides in from its own side.
    fn column_left(&self, full: f64, width: f64) -> f64 {
        if self.column_right() {
            let (w, _) = self.size();
            let dw = if self.drawer_shown() && !self.settings.b("drawer_left") { self.drawer_w() * self.drawer_frac } else { 0.0 };
            w - 2.0 * self.edge() - dw - self.right_w() - width
        } else {
            // A full-height sidebar is at the window's edge; an ordinary column is past the gaming one.
            (if self.full_side() { 0.0 } else { self.left_w() }) - (full - width)
        }
    }

    /// The room the tab column takes from the page. In focus mode it is a thin strip at the left
    /// edge until the pointer reaches it or the toolbar.
    pub(crate) fn column_w(&self) -> f64 {
        let full = self.column_full_w();
        if full > 0.0 && self.modes.focus {
            FOCUS_H + (full - FOCUS_H) * self.reveal_now()
        } else {
            full
        }
    }

    /// The browser's own rows as they are laid out now. Focus mode and full screen keep them at
    /// the top, where they slide in from.
    pub(crate) fn rows(&self) -> crate::frame::Frame {
        let s = &self.settings;
        let custom = !self.modes.focus && !self.fullscreen;
        let (tabs_h, bar_h) = crate::looks::heights_of(s);
        let marks = (s.b("show_bookmarks_bar") && !s.bookmarks.is_empty()).then(|| match s.s("marks_place") {
            "top" if custom => Some(false),
            "bottom" if custom => Some(true),
            _ => None,
        });
        crate::frame::frame(&crate::frame::Wish {
            vertical: self.vertical(),
            tabs_bottom: custom && s.b("tabs_bottom"),
            bar_bottom: custom && s.b("bar_bottom"),
            bar_edge: custom && s.b("bar_edge"),
            marks,
            tabs_h,
            bar_h,
            marks_h: crate::looks::marks_of(s),
        })
    }

    /// What the toolbar page needs to lay its rows out.
    pub(crate) fn frame_json(&self) -> Value {
        let rows = self.rows();
        let names = |list: &[(crate::frame::Row, f64)]| list.iter().map(|r| r.0.name()).collect::<Vec<_>>();
        json!({"on": !self.fullscreen && !self.modes.focus && !rows.classic(), "top": names(&rows.top), "bottom": names(&rows.bottom), "buttons": rows.buttons().name(), "flip": rows.flipped()})
    }

    /// The tab strip, toolbar and bookmarks bar when they are all showing.
    pub(crate) fn bar_h(&self) -> f64 {
        let rows = self.rows();
        rows.top_h() + rows.bottom_h()
    }

    /// Where pages start. In focus mode they move down as the toolbar slides in.
    pub(crate) fn page_top(&self) -> f64 {
        if self.fullscreen {
            0.0
        } else if self.modes.focus {
            FOCUS_H + (self.bar_h() - FOCUS_H).max(0.0) * self.reveal_now()
        } else {
            self.rows().top_h()
        }
    }

    /// The room the rows at the bottom take.
    pub(crate) fn page_bottom(&self) -> f64 {
        if self.fullscreen || self.modes.focus {
            0.0
        } else {
            self.rows().bottom_h()
        }
    }

    // ------------------------------------------------------------------ the tab column

    pub(crate) fn column_view(&self) -> Option<&thoren_engine::WebView> {
        self.modes.column.as_ref()
    }

    pub(crate) fn ensure_column(&mut self) {
        if self.modes.column.is_some() || !self.vertical() {
            return;
        }
        let (w, h) = self.size();
        let bg = self.frame_bg();
        if let Ok(v) = self.ui_view("https://thoren.chrome/?column", rect(-w, h, 10.0, 10.0), Ev::Column, bg) {
            let _ = v.set_visible(false);
            windows_host::watch_focus(&v, self.proxy.clone());
            self.modes.column = Some(v);
        }
    }

    /// A full-height sidebar lies over the left end of the toolbar, which has made room for it, and
    /// over the gaming sidebar while that slides in.
    pub(crate) fn raise_column(&self) {
        if let Some(v) = self.modes.column.as_ref().filter(|_| self.full_side()) {
            crate::bring_to_front(v);
        }
    }

    pub(crate) fn layout_column(&self) {
        let Some(v) = &self.modes.column else { return };
        let width = self.column_w();
        if width > 0.0 {
            let (_, h) = self.size();
            let (e, top) = (self.edge(), self.column_top());
            // Sliding: the column keeps its width and comes in from the left.
            let full = if self.modes.focus && self.modes.reveal <= 0.0 { width } else { self.column_full_w() };
            // A full-height sidebar reaches the bottom too; an ordinary column stops at the bottom rows.
            let bottom = if self.full_side() { 0.0 } else { self.page_bottom() };
            let _ = v.set_bounds(rect(e + self.column_left(full, width), e + top, full, h - 2.0 * e - top - bottom));
        }
        let _ = v.set_visible(width > 0.0);
    }

    /// Runs in whatever draws the tabs.
    pub(crate) fn strip_script(&self, js: &str) {
        let _ = self.chrome.evaluate_script(js);
        if let Some(v) = &self.modes.column {
            let _ = v.evaluate_script(js);
        }
    }

    /// A message from the tab column. Its coordinates are from its own corner.
    pub(crate) fn on_column(&mut self, msg: &str) {
        let Ok(mut v) = serde_json::from_str::<Value>(msg) else { return };
        match v.get("cmd").and_then(Value::as_str).unwrap_or("") {
            // The names are in plain view here, so there are no hover cards.
            "tab-card" | "tab-card-end" => return,
            "peek" => {
                let on = v.get("on").and_then(Value::as_bool).unwrap_or(false);
                return self.pointer_over(true, on);
            }
            "vsmall" => {
                let small = !self.settings.b("vertical_small");
                self.change_setting("vertical_small", &json!(small));
                return;
            }
            "ctx" => {
                let (dx, dy) = (self.column_left(self.column_full_w(), self.column_w()), self.column_top());
                let x = v.get("x").and_then(Value::as_f64).unwrap_or(0.0);
                let y = v.get("y").and_then(Value::as_f64).unwrap_or(0.0);
                v["x"] = json!(x + dx);
                v["y"] = json!(y + dy);
            }
            _ => {}
        }
        self.on_chrome(&v.to_string(), false);
    }

    // ------------------------------------------------------------------ focus mode

    pub(crate) fn set_focus_mode(&mut self, on: bool) {
        if self.modes.focus == on {
            return;
        }
        self.leave_page_fullscreen();
        self.hide_overlay(false);
        (self.modes.focus, self.modes.peek) = (on, false);
        (self.modes.reveal, self.modes.slide, self.modes.over_bar, self.modes.over_column) = (0.0, None, false, false);
        self.layout();
        self.last_state.clear();
        self.push_state();
        self.focus_content();
        if on {
            self.page_hint("Focus mode. Point at the top edge for the toolbar. Ctrl+Shift+F leaves.");
        }
    }

    pub(crate) fn set_peek(&mut self, on: bool) {
        // A menu opened from the toolbar keeps it where it is.
        if !self.modes.focus || self.modes.peek == on || !on && (self.mode != Mode::None || self.drawer_open.is_some()) {
            return;
        }
        self.modes.peek = on;
        let to = if on { 1.0 } else { 0.0 };
        if self.settings.b("animations") {
            self.modes.slide = Some((std::time::Instant::now(), self.modes.reveal, to));
        } else {
            self.modes.reveal = to;
        }
        self.layout();
        if let Some(slide) = &mut self.modes.slide {
            slide.0 = std::time::Instant::now() + SETTLE;
        }
    }

    /// The pointer came onto or left the toolbar or the tab column. Either one keeps both out.
    pub(crate) fn pointer_over(&mut self, column: bool, on: bool) {
        if column {
            self.modes.over_column = on;
        } else {
            self.modes.over_bar = on;
        }
        self.set_peek(on || self.modes.over_bar || self.modes.over_column);
    }

    /// One frame of the slide.
    pub(crate) fn step_focus(&mut self) {
        if let Some((start, from)) = self.modes.col_slide {
            let p = (since(start).as_secs_f64() / COLUMN_OPEN).min(1.0);
            // Slows down as it arrives.
            self.modes.col_grow = from * (1.0 - ease(p));
            if p >= 1.0 {
                (self.modes.col_grow, self.modes.col_slide) = (0.0, None);
                self.glide_home(180);
            }
            self.layout();
        }        let Some((start, from, to)) = self.modes.slide else { return };
        let p = (since(start).as_secs_f64() / SLIDE).min(1.0);
        self.modes.reveal = from + (to - from) * ease(p);
        if p >= 1.0 {
            (self.modes.reveal, self.modes.slide) = (to, None);
        }
        self.layout();
    }

    /// Where the toolbar goes in focus mode: a thin line when hidden, else all of it, slid down as
    /// far as the page has moved.
    pub(crate) fn focus_bar(&self) -> Option<(f64, f64)> {
        (self.modes.focus && !self.fullscreen).then(|| {
            if self.modes.reveal <= 0.0 {
                (0.0, FOCUS_H)
            } else {
                (self.page_top() - self.bar_h(), self.bar_h())
            }
        })
    }

    // ------------------------------------------------------------------ a name for the window

    pub(crate) fn ask_window_name(&mut self) {
        let js = format!("showPrompt({})", json!({"window": true, "title": self.modes.name}));
        let (w, _) = self.size();
        let (e, top) = (self.edge(), self.top_h());
        self.show_overlay(Mode::Prompt, (w / 2.0 - 190.0).max(e), e + top + 12.0, 380.0, 160.0, js);
    }

    pub(crate) fn set_window_name(&mut self, name: &str) {
        self.modes.name = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        self.last_state.clear();
        self.push_state();
    }

    // ------------------------------------------------------------------ split view

    /// The two tabs on screen side by side, if the one in front is one of them.
    pub(crate) fn split_shown(&self) -> Option<&Split> {
        self.modes.split.as_ref().filter(|s| !self.fullscreen && (s.left == self.active || s.right == self.active))
    }

    /// The tab shown beside this one.
    pub(crate) fn partner_of(&self, id: u32) -> Option<u32> {
        let s = self.modes.split.as_ref()?;
        if s.left == id {
            Some(s.right)
        } else if s.right == id {
            Some(s.left)
        } else {
            None
        }
    }

    pub(crate) fn page_visible(&self, id: u32) -> bool {
        id == self.active || self.split_shown().is_some_and(|s| s.left == id || s.right == id) || self.glance_shown().is_some_and(|(_, behind)| behind == id)
    }

    pub(crate) fn page_rect(&self, id: u32) -> Rect {
        let (mut x, y, mut w, h) = self.content_area();
        // While the sidebar narrows, a page waits where it is and moves once, when the strip has
        // gone past; only the shared new tab page moves at once and glides with it.
        if let Some((_, from)) = self.gx.rail_anim {
            if !self.tabs.iter().any(|t| t.id == id && t.view.is_home()) {
                let wait = (from - self.rail_w()).max(0.0);
                if !self.side_right() {
                    x += wait;
                }
                w = (w - wait).max(1.0);
            }
        }
        if self.glance_shown().is_some_and(|(g, _)| g == id) {
            return self.glance_rect();
        }
        match self.split_shown() {
            Some(s) if s.left == id => rect(x, y, halves(w, s.at).0, h),
            Some(s) if s.right == id => {
                let (left, right) = halves(w, s.at);
                rect(x + left + GAP, y, right, h)
            }
            _ => rect(x, y, w, h),
        }
    }

    /// Moves the pages on screen, for each step of a sliding panel.
    pub(crate) fn move_pages(&self) {
        for t in self.tabs.iter().filter(|t| self.page_visible(t.id)) {
            self.place_page(t);
        }
    }

    // ------------------------------------------------------------------ pages while something slides
    //
    // A page that is resized at every frame of a slide lays itself out again each time, and shakes.
    // So it keeps the size the slide leaves it the most room in, only moves, and is cut to what
    // should show; it is resized once, at the start or the end of the slide.

    /// True while the side panel, the sidebar, the toolbar or the tab column is sliding.
    pub(crate) fn pages_sliding(&self) -> bool {
        self.drawer_anim.is_some() || self.gx.side_anim.is_some() || self.strip_sliding() || self.modes.slide.is_some() || self.modes.col_slide.is_some()
    }

    /// Works something out with every sliding value at the end of its slide that leaves pages the
    /// most room.
    fn resting<T>(&self, work: impl FnOnce(&Self) -> T) -> T {
        self.at_rest.set(true);
        let out = work(self);
        self.at_rest.set(false);
        out
    }

    /// How far out the side panel is.
    pub(crate) fn drawer_now(&self) -> f64 {
        match self.drawer_anim {
            Some((_, from, to)) if self.at_rest.get() => from.min(to),
            _ => self.drawer_frac,
        }
    }

    /// How much of the toolbar is out in focus mode.
    fn reveal_now(&self) -> f64 {
        match self.modes.slide {
            Some((_, from, to)) if self.at_rest.get() => from.min(to),
            _ => self.modes.reveal,
        }
    }

    /// How much of the tab column's width is still to come as it grows in.
    fn grow_now(&self) -> f64 {
        match self.modes.col_slide {
            Some((_, from)) if self.at_rest.get() => from,
            _ => self.modes.col_grow,
        }
    }

    pub(crate) fn page_radius(&self) -> f64 {
        if self.settings.b("rounded_content") { self.settings.n("corner_radius") as f64 } else { 0.0 }
    }

    /// Where a page is put now: where it shows, and while something slides the size it rests at.
    pub(crate) fn page_bounds(&self, id: u32) -> Rect {
        let shown = self.page_rect(id);
        if !self.pages_sliding() {
            return shown;
        }
        Rect { position: shown.position, size: self.resting(|a| a.page_rect(id)).size }
    }

    pub(crate) fn place_page(&self, t: &crate::Tab) {
        // Cut before it is sized, so a page that grows for a slide never shows all of itself for a
        // frame. Only pages on screen: a hidden one is not rounded again when the slide ends.
        if self.pages_sliding() && self.page_visible(t.id) {
            let scale = self.window.scale_factor();
            let shown = self.page_rect(t.id).size.to_logical::<f64>(scale);
            t.view.clip(shown.width, shown.height, self.page_radius(), scale);
        }
        let _ = t.view.set_bounds(self.page_bounds(t.id));
    }

    /// Called before the new tab page gets a new width around a slide: what is on it then glides
    /// from where it was rather than jumping.
    pub(crate) fn glide_home(&self, ms: u32) {
        let Some(t) = self.active_tab().filter(|t| t.view.is_home() && self.settings.b("animations")) else { return };
        let Some(before) = t.view.bounds() else { return };
        let (after, scale) = (self.page_bounds(t.id), self.window.scale_factor());
        if (before.size.to_physical::<f64>(scale).width - after.size.to_physical::<f64>(scale).width).abs() < 1.0 {
            return;
        }
        let moved = after.position.to_physical::<f64>(scale).x - before.position.to_physical::<f64>(scale).x;
        let _ = t.view.evaluate_script(&format!("window.__ntGlide && __ntGlide({moved},{ms})"));
    }

    /// Shows `other` beside the tab in front, opening a new tab when there is none to use.
    pub(crate) fn split_with(&mut self, other: Option<u32>) {
        let first = self.active;
        let second = match other.filter(|id| *id != first && self.tab_index(*id).is_some()) {
            Some(id) => id,
            None => {
                let new = crate::next_tab_id();
                self.open_tab(NEWTAB, false);
                if self.tab_index(new).is_none() {
                    return; // the tab limit said no
                }
                new
            }
        };
        self.modes.split = Some(Split { left: first, right: second, at: 0.5 });
        self.select(second);
        self.last_state.clear();
        self.push_state();
        self.page_hint("Split view. Drag the line between the pages to resize them.");
    }

    pub(crate) fn end_split(&mut self) {
        if self.modes.split.take().is_some() {
            self.set_cursor_over_divider(false);
            self.select(self.active);
        }
    }

    /// A click inside the other half makes it the tab the toolbar works on.
    pub(crate) fn split_focused(&mut self, id: u32) {
        if id != self.active && self.split_shown().is_some_and(|s| s.left == id || s.right == id) {
            self.active = id;
            self.last_state.clear();
            self.push_state();
        }
    }

    fn on_divider(&self, x: f64, y: f64) -> bool {
        let Some(s) = self.split_shown() else { return false };
        let (left_x, top, w, h) = self.content_area();
        let start = left_x + halves(w, s.at).0;
        x >= start - 2.0 && x <= start + GAP + 2.0 && y >= top && y <= top + h
    }

    fn set_cursor_over_divider(&mut self, over: bool) {
        if over != self.modes.over_divider {
            self.modes.over_divider = over;
            self.window.set_cursor_icon(if over { CursorIcon::EwResize } else { CursorIcon::Default });
        }
    }

    pub(crate) fn pointer_moved(&mut self, at: PhysicalPosition<f64>) {
        let at = at.to_logical::<f64>(self.window.scale_factor());
        self.modes.pointer = (at.x, at.y);
        if self.modes.dragging {
            let (x, _, w, _) = self.content_area();
            if let Some(s) = &mut self.modes.split {
                s.at = ((at.x - x - GAP / 2.0) / (w - GAP).max(1.0)).clamp(0.2, 0.8);
            }
            self.move_pages();
        } else {
            let over = self.on_divider(at.x, at.y);
            self.set_cursor_over_divider(over);
        }
    }

    pub(crate) fn pointer_button(&mut self, state: ElementState, button: MouseButton) {
        if button != MouseButton::Left {
            return;
        }
        let (x, y) = self.modes.pointer;
        if state == ElementState::Pressed {
            self.modes.dragging = self.on_divider(x, y);
        } else if std::mem::take(&mut self.modes.dragging) {
            self.layout();
        }
    }

    /// A line of help over the page for a moment.
    pub(crate) fn page_hint(&self, text: &str) {
        if let Some(t) = self.active_tab() {
            let _ = t.view.evaluate_script(&format!(
                "(()=>{{const d=document.createElement('div');d.textContent={};\
                 d.style.cssText='position:fixed;top:16px;left:50%;transform:translateX(-50%);max-width:90%;z-index:2147483647;padding:10px 18px;border-radius:20px;background:#000d;color:#fff;font:600 13px Segoe UI,sans-serif;text-align:center;pointer-events:none';\
                 (document.fullscreenElement||document.documentElement).appendChild(d);setTimeout(()=>d.remove(),3200)}})()",
                json!(text)
            ));
        }
    }

    /// Keeps `bring_to_front` in one place: the floating toolbar stays above the page.
    pub(crate) fn raise_peek(&self) {
        if self.modes.focus && self.modes.peek {
            bring_to_front(&self.chrome);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_view_shares_the_width() {
        assert_eq!(halves(1006.0, 0.5), (500.0, 500.0));
        // Neither page can be squeezed away.
        assert_eq!(halves(1006.0, 0.0), (200.0, 800.0));
        assert_eq!(halves(1006.0, 1.0), (800.0, 200.0));
        let (a, b) = halves(777.0, 0.5);
        assert_eq!(a + b + GAP, 777.0);
    }
}
