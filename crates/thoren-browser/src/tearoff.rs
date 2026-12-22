//! A tab dragged out of the tab strip (or "Move to new window") gets a window of its own.
//!
//! A new window is a second copy of the program, so the page is loaded again there. It is started as
//! soon as the tab leaves the strip and waits hidden, so letting go shows it at once. The address is
//! handed over through a pipe, not on the command line where other programs could read it, and the
//! tab is closed here only once the new window says it has it.
//!
//! Let go on another browser window's top bar, the tab moves into that window instead: it is sent
//! as a window message, and the other window takes it only if the point really is on its bar. While
//! the tab is still held over that bar, the window is told, so it can open a space for it.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use serde_json::{json, Value};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsIconic, ShowWindow, SW_RESTORE, AllowSetForegroundWindow,GetAncestor, GetClientRect, GetCursorPos, GetPropW, SendMessageTimeoutW, SetForegroundWindow, SetPropW, SetWindowPos, WindowFromPoint, GA_ROOT, HWND_NOTOPMOST, HWND_TOPMOST, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_COPYDATA};

use crate::{hwnd_of, store, App, Ev, NEWTAB};

/// Marks our windows, and the messages that carry a tab from one to another.
fn prop() -> HSTRING {
    HSTRING::from(format!("ThorenBrowserWindow.{}", crate::profiles::current()))
}
const CARRIES_A_TAB: usize = 0x4158_5442;
const HOLDS_A_TAB_HERE: usize = 0x4158_5448;
const TOOK_IT_AWAY: usize = 0x4158_544C;
const PLEASE_LEAVE: usize = 0x4158_4C56;
/// A space is open in our tab strip for a tab held over it.
static HOVERED: AtomicBool = AtomicBool::new(false);
/// How far down this window's top bar reaches, in pixels, and whether it is a private window.
static TOP: AtomicI32 = AtomicI32::new(0);
/// Where that bar starts: below the top of the window when the tabs are at the bottom.
static FROM: AtomicI32 = AtomicI32::new(0);
static PRIVATE: AtomicBool = AtomicBool::new(false);

/// Where the pointer ends up on the new window: over its first tab.
const GRAB: (f64, f64) = (130.0, 22.0);

/// The tab a new window is started for.
pub struct Torn {
    pub url: String,
    pub private: bool,
    pub pinned: bool,
    pub muted: bool,
    pub zoom: f64,
    /// Where it was let go, on the screen.
    pub at: (i32, i32),
    /// How big the window it came from is.
    pub size: (f64, f64),
    /// It was the last tab of the window that saves the session, so the receiver takes that on.
    pub saver: bool,
}

impl Torn {
    fn to_line(&self) -> String {
        json!({"url": self.url, "private": self.private, "pinned": self.pinned, "muted": self.muted, "zoom": self.zoom,
               "x": self.at.0, "y": self.at.1, "w": self.size.0, "h": self.size.1, "saver": self.saver})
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
            size: (num("w", 1320.0).clamp(560.0, 8000.0), num("h", 860.0).clamp(420.0, 8000.0)),
            saver: flag("saver"),
        })
    }
}

/// A window started while a tab is still being dragged out. It waits hidden to be told which tab and
/// where; closing its input ends it.
pub struct Spare {
    /// The tab being dragged.
    tab: u32,
    child: Option<Child>,
}

impl Spare {
    /// The process, if it is still waiting.
    fn take_waiting(mut self) -> Option<Child> {
        let mut child = self.child.take()?;
        matches!(child.try_wait(), Ok(None)).then_some(child)
    }

    /// Stops it now, as when this window closes.
    pub fn stop(mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Spare {
    fn drop(&mut self) {
        // Closing its input ends it. Anything still there a while later is stopped.
        if let Some(mut child) = self.child.take() {
            drop(child.stdin.take());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                if matches!(child.try_wait(), Ok(None)) {
                    let _ = child.kill();
                }
                let _ = child.wait();
            });
        }
    }
}

/// Starts a window for a tab. A spare one waits hidden until it is told which.
fn new_window(private: bool, spare: bool) -> std::io::Result<Child> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--tear").args(crate::profiles::args()).stdin(Stdio::piped()).stdout(Stdio::piped());
    if spare {
        command.arg("--spare");
        // It has to know before the tab arrives: a private window is set up differently.
        if private {
            command.arg("--private-window");
        }
    }
    command.spawn()
}

/// In a spare window: waits for its tab. None when the drag ended some other way.
pub fn wait_for_tab() -> Option<String> {
    let mut line = String::new();
    std::io::stdin().lock().take(64 * 1024).read_line(&mut line).ok()?;
    Torn::from_line(&line).map(|_| line)
}

/// Where a window of this size lands when let go at `at`.
fn landing(at: (i32, i32), size: (f64, f64), scale: f64) -> Option<RECT> {
    let work = work_area(at)?;
    let size = ((size.0 * scale) as i32, (size.1 * scale) as i32);
    let (x, y, w, h) = place(at, size, grab_on(scale, size.1), work);
    Some(RECT { left: x, top: y, right: x + w, bottom: y + h })
}

/// In the new window: the tab it was started for, if that is why it was started.
pub fn receive() -> Option<Torn> {
    if !crate::switch("--tear") {
        return None;
    }
    let mut line = String::new();
    std::io::stdin().lock().take(64 * 1024).read_line(&mut line).ok()?;
    Torn::from_line(&line)
}

/// In the new window: tells the old one the tab has arrived, and which window has it.
pub fn confirm(window: HWND) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "ready {}", window.0 as usize);
    let _ = out.flush();
}

/// The window in a "ready" line.
fn arrived_in(line: &str) -> Option<usize> {
    line.trim().strip_prefix("ready ")?.parse().ok().filter(|&w| w != 0)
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
    HSTRING::from(format!("ThorenBrowserWindow.{profile}"))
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

/// Lets other browser windows find this one and hand it a tab.
pub fn listen(window: HWND, private: bool, proxy: EventLoopProxy<Ev>) {
    PRIVATE.store(private, Ordering::Relaxed);
    unsafe {
        let _ = SetPropW(window, &prop(), Some(HANDLE(std::ptr::without_provenance_mut(1))));
        let data = Box::into_raw(Box::new(proxy)) as usize; // lives as long as the window
        let _ = SetWindowSubclass(window, Some(incoming), 1, data);
    }
}

/// How far down the tab strip and toolbar reach; 0 while they are hidden.
pub fn set_band(from: i32, to: i32) {
    FROM.store(from, Ordering::Relaxed);
    TOP.store(to, Ordering::Relaxed);
}

/// How far along our top bar a point on the screen is, if a tab may be dropped there.
fn along_bar(window: HWND, at: (i32, i32), private: bool) -> Option<i32> {
    let mut at = POINT { x: at.0, y: at.1 };
    let mut area = RECT::default();
    unsafe {
        if !ScreenToClient(window, &mut at).as_bool() || GetClientRect(window, &mut area).is_err() {
            return None;
        }
    }
    let on_bar = at.x >= 0 && at.x < area.right && at.y >= FROM.load(Ordering::Relaxed) && at.y < TOP.load(Ordering::Relaxed);
    // A private window takes private tabs only.
    (on_bar && (private || !PRIVATE.load(Ordering::Relaxed))).then_some(at.x)
}

/// Answers 1 to a tab let go on our top bar, which tells the sender to close its own, and to one
/// held over it that we would take.
unsafe extern "system" fn incoming(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, data: usize) -> LRESULT {
    unsafe {
        if msg != WM_COPYDATA {
            return DefSubclassProc(window, msg, wparam, lparam);
        }
        let sent = &*(lparam.0 as *const COPYDATASTRUCT);
        if sent.cbData > 64 * 1024 || sent.lpData.is_null() {
            return LRESULT(0);
        }
        let line = String::from_utf8_lossy(std::slice::from_raw_parts(sent.lpData as *const u8, sent.cbData as usize)).into_owned();
        let proxy = &*(data as *const EventLoopProxy<Ev>);
        let close_space = || {
            if HOVERED.swap(false, Ordering::Relaxed) {
                let _ = proxy.send_event(Ev::Hover(None));
            }
        };
        match sent.dwData {
            CARRIES_A_TAB => {
                let Some(torn) = Torn::from_line(&line) else { return LRESULT(0) };
                let Some(x) = along_bar(window, torn.at, torn.private) else { return LRESULT(0) };
                HOVERED.store(false, Ordering::Relaxed);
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
                HOVERED.store(true, Ordering::Relaxed);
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

/// Puts a window where a tab was let go, all of it on that screen.
pub fn move_to(window: &Window, at: (i32, i32), size: Option<(f64, f64)>) {
    // Onto that screen first, so the size follows its scaling.
    window.set_outer_position(PhysicalPosition::new(at.0, at.1));
    if let Some((w, h)) = size {
        window.set_inner_size(LogicalSize::new(w, h));
    }
    let Some(work) = work_area(at) else { return };
    let scale = window.scale_factor();
    let now = window.outer_size();
    let (x, y, w, h) = place(at, (now.width as i32, now.height as i32), grab_on(scale, now.height as i32), work);
    if (w, h) != (now.width as i32, now.height as i32) {
        window.set_inner_size(PhysicalSize::new(w, h));
    }
    window.set_outer_position(PhysicalPosition::new(x, y));
}

/// Where the pointer is on a window `height` tall when its first tab is under it.
fn grab_on(scale: f64, height: i32) -> (i32, i32) {
    let in_from_edge = (GRAB.1 * scale) as i32;
    ((GRAB.0 * scale) as i32, if FROM.load(Ordering::Relaxed) > 0 { height - in_from_edge } else { in_from_edge })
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
        if !self.can_be_a_site(id) || self.tearing.contains(&id) {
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

    /// A tab is being dragged out of the strip: a window for it starts now, not when it is let go.
    pub(crate) fn warm_spare(&mut self, id: u32) {
        if self.spare.as_ref().is_some_and(|s| s.tab == id) {
            return;
        }
        self.spare = None;
        let Some(i) = self.tab_index(id) else { return };
        let t = &self.tabs[i];
        // Only where letting go would open a new window.
        if self.tabs.len() < 2 || !store::is_web_url(&t.url) || self.restart_needed || crate::tor::is_window() {
            return;
        }
        self.spare = new_window(t.private, true).ok().map(|child| Spare { tab: id, child: Some(child) });
    }

    /// The tab this window was started ahead for has been let go: it is shown.
    pub(crate) fn show_spare(&mut self, line: &str) {
        let Some(t) = Torn::from_line(line) else { std::process::exit(0) };
        let own = hwnd_of(&self.window);
        move_to(&self.window, t.at, Some(t.size));
        listen(own, t.private, self.proxy.clone());
        self.window.set_visible(true);
        let restoring = std::mem::replace(&mut self.restoring, true); // moving a tab is never refused
        self.open_tab_ex(&t.url, t.private, t.pinned, true);
        self.restoring = restoring;
        if !self.tabs.is_empty() {
            if t.muted {
                self.toggle_mute(self.active);
            }
            self.zoom_tab(0, t.zoom);
        }
        self.layout();
        raise(own); // in front of the window it came from
        confirm(own);
    }

    pub(crate) fn tear_off_at(&mut self, id: u32, at: (i32, i32)) {
        self.clear_drop_marks();
        let Some(i) = self.tab_index(id) else { return };
        if self.tearing.contains(&id) {
            return;
        }
        // A Tor tab stays in its Tor window: any other window would load it without Tor.
        if crate::tor::is_window() {
            self.ghost = None;
            self.spare = None;
            self.put_tab_back(id);
            self.notice("info", "Tor tabs stay here", "A tab cannot leave a Tor window, so nothing loads outside Tor.");
            return;
        }
        let size = if self.window.is_maximized() || self.fullscreen {
            (1320.0, 860.0)
        } else {
            let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
            (s.width, s.height)
        };
        let last = self.tabs.len() == 1;
        let t = &self.tabs[i];
        let web = store::is_web_url(&t.url);
        let mut torn = Torn { url: t.url.clone(), private: t.private, pinned: t.pinned, muted: t.muted, zoom: t.zoom, at, size, saver: last && self.mark.first };
        let own = hwnd_of(&self.window);
        // The floating card stops where it was let go.
        let card = self.ghost.take().filter(|(t, _)| *t == id);
        if let Some((_, g)) = &card {
            g.hold();
        }
        // A window started during the drag, if this tab's and still waiting.
        let spare = self.spare.take().filter(|s| s.tab == id);
        if let Some(other) = window_under(torn.at, own).filter(|_| web) {
            if hand_over(other, own, &torn.to_line()) {
                raise(other);
                self.handed_over(id, torn.private, other.0 as usize);
                return;
            }
        }
        // The only tab: the window itself goes where the tab was let go.
        if last {
            if !self.fullscreen {
                self.window.set_maximized(false);
                move_to(&self.window, torn.at, None);
            }
            self.put_tab_back(id);
            return;
        }
        if !web {
            self.put_tab_back(id);
            return;
        }
        if self.restart_needed {
            self.put_tab_back(id);
            self.notice("warn", "Restart needed", "Some settings need a restart first. Choose Restart now in Settings, then move the tab.");
            return;
        }
        torn.saver = false;
        if let (Some((_, g)), Some(to)) = (&card, landing(torn.at, torn.size, self.window.scale_factor())) {
            g.land(to);
        }
        let child = spare.and_then(Spare::take_waiting).map_or_else(|| new_window(torn.private, false), Ok);
        let pipes = child.ok().and_then(|mut c| {
            // This window is in front, so it is the one that may let the new one come forward.
            unsafe {
                let _ = AllowSetForegroundWindow(c.id());
            }
            c.stdin.take().zip(c.stdout.take())
        });
        let Some((mut to, from)) = pipes else {
            self.put_tab_back(id);
            return;
        };
        if writeln!(to, "{}", torn.to_line()).is_err() {
            self.put_tab_back(id);
            return;
        }
        drop(to);
        self.tearing.insert(id);
        self.ghost = card; // stays until the new window is there
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = BufReader::new(from).read_line(&mut line);
            let _ = proxy.send_event(Ev::Torn(id, arrived_in(&line).filter(|_| read.is_ok())));
        });
    }

    /// Another window took the tab.
    fn handed_over(&mut self, id: u32, private: bool, other: usize) {
        if self.tabs.len() == 1 {
            self.mark.first = false; // the other window saves the session from now on
        }
        if !private {
            self.torn_off(id, Some(other));
            return;
        }
        // Closed a moment later, so the other window joins the private session before ours leaves it.
        self.tearing.insert(id);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = proxy.send_event(Ev::Torn(id, Some(other)));
        });
    }

    /// A tab from another window was let go on our top bar, `x` pixels from the left. The tab strip
    /// is asked where that is.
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
    fn put_tab_back(&self, id: u32) {
        self.strip_script(&format!("window.__tabBack && __tabBack({id})"));
    }

    /// Opens a tab that came from another window.
    pub(crate) fn adopt(&mut self, line: &str, before: u32, group: u32) {
        let Some(torn) = Torn::from_line(line) else { return };
        if torn.saver {
            self.mark.first = true;
        }
        self.hide_overlay(false);
        let id = self.next_id;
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

    /// Another window (`to`) has the tab, or the new one could not open and the tab stays here.
    pub(crate) fn torn_off(&mut self, id: u32, to: Option<usize>) {
        self.tearing.remove(&id);
        if self.ghost.as_ref().is_some_and(|(t, _)| *t == id) {
            self.ghost = None;
        }
        let Some(window) = to else {
            self.put_tab_back(id);
            return;
        };
        raise(HWND(window as *mut _));
        let closed = self.closed.clone(); // moved, not closed: nothing to reopen
        // Closing a tab hands the keyboard to its neighbour, which would pull this window back over
        // the one the tab went to.
        self.handing_off = true;
        self.close_tab(id);
        self.handing_off = false;
        self.closed = closed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_survives_the_trip_to_its_new_window() {
        let torn = Torn { url: "https://example.com/a?b=\"c\"".into(), private: true, pinned: true, muted: false, zoom: 1.5, at: (-900, 40), size: (1000.0, 700.0), saver: true };
        let line = torn.to_line();
        assert!(!line.contains('\n'));
        let got = Torn::from_line(&line).unwrap();
        assert_eq!((got.url, got.private, got.pinned, got.muted), (torn.url, true, true, false));
        assert_eq!((got.zoom, got.at, got.size, got.saver), (1.5, (-900, 40), (1000.0, 700.0), true));
        // Only web addresses are opened, whatever arrives.
        assert!(Torn::from_line(r#"{"url":"file:///C:/Windows/win.ini"}"#).is_none());
        assert!(Torn::from_line("").is_none());
    }

    #[test]
    fn only_a_ready_line_with_a_window_counts() {
        assert_eq!(arrived_in("ready 6620\r\n"), Some(6620));
        assert_eq!(arrived_in("ready 0"), None);
        assert_eq!(arrived_in("ready"), None);
        assert_eq!(arrived_in(""), None);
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
