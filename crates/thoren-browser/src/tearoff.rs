//! A tab dragged out of the tab strip (or "Move to new window") gets a window of its own, and one let
//! go on another window's top bar moves into that window.
//!
//! All the browser's windows of a profile belong to one program, so the tab's page moves as it is,
//! with nothing loaded again (multiwindow.rs does the moving). A Tor window is a program of its own:
//! a tab let go on one is sent as a window message, and it takes the tab only if the point really is
//! on its bar. While a tab is held over a bar, that window is told, so it can open a space for it.

use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::{json, Value};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::window::Window;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsIconic, ShowWindow, SW_RESTORE, GetAncestor, GetClientRect, GetCursorPos, GetPropW, GetWindowThreadProcessId, RemovePropW, SendMessageTimeoutW, SetForegroundWindow, SetPropW, SetWindowPos, WindowFromPoint, GA_ROOT, HWND_NOTOPMOST, HWND_TOPMOST, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_COPYDATA, WM_NCDESTROY};

use crate::{hwnd_of, multiwindow::Request, store, App, Ev, Proxy, NEWTAB};

/// Marks our windows, and the messages that carry a tab from one to another.
fn prop() -> HSTRING {
    mark_of(crate::profiles::current())
}
const CARRIES_A_TAB: usize = 0x4158_5442;
const HOLDS_A_TAB_HERE: usize = 0x4158_5448;
const TOOK_IT_AWAY: usize = 0x4158_544C;
const PLEASE_LEAVE: usize = 0x4158_4C56;

/// The top bar of one window, where a tab may be let go.
#[derive(Clone, Copy, Default)]
struct Bar {
    /// Where it starts and ends, in pixels from the top of the window: below the top when the tabs
    /// are at the bottom.
    from: i32,
    to: i32,
    /// A private window takes private tabs only.
    private: bool,
    /// A space is open in the tab strip for a tab held over it.
    hovered: bool,
}

thread_local! {
    static BARS: RefCell<HashMap<isize, Bar>> = RefCell::new(HashMap::new());
}

fn bar(window: HWND) -> Bar {
    BARS.with_borrow(|all| all.get(&(window.0 as isize)).copied().unwrap_or_default())
}

fn set_bar(window: HWND, change: impl FnOnce(&mut Bar)) {
    BARS.with_borrow_mut(|all| change(all.entry(window.0 as isize).or_default()));
}

/// Where the pointer ends up on the new window: over its first tab.
const GRAB: (f64, f64) = (130.0, 22.0);

/// A tab on its way to another program's window.
pub struct Torn {
    pub url: String,
    pub private: bool,
    pub pinned: bool,
    pub muted: bool,
    pub zoom: f64,
    /// Where it was let go, on the screen.
    pub at: (i32, i32),
}

impl Torn {
    fn to_line(&self) -> String {
        json!({"url": self.url, "private": self.private, "pinned": self.pinned, "muted": self.muted, "zoom": self.zoom,
               "x": self.at.0, "y": self.at.1})
        .to_string()
    }

    fn from_line(line: &str) -> Option<Torn> {
        let v: Value = serde_json::from_str(line.trim()).ok()?;
        let url = v.get("url")?.as_str()?.to_string();
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let num = |k: &str, or: f64| v.get(k).and_then(Value::as_f64).unwrap_or(or);
        store::is_web_url(&url).then(|| Torn {
            url,
            private: flag("private"),
            pinned: flag("pinned"),
            muted: flag("muted"),
            zoom: num("zoom", 1.0).clamp(0.25, 5.0),
            at: (num("x", 0.0) as i32, num("y", 0.0) as i32),
        })
    }
}

/// Puts a window in front of the others, with the keyboard if Windows allows that.
pub fn raise(window: HWND) {
    unsafe {
        // "Always on top" for an instant moves it above the rest even when it may not take the keyboard.
        for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
            let _ = SetWindowPos(window, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let _ = SetForegroundWindow(window);
    }
}

fn mark_of(profile: &str) -> HSTRING {
    HSTRING::from(format!("{}Window.{profile}", crate::identity::LOCKS))
}

fn handle(window: usize) -> HWND {
    HWND(std::ptr::without_provenance_mut(window))
}

/// Whether this is a window of that profile.
pub fn is_of(window: usize, profile: &str) -> bool {
    unsafe { !GetPropW(handle(window), &mark_of(profile)).is_invalid() }
}

/// An open window of a profile.
pub fn window_of(profile: &str) -> Option<usize> {
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            let found = &mut *(data.0 as *mut (HSTRING, usize));
            if found.1 == 0 && !GetPropW(window, &found.0).is_invalid() {
                found.1 = window.0 as usize;
            }
        }
        BOOL(1)
    }
    let mut found = (mark_of(profile), 0usize);
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&mut found as *mut _ as isize));
    }
    (found.1 != 0).then_some(found.1)
}

/// Every open window of a profile.
pub fn windows_of(profile: &str) -> Vec<usize> {
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            let found = &mut *(data.0 as *mut (HSTRING, Vec<usize>));
            if !GetPropW(window, &found.0).is_invalid() {
                found.1.push(window.0 as usize);
            }
        }
        BOOL(1)
    }
    let mut found = (mark_of(profile), Vec::new());
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&mut found as *mut _ as isize));
    }
    found.1
}

/// Brings a window back from the task bar if need be, and to the front.
pub fn show(window: usize) {
    unsafe {
        if IsIconic(handle(window)).as_bool() {
            let _ = ShowWindow(handle(window), SW_RESTORE);
        }
    }
    raise(handle(window));
}

/// Asks a window to close because another profile is taking its place.
pub fn leave(window: usize) {
    tell(handle(window), HWND::default(), PLEASE_LEAVE, "{}", 2000);
}

/// Lets other windows find this one and hand it a tab.
pub fn listen(window: HWND, private: bool, proxy: Proxy) {
    set_bar(window, |b| b.private = private);
    unsafe {
        let _ = SetPropW(window, &prop(), Some(HANDLE(std::ptr::without_provenance_mut(1))));
        let data = Box::into_raw(Box::new(proxy)) as usize; // freed with the window
        let _ = SetWindowSubclass(window, Some(incoming), 1, data);
    }
}

/// How far down the tab strip and toolbar reach; 0 while they are hidden.
pub fn set_band(window: HWND, from: i32, to: i32) {
    set_bar(window, |b| (b.from, b.to) = (from, to));
}

/// Whether this window's tabs are along the bottom.
pub fn tabs_at_bottom(window: HWND) -> bool {
    bar(window).from > 0
}

/// Whether a window is one of this program's.
pub fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        process == GetCurrentProcessId()
    }
}

/// A window that is closing takes no more tabs, though it stays a moment for its pages to close.
pub fn stop_listening(window: HWND) {
    BARS.with_borrow_mut(|all| all.remove(&(window.0 as isize)));
    unsafe {
        let _ = RemovePropW(window, &prop());
    }
}

/// How far along our top bar a point on the screen is, if a tab may be dropped there.
pub fn along_bar(window: HWND, at: (i32, i32), private: bool) -> Option<i32> {
    let mut at = POINT { x: at.0, y: at.1 };
    let mut area = RECT::default();
    unsafe {
        if !ScreenToClient(window, &mut at).as_bool() || GetClientRect(window, &mut area).is_err() {
            return None;
        }
    }
    let bar = bar(window);
    let on_bar = at.x >= 0 && at.x < area.right && at.y >= bar.from && at.y < bar.to;
    (on_bar && (private || !bar.private)).then_some(at.x)
}

/// Answers 1 to a tab let go on our top bar, which tells the sender to close its own, and to one
/// held over it that we would take.
unsafe extern "system" fn incoming(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, id: usize, data: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            BARS.with_borrow_mut(|all| all.remove(&(window.0 as isize)));
            let _ = RemovePropW(window, &prop());
            let _ = RemoveWindowSubclass(window, Some(incoming), id);
            drop(Box::from_raw(data as *mut Proxy));
            return DefSubclassProc(window, msg, wparam, lparam);
        }
        if msg != WM_COPYDATA {
            return DefSubclassProc(window, msg, wparam, lparam);
        }
        let sent = &*(lparam.0 as *const COPYDATASTRUCT);
        if sent.cbData > 64 * 1024 || sent.lpData.is_null() {
            return LRESULT(0);
        }
        let line = String::from_utf8_lossy(std::slice::from_raw_parts(sent.lpData as *const u8, sent.cbData as usize)).into_owned();
        let proxy = &*(data as *const Proxy);
        let close_space = || {
            let hovered = bar(window).hovered;
            set_bar(window, |b| b.hovered = false);
            if hovered {
                let _ = proxy.send_event(Ev::Hover(None));
            }
        };
        match sent.dwData {
            CARRIES_A_TAB => {
                let Some(torn) = Torn::from_line(&line) else { return LRESULT(0) };
                let Some(x) = along_bar(window, torn.at, torn.private) else { return LRESULT(0) };
                set_bar(window, |b| b.hovered = false);
                LRESULT(proxy.send_event(Ev::Dropped(line, x)).is_ok() as isize)
            }
            HOLDS_A_TAB_HERE => {
                let v: Value = serde_json::from_str(&line).unwrap_or_default();
                let n = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(-1) as i32;
                let private = v.get("private").and_then(Value::as_bool).unwrap_or(false);
                let Some(x) = along_bar(window, (n("x"), n("y")), private) else {
                    close_space();
                    return LRESULT(0);
                };
                let title: String = v.get("title").and_then(Value::as_str).unwrap_or("").chars().take(80).collect();
                set_bar(window, |b| b.hovered = true);
                LRESULT(proxy.send_event(Ev::Hover(Some((x, title)))).is_ok() as isize)
            }
            TOOK_IT_AWAY => {
                close_space();
                LRESULT(1)
            }
            PLEASE_LEAVE => LRESULT(proxy.send_event(Ev::Leave).is_ok() as isize),
            _ => LRESULT(0),
        }
    }
}

/// Another browser window whose surface is under a point.
pub fn window_under(at: (i32, i32), own: HWND) -> Option<HWND> {
    unsafe {
        let top = GetAncestor(WindowFromPoint(POINT { x: at.0, y: at.1 }), GA_ROOT);
        (!top.is_invalid() && top != own && !GetPropW(top, &prop()).is_invalid()).then_some(top)
    }
}

/// A message to another window. True if it answered yes.
fn tell(to: HWND, own: HWND, kind: usize, line: &str, wait_ms: u32) -> bool {
    let data = COPYDATASTRUCT { dwData: kind, cbData: line.len() as u32, lpData: line.as_ptr() as *mut _ };
    let mut answer = 0usize;
    unsafe {
        let sent = SendMessageTimeoutW(to, WM_COPYDATA, WPARAM(own.0 as usize), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, wait_ms, Some(&mut answer));
        sent.0 != 0 && answer == 1
    }
}

/// Offers a tab to another window. True if it took it.
fn hand_over(to: HWND, own: HWND, line: &str) -> bool {
    tell(to, own, CARRIES_A_TAB, line, 2000)
}

/// A tab is held over another window. True if it is on that window's tab bar and would be taken.
/// Only the name is sent: the address goes when the tab is let go.
pub fn hover(to: HWND, own: HWND, at: (i32, i32), private: bool, title: &str) -> bool {
    tell(to, own, HOLDS_A_TAB_HERE, &json!({"x": at.0, "y": at.1, "private": private, "title": title}).to_string(), 200)
}

/// The held tab has moved on from that window.
pub fn hover_end(to: HWND, own: HWND) {
    tell(to, own, TOOK_IT_AWAY, "{}", 200);
}

/// Puts a window where a tab was let go, all of it on that screen. `bottom` when the window the tab
/// came from had its tabs along the bottom.
pub fn move_to(window: &Window, at: (i32, i32), size: Option<(f64, f64)>, bottom: bool) {
    // Onto that screen first, so the size follows its scaling.
    window.set_outer_position(PhysicalPosition::new(at.0, at.1));
    if let Some((w, h)) = size {
        window.set_inner_size(LogicalSize::new(w, h));
    }
    let Some(work) = work_area(at) else { return };
    let scale = window.scale_factor();
    let now = window.outer_size();
    let (x, y, w, h) = place(at, (now.width as i32, now.height as i32), grab_on(scale, now.height as i32, bottom), work);
    if (w, h) != (now.width as i32, now.height as i32) {
        window.set_inner_size(PhysicalSize::new(w, h));
    }
    window.set_outer_position(PhysicalPosition::new(x, y));
}

/// Where the pointer is on a window `height` tall when its first tab is under it.
fn grab_on(scale: f64, height: i32, bottom: bool) -> (i32, i32) {
    let in_from_edge = (GRAB.1 * scale) as i32;
    ((GRAB.0 * scale) as i32, if bottom { height - in_from_edge } else { in_from_edge })
}

/// Where a window of this size lands when let go at `at`.
pub fn landing(at: (i32, i32), size: (f64, f64), scale: f64, bottom: bool) -> Option<RECT> {
    let work = work_area(at)?;
    let size = ((size.0 * scale) as i32, (size.1 * scale) as i32);
    let (x, y, w, h) = place(at, size, grab_on(scale, size.1, bottom), work);
    Some(RECT { left: x, top: y, right: x + w, bottom: y + h })
}

/// Position and size of a window of `size` dropped at `at`, kept inside `work` (left, top, right,
/// bottom).
fn place(at: (i32, i32), size: (i32, i32), grab: (i32, i32), work: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (left, top, right, bottom) = work;
    let (w, h) = (size.0.min(right - left), size.1.min(bottom - top));
    ((at.0 - grab.0).clamp(left, right - w), (at.1 - grab.1).clamp(top, bottom - h), w, h)
}

/// The part of the screen under a point that the taskbar leaves free.
fn work_area(at: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let r = GetMonitorInfoW(monitor, &mut info).as_bool().then_some(info.rcWork)?;
        (r.right > r.left && r.bottom > r.top).then_some((r.left, r.top, r.right, r.bottom))
    }
}

pub fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

impl App {
    /// A tab let go away from the strip: into the window under the pointer, or into a new one.
    pub(crate) fn tear_off(&mut self, id: u32) {
        let at = pointer();
        if !self.ask_add_site(id, at) {
            self.dragged_from = None;
            self.tear_off_at(id, at);
        }
    }

    /// Whether a tab may be dropped on "Add site": a web page that is not private.
    fn can_be_a_site(&self, id: u32) -> bool {
        self.tab_index(id).is_some_and(|i| store::is_web_url(&self.tabs[i].url) && !self.tabs[i].private)
    }

    fn is_new_tab(&self, id: u32) -> bool {
        self.tab_index(id).is_some_and(|i| self.tabs[i].url.starts_with(NEWTAB) && !self.tabs[i].private)
    }

    /// Pressing a tab to drag it selects it, which hides the new tab page it was meant for. Pulled
    /// out of the strip, that page (`was`) comes back with "Add site" lit up.
    pub(crate) fn offer_add_site(&mut self, id: u32, was: u32) {
        if !self.can_be_a_site(id) {
            return;
        }
        if self.active == id && was != id && self.is_new_tab(was) {
            self.dragged_from = Some(id);
            self.select(was);
        }
        if self.is_new_tab(self.active) {
            self.tab_script(self.active, "window.dragSite && dragSite(true)");
        }
    }

    /// Back into the strip, or let go with nothing done: the dragged tab is shown again.
    pub(crate) fn end_add_site(&mut self, id: u32) {
        self.clear_drop_marks();
        if self.dragged_from.take() == Some(id) {
            self.select(id);
        }
    }

    /// "Drop here" goes back to "Add site" on every new tab page, however the drag ended.
    pub(crate) fn clear_drop_marks(&self) {
        const OFF: &str = "window.dragSite && dragSite(false)";
        for t in self.tabs.iter().filter(|t| t.url.starts_with(NEWTAB)) {
            let _ = t.view.evaluate_script(OFF);
        }
        if let Some(home) = &self.home {
            let _ = home.view().evaluate_script(OFF);
        }
    }

    /// Let go over a new tab page: the page says whether that was on its sites.
    pub(crate) fn ask_add_site(&mut self, id: u32, at: (i32, i32)) -> bool {
        if id == self.active || !self.can_be_a_site(id) || !self.is_new_tab(self.active) {
            return false;
        }
        let (Ok(origin), Some(page)) = (self.window.inner_position(), self.active_tab()) else { return false };
        let scale = self.window.scale_factor();
        let (left, top, width, height) = self.content_area();
        let (x, y) = ((at.0 - origin.x) as f64 / scale - left, (at.1 - origin.y) as f64 / scale - top);
        if x < 0.0 || y < 0.0 || x > width || y > height {
            return false;
        }
        let zoom = page.zoom.max(0.1);
        let proxy = self.proxy.clone();
        let ask = format!("!!(window.dropSite && dropSite({}, {}))", x / zoom, y / zoom);
        page.view.evaluate_script_with_callback(&ask, move |answer| {
            let _ = proxy.send_event(Ev::SiteDrop(id, at, answer == "true"));
        }).is_ok()
    }

    pub(crate) fn site_dropped(&mut self, id: u32, at: (i32, i32), taken: bool) {
        self.dragged_from = None;
        if !taken {
            self.tear_off_at(id, at);
            return;
        }
        self.ghost = None;
        self.clear_drop_marks();
        self.put_tab_back(id);
        // The page saves it, after asking if it has that site already.
        if let Some(i) = self.tab_index(id) {
            let give = format!("window.takeSite && takeSite({}, {})", json!(self.tabs[i].url), json!(self.tabs[i].title));
            self.tab_script(self.active, &give);
        }
    }

    pub(crate) fn tear_off_at(&mut self, id: u32, at: (i32, i32)) {
        self.clear_drop_marks();
        let Some(i) = self.tab_index(id) else { return };
        let own = hwnd_of(&self.window);
        // The floating card stops where it was let go.
        let card = self.ghost.take().filter(|(t, _)| *t == id);
        if let Some((_, g)) = &card {
            g.hold();
        }
        if let Some(other) = window_under(at, own) {
            // One of this program's windows, on its top bar: the tab moves there with its page.
            if is_ours(other) {
                if along_bar(other, at, self.tabs[i].private).is_some() {
                    self.ghost = card;
                    self.requests.push(Request::MoveTab { tab: id, to: other.0 as isize, at });
                    return;
                }
            } else if crate::tor::is_window() {
                // A Tor tab stays in Tor: any other program would load it without.
                self.put_tab_back(id);
                self.notice("info", "Tor tabs stay here", "A tab cannot leave a Tor window, so nothing loads outside Tor.");
                return;
            } else {
                // Another program's (a Tor window, say): it loads the address again.
                let t = &self.tabs[i];
                let torn = Torn { url: t.url.clone(), private: t.private, pinned: t.pinned, muted: t.muted, zoom: t.zoom, at };
                if store::is_web_url(&torn.url) && hand_over(other, own, &torn.to_line()) {
                    self.handed_over(id, other);
                    return;
                }
            }
        }
        // The only tab: the window itself goes where the tab was let go.
        if self.tabs.len() == 1 {
            if !self.fullscreen {
                self.window.set_maximized(false);
                move_to(&self.window, at, None, tabs_at_bottom(own));
            }
            self.put_tab_back(id);
            return;
        }
        self.ghost = card; // stays until the new window is there
        self.requests.push(Request::TearOut { tab: id, at: Some(at) });
    }

    /// Another program's window took the tab.
    fn handed_over(&mut self, id: u32, other: HWND) {
        raise(other);
        let closed = self.closed.clone(); // moved, not closed: nothing to reopen
        // Closing a tab hands the keyboard to its neighbour, which would pull this window back over
        // the one the tab went to.
        self.handing_off = true;
        self.close_tab(id);
        self.handing_off = false;
        self.closed = closed;
    }

    /// A tab from another program's window was let go on our top bar, `x` pixels from the left. The
    /// tab strip is asked where that is.
    pub(crate) fn tab_dropped(&mut self, line: String, x: i32) {
        let x = x as f64 / self.window.scale_factor() - self.edge();
        let proxy = self.proxy.clone();
        let _ = self.chrome.evaluate_script_with_callback(&format!("window.__dropSpot ? __dropSpot({x}) : [0, 0]"), move |answer| {
            let at: Vec<u32> = serde_json::from_str(&answer).unwrap_or_default();
            let _ = proxy.send_event(Ev::Adopt(line.clone(), at.first().copied().unwrap_or(0), at.get(1).copied().unwrap_or(0)));
        });
    }

    /// A tab from another window is held over our top bar (or no longer is): the strip shows where
    /// it would land.
    pub(crate) fn tab_hover(&mut self, over: Option<(i32, String)>) {
        let js = match over {
            Some((x, title)) => format!("window.__dragOver && __dragOver({}, {})", x as f64 / self.window.scale_factor() - self.edge(), json!(title)),
            None => "window.__dragOver && __dragOver(null)".into(),
        };
        let _ = self.chrome.evaluate_script(&js);
    }

    /// The tab stays in this window after all: it drops back into the strip.
    pub(crate) fn put_tab_back(&self, id: u32) {
        self.strip_script(&format!("window.__tabBack && __tabBack({id})"));
    }

    /// Opens a tab that came from another program's window.
    pub(crate) fn adopt(&mut self, line: &str, before: u32, group: u32) {
        let Some(torn) = Torn::from_line(line) else { return };
        self.hide_overlay(false);
        let id = crate::next_tab_id();
        let restoring = std::mem::replace(&mut self.restoring, true); // moving a tab is never refused
        self.open_tab_ex(&torn.url, torn.private, torn.pinned, true);
        self.restoring = restoring;
        let Some(i) = self.tab_index(id) else { return };
        if torn.muted {
            self.toggle_mute(id);
        }
        self.zoom_tab(i, torn.zoom);
        self.drop_tab(id, before, group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_survives_the_trip_to_another_window() {
        let torn = Torn { url: "https://example.com/a?b=\"c\"".into(), private: true, pinned: true, muted: false, zoom: 1.5, at: (-900, 40) };
        let line = torn.to_line();
        assert!(!line.contains('\n'));
        let got = Torn::from_line(&line).unwrap();
        assert_eq!((got.url, got.private, got.pinned, got.muted), (torn.url, true, true, false));
        assert_eq!((got.zoom, got.at), (1.5, (-900, 40)));
        // Only web addresses are opened, whatever arrives.
        assert!(Torn::from_line(r#"{"url":"file:///C:/Windows/win.ini"}"#).is_none());
        assert!(Torn::from_line("").is_none());
    }

    #[test]
    fn the_new_window_stays_on_the_screen() {
        let screen = (0, 0, 1920, 1040);
        // Under the pointer.
        assert_eq!(place((600, 300), (1000, 700), (130, 22), screen), (470, 278, 1000, 700));
        // Let go near a corner: pushed back inside.
        assert_eq!(place((1900, 1030), (1000, 700), (130, 22), screen), (920, 340, 1000, 700));
        assert_eq!(place((5, 2), (1000, 700), (130, 22), screen), (0, 0, 1000, 700));
        // A screen to the left, smaller than the window.
        assert_eq!(place((-500, 100), (1600, 1200), (130, 22), (-1280, 0, 0, 680)), (-1280, 0, 1280, 680));
    }
}
