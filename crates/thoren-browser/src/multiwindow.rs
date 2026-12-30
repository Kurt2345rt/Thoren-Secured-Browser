//! The program's windows. All the windows of a profile are one program: they share its Chromium, the
//! profile and the settings. Each window is one `App`, and this module opens and closes them, moves
//! tabs between them, saves all of their tabs, and sends each event to its own window.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Window, WindowBuilder};
use thoren_engine::WebContext;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowPlacement, SetWindowPlacement, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED};

use crate::pages::{self, Assets};
use crate::{
    chrome_view, family, hwnd_of, limits, looks, ollama, pagemenu, pane, permits, privacy, rect, shields, snap, store, tearoff, tor, unreachable, window_look, windows_host, App, Download,
    Ev, Mode, NavShared, Tab, EDGE, NEWTAB, RETIRE,
};

/// An event and the window it is for.
pub(crate) type Msg = (u32, Ev);

/// The number of the first window.
pub(crate) const FIRST_WINDOW: u32 = 1;

/// Sends events to one window.
#[derive(Clone)]
pub(crate) struct Proxy {
    events: EventLoopProxy<Msg>,
    to: Arc<AtomicU32>,
}

impl Proxy {
    pub fn new(events: EventLoopProxy<Msg>, window: u32) -> Proxy {
        Proxy { events, to: Arc::new(AtomicU32::new(window)) }
    }

    pub fn send_event(&self, ev: Ev) -> Result<(), ()> {
        self.events.send_event((self.window(), ev)).map_err(|_| ())
    }

    /// A proxy that can be pointed at another window by itself, for one tab.
    pub fn apart(&self) -> Proxy {
        Proxy::new(self.events.clone(), self.window())
    }

    pub fn move_to(&self, window: u32) {
        self.to.store(window, Ordering::Relaxed);
    }

    pub fn window(&self) -> u32 {
        self.to.load(Ordering::Relaxed)
    }
}

thread_local! {
    /// What each window's pages read (see `assets_for`).
    static ASSETS: RefCell<HashMap<u32, Arc<Assets>>> = RefCell::new(HashMap::new());
}

/// What the pages of the window that `route` points at read. A tab keeps the handler it was made
/// with, so its pages ask this for the window it is in now.
pub(crate) fn assets_for(route: &Proxy, made_with: &Arc<Assets>) -> Arc<Assets> {
    ASSETS.with_borrow(|all| all.get(&route.window()).cloned()).unwrap_or_else(|| made_with.clone())
}

/// What a window asks of the program.
pub(crate) enum Request {
    /// Close this window; closing the last one ends the program.
    Close,
    /// A new window, private or not.
    Open { private: bool },
    /// Tabs saved before, in a window of their own.
    OpenSaved(store::SavedWindow),
    /// A tab let go on another of this program's windows (given by its handle).
    MoveTab { tab: u32, to: isize, at: (i32, i32) },
    /// A tab of window `from` goes into this one, before a tab and into a group (0 for neither).
    Move { from: u32, tab: u32, before: u32, group: u32 },
    /// A tab gets a window of its own, where it was let go (or beside this one).
    TearOut { tab: u32, at: Option<(i32, i32)> },
    /// The last tab of a site you asked to forget was closed here: forgotten unless another window
    /// still has it.
    ForgetSite(String),
    /// Browsing data was cleared: every window forgets its closed tabs and recent sites.
    Forget,
    /// Another profile takes this window's place.
    Leave,
    /// Restart the whole program.
    Restart,
    /// End the whole program, as for installing an update.
    Quit,
}

/// What a window's timer needs to know of the others.
pub(crate) struct Tick {
    /// The window in front does what is done once for the whole program.
    pub front: bool,
    /// Some window is in front of other programs' windows.
    pub awake: bool,
    /// The AI panel is open in another window.
    pub ai_open: bool,
}

/// A tab on its way between windows, with what its window knew about it.
struct Moving {
    tab: Tab,
    volume: Option<u8>,
    unreached: Option<String>,
    from_home: bool,
    from_own: Option<String>,
    clear: bool,
    unapplied: bool,
    questions: Vec<permits::Question>,
}

/// Where a new window goes.
pub(crate) enum Spot {
    /// Filling the screen, as the first window always has.
    Maximized,
    /// Where it was saved, or beside another window.
    Placed(store::Place),
    /// Where a tab was let go, at this size; `bottom` when its tabs are along the bottom.
    Dropped { at: (i32, i32), size: (f64, f64), bottom: bool },
}

/// A window made and not yet shown.
pub(crate) struct Opened {
    pub id: u32,
    maximize: bool,
}

/// What every window shares.
pub(crate) struct Program {
    pub events: EventLoopProxy<Msg>,
    pub nav: Arc<NavShared>,
    pub shields: Arc<shields::Shared>,
    /// What the engine was started with.
    pub args: String,
    pub extensions_on: bool,
    pub downloads: Rc<RefCell<Vec<Download>>>,
    pub download_control: limits::Downloads,
    pub received: Rc<Cell<u64>>,
    pub tab_icons: Arc<RwLock<HashMap<String, Vec<u8>>>>,
    /// Ads and trackers blocked in earlier runs.
    pub blocked_before: u64,
    pub mark: windows_host::WindowMark,
}

pub(crate) struct Windows {
    program: Program,
    apps: Vec<App>,
    /// Window numbers, the one in front first.
    recent: Vec<u32>,
    next_window: u32,
    /// Closed windows, hidden until their pages are gone.
    closing: Vec<(Window, Instant)>,
    /// What was last written to the saved session.
    session: String,
    /// The processor limit in place.
    cap: Option<Option<u32>>,
    /// The window whose Discord status is live.
    presence: u32,
    /// Windows another profile is taking the place of, and since when.
    leaving: Vec<u32>,
    leaving_since: Option<Instant>,
    next_tick: Instant,
    last_frame: Instant,
    last_pace: Instant,
    /// Says when the screen has shown a frame, while something slides.
    frames: Frames,
    /// When the newest frame not yet stepped for was shown.
    frame_due: Option<Instant>,
    /// Files dropped on a window in this turn of the loop, and on which one. Drops on the screens
    /// drawn off screen (see-through ones) reach the window itself.
    dropped: Vec<(u32, std::path::PathBuf)>,
}

/// While something slides it is stepped once for every frame the screen shows. Stepping by the
/// clock drifted against the screen's refresh: some frames showed two steps and some none, which
/// looked like judder.
struct Frames {
    on: Arc<(Mutex<bool>, Condvar)>,
}

impl Frames {
    fn new(events: EventLoopProxy<Msg>) -> Frames {
        let on: Arc<(Mutex<bool>, Condvar)> = Default::default();
        let shared = on.clone();
        let _ = std::thread::Builder::new().name("frames".into()).spawn(move || loop {
            {
                let (lock, changed) = &*shared;
                let mut on = lock.lock().unwrap_or_else(|p| p.into_inner());
                while !*on {
                    on = changed.wait(on).unwrap_or_else(|p| p.into_inner());
                }
            }
            // Returns once Windows has put the next frame together.
            if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() {
                std::thread::sleep(Duration::from_millis(8));
            }
            if events.send_event((0, Ev::Frame(Instant::now()))).is_err() {
                return;
            }
        });
        Frames { on }
    }

    fn run(&self, wanted: bool) {
        let (lock, changed) = &*self.on;
        let mut on = lock.lock().unwrap_or_else(|p| p.into_inner());
        if *on != wanted {
            *on = wanted;
            changed.notify_all();
        }
    }
}

/// How long closed windows wait for their pages before they go anyway.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);
/// Windows asked to leave are taken together after this long.
const LEAVE_TOGETHER: Duration = Duration::from_millis(400);
/// How far a new window is set off from the one it was opened from.
const STEP: i32 = 30;

/// Where a window is, as Windows keeps it, for saving and for placing another beside it.
pub(crate) fn place_of(window: &Window) -> Option<store::Place> {
    let mut at = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd_of(window), &mut at) }.ok()?;
    let r = at.rcNormalPosition;
    let maximized = at.showCmd == SW_SHOWMAXIMIZED.0 as u32 || (at.showCmd == SW_SHOWMINIMIZED.0 as u32 && at.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0);
    Some(store::Place { left: r.left, top: r.top, right: r.right, bottom: r.bottom, maximized })
}

/// Puts a hidden window where `place` says, still hidden. Windows moves one that would be off every
/// screen back onto one.
fn put_at(window: &Window, place: store::Place) {
    let mut at = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        if GetWindowPlacement(hwnd_of(window), &mut at).is_err() {
            return;
        }
        at.rcNormalPosition = windows::Win32::Foundation::RECT { left: place.left, top: place.top, right: place.right, bottom: place.bottom };
        at.showCmd = SW_HIDE.0 as u32;
        let _ = SetWindowPlacement(hwnd_of(window), &at);
    }
}

fn title() -> &'static str {
    if tor::is_window() {
        "Thoren \u{d7} Tor"
    } else {
        "Thoren Browser"
    }
}

impl Windows {
    pub fn new(program: Program) -> Windows {
        let now = Instant::now();
        let frames = Frames::new(program.events.clone());
        Windows {
            program,
            apps: Vec::new(),
            recent: Vec::new(),
            next_window: FIRST_WINDOW,
            closing: Vec::new(),
            session: String::new(),
            cap: None,
            presence: FIRST_WINDOW,
            leaving: Vec::new(),
            leaving_since: None,
            next_tick: now + Duration::from_millis(250),
            last_frame: now,
            last_pace: now,
            frames,
            frame_due: None,
            dropped: Vec::new(),
        }
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.apps.iter().position(|a| a.id == id)
    }

    fn front(&self) -> Option<usize> {
        self.recent.iter().find_map(|id| self.index(*id)).or((!self.apps.is_empty()).then_some(0))
    }

    pub fn app(&mut self, id: u32) -> Option<&mut App> {
        self.apps.iter_mut().find(|a| a.id == id)
    }

    /// The window in front.
    pub fn front_app(&mut self) -> Option<&mut App> {
        let i = self.front()?;
        self.apps.get_mut(i)
    }

    fn to_front(&mut self, id: u32) {
        self.recent.retain(|w| *w != id);
        self.recent.insert(0, id);
    }

    fn count_others(&mut self) {
        let others = self.apps.len().saturating_sub(1);
        for app in &mut self.apps {
            app.others = others;
        }
    }

    // ------------------------------------------------------------------ opening

    /// A new window with its toolbar and no tabs yet. `show` puts it on screen.
    pub fn create(&mut self, target: &EventLoopWindowTarget<Msg>, private: bool, spot: Spot) -> thoren_engine::Result<Opened> {
        let id = self.next_window;
        self.next_window += 1;
        let first = self.apps.is_empty();
        let private = (private || tor::is_window()) && !family::window_is_kid();
        let settings = store::Settings::load();
        // The first window fills the screen and shows at once, as it always has. Others show when
        // their tabs are ready.
        let visible = first && matches!(spot, Spot::Maximized);
        let window = WindowBuilder::new()
            .with_title(title())
            .with_decorations(false)
            .with_inner_size(tao::dpi::LogicalSize::new(1320.0, 860.0))
            .with_maximized(visible)
            .with_visible(visible)
            .with_min_inner_size(tao::dpi::LogicalSize::new(560.0, 420.0))
            .build(target)
            .map_err(|_| thoren_engine::Error::Browser)?;
        crate::set_logo(hwnd_of(&window));
        let mut maximize = false;
        match spot {
            Spot::Maximized => maximize = !visible,
            Spot::Placed(place) => {
                put_at(&window, place);
                maximize = place.maximized;
            }
            Spot::Dropped { at, size, bottom } => tearoff::move_to(&window, at, Some(size), bottom),
        }
        pane::style(hwnd_of(&window), &window_look(&settings));
        let proxy = Proxy::new(self.program.events.clone(), id);
        tearoff::listen(hwnd_of(&window), private, proxy.clone());
        privacy::block_recall(window.hwnd() as isize, settings.b("block_recall"));
        let assets = Arc::new(Assets::sharing(self.program.tab_icons.clone()));
        *assets.theme.write().unwrap() = pages::theme_css(settings.s("theme"), settings.s("accent"), settings.b("animations"), settings.n("tab_width")) + &looks::css(&settings) + &pages::glass_css(settings.b("glass"), settings.s("theme"), settings.n("glass_level"));
        ASSETS.with_borrow_mut(|all| all.insert(id, assets.clone()));
        pagemenu::ai_rows(&settings);
        let mut ctx = WebContext::new(Some(store::engine_profile()));
        let (br, bg, bb) = pages::theme_bg(settings.s("theme"));
        let (strip, bar) = looks::heights_of(&settings);
        let top = strip + bar + looks::marks_of(&settings);
        let see_through = settings.b("glass") && pane::supported();
        let chrome = chrome_view(&mut ctx, &window, assets.clone(), proxy.clone(), self.program.args.clone(), self.program.extensions_on, rect(EDGE, EDGE, 1320.0 - 2.0 * EDGE, top), (br, bg, bb), see_through);
        let chrome = match chrome {
            Ok(v) => v,
            Err(e) => {
                ASSETS.with_borrow_mut(|all| all.remove(&id));
                return Err(e);
            }
        };
        windows_host::watch_focus(&chrome, proxy.clone());
        unreachable::watch_crashes(&chrome, proxy.clone());
        let snap = snap::Snap::new(hwnd_of(&window), proxy.clone());
        let look = window_look(&settings);
        let stopped = self.program.nav.kid.read().unwrap().as_ref().and_then(|(_, stop)| *stop);
        let mut app = App {
            id,
            window,
            ctx,
            proxy,
            requests: Vec::new(),
            others: 0,
            settings_seen: store::settings_saved(),
            chrome,
            drawer: None,
            overlay: None,
            overlay_ready: false,
            overlay_pending: None,
            overlay_at: [0.0; 6],
            pal: Default::default(),
            forget_offer: None,
            permission_asking: None,
            permission_queue: Default::default(),
            once_allowed: Default::default(),
            app_link: None,
            unreached: Default::default(),
            mode: Mode::None,
            tabs: Vec::new(),
            active: 0,
            settings,
            shared: self.program.shields.clone(),
            nav: self.program.nav.clone(),
            assets,
            args: self.program.args.clone(),
            restart_needed: false,
            open_anyway: None,
            look,
            fade: None,
            clear_tabs: Default::default(),
            retiring: Vec::new(),
            cover: None,
            from_own: Default::default(),
            custom_at: None,
            scroll_at: None,
            drawer_open: None,
            dl_held: None,
            power: crate::power::read(),
            power_read: Instant::now(),
            power_saving: false,
            clarity_sent: 0,
            tasks_at: None,
            ocr_png: None,
            presence: Default::default(),
            ocr_direct: None,
            ocr_lines: Vec::new(),
            qr_text: String::new(),
            qr_copies: Vec::new(),
            ocr_now: String::new(),
            ocr_as: None,
            volumes: Default::default(),
            audio_ids: Vec::new(),
            audio_looked: None,
            boost_sent: 100,
            ocr_version: 0,
            tasks_times: Default::default(),
            drawer_frac: 0.0,
            hang_up: false,
            hung: None,
            menu_from_right: crate::popups::GAP,
            menu_bottom: None,
            clipped: Default::default(),
            layout_dirty: None,
            layout_closing: None,
            drawer_anim: None,
            at_rest: Default::default(),
            downloads: self.program.downloads.clone(),
            parting: Vec::new(),
            closed: Vec::new(),
            new_version: String::new(),
            update: Default::default(),
            memory_checked: Instant::now(),
            memory_low: false,
            home: None,
            from_home: Default::default(),
            recent: Vec::new(),
            last_state: String::new(),
            last_title: String::new(),
            started: Instant::now(),
            prewarmed: false,
            find_count: 0,
            private_window: private,
            fullscreen: false,
            page_full: None,
            app_menu_open: false,
            awake: true,
            menu_at: (0.0, 0.0, 0.0),
            menu_dismissed: None,
            popup: "",
            safety_url: String::new(),
            safety_card: serde_json::Value::Null,
            safety_pinned: false,
            safety_height: 0.0,
            safety_lock: 0.0,
            cast: Default::default(),
            gx: Default::default(),
            sugg: Default::default(),
            restoring: false,
            icons_asked: Default::default(),
            page_sizes: Default::default(),
            ai: Default::default(),
            ai_left: None,
            site_offer: None,
            kid_watch: family::Watch::new(stopped),
            lobby_session: Default::default(),
            pw_view: None,
            pw_user: None,
            snap,
            bubble: None,
            trusted_once: Default::default(),
            dragged_from: None,
            handing_off: false,
            popped: 0,
            card: None,
            widgets: Default::default(),
            ghost: None,
            groups: Vec::new(),
            next_group: 1,
            pw_offer: None,
            pw_risky: None,
            pw_warned: Default::default(),
            notify_told: Default::default(),
            domain_ages: Default::default(),
            verdict_cache: Default::default(),
            lock: Default::default(),
            translate_offer: None,
            edge_offers: Default::default(),
            translate_no: Default::default(),
            translate_from: String::new(),
            media_ask: None,
            dl_ready: None,
            blocked_before: self.program.blocked_before,
            crash_offer: 0,
            heal_misses: 0,
            pop_asked: None,
            ext_offer: None,
            ext_seen: String::new(),
            ext_cache: Vec::new(),
            ext_want: false,
            ext_panel_right: 0.0,
            ext_asked: false,
            ext_pop: None,
            ext_ask: None,
            ext_dedupe_tries: 0,
            blocked_saved: 0,
            media_pick: Default::default(),
            picking: None,
            search_at: Instant::now(),
            extensions_on: self.program.extensions_on,
            modes: Default::default(),
        };
        app.gx.downloads = self.program.download_control.clone();
        app.gx.received = self.program.received.clone();
        app.gx.received_seen = self.program.received.get();
        app.ensure_column();
        if app.settings.s("newtab_sites") == "recent" && !app.settings.b("clear_on_exit") {
            app.recent = store::load_recent();
        }
        self.apps.push(app);
        self.recent.push(id);
        self.count_others();
        if let Some(app) = self.app(id) {
            app.layout();
        }
        Ok(Opened { id, maximize })
    }

    /// Puts a made window on screen, in front of the others.
    pub fn show(&mut self, opened: Opened) {
        let id = opened.id;
        self.put_on_screen(opened);
        self.bring_forward(id);
    }

    fn put_on_screen(&mut self, opened: Opened) {
        let Some(app) = self.app(opened.id) else { return };
        // Maximized first: it then appears that way, with no flash of the smaller size.
        if opened.maximize {
            app.window.set_maximized(true);
        }
        app.window.set_visible(true);
        app.layout();
    }

    /// In front of the others, with the keyboard.
    fn bring_forward(&mut self, id: u32) {
        let Some(app) = self.app(id) else { return };
        tearoff::raise(hwnd_of(&app.window));
        // Asked of the engine too: it gives the keyboard a moment later, and the window it was last
        // asked for comes up then.
        if app.active_tab().is_some_and(|t| t.url.starts_with(NEWTAB)) {
            app.focus_address();
        } else {
            app.focus_content();
        }
        self.to_front(id);
    }

    /// Where a new window goes when it is opened from window `from`: like it, a step down and right.
    fn beside(&self, from: Option<u32>) -> Spot {
        let from = from.and_then(|id| self.index(id)).or_else(|| self.front());
        match from.and_then(|i| place_of(&self.apps[i].window)) {
            Some(p) if !p.maximized => Spot::Placed(store::Place { left: p.left + STEP, top: p.top + STEP, right: p.right + STEP, bottom: p.bottom + STEP, maximized: false }),
            _ => Spot::Maximized,
        }
    }

    /// Says in window `from` that a window could not be opened.
    fn not_opened(&mut self, from: Option<u32>, error: &thoren_engine::Error) {
        if let Some(app) = from.and_then(|id| self.app(id)) {
            app.notice("warn", "Window not opened", &format!("The window could not be opened: {error}"));
        }
    }

    fn open_new(&mut self, target: &EventLoopWindowTarget<Msg>, from: Option<u32>, private: bool, links: &[String]) {
        let spot = self.beside(from);
        let opened = match self.create(target, private, spot) {
            Ok(o) => o,
            Err(e) => return self.not_opened(from, &e),
        };
        if let Some(app) = self.app(opened.id) {
            if links.is_empty() {
                app.open_tab(NEWTAB, private);
            }
            for link in links {
                app.open_tab(link, private);
            }
        }
        self.show(opened);
    }

    /// Opens windows of saved tabs, behind the one in front.
    pub fn open_saved(&mut self, target: &EventLoopWindowTarget<Msg>, saved: Vec<store::SavedWindow>) {
        let front = self.front().map(|i| self.apps[i].id);
        for window in saved {
            let spot = window.place.map_or(Spot::Maximized, Spot::Placed);
            let Ok(opened) = self.create(target, false, spot) else { break };
            if let Some(app) = self.app(opened.id) {
                // Its tabs open without the keyboard, which stays with the window in front.
                app.handing_off = true;
                app.restore_window(&window, false);
                app.tidy_groups();
                app.select(app.active); // opens the group of the tab in front
                app.handing_off = false;
            }
            self.put_on_screen(opened);
        }
        if let Some(id) = front {
            self.bring_forward(id);
        }
    }

    /// Another copy was started for this profile (the icon pressed again, a link opened from another
    /// app): a new window, or its links in the window last used.
    fn relaunched(&mut self, target: &EventLoopWindowTarget<Msg>, arguments: Vec<String>) {
        let has = |name: &str| arguments.iter().any(|a| a == name);
        let private = has("--private-window") && !family::window_is_kid();
        let links: Vec<String> = arguments.iter().skip(1).filter(|a| store::is_web_url(a) && !pages::is_internal(a)).cloned().collect();
        let files = if family::window_is_kid() { Vec::new() } else { crate::media::files_in(arguments.iter().skip(1)) };
        let normal = self.recent.iter().filter_map(|id| self.index(*id)).find(|i| !self.apps[*i].private_window || tor::is_window());
        match normal {
            Some(i) if !private && !files.is_empty() && !has("--new-window") => {
                let app = &mut self.apps[i];
                app.open_links(&links);
                app.open_tab(NEWTAB, false);
                let tab = app.active;
                app.open_media(tab, files);
                app.window.set_minimized(false);
                crate::tearoff::raise(hwnd_of(&app.window));
            }
            Some(i) if !private && !links.is_empty() && !has("--new-window") => self.apps[i].open_links(&links),
            _ => {
                self.open_new(target, None, private, &links);
                if !files.is_empty() {
                    if let Some(i) = self.front() {
                        let app = &mut self.apps[i];
                        app.open_tab(NEWTAB, private);
                        let tab = app.active;
                        app.open_media(tab, files);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ closing

    /// Closes one window. The last one ends the program.
    fn close(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        if self.apps.len() == 1 {
            self.end();
        }
        let mut app = self.apps.remove(i);
        self.recent.retain(|w| *w != id);
        self.leaving.retain(|w| *w != id);
        ASSETS.with_borrow_mut(|all| all.remove(&id));
        tearoff::stop_listening(hwnd_of(&app.window));
        app.window.set_visible(false);
        let heir = self.front().unwrap_or(0);
        // Sites to forget on closing are forgotten if no other window has them.
        let sites: Vec<String> = app.tabs.iter().filter(|t| !t.private && app.forgets(&t.url)).map(|t| t.url.clone()).collect();
        app.hand_over_to(&mut self.apps[heir]);
        // Its views close as it goes; the window itself waits for that.
        let App { window, .. } = app;
        self.closing.push((window, Instant::now()));
        for url in sites {
            if !self.apps.iter().any(|a| a.has_site(&url)) {
                self.apps[heir].forget_site_of(&url);
            }
        }
        self.count_others();
        // The closed window's tabs leave the session with it, unless it was the last with any.
        self.save_session();
        let app = &self.apps[heir];
        app.window.set_focus();
    }

    /// Ends the program.
    fn end(&mut self) -> ! {
        self.leave_screen();
        pagemenu::forget_secret_clipboard();
        let mut casting = false;
        for app in &mut self.apps {
            if app.casting() {
                app.stop_cast();
                casting = true;
            }
        }
        // Gives the speakers back, and leaves a moment to tell the TV to stop.
        if casting {
            std::thread::sleep(Duration::from_millis(500));
        }
        if tor::is_window() {
            tor::stop();
        } else {
            self.session.clear();
            self.save_session();
            store::closed_on_purpose();
        }
        // Each window knows the addresses it has open.
        for app in &self.apps {
            app.forget_chosen_sites();
        }
        let front = self.front().unwrap_or(0);
        // Closing one program of several must not sign the others out.
        let others = self.program.mark.release();
        if let Some(app) = self.apps.get_mut(front) {
            if app.settings.b("clear_on_exit") && !others {
                app.clear_recent();
                crate::history::clear();
                // Through the toolbar, not a tab: a private window's tabs have their own session.
                let _ = app.chrome.clear_all_browsing_data();
                crate::migrate::forget_old(&crate::store::browser_dir());
            }
        }
        // The taskbar menu, as history stands now.
        crate::jumplist::refresh_now();
        // The engine writes out what it keeps, then stops.
        thoren_engine::shutdown();
        if let Some(app) = self.apps.get_mut(front) {
            app.install_on_exit(windows_host::any_open());
        }
        ollama::quit();
        // Thoren was opened again as it was closing: now it can be.
        let asked = windows_host::unanswered();
        if !asked.is_empty() {
            let wanted = asked.iter().filter(|a| ["--private-window", "--new-window", "--tor-window"].contains(&a.as_str()) || (store::is_web_url(a) && !pages::is_internal(a)) || std::path::Path::new(a.as_str()).is_file());
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).args(crate::profiles::args()).args(wanted).arg(format!("--after={}", std::process::id())).spawn();
            }
        }
        std::process::exit(0);
    }

    /// Every window goes off the screen at once, before anything is saved or stopped. Shown, that
    /// looked like a crash: the window stood still while its parts vanished one by one.
    fn leave_screen(&self) {
        for app in &self.apps {
            app.window.set_visible(false);
        }
        // Windows takes its picture for the closing animation before any part of it goes.
        unsafe {
            let _ = windows::Win32::Graphics::Dwm::DwmFlush();
        }
    }

    fn restart(&mut self) -> ! {
        self.leave_screen();
        for app in &mut self.apps {
            app.stop_cast();
        }
        self.session.clear();
        self.save_session();
        self.program.mark.release(); // so the new copy restores the session
        store::closed_on_purpose();
        // Stopped first, so the new copy can have the profile; it also waits for this one to end.
        thoren_engine::shutdown();
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(crate::profiles::args()).arg(format!("--after={}", std::process::id())).spawn();
        }
        std::process::exit(0);
    }

    // ------------------------------------------------------------------ tabs between windows

    /// A tab was let go on another of this program's windows: its tab strip says where.
    fn ask_move(&mut self, from: u32, tab: u32, to: isize, at: (i32, i32)) {
        let to = self.apps.iter().position(|a| hwnd_of(&a.window).0 as isize == to);
        let Some(source) = self.app(from) else { return };
        let Some(i) = source.tab_index(tab) else { return };
        let private = source.tabs[i].private;
        let Some((to, x)) = to.and_then(|to| tearoff::along_bar(hwnd_of(&self.apps[to].window), at, private).map(|x| (to, x))) else {
            if let Some(source) = self.app(from) {
                source.ghost = None;
                source.put_tab_back(tab);
            }
            return;
        };
        let dest = &self.apps[to];
        let x = x as f64 / dest.window.scale_factor() - dest.edge();
        let proxy = dest.proxy.clone();
        let _ = dest.chrome.evaluate_script_with_callback(&format!("window.__dropSpot ? __dropSpot({x}) : [0, 0]"), move |answer| {
            let spot: Vec<u32> = serde_json::from_str(&answer).unwrap_or_default();
            let _ = proxy.send_event(Ev::TakeTab(from, tab, spot.first().copied().unwrap_or(0), spot.get(1).copied().unwrap_or(0)));
        });
    }

    fn move_tab(&mut self, from: u32, tab: u32, to: u32, before: u32, group: u32) {
        if from == to || self.index(to).is_none() {
            return;
        }
        let Some(source) = self.app(from) else { return };
        source.ghost = None;
        let Some(moving) = source.take_tab(tab) else { return };
        let empty = source.tabs.is_empty();
        if let Some(dest) = self.app(to) {
            dest.hide_overlay(false);
            dest.place_tab(moving, before, group);
        }
        self.bring_forward(to);
        if empty {
            self.close(from);
        } else {
            self.save_session();
        }
    }

    /// A tab gets a window of its own.
    fn tear_out(&mut self, target: &EventLoopWindowTarget<Msg>, from: u32, tab: u32, at: Option<(i32, i32)>) {
        let beside = self.beside(Some(from));
        let Some(source) = self.app(from) else { return };
        let card = source.ghost.take().filter(|(t, _)| *t == tab);
        let Some(i) = source.tab_index(tab) else { return };
        if source.tabs.len() < 2 {
            source.put_tab_back(tab);
            return;
        }
        let private = source.tabs[i].private;
        let own = hwnd_of(&source.window);
        let size = if source.window.is_maximized() || source.fullscreen {
            (1320.0, 860.0)
        } else {
            let s = source.window.inner_size().to_logical::<f64>(source.window.scale_factor());
            (s.width, s.height)
        };
        let bottom = tearoff::tabs_at_bottom(own);
        let spot = match at {
            Some(at) => Spot::Dropped { at, size, bottom },
            None => beside,
        };
        // The floating card grows into the new window's place while it is made.
        if let (Some((_, ghost)), Some(at)) = (&card, at) {
            if let Some(to) = tearoff::landing(at, size, source.window.scale_factor(), bottom) {
                ghost.land(to);
            }
        }
        let opened = match self.create(target, private, spot) {
            Ok(o) => o,
            Err(e) => {
                if let Some(source) = self.app(from) {
                    source.put_tab_back(tab);
                }
                return self.not_opened(Some(from), &e);
            }
        };
        let Some(moving) = self.app(from).and_then(|source| source.take_tab(tab)) else {
            self.close(opened.id);
            return;
        };
        if let Some(dest) = self.app(opened.id) {
            dest.place_tab(moving, 0, 0);
        }
        self.show(opened);
        drop(card);
        self.save_session();
    }

    // ------------------------------------------------------------------ what the program does once

    /// Every normal window's tabs, the one in front first. With only private windows left, what the
    /// last normal one had stays saved.
    fn save_session(&mut self) {
        if tor::is_window() || !self.program.mark.first {
            return;
        }
        let order: Vec<usize> = self.recent.iter().filter_map(|id| self.index(*id)).collect();
        let windows: Vec<store::SavedWindow> = order.into_iter().filter_map(|i| self.apps[i].session_part()).collect();
        if windows.is_empty() {
            return;
        }
        // Titles ride along; a title alone changing is not worth writing the file for.
        let key = format!("{:?}", windows.iter().map(|w| (&w.tabs, &w.groups, w.active, w.place)).collect::<Vec<_>>());
        if key != self.session {
            store::save_session(&windows);
            self.session = key;
        }
    }

    /// Windows read the settings again after another one saved them.
    fn sync_settings(&mut self) {
        let saved = store::settings_saved();
        for app in &mut self.apps {
            if app.settings_seen != saved {
                app.settings_seen = saved;
                let before = app.settings.to_json();
                app.sync_from_disk();
                if app.settings.to_json() != before {
                    app.refresh_own_pages();
                }
            }
        }
    }

    /// Gaming mode's processor limit covers the whole program: the most generous window decides, so
    /// that a video playing in one lifts it.
    fn apply_cap(&mut self) {
        let wishes: Vec<Option<u32>> = self.apps.iter().filter_map(|a| a.gx.cap_wish()).collect();
        if wishes.is_empty() {
            return;
        }
        let cap = if wishes.iter().any(Option::is_none) { None } else { wishes.into_iter().flatten().max() };
        if self.cap != Some(cap) {
            limits::set_cpu(cap);
            self.cap = Some(cap);
        }
    }

    fn tick(&mut self) {
        let front = self.front();
        let awake = self.apps.iter().any(|a| a.awake && !a.window.is_minimized());
        // One Discord status for the program: it goes with the window in front.
        if let Some(front) = front {
            let id = self.apps[front].id;
            if id != self.presence {
                if let Some(old) = self.index(self.presence) {
                    let presence = std::mem::take(&mut self.apps[old].presence);
                    self.apps[front].presence = presence;
                }
                self.presence = id;
            }
        }
        let ai: Vec<bool> = self.apps.iter().map(|a| a.drawer_open.as_deref() == Some("ai")).collect();
        for i in 0..self.apps.len() {
            let at = Tick { front: front == Some(i), awake, ai_open: ai.iter().enumerate().any(|(j, open)| *open && j != i) };
            let app = &mut self.apps[i];
            app.tick(&at);
            app.watch_page_sizes();
            app.end_visits();
        }
        self.save_session();
    }

    // ------------------------------------------------------------------ events

    /// One thing the windows ask for, then the next, until none is left.
    pub fn settle(&mut self, target: &EventLoopWindowTarget<Msg>) {
        loop {
            let next = self.apps.iter_mut().find(|a| !a.requests.is_empty()).map(|a| (a.id, a.requests.remove(0)));
            let Some((id, request)) = next else { break };
            match request {
                Request::Close => self.close(id),
                Request::Open { private } => self.open_new(target, Some(id), private, &[]),
                Request::OpenSaved(saved) => self.open_saved(target, vec![saved]),
                Request::MoveTab { tab, to, at } => self.ask_move(id, tab, to, at),
                Request::Move { from, tab, before, group } => self.move_tab(from, tab, id, before, group),
                Request::TearOut { tab, at } => self.tear_out(target, id, tab, at),
                Request::ForgetSite(url) => {
                    if !self.apps.iter().any(|a| a.has_site(&url)) {
                        if let Some(app) = self.app(id) {
                            app.forget_site_of(&url);
                        }
                    }
                }
                Request::Forget => {
                    for app in &mut self.apps {
                        app.closed.clear();
                        app.clear_recent();
                    }
                }
                Request::Leave => {
                    if !self.leaving.contains(&id) {
                        self.leaving.push(id);
                    }
                    self.leaving_since.get_or_insert_with(Instant::now);
                }
                Request::Restart => self.restart(),
                Request::Quit => self.end(),
            }
        }
        self.sync_settings();
        self.apply_cap();
    }

    fn deliver(&mut self, target: &EventLoopWindowTarget<Msg>, to: u32, ev: Ev) {
        match ev {
            Ev::Relaunched(arguments) => {
                windows_host::answered();
                self.relaunched(target, arguments)
            }
            Ev::NewVersion(release) => {
                for app in &mut self.apps {
                    app.found_update(release.clone());
                }
            }
            // Tor runs once for all of a Tor program's windows.
            Ev::Tor => {
                for app in &mut self.apps {
                    app.on_event(Ev::Tor);
                }
            }
            ev => {
                // A download checked for a window that has closed goes to the one in front.
                let i = self.index(to).or_else(|| matches!(ev, Ev::Scanned(..)).then(|| self.front()).flatten());
                if let Some(i) = i {
                    self.apps[i].on_event(ev);
                }
            }
        }
    }

    fn window_event(&mut self, i: usize, event: WindowEvent) {
        let id = self.apps[i].id;
        let app = &mut self.apps[i];
        match event {
            WindowEvent::Focused(on) => {
                if !on {
                    app.hide_link();
                }
                app.pal_focus(on);
                if on {
                    app.sync_from_disk();
                    // The engine gave the keyboard back to the view that had it; a window switched
                    // to for the first time has none, and gives it to its page.
                    if unsafe { GetFocus() } == hwnd_of(&app.window) {
                        app.focus_content();
                    }
                    self.to_front(id);
                }
            }
            WindowEvent::CloseRequested => app.ask_close(),
            WindowEvent::DroppedFile(path) => self.dropped.push((id, path)),
            WindowEvent::CursorMoved { position, .. } => app.pointer_moved(position),
            WindowEvent::MouseInput { state, button, .. } => app.pointer_button(state, button),
            WindowEvent::Moved(_) => app.hide_link(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                app.hide_link();
                app.hide_suggestions();
                app.layout();
                app.refit_overlay();
                app.fit_safety(app.safety_height);
                // The update card sits at the window's right edge, so it moves when the window does.
                if app.popup == "update" && app.mode == Mode::Notice && app.size().0 >= 2.0 {
                    app.show_update();
                }
                app.push_state();
            }
            _ => {}
        }
    }

    /// One turn of the program's loop.
    pub fn handle(&mut self, event: Event<'_, Msg>, target: &EventLoopWindowTarget<Msg>, control_flow: &mut ControlFlow) {
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if Instant::now() >= self.next_tick {
                    self.tick();
                    self.next_tick = Instant::now() + Duration::from_millis(250);
                }
            }
            Event::WindowEvent { window_id, event, .. } => {
                if let Some(i) = self.apps.iter().position(|a| a.window.id() == window_id) {
                    self.window_event(i, event);
                }
            }
            Event::UserEvent((_, Ev::Frame(at))) => self.frame_due = Some(at),
            Event::UserEvent((to, ev)) => self.deliver(target, to, ev),
            // All the files of one drop have arrived: they open together, as a playlist.
            Event::MainEventsCleared if !self.dropped.is_empty() => {
                let dropped = std::mem::take(&mut self.dropped);
                let id = dropped[0].0;
                if let Some(i) = self.index(id).filter(|_| !family::window_is_kid()) {
                    let app = &mut self.apps[i];
                    let tab = app.active;
                    app.open_media(tab, dropped.into_iter().map(|(_, p)| p).collect());
                }
            }
            Event::LoopDestroyed => thoren_engine::shutdown(),
            _ => {}
        }
        self.settle(target);
        *control_flow = ControlFlow::WaitUntil(self.animate());
    }

    /// Steps what is moving in every window, and says when to wake next.
    fn animate(&mut self) -> Instant {
        // Stepped on every loop turn: mouse and page events keep arriving while the panel slides,
        // and a timer that restarts on each of them would stall the animation.
        let mut wake = self.next_tick;
        let mut moving = false;
        for app in &mut self.apps {
            app.let_old_screens_go();
            if let Some((_, since)) = app.retiring.first() {
                wake = wake.min(*since + RETIRE);
            }
            // A page kept over a switch of tabs goes at the latest after a moment.
            if app.cover_until().is_some_and(|until| until <= Instant::now()) {
                app.uncover();
            }
            if let Some(until) = app.cover_until() {
                wake = wake.min(until);
            }
            let tucking = app.tuck();
            moving |= tucking || app.drawer_anim.is_some() || app.modes.slide.is_some() || app.modes.col_slide.is_some() || app.gx.side_anim.is_some() || app.gx.slide.is_some() || app.fade.is_some() || app.gx.rail_anim.is_some() || app.pal_flying();
        }
        self.frames.run(moving);
        if moving {
            // One step for each frame shown (Frames); the clock is only a fallback if none comes.
            let frame = self.frame_due.take();
            if frame.is_some() || self.last_frame.elapsed() >= Duration::from_millis(50) {
                crate::winmodes::set_frame(frame);
                for app in &mut self.apps {
                    app.step_anim();
                    app.step_focus();
                    app.step_side();
                    app.step_splash();
                    app.step_tuck();
                    app.step_pal();
                    app.step_fade();
                    app.step_rail();
                }
                crate::winmodes::set_frame(None);
                self.last_frame = Instant::now();
            }
            wake = wake.min(self.last_frame + Duration::from_millis(50));
        }
        wake = self.pace_downloads(wake);
        // Closed windows go once their pages have.
        self.closing.retain(|(window, since)| thoren_engine::closing_in(window) && since.elapsed() < CLOSE_LIMIT);
        if !self.closing.is_empty() {
            wake = wake.min(Instant::now() + Duration::from_millis(50));
        }
        if let Some(since) = self.leaving_since {
            if since.elapsed() >= LEAVE_TOGETHER {
                self.leaving_since = None;
                let leaving = std::mem::take(&mut self.leaving);
                // All of them leaving is the program leaving, with every window's tabs saved.
                if self.apps.iter().all(|a| leaving.contains(&a.id)) {
                    self.end();
                }
                for id in leaving {
                    self.close(id);
                }
            } else {
                wake = wake.min(since + LEAVE_TOGETHER);
            }
        }
        wake
    }

    /// The downloads of all windows are paced together, by the window in front.
    fn pace_downloads(&mut self, wake: Instant) -> Instant {
        let Some(front) = self.front() else { return wake };
        if !self.apps[front].gx.downloads.running() {
            return wake;
        }
        let every = self.apps[front].pace_every();
        if self.last_pace.elapsed() >= every {
            for done in self.apps[front].pace() {
                // Each finished one goes to the window whose tab started it.
                let owner = self.apps.iter().position(|a| a.owns_page(done.page)).unwrap_or(front);
                self.apps[owner].download_finished(done);
            }
            self.apps[front].measure_downloads();
            self.last_pace = Instant::now();
        }
        wake.min(self.last_pace + every)
    }
}

impl App {
    /// A tab moved to a new window of its own, from the tab's menu.
    pub(crate) fn move_to_new_window(&mut self, id: u32) {
        if self.tabs.len() > 1 && self.tab_index(id).is_some() {
            self.requests.push(Request::TearOut { tab: id, at: None });
        }
    }

    /// Whether this window has the page with this number, among its tabs and sidebar apps.
    fn owns_page(&self, page: u32) -> bool {
        self.tabs.iter().chain(&self.parting).chain(self.side_apps()).any(|t| t.id == page)
    }

    /// Takes a tab out of this window, on its way to another. The window is left in order; with no
    /// tabs left, the program closes it.
    fn take_tab(&mut self, id: u32) -> Option<Moving> {
        self.tab_index(id)?;
        self.end_card();
        if self.page_full == Some(id) {
            self.leave_page_fullscreen();
        }
        let questions = self.take_questions(id);
        if self.mode != Mode::None {
            self.hide_overlay(false);
        }
        let partner = self.partner_of(id);
        if partner.is_some() {
            self.modes.split = None;
        }
        let behind = self.modes.glance.filter(|(g, _)| *g == id).map(|(_, o)| o);
        if behind.is_some() || self.modes.glance.is_some_and(|(_, o)| o == id) {
            self.modes.glance = None;
        }
        if self.popped == id {
            self.popped = 0;
        }
        if self.picking == Some(id) {
            self.picking = None;
        }
        let i = self.tab_index(id)?;
        let tab = self.tabs.remove(i);
        // The shared new tab page stays here: it must not lie over whatever comes next.
        if tab.view.is_home() {
            if let Some(home) = self.home.as_ref().filter(|h| h.owner() == id) {
                let _ = home.view().set_visible(false);
            }
        }
        let unapplied = self.layout_dirty == Some(id);
        if unapplied {
            self.layout_dirty = None;
        }
        let moving = Moving {
            volume: self.volumes.remove(&id),
            unreached: self.unreached.remove(&id),
            from_home: self.from_home.remove(&id),
            from_own: self.from_own.remove(&id),
            clear: self.clear_tabs.remove(&id),
            unapplied,
            questions,
            tab,
        };
        self.tidy_groups();
        if !self.tabs.is_empty() {
            if self.active == id {
                let next = partner.or(behind).filter(|p| self.tab_index(*p).is_some()).unwrap_or_else(|| self.tabs[i.min(self.tabs.len() - 1)].id);
                // Its window is not given the keyboard: the tab's new window has it.
                self.handing_off = true;
                self.select(next);
                self.handing_off = false;
            } else {
                self.layout();
                self.push_state();
            }
        }
        Some(moving)
    }

    /// Puts a tab from another window in this one, before a tab and into a group (0 for neither).
    fn place_tab(&mut self, moving: Moving, before: u32, group: u32) {
        let Moving { mut tab, volume, unreached, from_home, from_own, clear, unapplied, questions } = moving;
        let id = tab.id;
        tab.route.move_to(self.id);
        tab.group = 0;
        tab.used = Instant::now();
        if tab.view.is_home() {
            // The shared new tab page belongs to its window: this window's takes its place.
            if let Some(fresh) = self.home_tab(id) {
                tab.view = fresh.view;
                tab.route = fresh.route;
            }
        } else if let Some(view) = tab.view.get() {
            if let Err(e) = view.set_parent(&self.window) {
                thoren_core::log::write(format!("Thoren Browser: a tab's page could not move to another window: {e}"));
            }
        }
        let at = if tab.pinned { self.tabs.iter().filter(|t| t.pinned).count() } else { self.tabs.len() };
        self.tabs.insert(at, tab);
        if let Some(volume) = volume {
            self.volumes.insert(id, volume);
        }
        if let Some(url) = unreached {
            self.unreached.insert(id, url);
        }
        if from_home {
            self.from_home.insert(id);
        }
        if let Some(url) = from_own {
            self.from_own.insert(id, url);
        }
        if clear {
            self.clear_tabs.insert(id);
        }
        if unapplied {
            self.layout_dirty = Some(id);
        }
        self.select(id);
        if before != 0 || group != 0 {
            self.drop_tab(id, before, group);
        }
        self.see_through_tab(id);
        self.apply_gaming();
        self.add_questions(questions);
        self.push_state();
    }

    /// Before this window goes: what must carry on moves to `heir`.
    fn hand_over_to(&mut self, heir: &mut App) {
        if self.casting() {
            self.stop_cast();
        }
        // Pages with a download still running stay until it is done; the rest close.
        let apps = self.take_side_apps();
        for tab in std::mem::take(&mut self.tabs).into_iter().chain(apps) {
            self.retire(tab);
        }
        for tab in std::mem::take(&mut self.parting) {
            tab.route.move_to(heir.id);
            if let Some(view) = tab.view.get() {
                let _ = view.set_parent(&heir.window);
                let _ = view.set_visible(false);
            }
            heir.parting.push(tab);
        }
        self.hand_reminders_to(heir);
    }
}
