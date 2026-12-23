//! Memory Saver. A tab left alone for a while is first put to sleep, and later unloaded: its page is
//! dropped altogether and loaded again when you go to it.
//!
//! Nothing is put to sleep or unloaded unless Memory Saver is on. With it on, when the computer runs
//! low on memory the tabs that have been left alone longest go sooner, a couple at a time. Tabs
//! reopened at start are not loaded until you go to them, as in other browsers.
//!
//! Only a tab where nothing is going on is touched. Freezing or reloading a quiz, an exam or a
//! meeting can lose it for good, so those, and anything you typed into, are left alone.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use thoren_engine::{Rect, View, WebView};

use thoren_core::web;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::{pages, shields, store, App, Ev, Tab};

const SLEEP_AFTER: Duration = Duration::from_secs(10 * 60);
const UNLOAD_AFTER: Duration = Duration::from_secs(30 * 60);
/// With the computer short of memory, a tab left alone this long may be unloaded.
const PRESSURE_AFTER: Duration = Duration::from_secs(5 * 60);
/// Tabs unloaded at a time while the computer is short of memory.
const PRESSURE_BATCH: usize = 2;
/// This many tabs behind the one in front may stay loaded until they have been idle that long.
const KEEP_LOADED: usize = 10;
const EVERY: Duration = Duration::from_secs(10);
/// Watches each page for what must not be interrupted (see the file).
pub const BUSY_SCRIPT: &str = include_str!("busy.js");
/// A page that cannot answer counts as busy.
const ASK: &str = "window.__thorenBusy ? __thorenBusy() : true";

/// Test builds only: pretend the computer is short of memory.
#[cfg(debug_assertions)]
pub static FAKE_LOW: AtomicBool = AtomicBool::new(false);

/// Short of memory: under 1 GB free, or under a tenth of it.
fn is_low(free: u64, total: u64) -> bool {
    total > 0 && (free < 1 << 30 || free < total / 10)
}

fn computer_is_low() -> bool {
    #[cfg(debug_assertions)]
    if FAKE_LOW.load(Ordering::Relaxed) {
        return true;
    }
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() && is_low(status.ullAvailPhys, status.ullTotalPhys)
}
/// Meetings, quizzes and exams, by their address: some can only be joined or attempted once.
pub fn must_stay(url: &str) -> bool {
    const SITES: &[&str] = &[
        "zoom.us", "zoom.com", "meet.google.com", "teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "webex.com",
        "gotomeeting.com", "whereby.com", "meet.jit.si", "classroom.google.com", "instructure.com", "blackboard.com", "schoology.com",
        "kahoot.it", "quizizz.com", "wayground.com", "socrative.com", "nearpod.com", "forms.gle", "forms.office.com", "forms.cloud.microsoft",
        "proctorio.com", "examity.com", "testportal.net", "hackerrank.com", "codility.com",
    ];
    // Whole words in the address after the site, as in Moodle's /mod/quiz/attempt.php.
    const WORDS: &[&str] = &["quiz", "quizzes", "exam", "exams", "assessment", "assessments", "attempt", "meeting", "forms"];
    let host = shields::host_of(url);
    if SITES.iter().any(|site| web::is_within(&host, site)) {
        return true;
    }
    let after = url.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map_or("", |(_, path)| path);
    // Not what follows a "?", where search words end up; a "#" route in a web app does count.
    let (before, route) = after.split_once('#').unwrap_or((after, ""));
    let path = before.split('?').next().unwrap_or("");
    [path, route].iter().any(|part| part.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|word| WORDS.contains(&word)))
}

/// The one new tab page that every new tab shares, as in other browsers: its page, and the tab it is
/// showing right now. A page of its own would cost each new tab a whole process.
pub struct Home {
    view: WebView,
    owner: Arc<AtomicU32>,
}

impl Home {
    pub fn new(view: WebView, owner: Arc<AtomicU32>) -> Rc<Home> {
        Rc::new(Home { view, owner })
    }
    pub fn owner(&self) -> u32 {
        self.owner.load(Ordering::Relaxed)
    }
    /// The tab that has the page now. True if it was another tab before.
    pub fn claim(&self, id: u32) -> bool {
        self.owner.swap(id, Ordering::Relaxed) != id
    }
    pub fn view(&self) -> &WebView {
        &self.view
    }
}

/// A tab's web page: its own, the shared new tab page, or nothing while the tab is unloaded. Calls
/// that mean nothing without a page do nothing; the shared page answers only the tab showing it.
pub struct Page {
    own: Option<WebView>,
    home: Option<(u32, Rc<Home>)>,
}

impl Page {
    pub fn new(view: WebView) -> Self {
        Page { own: Some(view), home: None }
    }
    pub fn unloaded() -> Self {
        Page { own: None, home: None }
    }
    pub fn shared(id: u32, home: Rc<Home>) -> Self {
        Page { own: None, home: Some((id, home)) }
    }
    /// Shows the shared new tab page and has no page of its own.
    pub fn is_home(&self) -> bool {
        self.home.is_some()
    }
    /// The page this tab controls right now.
    fn mine(&self) -> Option<&WebView> {
        self.own.as_ref().or_else(|| self.home.as_ref().filter(|(id, h)| h.owner() == *id).map(|(_, h)| h.view()))
    }
    /// The shared new tab page was made again: this tab now looks at the new one.
    pub(crate) fn rehome(&mut self, old: &Rc<Home>, new: &Rc<Home>) {
        if let Some((_, home)) = self.home.as_mut().filter(|(_, home)| Rc::ptr_eq(home, old)) {
            *home = new.clone();
        }
    }
    /// A page of its own.
    pub fn get(&self) -> Option<&WebView> {
        self.own.as_ref()
    }
    pub fn loaded(&self) -> bool {
        self.own.is_some()
    }
    /// The view on screen for this tab: its own, or the shared new tab page while it is this tab's.
    pub(crate) fn on_screen(&self) -> Option<&WebView> {
        self.mine()
    }
    /// Above the other pages: a glance sits on the page it came from.
    pub fn on_top(&self) {
        if let Some(v) = self.get() {
            crate::bring_to_front(v);
        }
    }

    /// A handle to the tab's own page.
    pub fn handle(&self) -> Option<View> {
        self.get().map(|v| v.handle())
    }
    /// A handle to the page the tab shows now: its own, or the shared new tab page while it is
    /// this tab's.
    pub fn shown(&self) -> Option<View> {
        self.mine().map(|v| v.handle())
    }
    pub fn url(&self) -> Option<String> {
        self.get().and_then(|v| v.url().ok())
    }
    fn with(&self, act: impl FnOnce(&WebView) -> thoren_engine::Result<()>) -> thoren_engine::Result<()> {
        self.mine().map_or(Ok(()), act)
    }
    /// Where the engine really has this page.
    pub fn bounds(&self) -> Option<Rect> {
        self.mine().and_then(|v| v.bounds().ok())
    }
    pub fn set_bounds(&self, bounds: Rect) -> thoren_engine::Result<()> {
        self.with(|v| v.set_bounds(bounds))
    }
    /// Cuts the page to a rounded shape (a radius of 0 gives the square one back).
    pub fn round(&self, width: f64, height: f64, radius: f64, scale: f64) {
        if let Some(v) = self.mine() {
            crate::round_corners(v, width, height, radius, scale);
        }
    }
    /// Cuts the page to its top left part, while a panel slides over the rest.
    pub fn clip(&self, width: f64, height: f64, radius: f64, scale: f64) {
        if let Some(v) = self.mine() {
            crate::clip_view(v, 0.0, width, height, radius, scale);
        }
    }
    pub fn set_visible(&self, visible: bool) -> thoren_engine::Result<()> {
        self.with(|v| v.set_visible(visible))
    }
    pub fn focus(&self) -> thoren_engine::Result<()> {
        self.with(|v| v.focus())
    }
    pub fn load_url(&self, url: &str) -> thoren_engine::Result<()> {
        self.with(|v| v.load_url(url))
    }
    pub fn zoom(&self, factor: f64) -> thoren_engine::Result<()> {
        self.with(|v| v.zoom(factor))
    }
    pub fn reload(&self) -> thoren_engine::Result<()> {
        self.with(|v| v.reload())
    }
    pub fn print(&self) -> thoren_engine::Result<()> {
        self.with(|v| v.print())
    }
    pub fn clear_all_browsing_data(&self) -> thoren_engine::Result<()> {
        match self.get() {
            Some(v) => v.clear_all_browsing_data(),
            None => Ok(()),
        }
    }
    pub fn evaluate_script(&self, js: &str) -> thoren_engine::Result<()> {
        self.with(|v| v.evaluate_script(js))
    }
    /// Fails without a page, as the answer would never come.
    pub fn evaluate_script_with_callback(&self, js: &str, answer: impl Fn(String) + Send + 'static) -> thoren_engine::Result<()> {
        match self.mine() {
            Some(v) => v.evaluate_script_with_callback(js, answer),
            None => Err(thoren_engine::Error::Closed),
        }
    }
    pub fn go_back(&self) -> thoren_engine::Result<()> {
        self.with(|v| v.go_back())
    }
    pub fn go_forward(&self) -> thoren_engine::Result<()> {
        self.with(|v| v.go_forward())
    }
    pub fn can_go_back(&self) -> thoren_engine::Result<bool> {
        self.get().map_or(Ok(false), |v| v.can_go_back())
    }
    pub fn can_go_forward(&self) -> thoren_engine::Result<bool> {
        self.get().map_or(Ok(false), |v| v.can_go_forward())
    }
    pub fn open_devtools(&self) {
        if let Some(v) = self.mine() {
            v.open_devtools();
        }
    }
}
impl App {
    /// The shared new tab page, made when the first new tab needs it.
    fn ensure_home(&mut self) -> Option<Rc<Home>> {
        if let Some(h) = &self.home {
            return Some(h.clone());
        }
        let owner = Arc::new(AtomicU32::new(0));
        let (assets, proxy, who) = (self.assets.clone(), self.proxy.clone(), owner.clone());
        let (proxy_nav, who_nav) = (self.proxy.clone(), owner.clone());
        let (proxy_drop, who_drop) = (self.proxy.clone(), owner.clone());
        let bounds = self.content_rect();
        let bg = self.frame_bg();
        // Made again from the Customize panel, the panel opens again where it was.
        let start = match self.custom_at.take() {
            Some((at, when)) if when.elapsed() < std::time::Duration::from_secs(2) => format!("{}#custom={at}", crate::NEWTAB),
            _ => crate::NEWTAB.to_string(),
        };
        let view = thoren_engine::WebViewBuilder::new_with_web_context(&mut self.ctx)
            .with_url(start)
            .with_bounds(bounds)
            .with_see_through(bg.3 == 0)
            .with_custom_protocol("thoren".into(), move |_, req| pages::serve(&req, &assets))
            .with_ipc_handler(move |req: thoren_engine::http::Request<String>| {
                let body = req.into_body();
                let _ = match crate::gaming::keys::message(&body) {
                    Some(kind) => proxy.send_event(Ev::Typed(kind)),
                    None => proxy.send_event(Ev::Home(who.load(Ordering::Relaxed), body)),
                };
            })
            .with_initialization_script(crate::gaming::keys::SCRIPT)
            .with_navigation_handler(move |u| {
                if pages::is_internal(&u) {
                    return true;
                }
                if store::is_web_url(&u) {
                    let _ = proxy_nav.send_event(Ev::LeaveHome(who_nav.load(Ordering::Relaxed), u));
                } else if let Some(path) = crate::media::file_of(&u).filter(|p| p.is_file()) {
                    // A file dropped on the new tab page.
                    let _ = proxy_nav.send_event(Ev::OpenFile(who_nav.load(Ordering::Relaxed), vec![path]));
                }
                false
            })
            .with_new_window_req_handler(move |u, _| {
                // A dropped file arrives here too. Nothing else may open a window from this page.
                if let Some(path) = crate::media::file_of(&u) {
                    let _ = proxy_drop.send_event(Ev::OpenFile(who_drop.load(Ordering::Relaxed), vec![path]));
                }
                thoren_engine::NewWindowResponse::Deny
            })
            .with_background_color(bg)
            .with_https_scheme(true)
            .with_additional_browser_args(self.args.clone())
            .with_browser_extensions_enabled(self.extensions_on)
            .with_browser_accelerator_keys(true)
            .with_hotkeys_zoom(false)
            .with_devtools(cfg!(debug_assertions))
            .with_focused(false)
            .build_as_child(&self.window)
            .ok()?;
        crate::windows_host::watch_keys(&view, self.proxy.clone());
        crate::unreachable::watch_crashes(&view, self.proxy.clone());
        crate::windows_host::watch_focus(&view, self.proxy.clone());
        crate::windows_host::watch_shared_focus(&view, owner.clone(), self.proxy.clone());
        let _ = view.set_visible(false);
        let home = Home::new(view, owner);
        self.home = Some(home.clone());
        Some(home)
    }

    /// A new tab that shows the shared new tab page.
    pub(crate) fn home_tab(&mut self, id: u32) -> Option<Tab> {
        let home = self.ensure_home()?;
        Some(Tab {
            capture: "",
            screen_allowed: false,
            id,
            view: Page::shared(id, home),
            title: "New tab".into(),
            url: crate::NEWTAB.into(),
            private: false,
            loading: false,
            pinned: false,
            group: 0,
            muted: false,
            asleep: false,
            clean: false,
            used: Instant::now(),
            net: Default::default(),
            stats: Default::default(),
            redirects: 0,
            redirect: String::new(),
            traps: 0,
            trap_script: Default::default(),
            calm_script: Default::default(),
            zoom: 1.0,
            can_back: false,
            can_fwd: false,
            noted: (String::new(), String::new(), Instant::now()),
            route: self.proxy.clone(),
        })
    }

    /// Gives the shared new tab page to the tab now in front, empty as a new tab should be. A second
    /// new tab in view (split view) gets a page of its own.
    pub(crate) fn settle_home(&mut self) {
        let Some(home) = self.home.clone() else { return };
        let front = self.active;
        if self.tab_index(front).is_some_and(|i| self.tabs[i].view.is_home()) && home.claim(front) {
            let _ = home.view().evaluate_script("window.__ntReset && __ntReset()");
            self.page_sizes.home_moved();
        }
        let extra: Vec<u32> = self.tabs.iter().filter(|t| t.view.is_home() && t.id != home.owner() && self.page_visible(t.id)).map(|t| t.id).collect();
        for id in extra {
            self.leave_home(id, crate::NEWTAB);
        }
    }

    /// The shared new tab page, made again, with the old one over it until it has drawn.
    pub(crate) fn remake_home(&mut self, now: Instant) {
        let Some(old) = self.home.take() else { return };
        let Some(new) = self.ensure_home() else {
            self.home = Some(old);
            return;
        };
        for t in &mut self.tabs {
            t.view.rehome(&old, &new);
        }
        new.claim(old.owner());
        crate::under(new.view(), old.view());
        self.retiring.push((crate::Retired::Home(old), now));
    }

    /// One of Thoren's see-through pages goes to a website: the tab gets an ordinary page for it.
    pub(crate) fn leave_clear(&mut self, id: u32, url: &str) {
        let Some(was) = self.tabs.iter().find(|t| t.id == id && t.view.get().is_some_and(|v| v.is_see_through())).map(|t| t.url.clone()) else { return };
        self.from_own.insert(id, was);
        self.replace_page(id, url, None);
    }

    /// Back past that website, to the page of Thoren's it was opened from.
    pub(crate) fn back_to_own(&mut self, id: u32) {
        let Some(url) = self.from_own.remove(&id) else { return };
        self.replace_page(id, &url, None);
    }

    /// Thoren's own page in a tab, drawn the other way.
    pub(crate) fn remake_tab(&mut self, id: u32, url: &str, now: Instant) {
        self.replace_page(id, url, Some(now));
    }

    /// Gives a tab a new page at `url`. With `retire`, the old one stays over it for a moment.
    fn replace_page(&mut self, id: u32, url: &str, retire: Option<Instant>) {
        let Some(i) = self.tab_index(id) else { return };
        let (private, zoom, bounds) = (self.tabs[i].private, self.page_zoom(url), self.page_rect(id));
        let Some(fresh) = self.build_page(id, url, private, bounds, zoom, None) else { return };
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        let old = std::mem::replace(&mut t.view, fresh.view);
        t.net = fresh.net;
        t.stats = fresh.stats;
        t.trap_script = fresh.trap_script;
        t.calm_script = fresh.calm_script;
        t.route = fresh.route;
        t.zoom = zoom;
        t.url = url.into();
        t.loading = true;
        t.can_back = self.from_own.contains_key(&id);
        t.can_fwd = false;
        if let Some(now) = retire {
            if let (Some(new), Some(before)) = (t.view.get(), old.get()) {
                crate::under(new, before);
            }
            self.retiring.push((crate::Retired::Page(old), now));
        }
        self.layout();
        self.push_state();
        if retire.is_none() && self.page_visible(id) {
            if let Some(i) = self.tab_index(id) {
                let _ = self.tabs[i].view.focus();
            }
        }
    }

    /// A new tab goes somewhere: it gets a page of its own for that.
    pub(crate) fn leave_home(&mut self, id: u32, url: &str) {
        let Some(i) = self.tab_index(id).filter(|i| self.tabs[*i].view.is_home()) else { return };
        let (private, zoom, bounds) = (self.tabs[i].private, self.page_zoom(url), self.page_rect(id));
        let Some(fresh) = self.build_page(id, url, private, bounds, zoom, None) else { return };
        if let Some(home) = self.home.as_ref().filter(|h| h.owner() == id) {
            let _ = home.view().set_visible(false);
        }
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.view = fresh.view;
        t.net = fresh.net;
        t.stats = fresh.stats;
        t.trap_script = fresh.trap_script;
        t.calm_script = fresh.calm_script;
        t.route = fresh.route;
        t.zoom = zoom;
        t.url = url.into();
        t.loading = true;
        if url != crate::NEWTAB {
            self.from_home.insert(id);
        }
        self.layout();
        self.push_state();
        if self.page_visible(id) {
            if let Some(i) = self.tab_index(id) {
                let _ = self.tabs[i].view.focus();
            }
        }
    }
    /// Gives an unloaded tab its page again.
    pub(crate) fn load_tab(&mut self, i: usize) {
        let (id, url, private, zoom) = {
            let t = &self.tabs[i];
            (t.id, t.url.clone(), t.private, t.zoom)
        };
        let bounds = self.content_rect();
        let Some(fresh) = self.build_page(id, &url, private, bounds, zoom, None) else { return };
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.view = fresh.view;
        t.net = fresh.net;
        t.stats = fresh.stats;
        t.trap_script = fresh.trap_script;
        t.calm_script = fresh.calm_script;
        t.route = fresh.route;
        t.loading = true;
    }

    fn unload_tab(&mut self, id: u32) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.view = Page::unloaded();
        t.net = Default::default();
        t.loading = false;
        t.can_back = false;
        t.can_fwd = false;
        t.asleep = true;
    }

    /// A tab that may be unloaded, if it also says that nothing is going on in it. Never one you
    /// pinned, a private one (its sign-ins would go), a meeting, quiz or exam, one with sound, or
    /// one that is downloading.
    fn unloadable(&self, t: &Tab) -> bool {
        t.view.loaded() && !t.pinned && !t.private && !must_stay(&t.url) && store::is_web_url(&t.url) && !pages::is_internal(&t.url)
            && !self.page_visible(t.id) && t.id != self.popped && !self.gx.downloads.busy(t.id) && !crate::gaming::playing_audio(t) && t.capture.is_empty()
    }

    fn can_unload(&self, t: &Tab) -> bool {
        t.asleep && t.clean && self.unloadable(t)
    }

    /// Whatever is on screen has to have its page.
    pub(crate) fn wake_visible(&mut self) {
        let waiting: Vec<u32> = self.tabs.iter().filter(|t| t.asleep && self.page_visible(t.id)).map(|t| t.id).collect();
        if waiting.is_empty() {
            return;
        }
        for id in waiting {
            if let Some(i) = self.tab_index(id) {
                self.wake_tab(i);
            }
        }
        self.layout();
        self.apply_gaming();
    }

    /// Called from the timer. Everything past the first lines happens only with Memory Saver on.
    pub(crate) fn save_memory(&mut self) {
        self.wake_visible();
        self.settle_home();
        if self.home.is_some() && !self.tabs.iter().any(|t| t.view.is_home()) {
            self.home = None;
        }
        if self.memory_checked.elapsed() < EVERY {
            return;
        }
        self.memory_checked = Instant::now();
        if !self.settings.b("memory_saver") {
            self.memory_low = false;
            return;
        }
        self.memory_low = computer_is_low();
        // Idle tabs are first asked whether anything is going on in them. Every one that has been
        // left alone long enough is asked; when the computer is short of memory, the longest idle two
        // at a time and after a shorter wait.
        let after = if self.memory_low { PRESSURE_AFTER } else { SLEEP_AFTER };
        let mut idle: Vec<(Instant, u32)> = self.tabs.iter().filter(|t| self.can_sleep(t) && t.used.elapsed() > after).map(|t| (t.used, t.id)).collect();
        idle.sort();
        idle.truncate(if self.memory_low { PRESSURE_BATCH } else { usize::MAX });
        for (_, id) in idle {
            let Some(t) = self.tabs.iter().find(|t| t.id == id) else { continue };
            let proxy = self.proxy.clone();
            let _ = t.view.evaluate_script_with_callback(ASK, move |answer| {
                let _ = proxy.send_event(Ev::Idle(id, answer != "false"));
            });
        }
        let mut loaded = self.tabs.iter().filter(|t| t.view.loaded() && !self.page_visible(t.id)).count();
        let mut oldest: Vec<(Instant, u32)> = self.tabs.iter().filter(|t| self.can_unload(t)).map(|t| (t.used, t.id)).collect();
        oldest.sort();
        let mut unloaded = false;
        for (used, id) in oldest.into_iter().take(if self.memory_low { PRESSURE_BATCH } else { usize::MAX }) {
            if !self.memory_low && loaded <= KEEP_LOADED && used.elapsed() < UNLOAD_AFTER {
                break;
            }
            self.unload_tab(id);
            loaded -= 1;
            unloaded = true;
        }
        if unloaded {
            self.push_state();
        }
    }

    /// An idle tab's answer. One in use is left running, and asked again much later.
    pub(crate) fn tab_idle(&mut self, id: u32, busy: bool) {
        let Some(i) = self.tab_index(id) else { return };
        // An answer that arrives after Memory Saver was switched off changes nothing.
        if !self.settings.b("memory_saver") || self.tabs[i].used.elapsed() <= if self.memory_low { PRESSURE_AFTER } else { SLEEP_AFTER } {
            return;
        }
        if busy {
            self.tabs[i].used = Instant::now();
        } else if self.sleep_tab(id) {
            self.tabs[i].clean = true;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_of_memory() {
        const GB: u64 = 1 << 30;
        assert!(is_low(GB / 2, 16 * GB), "under 1 GB free");
        assert!(is_low(3 * GB / 2, 16 * GB), "under a tenth free");
        assert!(!is_low(4 * GB, 16 * GB));
        assert!(!is_low(2 * GB, 8 * GB));
        assert!(!is_low(GB, 8 * GB));
        assert!(!is_low(0, 0));
    }

    #[test]
    fn meetings_and_quizzes_are_never_touched() {
        for url in [
            "https://us05web.zoom.us/j/123456", "https://app.zoom.us/wc/join/123", "https://meet.google.com/abc-defg-hij",
            "https://school.instructure.com/courses/1/quizzes/2/take", "https://moodle.example.edu/mod/quiz/attempt.php?attempt=7",
            "https://docs.google.com/forms/d/e/abc/viewform", "https://kahoot.it/", "https://lms.example.edu/course/final-exam", "https://school.example.org/app#/quiz/12",
        ] {
            assert!(must_stay(url), "{url}");
        }
        for url in ["https://example.com/", "https://www.youtube.com/watch?v=exam", "https://news.example.com/examples-of-art", "https://github.com/a/b", "https://notzoom.usa.example/"] {
            assert!(!must_stay(url), "{url}");
        }
    }
}
