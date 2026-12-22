//! Thoren Browser: a private, secure browser that comes with Thoren Antivirus.
//!
//! The interface, tabs, Shields (ad, tracker and fingerprint blocking), HTTPS upgrades and the
//! Thoren Site Watch checks are our own code. Pages are drawn by Microsoft's WebView2 engine
//! (Chromium, kept up to date by Windows), the same approach Brave takes with Chromium: building a
//! web engine from scratch would leave users less safe, not more.
//!
//! Window layout (no system title bar): a "chrome" webview on top (tabs, window buttons, address
//! bar, bookmarks), one webview per tab below it, a side drawer on the right (Shields, downloads,
//! bookmarks, menu), a sidebar on the left in gaming mode, and a small overlay webview for pop-up
//! menus, the find bar and dialogs.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// The state sent to the toolbar is one long list.
#![recursion_limit = "256"]

mod appmenu;
mod extensions;
mod family;
mod frame;
mod extras;
mod linkcheck;
mod pane;
mod memory;
mod security;
mod ai;
mod brain;
mod helper;
mod webanswer;
mod engine;
mod pc;
mod whatsnew;
mod lobby;
mod profiles;
mod ollama;
mod deepscan;
mod pagemenu;
mod qr;
mod vault;
mod tabtools;
mod downloads;
mod dlguard;
mod media;
mod volume;
mod translate;
mod devices;
mod discord;
mod tor;
mod ocr;
mod voice;
mod tasks;
mod unzip;
mod clarity;
mod power;
mod filters;
mod gaming;
mod ghost;
mod groups;
mod guard;
mod history;
mod icons;
mod limits;
mod pages;
mod pagesize;
mod unreachable;
mod popout;
mod popups;
mod navlist;
mod shields;
mod store;
mod suggest;
mod tearoff;
mod wallpaper;
mod widgets;
mod windows_host;
mod winmodes;
mod reading;
mod hello;
mod privacy;
mod cast;
mod closeask;
mod snap;
mod perf;
mod devwarn;
mod updates;
mod sites;
mod pal;
mod pagetools;
mod smart;
mod teach;
mod chat;
mod chats;
mod glance;
mod levels;
mod looks;
mod mainbrowser;
mod mind;
mod protect;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use thoren_core::web;
use serde_json::{json, Value};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{IconExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::NavigationCompletedEventHandler;
use windows::core::{Interface, BOOL};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use pages::Assets;
use shields::TabStats;
use store::Settings;

/// Set from the "block pop-up windows" setting; read by every tab's new-window handler.
static BLOCK_POPUPS: AtomicBool = AtomicBool::new(false);

pub const NEWTAB: &str = "https://thoren.newtab/";
pub const SETTINGS: &str = "https://thoren.settings/";
pub const HISTORY: &str = "https://thoren.history/";
pub const PROFILES: &str = "https://thoren.profiles/";
pub const ARCADE: &str = "https://thoren.arcade/";
pub const TASKS: &str = "https://thoren.tasks/";
const NEWTAB_PRIVATE: &str = "https://thoren.newtab/?private=1";
/// Space left around the window so Windows can show its resize cursor on the edges.
const EDGE: f64 = 4.0;

/// Thoren Copy Guard (also used by the Linux browser).
const COPY_GUARD: &str = include_str!("../ui/copyguard.js");

pub enum Ev {
    /// A newer version is on the Releases page.
    NewVersion(updates::Release),
    UpdateAnswer(Result<Option<updates::Release>, String>),
    UpdateFetched(Result<updates::Fetched, String>),
    /// A tab left alone for a while says whether anything was typed into it.
    Idle(u32, bool),
    /// A message from the shared new tab page: the tab showing it, and what it said.
    Home(u32, String),
    /// A new tab goes somewhere: it gets a page of its own for that.
    LeaveHome(u32, String),
    /// The certificate of a site could not be had.
    NoCertificate,
    /// Ideas from the search engine for the new tab page's search box: tab, request, ideas.
    SearchIdeas(u32, u64, Vec<String>),
    /// Windows Hello answered.
    Hello(hello::Unlock, hello::Answer),
    /// Messages from the cast window and the recording view, and news about devices.
    Cast(String),
    CastEngine(String),
    CastNews(cast::News),
    /// The pointer is on the maximize button, or clicked it (see snap.rs).
    MaxHover(bool),
    MaxClick,
    /// A dragged tab was let go on a new tab page: whether it took it as a site.
    SiteDrop(u32, (i32, i32), bool),
    Chrome(String),
    Drawer(String),
    Overlay(String),
    /// A message from the companion shown on websites (pal.rs).
    Pal(String),
    /// A page was saved as a PDF: the file's name, and whether it worked.
    PdfSaved(String, bool),
    /// A page tried to open a risky Windows link, which was stopped: which kind.
    AppBlocked(String),
    /// A message from the column of tabs.
    Column(String),
    /// A message from the gaming sidebar.
    Side(String),
    /// Which process draws which page: (process, the page's top frame).
    Frames(Vec<(u32, u32)>),
    /// tab id, page URL, message
    Content(u32, String, String),
    Title(u32, String),
    Loading(u32, bool),
    Load(u32, String),
    /// tab id, URL, reason, level
    Warn(u32, String, String, u8),
    /// tab id, the http:// address whose secure version failed
    Insecure(u32, String),
    /// A page asked for a new tab: the tab that asked, the address, whether to stay where we are.
    PageOpened(u32, String, bool),
    /// tab id, zoom factor (Ctrl+scroll and pinch change it inside the page)
    Zoomed(u32, f64),
    /// A tab's page changed its address.
    Shown(u32),
    /// tab id, whether something on the page wants the whole screen
    PageFullscreen(u32, bool),
    /// tab id, the address a page tried to send the browser to
    RedirectBlocked(u32, String),
    /// The page called window.close().
    PageClose(u32),
    /// One of the browser's own views or a page was given the keyboard (usually by a click).
    ClickedAway,
    /// The engine that draws every page stopped.
    EngineDied,
    /// A tab or a sidebar app was given the keyboard.
    PageFocused(u32),
    /// The sidebar's cleaner finished.
    Cleaned(bool),
    /// How much the web cache takes on disk.
    CacheSize(u64),
    DownloadStarted(String, PathBuf),
    /// Refused by the first layer before anything was saved: address, the name it would have had, why.
    DownloadStopped(String, PathBuf, &'static str),
    /// A download nobody asked for was stopped in this tab: its address, and whether the site is blocked.
    DownloadHeld(u32, String, bool),
    /// Progress of the speed test in the sidebar (a JSON text).
    /// The engine found the icon of the site of a tab (the site, the picture).
    TabIcon(String, Vec<u8>),
    /// What the leak check found; for a settings tab, or after a save.
    Leaks(Option<u32>, Value),
    /// The site permissions, for this settings tab.
    Permissions(u32, Value),
    /// How many days ago a domain was registered.
    DomainAge(String, Option<i64>),
    /// The words of a page, for Thoren AI.
    AiPage(String, bool),
    /// What a web lookup found, for the question that was asked.
    AiWeb(String, Result<webanswer::Found, String>),
    /// The words of the page asked about, for the question with this number.
    AiWords(u64, String),
    /// A model is answering the question with this number.
    AiStream(u64, brain::Piece),
    /// The models found on this PC; None when nothing there answered.
    AiModels(Option<Vec<String>>),
    /// The model on this PC wants something done in the browser; the answer goes back to it.
    AiAct(u64, String, serde_json::Value, std::sync::mpsc::Sender<String>),
    /// Something the model did, to say in the panel.
    AiDid(u64, String),
    /// The program that runs the models is being downloaded.
    AiEngine(engine::Step),
    /// Models were taken off the PC: which, and what went wrong if anything did.
    AiRemoved(Vec<String>, Option<String>),
    /// A free model is being downloaded.
    AiPull(String, brain::Pull),
    /// What a page says its own size is.
    PageSize(u32, String),
    /// Files to show in the player, in this tab.
    OpenFile(u32, Vec<PathBuf>),
    /// A picture of a tab for Screenshot to text, and later the words read from it.
    OcrShot(u32, Vec<u8>),
    OcrDone(u32, Result<ocr::Seen, String>),
    OcrTranslated(u32, Result<Vec<String>, String>),
    /// The picked box is on the clipboard as a picture (width, height), for Thoren Lens (ocr.rs).
    OcrLens(u32, Result<(u32, u32), String>),
    /// A search page opened by Thoren Lens had time to load: paste the picture into it.
    OcrPaste(u32),
    /// A tab's own history, asked for by holding Back or Forward: the tab, which way, where the
    /// button is and the engine's answer.
    NavList(u32, bool, f64, String),
    /// Where the picture that was right-clicked is on the page (ocr.rs).
    OcrRect(u32, String),
    /// What video the tab shows, asked before casting it (cast.rs).
    CastVideo(String, String),
    /// file as downloaded, file now, state, why
    Scanned(PathBuf, PathBuf, &'static str, String),
    FindCount(i64),
    /// A keyboard shortcut reported by WebView2 itself.
    Shortcut(&'static str),
    /// file, whether it was written
    Screenshot(PathBuf, bool),
    /// The icon of a website on the sidebar: (the site's address, the picture).
    SiteIcon(String, Vec<u8>),
    /// tab id moved to a new window, and whether that window got it
    Torn(u32, Option<usize>),
    /// In a window started during a drag: the tab it is to show.
    Spare(String),
    /// A tab answered the request to pop its video out.
    PopOut(u32, String),
    /// What Windows Hello said to the profiles page in that tab.
    LobbyHello(u32, bool),
    /// A row we added to a page's right-click menu: tab id, action, what with.
    PageMenu(u32, &'static str, String),
    /// A deep scan finished: the address it was for, and what the code showed.
    DeepScan(String, Vec<deepscan::Found>),
    /// The code of a page as it stands on screen, for a deep scan of it: tab id, address, code.
    PageCode(u32, String, String),
    /// The installed extensions, for the settings tab that asked.
    Extensions(u32, Value),
    /// Words from inside an extension's small window under its button (a JSON text).
    ExtPop(String),
    /// Tor was downloaded, started, or moved on.
    Tor,
    /// An extension downloaded from a store and checked, or why not: the tab that asked.
    ExtensionFile(u32, Result<PathBuf, String>),
    /// "Add to Chrome" was pressed on a store page: the tab, the store and the extension's id.
    StoreInstall(u32, &'static str, String),
    /// Weather, headlines and city search results for the new tab page.
    Weather(String, Value),
    News(String, Value),
    Places(Value),
    Holidays(String, Value),
    /// A key typed into a text box: 0 letter, 1 space, 2 Enter, 3 delete.
    Typed(u8),
    /// A script to run in a tab (from a worker thread).
    Script(u32, String),
    MediaDevices(u32, u64, String, Vec<String>, Vec<String>),
    /// a tab from another window let go on our top bar, and how far from the left
    Dropped(String, i32),
    /// another profile is taking this window's place
    Leave,
    /// A kids window kept something from opening: the tab, the address and why.
    KidBlocked(u32, String, &'static str),
    /// the same tab, with the tab it goes before and the group it joins
    Adopt(String, u32, u32),
    /// A tab from another window is held over our top bar (pixels from the left, its name), or has
    /// moved away.
    Hover(Option<(i32, String)>),
}

/// Read by the navigation, permission and download handlers, which run outside the event loop.
pub struct NavShared {
    /// A kids window: its rules, and why it is stopped when it is.
    kid: RwLock<Option<(family::Rules, Option<family::Stop>)>>,
    https_only: AtomicBool,
    site_watch: AtomicBool,
    block_camera: AtomicBool,
    /// Until when (milliseconds since 1970) the engine's own camera question is answered yes.
    media_ok_until: std::sync::atomic::AtomicU64,
    block_location: AtomicBool,
    block_notifications: AtomicBool,
    block_clipboard: AtomicBool,
    tunnel_warn: AtomicBool,
    download_dir: RwLock<String>,
    /// Question downloads a page starts by itself (dlguard.rs).
    download_ask: AtomicBool,
    /// Sites whose downloads you trusted (true) or blocked (false).
    download_sites: RwLock<dlguard::Sites>,
    /// Sites you allowed once, and when.
    download_once: Mutex<std::collections::HashMap<String, Instant>>,
    /// Where each tab is, for Redirect Guard.
    tabs: guard::Paths,
    /// Files still being downloaded, so a second one of the same name gets its own.
    claimed: Mutex<HashSet<PathBuf>>,
    /// Sites the user chose to open after a warning (this session only).
    allowed: RwLock<HashSet<String>>,
    /// Sites the user chose to open without HTTPS (this session only).
    http_ok: RwLock<HashSet<String>>,
    /// tab id -> the http:// address being upgraded
    upgrades: guard::Upgrades,
    /// Sites blocked in Thoren Antivirus.
    blocked: Vec<String>,
}

struct Tab {
    id: u32,
    view: memory::Page,
    title: String,
    url: String,
    private: bool,
    loading: bool,
    pinned: bool,
    /// The tab group it is in, 0 for none.
    group: u32,
    muted: bool,
    /// Frozen, or unloaded, until it is selected again.
    asleep: bool,
    /// It said nothing was typed into it, so Memory Saver may unload it.
    clean: bool,
    /// When it was last in front.
    used: Instant,
    net: std::rc::Rc<limits::TabNet>,
    stats: Arc<TabStats>,
    /// Redirects stopped on this page, the last address, and click traps removed.
    redirects: u32,
    redirect: String,
    traps: u32,
    trap_script: guard::ScriptSlot,
    /// The performance mode script, while gaming's performance mode is on.
    calm_script: guard::ScriptSlot,
    zoom: f64,
    can_back: bool,
    can_fwd: bool,
    /// The visit last written to history: address, title and when.
    noted: (String, String, Instant),
}

struct Download {
    url: String,
    path: PathBuf,
    state: &'static str,
    /// Why Thoren warned about or stopped the file.
    note: String,
    progress: Progress,
    started_at: Option<Instant>,
}

/// How far a download is, for its progress bar.
#[derive(Default)]
struct Progress {
    got: u64,
    /// 0 when the site does not say how big the file is.
    total: u64,
    /// Bytes a second.
    speed: f64,
    paused: bool,
    measured: Option<Instant>,
}

/// The list entry a finished download belongs to: the same file, or else the same address. Two
/// downloads of one address can run at once, so the file decides first.
fn finished_entry(list: &[Download], url: &str, path: Option<&Path>) -> Option<usize> {
    let running = |d: &Download| d.state == "downloading";
    path.and_then(|p| list.iter().position(|d| running(d) && d.path == p))
        .or_else(|| list.iter().rposition(|d| running(d) && d.url == url))
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    None,
    Menu,
    Prompt,
    Find,
    /// The gaming mode animation, over the whole window.
    Splash,
    /// The list under the address bar.
    Suggest,
    /// The card of the tab under the pointer. It never takes the keyboard.
    Tip,
    /// A question in the corner (save a password, translate). It never takes the keyboard.
    Notice,
    /// Your saved accounts under a sign-in box. It never takes the keyboard, so you can keep typing.
    Autofill,
    /// What the link scanner found. It never takes the keyboard.
    LinkTip,
    /// The full answer about a link you asked about.
    Safety,
    /// The list of tabs with its search box.
    TabSearch,
    /// The warning before developer tools open.
    DevTools,
    /// "Close the browser?"
    CloseAsk,
    /// Screenshot to text: the dimmed page where the box is drawn (ocr.rs).
    Ocr,
}

/// Room around a pop-up's card for its shadow, by kind of pop-up. The view is see-through there.
fn overlay_pad(mode: Mode) -> f64 {
    match mode {
        Mode::Splash | Mode::Ocr => 0.0,
        Mode::Tip | Mode::LinkTip | Mode::Suggest => 8.0,
        Mode::Find => 10.0,
        _ => 16.0,
    }
}

/// How long see-through takes to come and to go.
const FADE_IN: Duration = Duration::from_millis(320);
const FADE_OUT: Duration = Duration::from_millis(240);

/// The window's pane moving from one colour to another, as see-through comes or goes.
struct Fade {
    from: (u8, u8, u8, u8),
    to: (u8, u8, u8, u8),
    since: Instant,
    /// The see-through look being faded.
    look: pane::Look,
    /// Going: see-through is switched off for real once the colour is solid.
    off: bool,
}

struct App {
    window: Window,
    ctx: WebContext,
    proxy: EventLoopProxy<Ev>,
    chrome: WebView,
    drawer: Option<WebView>,
    overlay: Option<WebView>,
    overlay_ready: bool,
    overlay_pending: Option<String>,
    /// Where the overlay was put, and the size the window had then: x, y, w, h, window w and h.
    overlay_at: [f64; 6],
    /// The companion on websites (pal.rs).
    pal: pal::Pal,
    /// The tab and page that "Forget this site?" was asked about.
    forget_offer: Option<(u32, String)>,
    mode: Mode,
    tabs: Vec<Tab>,
    active: u32,
    next_id: u32,
    settings: Settings,
    shared: Arc<shields::Shared>,
    nav: Arc<NavShared>,
    assets: Arc<Assets>,
    args: String,
    restart_needed: bool,
    /// What the window was last set up to show behind the pages.
    look: pane::Look,
    /// See-through coming or going.
    fade: Option<Fade>,
    /// The tabs whose page is see-through right now.
    clear_tabs: std::collections::HashSet<u32>,
    /// A file that was warned about, waiting for "Open anyway".
    open_anyway: Option<PathBuf>,
    drawer_open: Option<String>,
    /// A download that was stopped and waits for your answer.
    dl_held: Option<dlguard::Held>,
    /// The battery, when this PC has one, and when it was last read.
    power: Option<power::Power>,
    power_read: Instant,
    /// Power saving is calming the pages now.
    power_saving: bool,
    /// The Clarity strength the pages were last told.
    clarity_sent: u8,
    /// The Task Manager page: when it last read the processes, and their processor times then.
    tasks_at: Option<Instant>,
    /// The picture Screenshot to text is being drawn on, and how many were taken.
    ocr_png: Option<Vec<u8>>,
    presence: discord::Presence,
    /// A picture was right-clicked: its box on the page (x y w h) and the page's size, read at once.
    ocr_direct: Option<(f64, f64, f64, f64, f64, f64)>,
    /// The lines read off the picture, and what the last QR code said (ocr.rs).
    ocr_lines: Vec<String>,
    qr_text: String,
    /// What the buttons of the card for a QR code copy (ocr.rs).
    qr_copies: Vec<String>,
    /// What this use of the OCR tool does, and what a right-click asked for.
    ocr_now: String,
    ocr_as: Option<&'static str>,
    /// Each tab's own volume (percent), the tabs making sound, and when that was last looked at.
    volumes: std::collections::HashMap<u32, u8>,
    audio_ids: Vec<u32>,
    audio_looked: Option<Instant>,
    boost_sent: u16,
    ocr_version: u32,
    tasks_times: std::collections::HashMap<u32, u64>,
    drawer_frac: f64,
    /// The popup being shown hangs upward, as its button is in a row at the bottom.
    hang_up: bool,
    /// Set for a popup that hangs from the toolbar: how tall it may be.
    hung: Option<f64>,
    /// How far the menu button's right edge is from the window's.
    menu_from_right: f64,
    /// The bottom edge of an open menu that hangs upward.
    menu_bottom: Option<f64>,
    /// What the toolbar page is cut to while rows sit at the bottom: width, height, top, bottom.
    clipped: std::cell::Cell<Option<[i32; 4]>>,
    /// The Settings tab with layout changes not yet applied, and one waiting to close after them.
    layout_dirty: Option<u32>,
    layout_closing: Option<u32>,
    drawer_anim: Option<(Instant, f64, f64)>,
    downloads: Vec<Download>,
    /// Closed pages kept alive until their download is over.
    parting: Vec<Tab>,
    closed: Vec<(String, bool)>,
    /// A newer version that was found, or empty.
    new_version: String,
    update: updates::Update,
    memory_checked: Instant,
    /// The computer was short of memory at the last look.
    memory_low: bool,
    /// The new tab page that all new tabs share (see memory.rs).
    home: Option<std::rc::Rc<memory::Home>>,
    /// Tabs that began as a new tab: Back from their first page goes to the new tab page again.
    from_home: std::collections::HashSet<u32>,
    /// Recently visited sites; stays empty unless the new tab page is set to show them.
    recent: Vec<store::Bookmark>,
    last_state: String,
    last_session: String,
    last_title: String,
    started: Instant,
    prewarmed: bool,
    find_count: i64,
    mark: windows_host::WindowMark,
    kid_watch: family::Watch,
    /// What the profiles page has been told: the password given, a code to show.
    lobby_session: lobby::Session,
    private_window: bool,
    fullscreen: bool,
    /// The tab whose page (a video) put the window in full screen.
    page_full: Option<u32>,
    app_menu_open: bool,
    awake: bool,
    /// Where the main menu is, and when a click outside last closed it.
    menu_at: (f64, f64, f64),
    menu_dismissed: Option<(&'static str, Instant)>,
    /// The address the safety card is about.
    safety_url: String,
    /// What the safety card is showing, so a deep scan can add to it.
    safety_card: Value,
    /// The link report is open until you close it, whatever else is clicked.
    safety_pinned: bool,
    safety_height: f64,
    /// Where the lock is, for the card it opens.
    safety_lock: f64,
    /// The toolbar button whose menu or panel is open ("" for none).
    popup: &'static str,
    cast: cast::Cast,
    /// Gaming mode.
    gx: gaming::Gaming,
    /// The list under the address bar.
    sugg: suggest::State,
    /// Opening the tabs the browser starts with.
    restoring: bool,
    /// Sidebar sites whose icon has been asked for since the browser started.
    icons_asked: std::collections::HashSet<String>,
    page_sizes: pagesize::Watch,
    ai: ai::Chat,
    /// When the AI panel was last open, until the AI is switched off for being left alone.
    ai_left: Option<Instant>,
    /// Tabs on their way to a new window.
    tearing: HashSet<u32>,
    /// A window started while a tab is being dragged out, waiting to show it.
    spare: Option<tearoff::Spare>,
    /// A link waiting for "you already have this site, save it too?".
    site_offer: Option<(String, String)>,
    /// The settings tab that Windows Hello let see the passwords, and since when.
    pw_view: Option<(u32, Instant)>,
    /// A user name typed on its own screen: (tab, origin, name, when).
    pw_user: Option<(u32, String, String, Instant)>,
    /// What lies over the maximize button so Windows can offer its layouts.
    snap: snap::Snap,
    /// Sites trusted "just this once": Shields stay down for them until you leave. Never saved.
    trusted_once: HashSet<String>,
    /// The tab being dragged, while the new tab page is shown for it to be dropped on.
    dragged_from: Option<u32>,
    /// A tab that moved to another window is being closed: leave the keyboard where it is.
    handing_off: bool,
    /// The tab whose video is in its own small window, or 0.
    popped: u32,
    /// The tab whose card shows, and where that tab starts.
    card: Option<(u32, f64)>,
    widgets: widgets::Widgets,
    /// The card floating with the tab being dragged.
    ghost: Option<(u32, ghost::Ghost)>,
    groups: Vec<groups::Group>,
    next_group: u32,
    /// The sign-in waiting for an answer to "Save password?".
    pw_offer: Option<vault::Login>,
    /// The site the wrong-site warning is about.
    pw_risky: Option<String>,
    /// Tabs and sites already warned about.
    pw_warned: std::collections::HashSet<(u32, String)>,
    notify_told: std::collections::HashSet<String>,
    /// Domain: days since it was registered, and whether you were told.
    domain_ages: std::collections::HashMap<String, (Option<i64>, bool)>,
    /// The last verdict on the address in front, for the coloured dot by the lock.
    verdict_cache: std::cell::RefCell<(String, u8)>,
    lock: hello::Lock,
    /// The page waiting for an answer to "Translate?": tab, address, language.
    translate_offer: Option<(u32, String, String)>,
    /// Sites you said not to translate, until the browser closes.
    translate_no: HashSet<String>,
    /// The language of the page being translated (empty when not known).
    translate_from: String,
    /// The microphone/camera question on screen (tab, request, site) and what was chosen per site.
    media_ask: Option<(u32, u64, String)>,
    /// The finished download the corner notice offers to open or install.
    dl_ready: Option<PathBuf>,
    /// Ads and trackers blocked in earlier runs, and the total last written to disk.
    blocked_before: u64,
    /// 0: the last run ended normally. 1: it did not, and the question is waiting. 2: asked.
    crash_offer: u8,
    /// How many checks in a row found the page not where it should be.
    heal_misses: u8,
    engine_restarting: bool,
    /// The site a pop-up question was last asked for, and when.
    pop_asked: Option<(String, Instant)>,
    /// The extension a store page offered, as (store, id), and the one last offered.
    ext_offer: Option<(&'static str, String)>,
    ext_seen: String,
    /// The installed extensions as the engine last listed them, for the panel and the toolbar.
    ext_cache: Vec<Value>,
    /// The list was asked for to open the panel; and where the panel goes.
    ext_want: bool,
    ext_panel_right: f64,
    ext_asked: bool,
    /// An extension's small window, while it is open.
    ext_pop: Option<extensions::ExtPop>,
    /// An extension question waiting for its button, and how many duplicates were removed.
    ext_ask: Option<extensions::ExtAsk>,
    ext_dedupe_tries: u8,
    blocked_saved: u64,
    media_pick: std::collections::HashMap<String, (String, String)>,
    /// The tab where you are choosing an element to block.
    picking: Option<u32>,
    /// When tab search was last drawn: opening it, or closing a tab from it, moves the keyboard
    /// around, which must not count as clicking away.
    search_at: Instant,
    /// Whether the engine was started with extensions allowed.
    extensions_on: bool,
    /// Tabs down the side, focus mode, split view and the window's name.
    modes: winmodes::Modes,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w.max(1.0), h.max(1.0)).into() }
}

fn message_box(text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("Thoren Browser"), MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
    }
}

/// `ThorenBrowser.exe --uninstall`: opens the uninstall wizard that setup put next to the browser.
/// Whether the browser was started with this switch. What follows "--" is a link Windows passed
/// on from another program, and is never read as a switch.
fn switch(name: &str) -> bool {
    std::env::args().skip(1).take_while(|a| a != "--").any(|a| a == name)
}

/// A page served by this PC itself (localhost), which has nothing to encrypt on the way.
fn on_this_pc(url: &str) -> bool {
    url.starts_with("http://") && shields::is_this_pc(&shields::host_of(url))
}

fn uninstall_self() {
    let wizard = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("Uninstall Thoren Browser.exe"))).filter(|p| p.is_file());
    match wizard {
        Some(w) => {
            limits::spawn_outside(&mut std::process::Command::new(w));
        }
        None => message_box("This copy of Thoren Browser was not installed by its setup program, so there is nothing to uninstall.\n\nIf it came with Thoren Antivirus, remove it with Thoren Antivirus."),
    }
}
fn hwnd_of(window: &Window) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(window.hwnd() as _)
}

/// Puts a style sheet into a page at once, where its theme.css is, with nothing loaded again.
fn theme_script(css: &str) -> String {
    format!(
        "(()=>{{const css={};let s=document.getElementById('thoren-theme');if(!s){{s=document.createElement('style');s.id='thoren-theme';const l=document.getElementById('themecss');if(l)l.after(s);else (document.head||document.documentElement).appendChild(s);}}s.textContent=css;for(const l of document.querySelectorAll('link[href^=\"/theme.css\"]'))l.disabled=true;}})()",
        json!(css)
    )
}

/// What the window shows behind the pages, for the settings' theme.
fn window_look(s: &store::Settings) -> pane::Look {
    let theme = s.s("theme");
    pane::Look {
        solid: pages::theme_bg(theme),
        light: pages::is_light(theme),
        pane: pages::glass_pane(s.b("glass"), theme, s.s("accent"), s.n("glass_level"), s.n("glass_tint")),
        shimmer: theme == "pearl" && s.b("glass"),
        keep: !s.b("glass_solid_away"),
        blur: s.b("glass_blur"),
    }
}

/// Under every other view of the window.
fn send_to_back(view: &WebView) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    unsafe {
        let mut h = windows::Win32::Foundation::HWND::default();
        if view.controller().ParentWindow(&mut h).is_ok() && !h.is_invalid() {
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

fn bring_to_front(view: &WebView) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    unsafe {
        let mut h = windows::Win32::Foundation::HWND::default();
        if view.controller().ParentWindow(&mut h).is_ok() && !h.is_invalid() {
            let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Soft corners for a popup. A web view is a plain rectangle, so Windows is told which part of it
/// to show. `radius` 0 gives the whole rectangle back.
fn round_corners(view: &WebView, width: f64, height: f64, radius: f64, scale: f64) {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    let px = |v: f64| (v * scale).round() as i32;
    unsafe {
        let mut h = windows::Win32::Foundation::HWND::default();
        if view.controller().ParentWindow(&mut h).is_err() || h.is_invalid() {
            return;
        }
        // Cut a little less round than the page draws its border, so the border is never clipped.
        let round = px((radius - 1.0).max(0.0) * 2.0);
        let region = (radius > 0.0).then(|| CreateRoundRectRgn(0, 0, px(width) + 1, px(height) + 1, round, round));
        // The window owns the region from now on.
        SetWindowRgn(h, region, true);
    }
}

/// The refresh rate the screen this window is on is running at now (180 for a 180 Hz screen), or 0.
fn screen_hz(window: &Window) -> u32 {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let monitor = MonitorFromWindow(hwnd_of(window), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
            return 0;
        }
        let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        if EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool() { mode.dmDisplayFrequency } else { 0 }
    }
}

/// How round the popups are; the same number as in overlay.html.
const CORNER: f64 = 8.0;

/// True when Site Watch or the user's block list has something to say about `u`.
fn flagged(u: &str, nav: &NavShared) -> bool {
    let host = shields::host_of(u);
    !host.is_empty()
        && nav.site_watch.load(Ordering::Relaxed)
        && !nav.allowed.read().unwrap().iter().any(|a| web::is_within(&host, a))
        && (nav.blocked.iter().any(|b| web::is_within(&host, b)) || web::classify(&host).is_some())
}

/// Decides whether a page may open. Runs for every top-level navigation.
fn nav_decide(id: u32, u: &str, nav: &NavShared, proxy: &EventLoopProxy<Ev>) -> bool {
    if let Some(why) = family::refuses_address(&nav.kid.read().unwrap(), u) {
        let _ = proxy.send_event(Ev::KidBlocked(id, u.to_string(), why));
        return false;
    }
    if pages::is_internal(u) {
        return true;
    }
    let lower = u.to_ascii_lowercase();
    // A file from this PC (dropped on the page, or opened) shows in our own viewer.
    if lower.starts_with("file:") {
        if let Some(path) = media::viewer_path(u) {
            let _ = proxy.send_event(Ev::OpenFile(id, vec![path]));
            return false;
        }
    }
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        // No silent launching of other programs through links (mailto:, ms-settings:, custom app links).
        return ["about:", "data:", "blob:", "file:", "view-source:http", "chrome-extension://"].iter().any(|s| lower.starts_with(s));
    }
    let host = shields::host_of(u);
    if nav.https_only.load(Ordering::Relaxed) && lower.starts_with("http://") && !nav.http_ok.read().unwrap().contains(&host) {
        if let Some(up) = shields::https_upgrade(u) {
            let first_try = nav.upgrades.start(id, u, &up);
            let _ = proxy.send_event(if first_try { Ev::Load(id, up) } else { Ev::Insecure(id, u.to_string()) });
            return false;
        }
    }
    // Free tunnel addresses (trycloudflare.com and friends): stopped until the user says they know them.
    if nav.tunnel_warn.load(Ordering::Relaxed) && store::tunnel_service(&host).is_some() && !nav.allowed.read().unwrap().contains(&host) && !store::tunnel_allowed(&host) {
        let reason = "This is a free temporary address that points to somebody's own computer, made with a tunnel service. Anyone can make one in seconds without signing up, so they are often used for fake login pages and malware, and they disappear before they can be reported.";
        let _ = proxy.send_event(Ev::Warn(id, u.to_string(), reason.to_string(), 3));
        return false;
    }
    if nav.site_watch.load(Ordering::Relaxed) && !nav.allowed.read().unwrap().iter().any(|a| web::is_within(&host, a)) {
        if let Some(b) = nav.blocked.iter().find(|b| web::is_within(&host, b)) {
            let _ = proxy.send_event(Ev::Warn(id, u.to_string(), format!("You blocked {b} in Thoren Antivirus."), 2));
            return false;
        }
        if let Some(t) = web::classify(&host) {
            let _ = proxy.send_event(Ev::Warn(id, u.to_string(), t.reason, t.level));
            return false;
        }
    }
    true
}

/// Notices when a page fails to load. An upgraded (https://) address that fails offers the insecure
/// version; a new tab whose very first connection broke off is tried once more by itself.
fn watch_failures(core: &ICoreWebView2, id: u32, nav: Arc<NavShared>, proxy: EventLoopProxy<Ev>) {
    let mut fresh = true;
    let handler = NavigationCompletedEventHandler::create(Box::new(move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2NavigationCompletedEventArgs>| {
        let Some(args) = args else { return Ok(()) };
        let mut ok = BOOL::default();
        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
        let mut navigation = 0u64;
        unsafe {
            args.IsSuccess(&mut ok)?;
            args.WebErrorStatus(&mut status)?;
            args.NavigationId(&mut navigation)?;
        }
        let ok = ok.as_bool();
        // Our own checks cancel loads to replace them; those are not failures.
        let cancelled = !ok && status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
        if let Some(http) = nav.upgrades.finished(id, navigation, !ok && !cancelled) {
            fresh = false;
            let _ = proxy.send_event(Ev::Insecure(id, http));
            return Ok(());
        }
        if cancelled {
            return Ok(());
        }
        let broke_off = [COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET, COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED].contains(&status);
        let again = std::mem::replace(&mut fresh, false) && !ok && broke_off;
        if let Some(sender) = sender {
            if again {
                let _ = unsafe { sender.Reload() };
            } else if !ok {
                let mut uri = windows::core::PWSTR::null();
                let mut http = 0;
                unsafe {
                    sender.Source(&mut uri)?;
                    if let Ok(a2) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                        let _ = a2.HttpStatusCode(&mut http);
                    }
                }
                unreachable::show(&sender, &webview2_com::take_pwstr(uri), status, http);
            }
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = core.add_NavigationCompleted(&handler, &mut token);
    }
}
/// The address of one of Thoren's own pages, as people see it: "thoren://settings/privacy".
pub(crate) fn own_link(url: &str) -> Option<String> {
    if url.starts_with(SETTINGS) {
        let part = url.split_once('#').map_or("", |(_, p)| p);
        let named = !part.is_empty() && part != "start" && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/');
        return Some(if named { format!("thoren://settings/{part}") } else { "thoren://settings".into() });
    }
    if url.starts_with(HISTORY) {
        return Some("thoren://history".into());
    }
    url.starts_with(ARCADE).then(|| "thoren://arcade".into())
}

/// The link a tab's card shows: the whole address of a web page, or the address of Thoren's page.
pub(crate) fn link_of(url: &str) -> String {
    own_link(url).unwrap_or_else(|| if pages::is_internal(url) { String::new() } else { url.to_string() })
}

fn warning_target(page: &str) -> String {
    url::Url::parse(page).ok().and_then(|u| u.query_pairs().find(|(k, _)| k == "u").map(|(_, v)| v.to_string())).unwrap_or_default()
}

fn item(act: &str, arg: &str, label: &str, kbd: &str) -> Value {
    json!({"act": act, "arg": arg, "label": label, "kbd": kbd})
}
fn item_x(act: &str, arg: &str, label: &str, kbd: &str, danger: bool, disabled: bool) -> Value {
    json!({"act": act, "arg": arg, "label": label, "kbd": kbd, "danger": danger, "disabled": disabled})
}
fn sep() -> Value {
    json!({"sep": true})
}
/// Settings, History and the games: the browser's own pages, which the gaming tab limit leaves alone.
fn own_page(url: &str) -> bool {
    url.starts_with(SETTINGS) || url.starts_with(HISTORY) || url.starts_with(ARCADE)
}

impl App {
    fn edge(&self) -> f64 {
        if self.window.is_maximized() || self.fullscreen { 0.0 } else { EDGE }
    }

    /// How tall the browser's own top part is right now. Menus and questions open under it.
    fn top_h(&self) -> f64 {
        if self.modes.focus && !self.modes.peek {
            return self.page_top();
        }
        if self.fullscreen { 0.0 } else { self.rows().top_h() }
    }

    fn drawer_left(&self) -> bool {
        self.settings.b("drawer_left")
    }

    /// Where the side panel's left edge is: on the right it slides in from the window's edge; on
    /// the left it waits where the pages start, and they move off it.
    fn drawer_x(&self) -> f64 {
        let (w, _) = self.size();
        if self.drawer_left() {
            self.edge() + self.left_w() + if self.column_right() { 0.0 } else { self.column_w() }
        } else {
            w - self.edge() - self.right_w() - self.drawer_w() * self.drawer_frac
        }
    }

    /// The right edge of the pages, where notices and cards line up.
    pub(crate) fn page_right(&self) -> f64 {
        let (x, _, w, _) = self.content_area();
        x + w
    }

    fn size(&self) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        (s.width, s.height)
    }

    fn drawer_w(&self) -> f64 {
        let (w, _) = self.size();
        (self.settings.n("drawer_width") as f64).min(w * 0.8).max(260.0)
    }

    fn drawer_shown(&self) -> bool {
        self.drawer_open.is_some() || self.drawer_frac > 0.001
    }

    /// Where pages go: x, y, width and height.
    fn content_area(&self) -> (f64, f64, f64, f64) {
        let (w, h) = self.size();
        let (e, top, bottom) = (self.edge(), self.page_top(), self.page_bottom());
        // The page narrows in step with the panel, so its content glides instead of jumping.
        let dw = if self.drawer_shown() { self.drawer_w() * self.drawer_frac } else { 0.0 };
        // The tab column and the side panel take room on their own side of the page.
        let (column_left, column_right) = if self.column_right() { (0.0, self.column_w()) } else { (self.column_w(), 0.0) };
        let (panel_left, panel_right) = if self.drawer_left() { (dw, 0.0) } else { (0.0, dw) };
        let left = self.left_w() + column_left + panel_left;
        let right = self.right_w() + column_right + panel_right;
        // A margin around the page, so it sits on the window like a card; none when full screen.
        let g = if self.fullscreen || self.page_full.is_some() { 0.0 } else { self.settings.n("page_gap") as f64 };
        (e + left + g, e + top + g, (w - 2.0 * e - left - right - 2.0 * g).max(1.0), (h - 2.0 * e - top - bottom - 2.0 * g).max(1.0))
    }

    fn content_rect(&self) -> Rect {
        let (x, y, w, h) = self.content_area();
        rect(x, y, w, h)
    }

    fn layout(&self) {
        let (w, h) = self.size();
        if w < 2.0 || h < 2.0 {
            return; // minimised
        }
        let rows = self.rows();
        let (e, top, scale) = (self.edge(), self.top_h(), self.window.scale_factor());
        // Tabs from other windows can be dropped on the rows the tabs are in.
        let (from, to) = if !self.fullscreen && rows.at_bottom(frame::Row::Tabs) { (h - e - rows.bottom_h(), h - e) } else { (0.0, e + top) };
        tearoff::set_band((from * scale) as i32, (to * scale) as i32);
        // With rows at the bottom too, the toolbar page covers the window and is cut to its rows,
        // so the pages between them show and take the mouse.
        let framed = !self.fullscreen && !self.modes.focus && !rows.classic();
        if framed {
            let _ = self.chrome.set_bounds(rect(e, e, w - 2.0 * e, h - 2.0 * e));
        } else {
            let (y, tall) = self.focus_bar().unwrap_or((0.0, top));
            let _ = self.chrome.set_bounds(rect(e, e + y, w - 2.0 * e, tall));
        }
        let px = |v: f64| (v * scale).round() as i32;
        let cut = framed.then(|| [px(w - 2.0 * e), px(h - 2.0 * e), px(rows.top_h()), px(rows.bottom_h())]);
        if self.clipped.get() != cut {
            self.clipped.set(cut);
            frame::clip(&self.chrome, cut);
        }
        // Soft page corners, when asked for: the page in front is cut to a rounded shape.
        let radius = if self.settings.b("rounded_content") { self.settings.n("corner_radius") as f64 } else { 0.0 };
        let scale = self.window.scale_factor();
        for t in &self.tabs {
            let r = self.page_rect(t.id);
            let _ = t.view.set_bounds(r);
            let visible = self.page_visible(t.id);
            let _ = t.view.set_visible(visible);
            if visible {
                let size = r.size.to_logical::<f64>(scale);
                t.view.round(size.width, size.height, radius, scale);
            }
        }
        // The shared new tab page shows only while the tab that has it is on screen. Closing or
        // moving that tab would otherwise leave it lying over whatever came next.
        if let Some(home) = &self.home {
            let owner = home.owner();
            if !self.tabs.iter().any(|t| t.id == owner && t.view.is_home() && self.page_visible(t.id)) {
                let _ = home.view().set_visible(false);
            }
        }
        if let Some((g, _)) = self.glance_shown() {
            if let Some(i) = self.tab_index(g) {
                self.tabs[i].view.on_top();
            }
        }
        pane::repaint(hwnd_of(&self.window));
        self.layout_column();
        let _ = self.chrome.evaluate_script(&format!("window.sideRoom && sideRoom({})", self.side_room()));
        self.layout_drawer();
        self.layout_side();
        self.raise_column();
        // An open menu stays above what was just raised.
        if self.full_side() && self.mode != Mode::None {
            if let Some(o) = &self.overlay {
                bring_to_front(o);
            }
        }
        self.raise_peek();
        self.layout_cast();
        self.layout_ext_pop();
        self.snap.raise();
        self.layout_pal();
        if self.drawer_shown() {
            if let Some(d) = &self.drawer {
                // On the left it lies under the pages, which move off it.
                if self.drawer_left() {
                    send_to_back(d);
                } else {
                    bring_to_front(d);
                    if self.settings.b("side_right") {
                        if let Some(side) = self.side_view() {
                            bring_to_front(side);
                        }
                    }
                }
            }
        }
        if self.mode != Mode::None {
            if let Some(o) = &self.overlay {
                bring_to_front(o);
            }
        }
    }

    fn layout_drawer(&self) {
        let Some(d) = &self.drawer else { return };
        let (_, h) = self.size();
        let (e, top, bottom, dw) = (self.edge(), self.page_top(), self.page_bottom(), self.drawer_w());
        let shown = self.drawer_shown();
        if shown {
            let _ = d.set_bounds(rect(self.drawer_x(), e + top, dw, h - 2.0 * e - top - bottom));
        }
        let _ = d.set_visible(shown);
    }

    fn step_anim(&mut self) {
        let Some((start, from, to)) = self.drawer_anim else { return };
        let secs = if to > from { 0.30 } else { 0.22 };
        let p = (start.elapsed().as_secs_f64() / secs).min(1.0);
        let ease = 1.0 - (1.0 - p).powi(4);
        self.drawer_frac = from + (to - from) * ease;
        if p >= 1.0 {
            self.drawer_anim = None;
            self.drawer_frac = to;
            self.layout();
        } else {
            // Only the visible pages move each frame; hidden tabs are sized when the slide ends.
            self.move_pages();
            self.layout_drawer();
        }
    }

    fn tab_index(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == self.active)
    }

    fn tab_script(&self, id: u32, js: &str) {
        if let Some(i) = self.tab_index(id) {
            let _ = self.tabs[i].view.evaluate_script(js);
        }
    }

    // ------------------------------------------------------------------ side webviews

    fn ui_view(&mut self, url: &str, bounds: Rect, wrap: fn(String) -> Ev, background: (u8, u8, u8, u8)) -> wry::Result<WebView> {
        let (a1, a2) = (self.assets.clone(), self.proxy.clone());
        WebViewBuilder::new_with_web_context(&mut self.ctx)
            .with_url(url)
            .with_bounds(bounds)
            .with_custom_protocol("thoren".into(), move |_, req| pages::serve(&req, &a1))
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let _ = a2.send_event(gaming::keys::message(req.body()).map_or_else(|| wrap(req.into_body()), Ev::Typed));
            })
            .with_initialization_script(gaming::keys::SCRIPT)
            .with_navigation_handler(|u| pages::is_internal(&u))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_background_color(background)
            .with_https_scheme(true)
            .with_additional_browser_args(self.args.clone())
            .with_browser_extensions_enabled(self.extensions_on)
            .with_browser_accelerator_keys(false)
            .with_hotkeys_zoom(false)
            .with_devtools(cfg!(debug_assertions))
            // Made in the background, often while someone is typing: it must not take the keyboard.
            .with_focused(false)
            .build_as_child(&self.window)
    }

    fn bg(&self) -> (u8, u8, u8, u8) {
        let (r, g, b) = pages::theme_bg(self.settings.s("theme"));
        (r, g, b, 255)
    }

    /// The background of a view that is part of the window itself: clear on a glass theme.
    fn frame_bg(&self) -> (u8, u8, u8, u8) {
        let (r, g, b, a) = self.bg();
        (r, g, b, if self.settings.b("glass") { 0 } else { a })
    }

    fn ensure_drawer(&mut self) {
        if self.drawer.is_some() {
            return;
        }
        let (w, h) = self.size();
        let bg = self.frame_bg();
        if let Ok(v) = self.ui_view("https://thoren.drawer/", rect(w, h, 10.0, 10.0), Ev::Drawer, bg) {
            let _ = v.set_visible(false);
            windows_host::watch_focus(&v.controller(), self.proxy.clone());
            self.drawer = Some(v);
        }
    }

    fn ensure_overlay(&mut self) {
        if self.overlay.is_some() {
            return;
        }
        // See-through: each pop-up draws its own card, so its corners and shadow are smooth.
        let (r, g, b, _) = self.bg();
        if let Ok(v) = self.ui_view("https://thoren.overlay/", rect(0.0, 0.0, 10.0, 10.0), Ev::Overlay, (r, g, b, 0)) {
            let _ = v.set_visible(false);
            self.overlay = Some(v);
        }
    }

    // ------------------------------------------------------------------ tabs

    fn open_tab(&mut self, url: &str, private: bool) {
        self.open_tab_ex(url, private, false, true);
    }

    fn open_tab_ex(&mut self, url: &str, private: bool, pinned: bool, select: bool) {
        self.open_tab_from(url, private, pinned, select, None);
    }

    /// `opener` is the tab whose page asked for this one.
    fn open_tab_from(&mut self, url: &str, private: bool, pinned: bool, select: bool, opener: Option<u32>) {
        // Gaming mode's tab limit. Tabs coming back at startup are never dropped.
        if !self.restoring && !self.tabs.is_empty() && !own_page(url) && !self.room_for_tab() {
            self.tab_limit_notice();
            return;
        }
        // Everything opened in a private window stays private.
        let private = (private || self.private_window) && !family::window_is_kid();
        let url = if url == NEWTAB_PRIVATE && !private { NEWTAB } else { url };
        let url = if private && url == NEWTAB { NEWTAB_PRIVATE } else { url };
        let id = self.next_id;
        self.next_id += 1;
        let zoom = self.page_zoom(url);
        let bounds = self.content_rect();
        let shared = if url == NEWTAB && !private { self.home_tab(id) } else { None };
        let Some(mut tab) = shared.or_else(|| self.build_page(id, url, private, bounds, zoom, opener)) else { return };
        tab.pinned = pinned;
        let at = if pinned { self.tabs.iter().filter(|t| t.pinned).count() } else { self.tabs.len() };
        self.tabs.insert(at, tab);
        if select || self.tabs.len() == 1 {
            self.select(id);
        } else {
            self.apply_memory();
            self.apply_gaming();
            self.push_state();
        }
    }

    /// A web page with every protection attached: used for tabs and for the sidebar's apps.
    fn build_page(&mut self, id: u32, url: &str, private: bool, bounds: Rect, zoom: f64, opener: Option<u32>) -> Option<Tab> {
        self.clear_tabs.remove(&id);
        let stats = Arc::new(TabStats::default());
        let (p1, p3, p4, p5, p6) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        let (nav_d, nav_p, nav_w) = (self.nav.clone(), self.nav.clone(), self.nav.clone());
        let nav_m = self.nav.clone();
        let shared_w = self.shared.clone();
        let assets = self.assets.clone();
        let script = // A private tab always gets fingerprint noise and Global Privacy Control, whatever the settings say.
        shields::content_script(self.settings.b("fingerprint") || private, self.settings.b("block_ads"), self.settings.b("send_gpc") || private, self.settings.b("preload_links") && !private, private);
        let amp = if self.settings.b("amp_redirect") { privacy::AMP_SCRIPT } else { "" };
        let language = if self.settings.b("language_privacy") { privacy::LANGUAGE_SCRIPT } else { "" };
        let copy_guard = if self.settings.b("copy_guard") { COPY_GUARD } else { "" };
        let notify = if self.settings.b("notify_guard") { security::NOTIFY_SCRIPT } else { "" };
        let typing = if self.settings.b("hide_cursor_typing") { shields::TYPING_SCRIPT } else { "" };
        let builder = WebViewBuilder::new_with_web_context(&mut self.ctx)
            .with_bounds(bounds)
            .with_initialization_script_for_main_only(amp, true)
            .with_initialization_script_for_main_only(language, false)
            .with_initialization_script_for_main_only(copy_guard, false)
            .with_initialization_script_for_main_only(notify, false)
            .with_initialization_script_for_main_only(typing, true)
            .with_initialization_script_for_main_only(memory::BUSY_SCRIPT, false)
            .with_initialization_script_for_main_only(script, false)
            .with_initialization_script_for_main_only(gaming::keys::SCRIPT, false)
            .with_initialization_script_for_main_only(vault::SCRIPT, true)
            .with_initialization_script_for_main_only(linkcheck::SCRIPT, true)
            .with_initialization_script_for_main_only(protect::SCRIPT, true)
            .with_initialization_script_for_main_only(pagemenu::SCRIPT, true)
            .with_initialization_script_for_main_only(dlguard::script(), false)
            .with_initialization_script_for_main_only(clarity::SCRIPT, true)
            .with_initialization_script_for_main_only(volume::SCRIPT, false)
            .with_initialization_script_for_main_only(devices::SCRIPT, true)
            .with_custom_protocol("thoren".into(), move |_, req| pages::serve(&req, &assets))
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                if let Some(kind) = gaming::keys::message(req.body()) {
                    let _ = p1.send_event(Ev::Typed(kind));
                    return;
                }
                // A clicked link is noted at once: the window it opens may be asked for next.
                if guard::link_message(&nav_m, id, req.body()) {
                    return;
                }
                let uri = req.uri().to_string();
                let _ = p1.send_event(Ev::Content(id, uri, req.into_body()));
            })
            .with_new_window_req_handler(move |u, features| {
                // A file dropped on the page arrives as a new window. A website cannot open one of
                // these itself: the engine refuses it a file: address.
                if let Some(path) = media::file_of(&u) {
                    let _ = p3.send_event(Ev::OpenFile(id, vec![path]));
                    return NewWindowResponse::Deny;
                }
                let how = guard::Move { new_window: true, sized: features.size.is_some(), clicked: nav_w.tabs.was_clicked(id, &u) || nav_w.tabs.acted_within(id, Duration::from_millis(1500)), just_opened: false };
                nav_w.tabs.opening(id);
                if shared_w.stops(&nav_w.tabs.source(id), &u, how) {
                    let _ = p3.send_event(Ev::RedirectBlocked(id, u));
                    return NewWindowResponse::Deny;
                }
                // A dangerous pop-up opens as a tab instead, where it gets the warning page.
                if features.size.is_some() && !flagged(&u, &nav_w) {
                    if BLOCK_POPUPS.load(Ordering::Relaxed) {
                        return NewWindowResponse::Deny;
                    }
                    NewWindowResponse::Allow // sign-in pop-ups need their opener
                } else {
                    let _ = p3.send_event(Ev::PageOpened(id, u, windows_host::wants_background()));
                    NewWindowResponse::Deny
                }
            })
            .with_document_title_changed_handler(move |t| {
                let _ = p4.send_event(Ev::Title(id, t));
            })
            .with_on_page_load_handler(move |e, _| {
                let _ = p5.send_event(Ev::Loading(id, matches!(e, PageLoadEvent::Started)));
            })
            .with_download_started_handler(move |u, path| {
                if nav_d.kid.read().unwrap().as_ref().is_some_and(|(rules, _)| !rules.downloads) {
                    let _ = p6.send_event(Ev::KidBlocked(id, u, "download"));
                    return false;
                }
                // "Add to Chrome" on a store page: the engine starts a download of its own that can
                // never finish here, and it would sit in the list as a failed or blocked file. Thoren
                // stops it and does the install itself: gets the extension, checks it, asks, adds it.
                if let Some((store, extension)) = extensions::store_install_link(&u) {
                    let _ = p6.send_event(Ev::StoreInstall(id, store, extension));
                    return false;
                }
                // Thoren's own first layer: refused at once, before anything is saved.
                if let Some(why) = downloads::refused_at_start(path, flagged(&u, &nav_d)) {
                    let _ = p6.send_event(Ev::DownloadStopped(u, path.clone(), why));
                    return false;
                }
                // A file nobody asked for waits for your answer (dlguard.rs).
                match nav_d.download_verdict(id, &u) {
                    dlguard::Verdict::Allow => {}
                    dlguard::Verdict::Ask(_) => {
                        let _ = p6.send_event(Ev::DownloadHeld(id, u, false));
                        return false;
                    }
                    dlguard::Verdict::Refuse(_) => {
                        let _ = p6.send_event(Ev::DownloadHeld(id, u, true));
                        return false;
                    }
                }
                let dir = nav_d.download_dir.read().unwrap().clone();
                if !dir.is_empty() {
                    let d = PathBuf::from(&dir);
                    if d.is_dir() {
                        if let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) {
                            let (stem, ext) = match name.rsplit_once('.') {
                                Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
                                _ => (name.clone(), String::new()),
                            };
                            let mut p = d.join(&name);
                            let mut n = 1;
                            let claimed = nav_d.claimed.lock().unwrap();
                            while (p.exists() || claimed.contains(&p)) && n < 500 {
                                p = d.join(format!("{stem} ({n}){ext}"));
                                n += 1;
                            }
                            *path = p;
                        }
                    }
                }
                nav_d.claimed.lock().unwrap().insert(path.clone());
                let _ = p6.send_event(Ev::DownloadStarted(u, path.clone()));
                true
            })
            .with_permission_handler(move |kind| {
                let block = match kind {
                    PermissionKind::Camera | PermissionKind::Microphone => nav_p.block_camera.load(Ordering::Relaxed),
                    PermissionKind::Geolocation => nav_p.block_location.load(Ordering::Relaxed),
                    PermissionKind::Notifications => nav_p.block_notifications.load(Ordering::Relaxed),
                    PermissionKind::ClipboardRead => nav_p.block_clipboard.load(Ordering::Relaxed),
                    _ => false,
                };
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                let asked = matches!(kind, PermissionKind::Camera | PermissionKind::Microphone) && nav_p.media_ok_until.load(Ordering::Relaxed) > now;
                if block { PermissionResponse::Deny } else if asked { PermissionResponse::Allow } else { PermissionResponse::Default }
            })
            .with_incognito(private)
            .with_devtools(!family::window_is_kid())
            .with_background_color((255, 255, 255, 255))
            .with_https_scheme(true)
            .with_additional_browser_args(self.args.clone())
            .with_browser_extensions_enabled(self.extensions_on)
            .with_browser_accelerator_keys(true)
            .with_hotkeys_zoom(true); // Ctrl+scroll and pinch zoom
        let view = match builder.build_as_child(&self.window) {
            Ok(v) => v,
            Err(e) => {
                self.notice("warn", "Page not opened", &format!("The page could not be opened: {e}"));
                return None;
            }
        };
        let core = view.webview();
        // Passwords are kept by our own vault, never by the engine.
        let _ = shields::attach(&core, self.shared.clone(), stats.clone(), false);
        let language = pagemenu::LANGUAGES.iter().find(|(c, _)| *c == self.settings.s("translate_to")).map_or("English", |(_, n)| *n);
        pagemenu::watch(&core, id, language.to_string(), self.proxy.clone());
        watch_failures(&core, id, self.nav.clone(), self.proxy.clone());
        unreachable::watch_crashes(&core, self.proxy.clone());
        pagetools::guard_app_links(&core, self.proxy.clone());
        windows_host::watch_keys(&view.controller(), self.proxy.clone());
        windows_host::watch_focus(&view.controller(), self.proxy.clone());
        windows_host::watch_page_focus(&view.controller(), id, self.proxy.clone());
        windows_host::watch_page(&view.controller(), &core, id, self.proxy.clone());
        guard::watch_navigation(&core, id, self.shared.clone(), self.nav.clone(), self.proxy.clone());
        guard::watch_frames(&core, id, self.nav.clone(), self.proxy.clone());
        let net = limits::TabNet::watch(&core, self.gx.received.clone());
        self.gx.downloads.watch(&core, id);
        if !private {
            icons::watch_tab_icon(&view, self.proxy.clone());
        }
        let calm_script = guard::ScriptSlot::default();
        perf::apply(&view, &core, &calm_script, self.perf_wanted());
        let trap_script = guard::ScriptSlot::default();
        guard::set_script(&core, &trap_script, guard::page_script(self.settings.b("overlay_guard"), self.settings.b("block_ads"), self.settings.b("youtube_skip"), &self.off_sites(), &self.settings.ads_ok));
        // A page's own request is checked like any other; ours is marked as ours.
        match opener {
            Some(from) => self.nav.tabs.opened_by(id, from, url),
            None => self.nav.tabs.ask(id, url),
        }
        let _ = view.load_url(url);
        if (zoom - 1.0).abs() > 0.001 {
            let _ = view.zoom(zoom);
        }
        let _ = view.set_visible(false);
        Some(Tab { id, view: memory::Page::new(view), title: String::new(), url: url.into(), private, loading: true, pinned: false, group: 0, muted: false, asleep: false, clean: false, used: Instant::now(), net, stats, redirects: 0, redirect: String::new(), traps: 0, trap_script, calm_script, zoom, can_back: false, can_fwd: false, noted: (String::new(), String::new(), Instant::now()) })
    }

    fn select(&mut self, id: u32) {
        self.end_card();
        if self.tab_index(id).is_none() {
            return;
        }
        if self.page_full.is_some_and(|t| t != id) {
            self.leave_page_fullscreen();
        }
        self.end_suggestions();
        // The page about to be given the keyboard was not clicked on: the sidebar stays as it is.
        self.keep_side_panel();
        let before = self.active;
        self.active = id;
        self.drop_glance(id);
        // The family password does not stay given once you have looked away.
        if before != id && self.lobby_session.unlocked {
            self.lobby_session = Default::default();
            if self.tabs.iter().any(|t| t.id == before && t.url.starts_with(PROFILES)) {
                self.tab_script(before, "location.reload()");
            }
        }
        if self.mode == Mode::Autofill {
            self.hide_overlay(false);
        }
        self.settle_home();
        // "Translate this page?" was about the tab you just left.
        if self.mode == Mode::Notice && self.pw_offer.is_none() && self.translate_offer.as_ref().is_some_and(|(tab, ..)| *tab != id) {
            self.translate_offer = None;
            self.hide_overlay(false);
        }
        // Going to a tab opens the group it is collapsed in.
        if let Some(g) = self.tab_index(id).map(|i| self.tabs[i].group) {
            if let Some(g) = self.groups.iter_mut().find(|x| x.id == g) {
                g.folded = false;
            }
        }
        for i in 0..self.tabs.len() {
            if self.tabs[i].id == id || self.tabs[i].id == before {
                self.tabs[i].used = Instant::now();
            }
            if self.tabs[i].id == id {
                self.wake_tab(i);
            }
        }
        // The other half of split view too.
        let others: Vec<u32> = self.tabs.iter().filter(|t| t.asleep && self.page_visible(t.id)).map(|t| t.id).collect();
        for i in others.into_iter().filter_map(|id| self.tab_index(id)).collect::<Vec<_>>() {
            self.wake_tab(i);
        }
        for t in &self.tabs {
            let _ = t.view.set_visible(self.page_visible(t.id));
        }
        // A newly made page lands on top of everything; a floating sidebar goes back above it.
        self.layout();
        self.apply_memory();
        self.apply_gaming();
        if let Some(t) = self.active_tab().filter(|_| !self.handing_off) {
            let internal = t.url.starts_with(NEWTAB);
            let _ = t.view.focus();
            if internal {
                self.focus_address();
            }
        }
        self.push_state();
        // Leaving Settings with layout changes not applied: ask what to do with them.
        if before != id && self.unapplied_layout(before) && self.layout_closing != Some(before) {
            self.ask_layout(false);
        }
    }

    /// Tabs behind, and sleeping ones, get a low memory target: the engine trims what they hold on
    /// to, and they carry on running. A call, active download, or something playing is left as it is.
    fn apply_memory(&self) {
        for t in &self.tabs {
            let behind = !self.page_visible(t.id) && !memory::must_stay(&t.url) && !gaming::playing_audio(t) && !self.gx.downloads.busy(t.id);
            let level = if t.asleep || behind { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            unsafe {
                if let Some(Ok(w19)) = t.view.webview().map(|w| w.cast::<ICoreWebView2_19>()) {
                    let _ = w19.SetMemoryUsageTargetLevel(level);
                }
            }
        }
    }

    fn downloads_file() -> PathBuf {
        store::browser_dir().join("downloads.json")
    }

    fn load_downloads(&mut self) {
        let Ok(raw) = std::fs::read_to_string(Self::downloads_file()) else { return };
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) else { return };
        self.downloads = items
            .into_iter()
            .filter_map(|v| {
                let path_str = v.get("path")?.as_str()?;
                if path_str.is_empty() {
                    return None;
                }
                let path = PathBuf::from(path_str);
                let url = v.get("url").and_then(Value::as_str).unwrap_or("").to_string();
                let note = v.get("note").and_then(Value::as_str).unwrap_or("").to_string();
                let mut got = v.get("got").and_then(Value::as_u64).unwrap_or(0);
                let mut total = v.get("total").and_then(Value::as_u64).unwrap_or(0);
                if let Ok(meta) = std::fs::metadata(&path) {
                    if meta.is_file() {
                        got = meta.len();
                        if total < got {
                            total = got;
                        }
                    }
                }
                let state = match v.get("state").and_then(Value::as_str).unwrap_or("done") {
                    "warning" => "warning",
                    "blocked" => "blocked",
                    "failed" => "failed",
                    "downloading" => {
                        if path.is_file() && total > 0 && got >= total {
                            "done"
                        } else {
                            "failed"
                        }
                    }
                    "scanning" => {
                        if path.is_file() {
                            "done"
                        } else {
                            "failed"
                        }
                    }
                    _ => "done",
                };
                Some(Download {
                    url,
                    path,
                    state,
                    note,
                    progress: Progress { got, total, speed: 0.0, paused: false, measured: None },
                    started_at: None,
                })
            })
            .collect();
        self.downloads.dedup_by(|a, b| a.path == b.path && a.url == b.url);
    }

    fn save_downloads(&self) {
        let list: Vec<Value> = self
            .downloads
            .iter()
            .filter(|d| !d.path.as_os_str().is_empty())
            .take(500)
            .map(|d| {
                json!({
                    "url": d.url,
                    "path": d.path.display().to_string(),
                    "state": d.state,
                    "note": d.note,
                    "got": d.progress.got,
                    "total": d.progress.total,
                })
            })
            .collect();
        if let Ok(text) = serde_json::to_string_pretty(&list) {
            let _ = std::fs::write(Self::downloads_file(), text);
        }
    }

    /// Catches 75MB+ EXEs where WebView2 finished writing 100% to disk but delayed StateChanged,
    /// or where background signature scanning took too long.
    fn check_stalled_downloads(&mut self) {
        let ready: Vec<(String, PathBuf)> = self
            .downloads
            .iter()
            .filter(|d| {
                d.state == "downloading"
                    && !d.progress.paused
                    && d.progress.total > 0
                    && d.progress.got >= d.progress.total
                    && std::fs::metadata(&d.path).is_ok_and(|m| m.is_file() && m.len() >= d.progress.total)
            })
            .map(|d| (d.url.clone(), d.path.clone()))
            .collect();
        for (url, path) in ready {
            self.gx.downloads.forget(&path);
            self.download_finished(limits::Finished { url, path, ok: true, refused: false });
        }

        let mut timed_out = false;
        for d in &mut self.downloads {
            if d.state == "scanning" && d.started_at.is_some_and(|t| t.elapsed() > Duration::from_secs(600)) {
                d.state = "warning";
                d.note = "This file could not be checked. Open it only if you trust where it came from.".into();
                timed_out = true;
            }
        }
        if timed_out {
            self.save_downloads();
            self.push_state();
        }
    }

    /// Lets a page go. One with a download still running is emptied, hidden and kept until the file
    /// has arrived: once its page is gone, the engine no longer says how the download went.
    pub(crate) fn retire(&mut self, t: Tab) {
        if !self.gx.downloads.busy(t.id) {
            return;
        }
        let _ = t.view.set_visible(false);
        let Some(core) = t.view.webview() else { return };
        unsafe {
            if let Ok(w) = core.cast::<ICoreWebView2_8>() {
                let _ = w.SetIsMuted(true);
            }
            let _ = core.Navigate(&windows::core::HSTRING::from("about:blank"));
        }
        self.parting.push(t);
    }

    /// Entries left behind by a download the engine started over.
    fn drop_replaced(&mut self, url: &str, just_started: bool) {
        let gone = self.gx.downloads.drop_replaced(url, just_started);
        for path in &gone {
            self.nav.claimed.lock().unwrap().remove(path);
        }
        self.downloads.retain(|d| d.state != "downloading" || !gone.contains(&d.path));
        self.parting.retain(|t| self.gx.downloads.busy(t.id));
    }

    pub(crate) fn download_finished(&mut self, done: limits::Finished) {
        let limits::Finished { url, path, ok, refused } = done;
        self.nav.claimed.lock().unwrap().remove(&path);
        let mut found = finished_entry(&self.downloads, &url, Some(&path));
        // Ignore duplicate completion notices for a file already scanning or finished.
        if found.is_none() && ok && self.downloads.iter().any(|d| d.path == path && d.url == url && matches!(d.state, "scanning" | "done")) {
            return;
        }
        // A finished file is checked even if the list was cleared while it downloaded.
        if found.is_none() && ok {
            self.downloads.insert(0, Download { url: url.clone(), path: PathBuf::new(), state: "downloading", note: String::new(), progress: Progress::default(), started_at: Some(Instant::now()) });
            found = Some(0);
        }
        if let Some(d) = found.map(|i| &mut self.downloads[i]) {
            d.progress.got = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(d.progress.got);
            if d.progress.total < d.progress.got {
                d.progress.total = d.progress.got;
            }
            d.progress.paused = false;
            d.path = path;
            d.started_at = Some(Instant::now());
            if ok {
                d.state = "scanning";
                downloads::check(d.path.clone(), d.url.clone(), self.settings.b("defender_downloads"), self.proxy.clone());
            } else if refused || d.path.exists() && downloads::taken_by_antivirus(&d.path) {
                d.state = "blocked";
                d.note = downloads::TAKEN.into();
            } else {
                d.state = "failed";
            }
        }
        self.drop_replaced(&url, false);
        self.save_downloads();
        self.push_state();
    }

    /// What to do with layout changes not yet applied, asked when you leave them behind.
    fn ask_layout(&mut self, closing: bool) {
        let buttons: &[(&str, &str)] = if closing {
            &[("layout-apply-close", "Apply and close"), ("layout-drop-close", "Discard and close")]
        } else {
            &[("layout-keep", "Apply"), ("layout-drop", "Discard")]
        };
        self.ask_box("Apply your layout changes?", "You changed the layout in Settings but have not applied it yet.", buttons, None);
    }

    fn layout_answer(&mut self, cmd: &str) {
        self.hide_overlay(true);
        let Some(tab) = self.layout_dirty.take() else { return };
        match cmd {
            "layout-keep" => self.tab_script(tab, "window.ThorenLayoutEditor && ThorenLayoutEditor.answer('apply')"),
            "layout-drop" => self.tab_script(tab, "window.ThorenLayoutEditor && ThorenLayoutEditor.answer('discard')"),
            // The page applies, then says "layout-closed", and only then does the tab close.
            "layout-apply-close" => self.tab_script(tab, "window.ThorenLayoutEditor && ThorenLayoutEditor.answer('apply-close')"),
            _ => {
                self.layout_closing = None;
                self.close_tab(tab);
            }
        }
    }

    /// The Settings tab with changes not applied, if it is still on the Settings page.
    fn unapplied_layout(&self, id: u32) -> bool {
        self.layout_dirty == Some(id) && self.tabs.iter().any(|t| t.id == id && t.url.starts_with(SETTINGS))
    }

    fn close_tab(&mut self, id: u32) {
        let Some(i) = self.tab_index(id) else { return };
        // Closing Settings with changes not applied asks first; closing it again just closes it.
        if self.unapplied_layout(id) && self.layout_closing != Some(id) && !self.handing_off {
            self.layout_closing = Some(id);
            self.select(id);
            return self.ask_layout(true);
        }
        // The last tab closing the browser is asked about first, like pressing X. A tab handed to
        // another window leaves without asking.
        if self.tabs.len() == 1 && !self.handing_off {
            return self.ask_last_tab();
        }
        // Closing one half of split view leaves the other in front.
        let partner = self.partner_of(id);
        if partner.is_some() {
            self.modes.split = None;
        }
        // Closing a glance goes back to the page behind it.
        let behind = self.modes.glance.filter(|(g, _)| *g == id).map(|(_, o)| o);
        if behind.is_some() || self.modes.glance.is_some_and(|(_, o)| o == id) {
            self.modes.glance = None;
        }
        let partner = partner.or(behind);
        let t = self.tabs.remove(i);
        self.nav.tabs.forget(id);
        self.forget_if_closed(&t.url, t.private);
        if !t.private && store::is_web_url(&t.url) {
            self.closed.push((t.url.clone(), t.pinned));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        self.retire(t);
        if self.tabs.is_empty() {
            self.quit();
            return;
        }
        if self.active == id {
            let next = partner.filter(|p| self.tab_index(*p).is_some()).unwrap_or_else(|| self.tabs[i.min(self.tabs.len() - 1)].id);
            self.select(next);
        } else {
            if partner.is_some() {
                self.layout();
            }
            self.push_state();
        }
    }

    fn quit(&mut self) {
        pagemenu::forget_secret_clipboard();
        if let Some(spare) = self.spare.take() {
            spare.stop();
        }
        // Gives the speakers back, and leaves a moment to tell the TV to stop.
        if self.casting() {
            self.stop_cast();
            std::thread::sleep(Duration::from_millis(500));
        }
        if tor::is_window() {
            tor::stop();
        } else {
            self.save_session(true);
            store::closed_on_purpose();
        }
        self.forget_chosen_sites();
        // Closing one of several windows must not sign the others out.
        let others = self.mark.release();
        if self.settings.b("clear_on_exit") && !others {
            self.clear_recent();
            history::clear();
            if let Some(t) = self.tabs.iter().find(|t| t.view.loaded()) {
                let _ = t.view.clear_all_browsing_data();
            }
        }
        self.install_on_exit(windows_host::any_open());
        ollama::quit();
        std::process::exit(0);
    }

    fn clear_recent(&mut self) {
        self.recent.clear();
        store::save_recent(&[]);
    }

    /// Records a loaded page in the history and, when it is turned on, in "Recently visited".
    /// Private tabs and Thoren's own pages are never recorded.
    fn note_visit(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        if t.private || t.loading || !store::is_web_url(&t.url) || pages::is_internal(&t.url) {
            return;
        }
        let new_page = t.noted.0 != t.url;
        // A title that arrives just after the page belongs to the same visit; later changes
        // (like unread counters) are not new visits.
        let late_title = !new_page && t.noted.1 != t.title && t.noted.2.elapsed() < Duration::from_secs(10);
        if !new_page && !late_title {
            return;
        }
        t.noted = (t.url.clone(), t.title.clone(), if new_page { Instant::now() } else { t.noted.2 });
        if self.settings.b("save_history") {
            history::add(&t.url, &t.title);
        }
        if self.settings.s("newtab_sites") == "recent" {
            store::add_recent(&mut self.recent, &t.title, &t.url);
            store::save_recent(&self.recent);
        }
    }

    /// The retro mini games.
    fn open_arcade(&mut self) {
        if let Some(id) = self.tabs.iter().find(|t| t.url.starts_with(ARCADE)).map(|t| t.id) {
            self.select(id);
        } else {
            self.open_tab_ex(ARCADE, false, false, true);
        }
    }

    fn open_history(&mut self) {
        if let Some(id) = self.tabs.iter().find(|t| t.url.starts_with(HISTORY)).map(|t| t.id) {
            self.select(id);
        } else {
            self.open_tab_ex(HISTORY, false, false, true);
        }
    }
    /// Saves a change to the bookmarks or quick access sites and shows it everywhere.
    fn lists_changed(&mut self) {
        self.settings.save();
        self.layout();
        self.last_state.clear();
        self.push_state();
    }

    /// "Add to quick access": also switches the new tab page to show them.
    fn toggle_shortcut(&mut self, url: &str, title: &str) {
        if self.settings.is_shortcut(url) {
            self.settings.remove_shortcut(url);
        } else if self.settings.save_shortcut("", title, url) && self.settings.s("newtab_sites") != "shortcuts" {
            self.change_setting("newtab_sites", &json!("shortcuts"));
        }
        self.lists_changed();
    }

    fn star_menu(&mut self, x: f64, y: f64) {
        let Some(t) = self.active_tab() else { return };
        if !store::is_web_url(&t.url) {
            return;
        }
        let (marked, quick) = (self.settings.is_bookmarked(&t.url), self.settings.is_shortcut(&t.url));
        let mut items = vec![
            item("bar-bookmark", "", if marked { "Remove from bookmarks" } else { "Add to bookmarks" }, "Ctrl+D"),
            item("star-quick", "", if quick { "Remove from new tab page" } else { "Add to new tab page" }, ""),
            item("tab-later", &self.active.to_string(), if self.settings.in_reading(&t.url) { "Remove from reading list" } else { "Read later (reading list)" }, ""),
        ];
        if !marked && !quick {
            items.push(item("star-both", "", "Add to both", ""));
        }
        items.push(sep());
        items.push(item("bar-manage", "", "Manage bookmarks", ""));
        self.show_menu(items, x, y);
    }

    fn restart(&mut self) {
        self.stop_cast();
        self.save_session(true);
        self.mark.release(); // so the new copy restores the session
        store::closed_on_purpose();
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(profiles::args()).spawn();
        }
        std::process::exit(0);
    }

    fn save_session(&mut self, force: bool) {
        if !self.mark.first || tor::is_window() {
            return;
        }
        let kept: Vec<&Tab> = self.tabs.iter().filter(|t| !t.private && (store::is_web_url(&t.url) || t.url.starts_with(NEWTAB) || t.url.starts_with(SETTINGS) || t.url.starts_with(HISTORY) || t.url.starts_with(ARCADE))).collect();
        let groups: Vec<&groups::Group> = self.groups.iter().filter(|g| kept.iter().any(|t| t.group == g.id)).collect();
        // (address, pinned, which of the groups counted from 1, or 0)
        let tabs: Vec<(String, bool, usize)> = kept.iter().map(|t| (t.url.clone(), t.pinned, groups.iter().position(|g| g.id == t.group).map_or(0, |p| p + 1))).collect();
        // Titles ride along; a title alone changing is not worth writing the file for.
        let titles: Vec<String> = kept.iter().map(|t| t.title.clone()).collect();
        let groups: Vec<(String, &str, bool)> = groups.iter().map(|g| (g.name.clone(), g.color, g.folded)).collect();
        let active = kept.iter().position(|t| t.id == self.active).unwrap_or(0);
        let key = format!("{tabs:?}{groups:?}{active}");
        if force || key != self.last_session {
            store::save_session(&tabs, &titles, active, &groups);
            self.last_session = key;
        }
    }

    fn focus_address(&mut self) {
        self.set_peek(true);
        let _ = self.chrome.focus();
        let _ = self.chrome.evaluate_script("window.focusAddress && focusAddress()");
    }

    fn focus_content(&self) {
        if let Some(t) = self.active_tab() {
            let _ = t.view.focus();
        }
    }

    fn set_drawer(&mut self, name: Option<String>) {
        if name.as_deref() == Some("ai") && !self.settings.ai_may("assistant") {
            return;
        }
        let was_open = self.drawer_open.is_some();
        let had_ai = self.drawer_open.as_deref() == Some("ai");
        self.drawer_open = if name.is_some() && name == self.drawer_open { None } else { name };
        let now_open = self.drawer_open.is_some();
        let has_ai = self.drawer_open.as_deref() == Some("ai");
        if had_ai && !has_ai {
            ollama::panel_closed();
        }
        self.ensure_drawer();
        if was_open != now_open {
            let to = if now_open { 1.0 } else { 0.0 };
            if self.settings.b("animations") {
                self.drawer_anim = Some((Instant::now(), self.drawer_frac, to));
            } else {
                self.drawer_anim = None;
                self.drawer_frac = to;
            }
        } else if now_open && self.drawer_anim.is_none() {
            self.drawer_frac = 1.0;
        }
        self.layout();
        self.last_state.clear();
        self.push_state();
    }

    fn open_settings(&mut self, section: &str) {
        if let Some(t) = self.tabs.iter().find(|t| t.url.starts_with(SETTINGS)) {
            let id = t.id;
            self.select(id);
            if !section.is_empty() {
                self.tab_script(id, &format!("location.hash = {}", json!(section)));
            }
        } else {
            let u = if section.is_empty() { SETTINGS.to_string() } else { format!("{SETTINGS}#{section}") };
            self.open_tab_ex(&u, false, false, true);
        }
    }

    fn navigate_active(&mut self, text: &str) {
        let target = store::resolve_input(text, &self.settings);
        if let Some(t) = self.active_tab() {
            self.load_in(t.id, &target);
            let _ = t.view.focus();
        }
    }

    fn load_in(&self, id: u32, url: &str) {
        let page = self.tab_index(id).map(|i| &self.tabs[i]).or_else(|| self.side_app(id));
        if let Some(t) = page {
            // A new tab has no page of its own: it gets one for where it goes.
            if t.view.is_home() {
                let _ = self.proxy.send_event(Ev::LeaveHome(id, url.to_string()));
                return;
            }
            self.nav.tabs.ask(id, url);
            let _ = t.view.load_url(url);
        }
    }

    fn toggle_bookmark(&mut self) {
        let Some(t) = self.active_tab() else { return };
        if !store::is_web_url(&t.url) {
            return;
        }
        let (url, title) = (t.url.clone(), if t.title.is_empty() { shields::host_of(&t.url) } else { t.title.clone() });
        if self.settings.is_bookmarked(&url) {
            self.settings.bookmarks.retain(|b| b.url.trim_end_matches('/') != url.trim_end_matches('/'));
        } else {
            self.settings.bookmarks.push(store::Bookmark { title, url });
        }
        self.settings.save();
        self.layout(); // the bookmarks bar may appear or disappear
        self.push_state();
    }

    fn toggle_pin(&mut self, id: u32) {
        let Some(i) = self.tab_index(id) else { return };
        let mut tab = self.tabs.remove(i);
        tab.pinned = !tab.pinned;
        let pinned_left = self.tabs.iter().filter(|t| t.pinned).count();
        self.tabs.insert(pinned_left.min(self.tabs.len()), tab);
        self.tidy_groups(); // a pinned tab leaves its group
        self.push_state();
    }

    fn toggle_mute(&mut self, id: u32) {
        let Some(i) = self.tab_index(id) else { return };
        let t = &mut self.tabs[i];
        t.muted = !t.muted;
        unsafe {
            if let Some(Ok(w8)) = t.view.webview().map(|w| w.cast::<ICoreWebView2_8>()) {
                let _ = w8.SetIsMuted(t.muted);
            }
        }
        self.apply_gaming();
        self.push_state();
    }

    fn close_many(&mut self, keep: u32, right_only: bool) {
        let Some(ki) = self.tab_index(keep) else { return };
        let ids: Vec<u32> = self.tabs.iter().enumerate().filter(|(i, t)| t.id != keep && !t.pinned && (!right_only || *i > ki)).map(|(_, t)| t.id).collect();
        for id in ids {
            if let Some(i) = self.tab_index(id) {
                let t = self.tabs.remove(i);
                self.nav.tabs.forget(id);
                if !t.private && store::is_web_url(&t.url) {
                    self.closed.push((t.url.clone(), t.pinned));
                }
                self.retire(t);
            }
        }
        self.closed.drain(..self.closed.len().saturating_sub(25));
        if self.tab_index(self.active).is_none() {
            self.select(keep);
        } else {
            self.push_state();
        }
    }

    fn reopen_closed(&mut self) {
        // Asked before the tab leaves the closed list, so a full limit does not lose it.
        if self.closed.last().is_some_and(|(u, _)| !own_page(u)) && !self.room_for_tab() {
            self.tab_limit_notice();
            return;
        }
        if let Some((u, p)) = self.closed.pop() {
            self.open_tab_ex(&u, false, p, true);
        }
    }

    fn handle_key(&mut self, key: &str) {
        if self.kid_refused(key) {
            return;
        }
        match key {
            "devtools" => self.ask_devtools(),
            "newtab" => self.open_tab(NEWTAB, false),
            "newprivate" => self.open_window(true),
            "newwindow" => self.open_window(false),
            "fullscreen" => self.toggle_fullscreen(),
            "zoomin" => self.set_zoom(0.1),
            "zoomout" => self.set_zoom(-0.1),
            "zoomreset" => self.set_zoom(0.0),
            "cleardata" => self.app_menu("clear"),
            "print" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.print();
                }
            }
            "closetab" if self.close_focused_panel() => {}
            "closetab" => self.close_tab(self.active),
            "reopen" => self.reopen_closed(),
            "focusaddress" => self.focus_address(),
            "nexttab" | "prevtab" => {
                if let Some(i) = self.tab_index(self.active) {
                    let n = self.tabs.len();
                    let j = if key == "nexttab" { (i + 1) % n } else { (i + n - 1) % n };
                    let id = self.tabs[j].id;
                    self.select(id);
                }
            }
            "bookmark" => self.toggle_bookmark(),
            "tabsearch" => {
                if self.button_opens("tabsearch") {
                    self.tab_search();
                }
            }
            "downloads" => self.set_drawer(Some("downloads".into())),
            "find" => self.open_find(),
            "reader" => self.reader_view(self.active),
            "settings" => self.open_settings(""),
            "history" => self.open_history(),
            "openfile" => self.pick_media(),
            "ocr" => { self.ocr_direct = None; self.start_ocr() }
            "gaming" => self.toggle_gaming(),
            "focusmode" => self.set_focus_mode(!self.modes.focus),
            "copyurl" => {
                if let Some(url) = self.active_tab().map(|t| t.url.clone()).filter(|u| store::is_web_url(u) && !pages::is_internal(u)) {
                    pagemenu::set_clipboard(&tabtools::clean_link(&url));
                    self.strip_script("window.flashCopied && flashCopied()");
                }
            }
            k if k.starts_with("tab") => {
                if let Ok(n) = k[3..].parse::<usize>() {
                    let idx = if n == 9 { self.tabs.len().saturating_sub(1) } else { n.saturating_sub(1) };
                    if let Some(t) = self.tabs.get(idx) {
                        let id = t.id;
                        self.select(id);
                    }
                }
            }
            _ => {}
        }
    }

    /// The default page zoom for the page at this address. Settings and History stay at 100%, so
    /// the zoom slider does not move out from under the pointer while it is dragged.
    fn page_zoom(&self, url: &str) -> f64 {
        if own_page(url) { 1.0 } else { self.settings.n("default_zoom") as f64 / 100.0 }
    }

    fn zoom_tab(&mut self, i: usize, zoom: f64) {
        self.tabs[i].zoom = zoom;
        let _ = self.tabs[i].view.zoom(zoom);
    }

    /// A new default zoom takes hold of the pages already open, not only of new tabs.
    fn zoom_pages(&mut self) {
        for i in 0..self.tabs.len() {
            let zoom = self.page_zoom(&self.tabs[i].url);
            self.zoom_tab(i, zoom);
        }
        self.push_state();
    }

    fn set_zoom(&mut self, delta: f64) {
        let Some(i) = self.tab_index(self.active) else { return };
        let default = self.page_zoom(&self.tabs[i].url);
        let t = &mut self.tabs[i];
        t.zoom = if delta == 0.0 { default } else { (t.zoom + delta).clamp(0.25, 5.0) };
        let _ = t.view.zoom(t.zoom);
        self.push_state();
    }

    // ------------------------------------------------------------------ settings

    /// Another window may have changed settings, bookmarks or the recent list.
    fn sync_from_disk(&mut self) {
        let fresh = Settings::load();
        if fresh.to_json() != self.settings.to_json() {
            let zoom = self.settings.n("default_zoom");
            self.settings = fresh;
            self.apply_settings();
            if self.settings.n("default_zoom") != zoom {
                self.zoom_pages();
            }
        }
        if self.settings.s("newtab_sites") == "recent" && !self.settings.b("clear_on_exit") {
            let recent = store::load_recent();
            if recent != self.recent {
                self.recent = recent;
                self.push_state();
            }
        }
    }

    fn apply_settings(&mut self) {
        self.drop_hidden_apps();
        self.ensure_column();
        let s = &self.settings;
        BLOCK_POPUPS.store(s.b("block_popups"), Ordering::Relaxed);
        devwarn::set_warning(s.b("devtools_warning"));
        if s.s("newtab_sites") != "recent" && !self.recent.is_empty() {
            self.recent.clear();
            store::save_recent(&[]);
        }
        self.shared.enabled.store(s.b("block_ads"), Ordering::Relaxed);
        self.shared.strict.store(s.s("block_strength") == "strict", Ordering::Relaxed);
        *self.shared.no_scripts.write().unwrap() = s.scripts_off.iter().cloned().collect();
        filters::set_cookie_banners(s.b("block_cookie_banners"), s.b("update_lists"));
        self.shared.gpc.store(s.b("send_gpc"), Ordering::Relaxed);
        self.shared.dnt.store(s.b("send_dnt"), Ordering::Relaxed);
        self.shared.set_guard(s);
        self.shared.privacy.set(s);
        privacy::block_recall(self.window.hwnd() as isize, s.b("block_recall"));
        ocr::set_key(s.s("ocr_key"));
        self.nav.https_only.store(s.b("https_only"), Ordering::Relaxed);
        self.nav.site_watch.store(s.b("site_watch"), Ordering::Relaxed);
        self.nav.block_camera.store(s.b("block_camera"), Ordering::Relaxed);
        self.nav.block_location.store(s.b("block_location"), Ordering::Relaxed);
        self.nav.block_notifications.store(s.b("block_notifications"), Ordering::Relaxed);
        self.nav.block_clipboard.store(s.b("block_clipboard"), Ordering::Relaxed);
        self.nav.tunnel_warn.store(s.b("tunnel_warn"), Ordering::Relaxed);
        *self.nav.download_dir.write().unwrap() = s.s("download_dir").to_string();
        self.nav.download_ask.store(s.b("download_ask"), Ordering::Relaxed);
        *self.shared.site_off.write().unwrap() = self.off_sites().into_iter().collect();
        *self.shared.ads_ok.write().unwrap() = s.ads_ok.iter().cloned().collect();
        self.shared.set_guard(s);
        for t in self.tabs.iter().chain(self.side_apps()) {
            if let Some(core) = t.view.webview() {
                guard::set_script(&core, &t.trap_script, guard::page_script(s.b("overlay_guard"), s.b("block_ads"), s.b("youtube_skip"), &self.off_sites(), &s.ads_ok));
            }
        }
        let swipe = s.b("swipe_nav");
        for t in self.tabs.iter().chain(self.side_apps()) {
            unsafe {
                if let Some(Ok(s6)) = t.view.webview().map(|w| w.Settings().and_then(|x| x.cast::<ICoreWebView2Settings6>())) {
                    let _ = s6.SetIsSwipeNavigationEnabled(swipe);
                }
            }
        }
        self.settings.save();
        self.restart_needed = shields::browser_args(&self.settings) != self.args || self.settings.b("extensions_on") != self.extensions_on;
        self.apply_memory();
        self.apply_gaming();
        self.clarity_changed();
        self.boost_changed();
        self.update_theme();
        self.note_vertical();
        self.layout();
        self.last_state.clear();
        self.push_state();
    }

    fn update_theme(&mut self) {
        // A change in the middle of a fade: the fade is over, and the change is made from there.
        if self.fade.take().is_some() {
            pane::recolour(hwnd_of(&self.window), &self.look);
        }
        let s = &self.settings;
        let css = pages::theme_css(s.s("theme"), s.s("accent"), s.b("animations"), s.n("tab_width")) + &looks::css(s) + &pages::glass_css(s.b("glass"), s.s("theme"), s.n("glass_level"));
        let look = window_look(s);
        // Telling every page again when nothing changed only makes them flicker.
        let same = *self.assets.theme.read().unwrap() == css;
        if same && look == self.look {
            return;
        }
        let animate = s.b("animations");
        // Going: the glass fades into the theme's own colour first, then is switched off unseen.
        if let (Some(from), None) = (self.look.pane, look.pane) {
            if animate && from.3 < 250 {
                let (r, g, b) = look.solid;
                self.fade = Some(Fade { from, to: (r, g, b, 255), since: Instant::now(), look: self.look, off: true });
                return;
            }
        }
        // While a slider moves only the pane's colour changes: the window is just painted again.
        let was = std::mem::replace(&mut self.look, look);
        if look == was {
        } else if look.same_but_colour(&was) {
            pane::recolour(hwnd_of(&self.window), &look);
        } else {
            // Coming: the glass starts as solid as the window was, then clears.
            let mut first = look;
            if let (None, Some(to)) = (was.pane, look.pane) {
                if animate && to.3 < 250 {
                    let (r, g, b) = look.solid;
                    first.pane = Some((r, g, b, 255));
                    self.fade = Some(Fade { from: (r, g, b, 255), to, since: Instant::now(), look, off: false });
                }
            }
            pane::style(hwnd_of(&self.window), &first);
            // The window's own parts are clear when see-through is on. Web pages never are.
            let bg = self.frame_bg();
            let _ = self.chrome.set_background_color(bg);
            for v in [self.home.as_ref().map(|h| h.view()), self.column_view(), self.drawer.as_ref()].into_iter().flatten() {
                let _ = v.set_background_color(bg);
            }
            // The sidebar's view stays clear behind: its page paints itself (see the sidebar's slide).
            if let Some(v) = self.side_view() {
                let _ = v.set_background_color((bg.0, bg.1, bg.2, 0));
            }
            let ids: Vec<u32> = self.tabs.iter().map(|t| t.id).collect();
            self.clear_tabs.clear();
            for id in ids {
                self.see_through_tab(id);
            }
        }
        if same {
            return;
        }
        // The new style sheet is put into each page where it stands. Loading it again would show the
        // page without one for a moment, which flashes.
        let js = theme_script(&css);
        *self.assets.theme.write().unwrap() = css;
        self.strip_script(&js);
        self.side_theme(&js);
        if let Some(d) = &self.drawer {
            let _ = d.evaluate_script(&js);
        }
        if let Some(o) = &self.overlay {
            let _ = o.evaluate_script(&js);
        }
        if let Some(h) = &self.home {
            let _ = h.view().evaluate_script(&js);
        }
        for t in &self.tabs {
            if pages::is_internal(&t.url) {
                let _ = t.view.evaluate_script(&js);
            }
        }
    }

    /// One frame of see-through coming or going.
    fn step_fade(&mut self) {
        let Some(f) = &self.fade else { return };
        let length = if f.off { FADE_OUT } else { FADE_IN };
        let t = (f.since.elapsed().as_secs_f32() / length.as_secs_f32()).min(1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * eased).round() as u8;
        let (from, to, off) = (f.from, f.to, f.off);
        let now = (mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2), mix(from.3, to.3));
        pane::recolour(hwnd_of(&self.window), &pane::Look { pane: Some(now), ..f.look });
        if t >= 1.0 {
            self.fade = None;
            if off {
                self.look.pane = Some(to);
                self.update_theme();
                self.layout();
                self.push_state();
            }
        }
    }

    /// Thoren's own pages let the glass show behind them; websites are always painted white behind.
    fn see_through_tab(&mut self, id: u32) {
        let Some(i) = self.tab_index(id) else { return };
        let t = &self.tabs[i];
        let own = [SETTINGS, HISTORY, TASKS, NEWTAB, ARCADE].iter().any(|page| t.url.starts_with(page));
        // While see-through fades away, the pages stay clear until the window is solid.
        let clear = own && (self.settings.b("glass") || self.fade.as_ref().is_some_and(|f| f.off));
        if clear == self.clear_tabs.contains(&id) {
            return;
        }
        let Some(v) = t.view.get() else { return };
        let (r, g, b) = pages::theme_bg(self.settings.s("theme"));
        let _ = v.set_background_color(if clear { (r, g, b, 0) } else { (255, 255, 255, 255) });
        if clear {
            self.clear_tabs.insert(id);
        } else {
            self.clear_tabs.remove(&id);
        }
    }

    /// A slider being dragged: only the look changes, at once. Nothing else is redone or saved.
    fn glass_live(&mut self, key: &str, value: &Value) {
        if matches!(key, "glass_level" | "glass_tint") && self.settings.set_any(key, value) {
            self.update_theme();
        }
    }

    fn change_setting(&mut self, key: &str, value: &Value) {
        // Only Windows Hello changes the password lock.
        if key == "password_lock" {
            if let Some(on) = value.as_bool().filter(|on| *on != self.settings.b(key)) {
                self.unlock_then(hello::Unlock::SetLock(on));
            }
            return;
        }
        let rail_before = (key == "side_style").then(|| self.rail_w());
        if key == "drawer_width" {
            if self.settings.set_any(key, value) {
                self.layout(); // live while dragging; saved when the drag ends
            }
            return;
        }
        if self.settings.set_any(key, value) {
            // A density picked is the whole sizing: heights set by hand give way to it.
            if key == "density" {
                self.settings.set_any("tabs_height", &json!(0));
                self.settings.set_any("bar_height", &json!(0));
            }
            // See-through is kept for each theme on its own.
            if key == "theme" {
                self.settings.glass_follows_theme();
            }
            if key == "glass" {
                self.settings.remember_glass();
            }
            // A background picked while see-through is on is meant to be seen.
            if matches!(key, "newtab_background" | "gx_background") && self.settings.b("glass") && value.as_str() != Some("plain") {
                self.settings.set_any("glass_scene", &json!(true));
            }
            // Picked by hand: it is no longer the theme's own.
            if key == "newtab_background" {
                self.settings.set_any("theme_scene", &json!(false));
            }
            if matches!(key, "glass" | "theme") {
                self.settings.refill_empty_scene();
            }
            // A gaming background was picked: it is what shows in gaming mode from now on.
            if key == "gx_background" {
                self.settings.set_any("theme_scene", &json!(false));
            }
            self.settings.hold_for_kid();
            if matches!(key, "ai_block" | "ai_off" | "ai_allowed") {
                self.ai_apply_block();
            }
            if !self.settings.b("thoren_ai") && key == "thoren_ai" || key == "ai_engine" && matches!(self.settings.s(key), "basic" | "claude") {
                ollama::not_wanted();
            }
            self.apply_settings();
            if key == "default_zoom" {
                self.zoom_pages();
            }
            if key == "density" {
                self.layout();
            }
            if let Some(from) = rail_before {
                self.slide_rail(from);
            }
            if matches!(key, "side_style" | "gx_autohide") {
                self.layout();
                self.push_side();
            }
            if matches!(key, "gx_apps" | "gx_mode" | "gx_apps_place" | "gx_icon_size" | "gx_tab_cap" | "gx_background" | "gx_auto_tune" | "glass" | "glass_scene") {
                self.refresh_pages(); // open Gaming settings and new tab pages show the same choice
            }
            if key == "gx_background" {
                self.push_side(); // so does the sidebar's Themes panel
            }
        }
    }

    /// A ready-made arrangement of the browser: all at once, then applied once.
    fn apply_layout(&mut self, name: &str) {
        let values = looks::layout(name);
        if values.is_empty() {
            return;
        }
        for key in looks::OWN_SIZES {
            self.settings.set_any(key, &json!(0));
        }
        for (key, value) in looks::places() {
            self.settings.set_any(key, &value);
        }
        for (key, value) in values {
            self.settings.set_any(key, &value);
        }
        self.settings.hold_for_kid();
        self.apply_settings();
        self.layout();
        self.settings.save();
        self.push_state();
    }

    /// The layout editor's Apply: everything it changed, at once, then applied once.
    fn set_layout(&mut self, values: &Value) {
        let Some(values) = values.as_object() else { return };
        let rail = self.rail_w();
        for (key, value) in values.iter().filter(|(k, _)| looks::LAYOUT_KEYS.contains(&k.as_str())) {
            self.settings.set_any(key, value);
        }
        self.settings.hold_for_kid();
        self.apply_settings();
        if values.contains_key("side_style") {
            self.slide_rail(rail);
        }
        self.push_side();
        self.refresh_pages();
        self.settings.save();
    }

    /// A theme, with the colour and the moving scene that were made for it, all at once.
    fn use_theme(&mut self, id: &str) {
        if !store::THEMES.contains(&id) {
            return;
        }
        self.settings.set_any("theme", &json!(id));
        if let Some(&(_, _, accent, scene, _)) = pages::EXTRA_THEMES.iter().find(|t| t.0 == id) {
            self.settings.set_any("accent", &json!(accent));
            if !scene.is_empty() {
                self.settings.set_any("newtab_background", &json!(scene));
                self.settings.set_any("theme_scene", &json!(true));
            }
        }
        self.settings.glass_follows_theme();
        self.settings.refill_empty_scene();
        self.settings.hold_for_kid();
        self.apply_settings();
        self.settings.save();
        self.push_state();
        self.refresh_pages();
    }

    /// Picks a picture for the new tab page and switches the background to it. In gaming mode that
    /// is the gaming background, so what you pick is what you see.
    fn choose_wallpaper(&mut self) {
        match wallpaper::choose() {
            Ok(true) => {
                let key = if self.gaming_on() { "gx_background" } else { "newtab_background" };
                self.change_setting(key, &json!("image"));
                self.refresh_pages();
            }
            Ok(false) => {}
            Err(e) => {
                self.notice("warn", "Picture not used", &e);
            }
        }
    }

    fn settings_command(&mut self, tab: u32, cmd: &str, v: &Value) {
        if family::window_is_kid() {
            return;
        }
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let say = |app: &App, msg: &str| app.tab_script(tab, &format!("window.toast && toast({})", json!(msg)));
        match cmd {
            "set" => {
                let key = s("key");
                // Gaming settings are locked while gaming mode is off.
                if let Some(val) = v.get("value").filter(|_| !key.starts_with("gx_") || self.gaming_on()) {
                    self.change_setting(&key, val);
                }
            }
            "gx-app" => self.toggle_side_app(&s("id")),
            // The answer to "Turn on gaming mode?" on the locked Gaming section.
            "gaming-on" if !self.gaming_on() => self.toggle_gaming(),
            "settings-saved" => self.settings.save(),
            "reset" => {
                self.settings.reset();
                self.apply_settings();
                self.zoom_pages();
                say(self, "Settings were reset to their defaults.");
            }
            "clear-data" => {
                self.clear_browsing_data();
                say(self, "History, cookies, cache and site data were cleared.");
            }
            "open-history" => self.open_history(),
            c if c.starts_with("pw-") => self.password_settings(tab, c, v),
            c if c.starts_with("perm-") => self.permission_command(tab, c, v),
            c if c.starts_with("ext-") => self.extension_command(tab, c, v),
            "clear-history" => {
                history::clear();
                say(self, "Your browsing history was deleted.");
            }
            "import-bookmarks" => match store::read_bookmarks_of(&s("browser")) {
                Ok(list) => {
                    let n = self.settings.merge_bookmarks(list);
                    self.settings.save();
                    self.layout();
                    self.last_state.clear();
                    self.push_state();
                    say(self, &format!("{n} new bookmark(s) imported."));
                }
                Err(e) => say(self, &e),
            },
            "bg-choose" => self.choose_wallpaper(),
            // Downloads go where you choose in Windows' own folder window, not where a typed path says.
            "pick-download-dir" => {
                let mut ask = rfd::FileDialog::new().set_title("Choose where Thoren saves downloads").set_parent(&self.window);
                let now = std::path::PathBuf::from(self.settings.s("download_dir"));
                if now.is_dir() {
                    ask = ask.set_directory(&now);
                }
                if let Some(dir) = ask.pick_folder() {
                    self.change_setting("download_dir", &json!(dir.to_string_lossy()));
                    self.apply_settings();
                    self.refresh_pages();
                }
            }
            "clear-download-dir" => {
                self.change_setting("download_dir", &json!(""));
                self.apply_settings();
                self.refresh_pages();
            }
            "check-update" if updates::from_store() => say(self, "The Microsoft Store keeps this copy up to date."),
            "check-update" => {
                updates::check_now(self.proxy.clone());
                say(self, "Checking for updates…");
            }
            "dl-forget" | "dl-forget-all" => self.download_sites_command(cmd, v),
            "clear-recent" => {
                self.clear_recent();
                self.lists_changed();
                say(self, "The recently visited list was cleared.");
            }
            "remove-redirect-site" => {
                let h = s("host");
                self.settings.redirect_block.retain(|x| *x != h);
                self.settings.redirect_allow.retain(|x| *x != h);
                self.apply_settings();
            }
            "allow-remove" => self.allow_remove(&v["kind"].as_str().unwrap_or("").to_string(), v["host"].as_str().unwrap_or("")),
            "allow-clear" => self.allow_remove("", ""),
            "cert-manager" => protect::open_certificate_manager(),
            "default-open" => mainbrowser::open_windows_choice(),
            "theme-use" => self.use_theme(v["name"].as_str().unwrap_or("")),
            "glass-live" => self.glass_live(&s("key"), &v["value"]),
            "layout-apply" => self.apply_layout(v["name"].as_str().unwrap_or("")),
            "layout-set" => self.set_layout(&v["values"]),
            "layout-dirty" => self.layout_dirty = v["on"].as_bool().unwrap_or(false).then_some(tab),
            "layout-closed" => {
                if self.layout_closing.take() == Some(tab) {
                    self.close_tab(tab);
                }
            }
            // Ctrl+click on a section: it opens in a tab of its own, behind this one.
            "open-section" => {
                let part = s("part");
                if !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '/') {
                    self.open_tab_ex(&format!("{SETTINGS}#{part}"), false, false, false);
                }
            }
            "level-set" => {
                // All the switches first, then applied once: one at a time, the pages were drawn
                // again for each and flickered.
                for (key, value) in levels::values(v["level"].as_str().unwrap_or("")).unwrap_or_default() {
                    // A secure DNS provider you picked yourself is kept.
                    if key == "secure_dns" && value != "off" && self.settings.s(key) != "off" {
                        continue;
                    }
                    self.settings.set_any(key, &value);
                }
                self.settings.hold_for_kid();
                self.apply_settings();
                self.push_state();
            }
            "site-cert" => {
                if let Some(id) = v["tab"].as_u64() {
                    self.show_certificate(id as u32);
                }
            }
            "look-save" => {
                if looks::save_look(&mut self.settings, v["name"].as_str().unwrap_or("")) {
                    self.apply_settings();
                }
            }
            "look-apply" => {
                if looks::apply_look(&mut self.settings, v["name"].as_str().unwrap_or("")) {
                    self.apply_settings();
                    self.layout();
                }
            }
            "look-delete" => {
                looks::delete_look(&mut self.settings, v["name"].as_str().unwrap_or(""));
                self.apply_settings();
            }
            "look-reset" => {
                looks::restore(&mut self.settings);
                self.apply_settings();
                self.layout();
            }
            "activity-clear" => {
                protect::clear_activity();
                self.push_state();
            }
            "remove-ads-site" => {
                let h = s("host");
                self.settings.ads_ok.retain(|x| *x != h);
                self.apply_settings();
            }
            "remove-shield-site" => {
                let h = s("host");
                self.settings.shields_off.retain(|x| *x != h);
                self.apply_settings();
            }
            "remove-bookmark" => {
                let u = s("url");
                self.settings.bookmarks.retain(|b| b.url != u);
                self.settings.save();
                self.layout();
                self.last_state.clear();
                self.push_state();
            }
            "restart" => self.restart(),
            "open" => {
                let u = s("url");
                if store::is_web_url(&u) {
                    self.open_tab(&u, false);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ menus, find, dialogs

    fn show_overlay(&mut self, mode: Mode, x: f64, y: f64, w: f64, h: f64, js: String) {
        self.ensure_overlay();
        let (ww, wh) = self.size();
        // From a row at the bottom of the window the popup opens upward.
        let up = std::mem::take(&mut self.hang_up);
        if mode == Mode::Menu {
            self.menu_bottom = up.then_some(y);
        }
        let y = if up { y - h } else { y };
        let x = x.min(ww - w - 4.0).max(0.0);
        let y = y.min(wh - h - 4.0).max(0.0);
        self.forget_suggestions();
        if mode == Mode::Menu {
            self.hide_cast();
            self.hide_ext_pop();
        }
        self.mode = mode;
        self.popup = "";
        self.overlay_at = [x, y, w, h, ww, wh];
        self.layout_pal();
        self.place_overlay(x, y, w, h);
        let Some(o) = &self.overlay else { return };
        let _ = o.set_visible(true);
        bring_to_front(o);
        if self.overlay_ready {
            let _ = o.evaluate_script(&js);
            if !matches!(mode, Mode::Tip | Mode::Notice | Mode::LinkTip | Mode::Autofill) {
                let _ = o.focus();
            }
        } else {
            self.overlay_pending = Some(js);
        }
    }

    fn hide_overlay(&mut self, refocus: bool) {
        let closed = self.mode;
        if closed == Mode::Ocr {
            self.ocr_png = None;
            self.assets.ocr.write().unwrap().clear();
        }
        self.forget_suggestions();
        self.mode = Mode::None;
        self.popup = "";
        self.layout_pal();
        self.app_menu_open = false;
        if let Some(o) = &self.overlay {
            let _ = o.set_visible(false);
            let _ = o.evaluate_script("window.reset && reset()");
        }
        // Closing the report ends it. Another pop-up only borrowed its place, so it comes back.
        if closed == Mode::Safety {
            self.safety_pinned = false;
        } else if self.safety_pinned {
            self.restore_safety();
        }
        if refocus {
            self.focus_content();
        }
    }

    /// The window changed size with something open over it. A menu closes, as menus do; a question
    /// or a panel keeps to the side or the middle it was on.
    fn refit_overlay(&mut self) {
        let (ww, wh) = self.size();
        let [x, y, w, h, was_w, was_h] = self.overlay_at;
        if ww < 2.0 || wh < 2.0 || ((ww - was_w).abs() < 1.0 && (wh - was_h).abs() < 1.0) {
            return; // minimised, or the same size as before
        }
        match self.mode {
            Mode::None | Mode::Splash | Mode::Suggest => return, // the splash sizes itself every frame
            // The browser's own menu goes with its button, to wherever that is now.
            Mode::Menu if self.app_menu_open => return self.app_menu(""),
            // What was under them has moved, or (the screenshot) is a different shape now.
            Mode::Menu | Mode::Tip | Mode::LinkTip | Mode::Autofill | Mode::Ocr => return self.hide_overlay(false),
            _ => {}
        }
        let (x, w) = refit(x, w, was_w, ww);
        let (y, h) = refit(y, h, was_h, wh);
        self.overlay_at = [x, y, w, h, ww, wh];
        self.place_overlay(x, y, w, h);
    }

    /// Puts the pop-up view where its card goes, with room around it for the card's shadow.
    pub(crate) fn place_overlay(&self, x: f64, y: f64, w: f64, h: f64) {
        let Some(o) = &self.overlay else { return };
        let pad = overlay_pad(self.mode);
        let _ = o.set_bounds(rect(x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad));
        let _ = o.evaluate_script(&format!("window.pad && pad({pad})"));
    }

    fn show_menu(&mut self, items: Vec<Value>, x: f64, y: f64) {
        self.show_menu_as(Mode::Menu, items, x, y);
    }

    fn show_menu_as(&mut self, mode: Mode, mut items: Vec<Value>, x: f64, y: f64) {
        if family::window_is_kid() {
            family::trim_menu(&mut items);
        }
        let rows: f64 = items.iter().map(|i| {
            // A long note wraps onto more lines.
            let note = i.get("note").and_then(Value::as_str).map(|n| (10.0 + 17.0 * (n.len() as f64 / 34.0).ceil()).max(32.0));
            let banner = i.get("banner").map(|_| 75.0 + 17.0 * (i.get("text").and_then(Value::as_str).map_or(0, str::len) as f64 / 34.0).ceil());
            if i.get("sep").is_some() { 9.0 } else if i.get("vol").is_some() { 38.0 } else if i.get("head").is_some() { 26.0 } else if i.get("exthead").is_some() { 40.0 } else if i.get("ext").is_some() { 42.0 } else { banner.or(note).unwrap_or(32.0) }
        }).sum();
        // The Extensions panel is wider than a menu.
        let wide = items.iter().any(|i| i.get("exthead").is_some());
        let history = items.iter().any(|i| i.get("hist").is_some());
        let js = format!("showMenu({})", Value::Array(items));
        self.app_menu_open = false;
        // A menu taller than the window scrolls instead of being cut off.
        let (ww, wh) = self.size();
        let (w, h) = (if wide { extensions::PANEL_W } else if history { navlist::WIDTH } else { popups::MENU_WIDTH }, (rows + 14.0).min(wh - 8.0));
        // One hanging from the toolbar never grows back over it: a long one scrolls.
        let h = self.hung.take().map_or(h, |room| h.min(room));
        self.menu_at = (x.min(ww - w - 4.0).max(0.0), y.min(wh - h - 4.0).max(0.0), w);
        self.show_overlay(mode, x, y, w, h, js);
    }

    /// Closes an open menu because the user clicked or went somewhere else.
    fn dismiss_menu(&mut self) {
        self.left_app();
        self.end_card();
        self.dismiss_cast();
        self.dismiss_ext_pop();
        // Showing tab search moves the keyboard, which must not count as leaving it.
        let search = self.mode == Mode::TabSearch && self.search_at.elapsed().as_millis() > 400;
        if !search && self.mode != Mode::Menu {
            return;
        }
        let opener = if self.app_menu_open { "appmenu" } else { self.popup };
        if !opener.is_empty() {
            self.menu_dismissed = Some((opener, Instant::now()));
        }
        self.hide_overlay(false);
    }

    /// A button that opens a menu or panel was pressed. False when this press closes it instead:
    /// pressing has usually closed it already, and the click must not bring it straight back.
    fn button_opens(&mut self, name: &str) -> bool {
        let just_closed = self.menu_dismissed.take().is_some_and(|(n, t)| n == name && t.elapsed() < Duration::from_millis(600));
        if self.popup == name {
            self.hide_overlay(true);
            return false;
        }
        !just_closed
    }

    /// Remembers which button the menu now open belongs to.
    fn opened(&mut self, name: &'static str) {
        if self.mode != Mode::None {
            self.popup = name;
        }
    }

    fn open_find(&mut self) {
        let (e, top) = (self.edge(), self.top_h());
        let right = self.page_right();
        self.show_overlay(Mode::Find, right - 410.0, e + top + 8.0, 392.0, 52.0, "showFind()".into());
    }

    /// Opens the find bar on these words, which marks them on the page.
    pub(crate) fn find_words(&mut self, words: &str) {
        let (e, top) = (self.edge(), self.top_h());
        let right = self.page_right();
        self.show_overlay(Mode::Find, right - 410.0, e + top + 8.0, 392.0, 52.0, format!("showFind({})", json!(words)));
    }

    fn run_find(&mut self, text: &str, back: bool, fresh: bool, case: bool) {
        let Some(t) = self.active_tab() else { return };
        let q = json!(text);
        let js = format!(
            "(()=>{{const q={q},cs={case},b={back};const s=window.getSelection();if(!q){{s.removeAllRanges();return 0}}\
             if({fresh}&&s.rangeCount){{s.collapseToStart()}}window.find(q,cs,b,true,false,false,false);let n=0;\
             try{{const re=new RegExp(q.replace(/[.*+?^${{}}()|[\\]\\\\]/g,'\\\\$&'),cs?'g':'gi');n=(document.body.innerText.match(re)||[]).length}}catch(e){{}}return n}})()"
        );
        let p = self.proxy.clone();
        let _ = t.view.evaluate_script_with_callback(&js, move |r| {
            let _ = p.send_event(Ev::FindCount(r.trim().parse::<i64>().unwrap_or(0)));
        });
    }

    /// A file arrived and is clean: offer to install or open it from the corner.
    fn download_ready_notice(&mut self, path: &Option<PathBuf>) {
        let Some(path) = path else { return };
        if self.fullscreen || self.mode != Mode::None || self.drawer_open.as_deref() == Some("downloads") {
            return;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let setup = matches!(ext.as_str(), "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle");
        self.dl_ready = Some(path.clone());
        self.ask_bar(
            "Download finished",
            &format!("{name} was checked and is ready."),
            &[("dl-open-now", if setup { "Install" } else { "Open" }), ("dl-folder-now", "Show in folder"), ("close", "Later")],
        );
    }

    /// The all-time count is kept on disk, so it survives closing the browser.
    fn save_blocked_total(&mut self) {
        let now = self.blocked_before + self.shared.total_blocked.load(Ordering::Relaxed);
        if now != self.blocked_saved {
            self.blocked_saved = now;
            store::save_blocked_total(now);
        }
    }

    /// After a crash: asks once whether to bring the tabs back.
    fn offer_crash_restore(&mut self) {
        if self.crash_offer != 1 || self.started.elapsed() < Duration::from_millis(1800) || self.mode != Mode::None {
            return;
        }
        self.crash_offer = 2;
        self.ask_bar(
            "Thoren was not closed properly",
            "It looks like the browser closed by accident or crashed last time. Do you want your tabs back?",
            &[("crash-restore", "Restore tabs"), ("close", "No thanks")],
        );
    }

    /// Opens the tabs of the last session next to the new tab, then drops the empty new tab.
    fn restore_after_crash(&mut self) {
        let (tabs, _titles, active, saved) = store::load_crash_session();
        if tabs.is_empty() {
            return;
        }
        let blank: Vec<u32> = self.tabs.iter().filter(|t| t.url.starts_with(NEWTAB) && !t.private).map(|t| t.id).collect();
        self.restoring = true;
        let groups: Vec<u32> = saved.iter().map(|(name, colour, folded)| self.add_group(name, groups::color(colour), *folded)).collect();
        for (i, (u, pinned, group)) in tabs.iter().enumerate() {
            if !self.room_for_tab() {
                break;
            }
            let before = self.next_id;
            self.open_tab_ex(u, false, *pinned, i == active.min(tabs.len() - 1));
            if let (Some(&g), Some(t)) = (group.checked_sub(1).and_then(|n| groups.get(n)), self.tab_index(before)) {
                self.tabs[t].group = g;
            }
        }
        self.restoring = false;
        for id in blank {
            if self.tabs.len() > 1 {
                self.close_tab(id);
            }
        }
        self.tidy_groups();
        self.select(self.active);
    }

    fn tab_menu(&mut self, id: u32, x: f64, y: f64) {
        let Some(t) = self.tabs.iter().find(|t| t.id == id) else { return };
        let ids = id.to_string();
        let page = store::is_web_url(&t.url) && !pages::is_internal(&t.url);
        let mut items = vec![
            item("tab-new", "", "New tab", "Ctrl+T"),
            item("tab-newright", &ids, "New tab to the right", ""),
            item("tab-reload", &ids, "Reload", "F5"),
            item("tab-dup", &ids, "Duplicate tab", ""),
            item_x("tab-window", &ids, "Move to new window", "", false, self.tabs.len() < 2 || !store::is_web_url(&t.url)),
            item_x("tab-private", &ids, "Open in private tab", "", false, !page || t.private),
            item_x("tab-quick", &ids, if self.settings.is_shortcut(&t.url) { "Remove from new tab page" } else { "Add to new tab page" }, "", false, !store::is_web_url(&t.url) || pages::is_internal(&t.url)),
            item_x("tab-later", &ids, if self.settings.in_reading(&t.url) { "Remove from reading list" } else { "Read later" }, "", false, !App::can_read_later(&t.url)),
            sep(),
            if self.partner_of(id).is_some() {
                item("split-end", "", "Close split view", "")
            } else if id == self.active {
                item("split-new", "", "Split view with a new tab", "")
            } else {
                item("split-tab", &ids, "Show side by side with this page", "")
            },
            item("tab-pin", &ids, if t.pinned { "Unpin tab" } else { "Pin tab" }, ""),
            json!({"vol": if t.muted { 0 } else { self.tab_volume(id) }, "id": id, "muted": t.muted}),
            sep(),
        ];
        items.extend(self.group_items(t));
        items.push(sep());
        items.extend(self.thoren_items(t));
        items.extend([
            sep(),
            item("tab-close", &ids, "Close tab", "Ctrl+W"),
            item("tab-closeothers", &ids, "Close other tabs", ""),
            item("tab-closeright", &ids, "Close tabs to the right", ""),
            item_x("tab-closedupes", "", "Close duplicate tabs", "", false, self.duplicate_tabs().is_empty()),
            item("tab-bookmarkall", "", "Bookmark all tabs", ""),
            sep(),
            item_x("tab-reopen", "", "Reopen closed tab", "Ctrl+Shift+T", false, self.closed.is_empty()),
        ]);
        let e = self.edge();
        self.show_menu(items, e + x, e + y);
    }

    fn bookmark_menu(&mut self, url: &str, x: f64, y: f64) {
        let mut items = vec![
            item("bm-open", url, "Open", ""),
            item("bm-newtab", url, "Open in new tab", ""),
            item("bm-private", url, "Open in new private tab", ""),
            sep(),
            item("bm-edit", url, "Edit bookmark...", ""),
            json!({"act": "bm-copy", "arg": url, "label": "Copy link address", "kbd": "", "copy": url}),
            item("bm-quick", url, if self.settings.is_shortcut(url) { "Remove from new tab page" } else { "Add to new tab page" }, ""),
            sep(),
            item_x("bm-remove", url, "Remove bookmark", "", true, false),
        ];
        items.push(sep());
        items.push(item("bar-toggle", "", if self.settings.b("show_bookmarks_bar") { "Hide bookmarks bar" } else { "Show bookmarks bar" }, ""));
        self.show_menu(items, x, y);
    }

    fn bar_menu(&mut self, x: f64, y: f64) {
        let page = self.active_tab().map(|t| store::is_web_url(&t.url)).unwrap_or(false);
        let marked = self.active_tab().map(|t| self.settings.is_bookmarked(&t.url)).unwrap_or(false);
        let items = vec![
            item_x("bar-bookmark", "", if marked { "Remove this page from bookmarks" } else { "Bookmark this page" }, "Ctrl+D", false, !page),
            item("bar-manage", "", "Manage bookmarks", ""),
            sep(),
            item("bar-toggle", "", if self.settings.b("show_bookmarks_bar") { "Hide bookmarks bar" } else { "Show bookmarks bar" }, ""),
        ];
        self.show_menu(items, x, y);
    }

    fn strip_menu(&mut self, x: f64, y: f64) {
        let items = vec![
            item("tab-new", "", "New tab", "Ctrl+T"),
            item("tab-newprivate", "", "New private tab", ""),
            item("win-private", "", "New private window", "Ctrl+Shift+N"),
            item("win-tor", "", "New Tor window", ""),
            sep(),
            item_x("tab-reopen", "", "Reopen closed tab", "Ctrl+Shift+T", false, self.closed.is_empty()),
            item("tab-search", "", "Search tabs", "Ctrl+Shift+A"),
            item("tab-bookmarkall", "", "Bookmark all tabs", ""),
            sep(),
            item("win-vertical", "", if self.vertical() { "Show tabs at the top" } else { "Show tabs vertically" }, ""),
            item("win-focus", "", if self.modes.focus { "Leave focus mode" } else { "Focus mode" }, "Ctrl+Shift+F"),
            item("win-name", "", "Name window...", ""),
            sep(),
            item("win-cast", "", "Cast to a TV or phone...", ""),
            item("win-tasks", "", "Task manager", ""),
            item("win-min", "", "Minimize", ""),
            item("win-max", "", if self.window.is_maximized() { "Restore window" } else { "Maximize" }, ""),
            item("win-quit", "", "Close window", "Alt+F4"),
        ];
        let e = self.edge();
        self.show_menu(items, e + x, e + y);
    }

    /// Who is browsing, under the button in the toolbar. A menu of this window, so it opens at once.
    fn who_menu(&mut self, x: f64, y: f64) {
        let people = profiles::People::load(&store::root_dir());
        let kid = family::window_is_kid();
        let mut items = vec![json!({"head": if kid { "Kids profile" } else { "Profiles" }})];
        for p in people.list.iter().filter(|p| !kid || p.id == profiles::current()) {
            let picture = if p.picture.is_empty() { String::new() } else { format!("face/{}", p.picture) };
            let now = if p.id == profiles::current() { "Now" } else { "" };
            items.push(json!({"act": "who", "arg": p.id, "label": p.name, "kbd": now, "face": {"colour": p.colour, "picture": picture}}));
        }
        items.push(sep());
        items.push(item("who-manage", "", if kid { "Adults: switch profile…" } else { "Add or edit profiles…" }, ""));
        self.show_menu(items, x, y);
    }

    /// What the Tor button on the toolbar opens.
    fn tor_menu(&mut self, x: f64, y: f64) {
        let st = tor::state_json();
        let ready = st["phase"] == "ready";
        let line = match st["phase"].as_str().unwrap_or("") {
            "ready" => "Connected to Tor. Every page in this window goes through three Tor relays.".to_string(),
            "starting" => format!("Starting Tor, {}%. Pages open when it is ready.", st["percent"]),
            "downloading" => "Downloading Tor.".to_string(),
            "needs" => "Tor is not on this PC yet. Open a new tab to download it.".to_string(),
            _ => "Tor is not running. Open a new tab and press Try again.".to_string(),
        };
        let items = vec![json!({"head": "Thoren \u{d7} Tor"}), json!({"note": line}), sep(), item_x("tor-newid", "", "New Tor paths", "", false, !ready), item("tor-about", "", "About Tor", "")];
        self.show_menu(items, x, y);
    }

    fn tor_notify(&self) -> tor::Notify {
        let proxy = Mutex::new(self.proxy.clone());
        Arc::new(move || {
            if let Ok(p) = proxy.lock() {
                let _ = p.send_event(Ev::Tor);
            }
        })
    }

    /// The chooser, for adding, renaming and removing profiles.
    fn manage_profiles(&mut self) {
        // A page inside this window: it is there at once, and pressing again cannot open a second one.
        self.lobby_session = Default::default();
        if let Some(id) = self.tabs.iter().find(|t| t.url.starts_with(PROFILES)).map(|t| t.id) {
            self.select(id);
            self.tab_script(id, "location.reload()");
        } else {
            self.open_tab_ex(PROFILES, false, false, true);
        }
    }

    /// What the profiles page asked for.
    fn profiles_command(&mut self, tab: u32, cmd: &str, body: &str) {
        match cmd {
            "close" => self.close_profiles(tab),
            "minimize" | "drag" => {}
            "hello" if family::Family::load(&store::root_dir()).hello => {
                let (proxy, hwnd) = (self.proxy.clone(), hwnd_of(&self.window).0 as isize);
                std::thread::spawn(move || {
                    let yes = hello::answer(hwnd, "Set a new family password for Thoren Browser") == hello::Answer::Yes;
                    let _ = proxy.send_event(Ev::LobbyHello(tab, yes));
                });
            }
            _ => {
                let me = hwnd_of(&self.window).0 as usize;
                let (done, said) = lobby::command(body, &mut lobby::Screen::Manage, &mut self.lobby_session, Some(me), Vec::new());
                if done {
                    self.close_profiles(tab);
                } else {
                    self.show_profiles(tab, said);
                }
                // A name, picture, colour or a kid's time may have changed.
                self.kid_look_again();
                self.last_state.clear();
                self.push_state();
            }
        }
    }

    fn show_profiles(&mut self, tab: u32, said: Option<String>) {
        let mut state = lobby::state(lobby::Screen::Manage, &self.lobby_session);
        state["inside"] = json!(true);
        self.tab_script(tab, &format!("window.lobby && lobby({state}, {})", json!(said)));
    }

    fn close_profiles(&mut self, tab: u32) {
        self.lobby_session = Default::default();
        // Closing the only tab would close the window with it.
        if self.tabs.len() > 1 {
            self.close_tab(tab);
        } else {
            self.load_in(tab, NEWTAB);
        }
    }

    fn menu_action(&mut self, act: &str, arg: &str) {
        self.hide_overlay(false);
        if self.kid_refused(act) || (act == "who" && family::window_is_kid()) {
            return;
        }
        if act == "who-manage" {
            return self.manage_profiles();
        }
        match act {
            "nav-go" => return self.nav_go(arg),
            "nav-home" => {
                if let Ok(id) = arg.parse() {
                    self.back_to_new_tab(id);
                }
                return;
            }
            "nav-all" => return self.open_history(),
            _ => {}
        }
        if act == "who" {
            if arg != profiles::current() && profiles::People::load(&store::root_dir()).get(arg).is_some() {
                let _ = self.chrome.evaluate_script("{ const w = document.getElementById('who'); w.classList.add('going'); setTimeout(() => w.classList.remove('going'), 8000); }");
                if !lobby::change_from(arg, hwnd_of(&self.window).0 as usize, Vec::new()) {
                    let _ = self.chrome.evaluate_script("document.getElementById('who').classList.remove('going')");
                }
            }
            return;
        }
        if act.starts_with("grp-") {
            self.group_action(act, arg);
            return;
        }
        if act.starts_with("ext-") {
            self.ext_menu_action(act, arg);
            return;
        }
        if act.starts_with("gx-") {
            self.side_menu_action(act, arg);
            return;
        }
        let id = arg.parse::<u32>().unwrap_or(0);
        match act {
            "tab-new" => self.open_tab(NEWTAB, false),
            "update-get" => self.show_update(),
            "tab-newright" => self.tab_to_the_right(id),
            "tab-closedupes" => self.close_duplicates(),
            "tab-bookmarkall" => self.bookmark_all(),
            "tab-later" => self.toggle_reading(id),
            "bar-reading" => {
                if self.drawer_open.as_deref() != Some("reading") {
                    self.set_drawer(Some("reading".into()));
                }
            }
            "tab-search" => {
                self.tab_search();
                return;
            }
            "split-tab" => self.split_with(Some(id)),
            "split-new" => self.split_with(None),
            "split-end" => self.end_split(),
            "win-vertical" => {
                let on = !self.vertical();
                self.change_setting("vertical_tabs", &json!(on));
            }
            "win-focus" => self.set_focus_mode(!self.modes.focus),
            "win-name" => {
                self.ask_window_name();
                return;
            }
            "win-cast" => self.open_cast(),
            "win-tasks" => self.open_tasks(),
            "win-min" => self.window.set_minimized(true),
            "win-max" => {
                let max = !self.window.is_maximized();
                self.window.set_maximized(max);
            }
            "win-quit" => self.quit(),
            "pw-fill" => self.password_fill(arg),
            "power-set" => {
                self.change_setting("power_saving", &json!(arg));
                self.watch_power(true);
            }
            "pw-manage" => self.open_settings("passwords"),
            "tab-newprivate" => self.open_tab(NEWTAB_PRIVATE, true),
            "tab-reload" => {
                if let Some(i) = self.tab_index(id) {
                    let _ = self.tabs[i].view.reload();
                }
            }
            "tab-dup" => {
                if let Some(i) = self.tab_index(id) {
                    let (u, p) = (self.tabs[i].url.clone(), self.tabs[i].private);
                    self.open_tab(&u, p);
                }
            }
            "tab-pin" => self.toggle_pin(id),
            "tab-window" => self.tear_off(id),
            "tab-private" => {
                if let Some(url) = self.tabs.iter().find(|t| t.id == id).map(|t| t.url.clone()) {
                    self.open_tab(&url, true);
                }
            }
            "tab-shields" => self.toggle_site_shields(id),
            "tab-redirects" => {
                self.select(id);
                let on = self.active_tab().is_some_and(|t| self.shared.guard.guards(&guard::site(&t.url)));
                self.set_site_redirects(!on);
            }
            "redir-open" | "redir-allow" | "redir-dismiss" => self.redirect_action(act),
            "tab-shieldsview" => {
                self.select(id);
                self.app_menu_action("shields", "");
            }
            "tab-forget" => self.forget_site(id),
            "tab-copyclean" => {} // the menu itself copies it
            "tab-mute" => self.toggle_mute(id),
            "tab-close" => self.close_tab(id),
            "tab-closeothers" => self.close_many(id, false),
            "tab-closeright" => self.close_many(id, true),
            "tab-reopen" => self.reopen_closed(),
            "bm-open" => {
                self.navigate_active(arg);
            }
            "bm-newtab" => self.open_tab(arg, false),
            "bm-private" => self.open_tab(arg, true),
            "bm-remove" => {
                self.settings.bookmarks.retain(|b| b.url != arg);
                self.settings.save();
                self.layout();
                self.last_state.clear();
                self.push_state();
            }
            "bm-edit" => {
                if let Some(b) = self.settings.bookmarks.iter().find(|b| b.url == arg) {
                    let js = format!("showPrompt({})", json!({"title": b.title, "url": b.url}));
                    let (w, _) = self.size();
                    let (e, top) = (self.edge(), self.top_h());
                    self.show_overlay(Mode::Prompt, (w / 2.0 - 190.0).max(e), e + top + 12.0, 380.0, 210.0, js);
                }
            }
            "bar-toggle" => {
                let on = !self.settings.b("show_bookmarks_bar");
                self.change_setting("show_bookmarks_bar", &json!(on));
            }
            "bar-bookmark" => self.toggle_bookmark(),
            "bm-quick" => {
                let title = self.settings.bookmarks.iter().find(|b| b.url == arg).map(|b| b.title.clone()).unwrap_or_default();
                self.toggle_shortcut(arg, &title);
            }
            "tab-quick" | "star-quick" | "star-both" => {
                let wanted = if act == "tab-quick" { id } else { self.active };
                if let Some((url, title)) = self.tabs.iter().find(|t| t.id == wanted).map(|t| (t.url.clone(), t.title.clone())) {
                    if act == "star-both" && !self.settings.is_bookmarked(&url) {
                        self.toggle_bookmark();
                    }
                    self.toggle_shortcut(&url, &title);
                }
            }
            "bar-manage" => self.set_drawer(Some("bookmarks".into())),
            _ => {
                self.app_menu_action(act, arg);
            }
        }
        if self.mode == Mode::None && !matches!(act, "bm-edit" | "bar-manage" | "bar-reading" | "find" | "win-new" | "win-private") {
            if self.active_tab().is_some_and(|t| t.url.starts_with(NEWTAB)) {
                self.focus_address();
            } else {
                self.focus_content();
            }
        }
    }

    // ------------------------------------------------------------------ messages from the pages

    fn on_chrome(&mut self, msg: &str, from_drawer: bool) {
        // A menu asked for from a row at the bottom of the window says so.
        self.hang_up = serde_json::from_str::<Value>(msg).ok().and_then(|v| v.get("up").and_then(Value::as_bool)).unwrap_or(false);
        self.chrome_command(msg, from_drawer);
        (self.hang_up, self.hung) = (false, None);
    }

    fn chrome_command(&mut self, msg: &str, from_drawer: bool) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let id = v.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
        let asked = if s("cmd") == "drawer" { s("name") } else { s("cmd") };
        if self.kid_refused(&asked) {
            return;
        }
        match s("cmd").as_str() {
            "ready" => {
                self.last_state.clear();
                self.push_state();
                // Yes was said to the AI: open the panel on what there is to get.
                if !from_drawer && self.settings.b("ai_setup_due") {
                    self.settings.set_any("ai_setup_due", &json!(false));
                    self.settings.save();
                    self.set_drawer(Some("ai".into()));
                }
            }
            "press" => self.dismiss_menu(),
            "tab-card" if !from_drawer => self.tab_card(id, f("x")),
            "tab-card-end" if !from_drawer => self.end_card(),
            "newtab" => self.open_tab(NEWTAB, false),
            "newprivate" => self.open_tab(NEWTAB_PRIVATE, true),
            "select" => self.select(id),
            "update-get" if !from_drawer => self.show_update(),
            "glance-keep" if !from_drawer => self.keep_glance(),
            "glance-close" if !from_drawer => self.close_glance(),
            "tab-mute-click" if !from_drawer => self.toggle_mute(id),
            "close" if !from_drawer => self.close_tab(id),
            "close" => self.set_drawer(None),
            c if from_drawer && c.starts_with("ai-") => self.ai_command(c, &v),
            "navigate" => {
                let target = self.suggestion_for(&s("text"));
                // Nothing to open when an open tab was picked: it has been brought forward.
                if !target.is_empty() {
                    self.navigate_active(&target);
                }
            }
            "suggest" if !from_drawer => self.suggest(&s("text"), f("x"), f("y"), f("w")),
            "suggest-move" if !from_drawer => self.suggest_move(if f("by") < 0.0 { -1 } else { 1 }),
            "suggest-close" if !from_drawer => self.hide_suggestions(),
            "suggest-blur" if !from_drawer => self.address_left(),
            "openurl" => {
                let u = s("url");
                if store::is_web_url(&u) {
                    if v.get("newtab").and_then(Value::as_bool).unwrap_or(false) {
                        self.open_tab(&u, false);
                    } else {
                        self.navigate_active(&u);
                    }
                }
            }
            "back" => {
                if let Some(t) = self.active_tab() {
                    if !t.view.can_go_back().unwrap_or(false) && self.from_home.contains(&t.id) {
                        let id = t.id;
                        self.back_to_new_tab(id);
                    } else {
                        let _ = t.view.go_back();
                    }
                }
            }
            "nav-list" if !from_drawer => self.nav_list(s("dir") == "back", f("left")),
            "forward" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.go_forward();
                }
            }
            "reload" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.reload();
                }
            }
            "stop" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.evaluate_script("window.stop()");
                }
            }
            "home" => {
                let home = self.settings.home_url();
                if let Some(t) = self.active_tab() {
                    self.load_in(t.id, if t.private && home == NEWTAB { NEWTAB_PRIVATE } else { &home });
                }
            }
            "bookmark" => self.toggle_bookmark(),
            "drawer" => {
                let n = s("name");
                if n == "settings" {
                    self.open_settings("");
                } else {
                    self.set_drawer(if n.is_empty() { None } else { Some(n) });
                }
            }
            "settings" => self.open_settings(&s("section")),
            "key" => self.handle_key(&s("key")),
            "gaming" => self.toggle_gaming(),
            "gaming-side" => self.toggle_side_panel(),
            "cast" if !from_drawer => self.cast_button(f("right")),
            "ext-btn" if !from_drawer => self.ext_button(self.button_right(f("right"))),
            "ext-pin-open" if !from_drawer => {
                self.dismiss_menu();
                self.show_ext_pop(&s("id"), self.button_right(f("right")));
            }
            "site-info" if !from_drawer => {
                self.safety_lock = self.edge() + f("left");
                self.site_info();
            }
            "voice" if !from_drawer => self.voice_typing(None),
            // window controls (the browser has no system title bar)
            "drag" => {
                let _ = self.window.drag_window();
            }
            "minimize" => self.window.set_minimized(true),
            "maximize" => {
                let m = self.window.is_maximized();
                self.window.set_maximized(!m);
            }
            "winclose" => self.ask_close(),
            // Where the toolbar drew the maximize button.
            "maxrect" if !from_drawer => {
                let (scale, e) = (self.window.scale_factor(), self.edge());
                let px = |v: f64| (v * scale).round() as i32;
                let at = (f("w") > 0.0 && !self.fullscreen).then(|| (px(e + f("x")), px(e + f("y")), px(f("w")), px(f("h"))));
                self.snap.place(at);
            }
            "move" => self.drop_tab(id, f("before") as u32, f("group") as u32),
            "group-fold" => self.fold_group(id),
            "tear" => self.tear_off(id),
            "ghost" if !from_drawer => {
                let news = s("on");
                self.drag_ghost(id, &news);
                if news == "out" {
                    self.offer_add_site(id, f("was") as u32);
                } else {
                    self.end_add_site(id);
                }
            }
            "bm-move" => {
                let (from, to) = (f("from") as usize, f("to") as usize);
                if from < self.settings.bookmarks.len() && to < self.settings.bookmarks.len() && from != to {
                    let b = self.settings.bookmarks.remove(from);
                    self.settings.bookmarks.insert(to, b);
                    self.settings.save();
                    self.last_state.clear();
                    self.push_state();
                }
            }
            "ctx" => {
                let (x, y) = (f("x"), f("y"));
                let e = self.edge();
                // The side panel's coordinates are relative to its own corner.
                let (ox, oy) = if from_drawer { (self.drawer_x() + x, e + self.page_top() + y) } else { (e + x, e + y) };
                match s("kind").as_str() {
                    "tab" if !from_drawer => self.tab_menu(id, x, y),
                    "group" if !from_drawer => self.group_menu(id, x, y),
                    "strip" if !from_drawer => self.strip_menu(x, y),
                    "bookmark" => self.bookmark_menu(&s("url"), ox, oy),
                    "bookmarkbar" => self.bar_menu(ox, oy),
                    "star" if !from_drawer => {
                        if self.button_opens("star") {
                            let x = self.hang_x(self.button_right(f("right")), popups::MENU_WIDTH);
                            let y = self.hang();
                            self.star_menu(x, y);
                            self.opened("star");
                        }
                    }
                    "redirect" if !from_drawer => {
                        if self.button_opens("redirect") {
                            let y = self.hang();
                            self.redirect_menu(ox, y);
                            self.opened("redirect");
                        }
                    }
                    "profiles" if !from_drawer => {
                        if self.button_opens("who") {
                            let x = self.hang_x(self.button_right(f("right")), popups::MENU_WIDTH);
                            let y = self.hang();
                            self.who_menu(x, y);
                            self.opened("who");
                        }
                    }
                    "tor" if !from_drawer && tor::is_window() => {
                        if self.button_opens("tor") {
                            let x = self.hang_x(self.button_right(f("right")), popups::MENU_WIDTH);
                            let y = self.hang();
                            self.tor_menu(x, y);
                            self.opened("tor");
                        }
                    }
                    // A press on the button while the menu is open closes it instead of reopening it.
                    "appmenu" if !from_drawer => {
                        if self.app_menu_open {
                            self.hide_overlay(true);
                        } else if self.button_opens("appmenu") {
                            self.menu_from_right = self.size().0 - self.button_right(f("right"));
                            self.app_menu("");
                        }
                    }
                    _ => {}
                }
            }
            "profiles" if !from_drawer => self.manage_profiles(),
            // drawer-only commands
            c if from_drawer && c.starts_with("reading-") => self.reading_command(c, &s("url")),
            "set" if from_drawer => {
                if let Some(val) = v.get("value") {
                    self.change_setting(&s("key"), val);
                }
            }
            "drawer-width" if from_drawer => self.change_setting("drawer_width", &json!(f("w"))),
            "drawer-width-done" if from_drawer => self.settings.save(),
            "site-shields" if from_drawer => {
                let on = v.get("value").and_then(Value::as_bool).unwrap_or(true);
                self.trust_site(self.active, if on { "no" } else { "always" });
            }
            "site-trust" if from_drawer => self.trust_site(self.active, &s("value")),
            "site-ads" if from_drawer => self.set_site_ads(v.get("value").and_then(Value::as_bool).unwrap_or(false)),
            "site-scripts" if from_drawer => self.set_site_scripts(v.get("value").and_then(Value::as_bool).unwrap_or(false)),
            "site-forget" if from_drawer => self.set_site_forget(v.get("value").and_then(Value::as_bool).unwrap_or(false)),
            "site-redirects" if from_drawer => self.set_site_redirects(v.get("value").and_then(Value::as_bool).unwrap_or(true)),
            "clear-data" if from_drawer => {
                self.clear_browsing_data();
                if let Some(d) = &self.drawer {
                    let _ = d.evaluate_script("window.toast && toast('History, cookies, cache and site data were cleared.')");
                }
            }
            "engine" if from_drawer => {
                self.change_setting("search", &json!(s("engine")));
            }
            "remove-bookmark" if from_drawer => {
                let u = s("url");
                self.settings.bookmarks.retain(|b| b.url != u);
                self.settings.save();
                self.layout();
                self.last_state.clear();
                self.push_state();
            }
            "open-file" | "show-file" if from_drawer => {
                let p = PathBuf::from(s("path"));
                let Some(d) = self.downloads.iter().find(|d| d.path == p) else { return };
                if s("cmd") == "show-file" && matches!(d.state, "done" | "warning" | "blocked") {
                    limits::spawn_outside(std::process::Command::new("explorer.exe").arg(format!("/select,{}", p.display())));
                } else if s("cmd") == "open-file" && d.state == "done" {
                    limits::spawn_outside(std::process::Command::new("explorer.exe").arg(&p));
                } else if s("cmd") == "open-file" && d.state == "warning" {
                    // The safe answer is the one that stands out.
                    let text = format!("Thoren thinks this file may be harmful.\n{}", d.note);
                    self.open_anyway = Some(p);
                    self.ask_bar("Open this file?", &text, &[("close", "Keep it closed"), ("dl-open-anyway", "Open anyway")]);
                }
            }
            "delete-file" if from_drawer => {
                let p = PathBuf::from(s("path"));
                // Only files Thoren stopped or warned about, from this session's own list.
                if self.downloads.iter().any(|d| d.path == p && matches!(d.state, "blocked" | "warning")) && (std::fs::remove_file(&p).is_ok() || !p.exists()) {
                    self.downloads.retain(|d| d.path != p);
                    self.save_downloads();
                    self.push_state();
                }
            }
            "pause-download" | "resume-download" if from_drawer => {
                let (p, hold) = (PathBuf::from(s("path")), s("cmd") == "pause-download");
                self.gx.downloads.hold(&p, hold);
                if let Some(d) = self.downloads.iter_mut().find(|d| d.path == p && d.state == "downloading") {
                    d.progress.paused = hold;
                    d.progress.speed = 0.0;
                }
                self.push_state();
            }
            "cancel-download" if from_drawer => {
                let p = PathBuf::from(s("path"));
                if self.gx.downloads.cancel(&p) {
                    self.nav.claimed.lock().unwrap().remove(&p);
                    self.downloads.retain(|d| d.path != p || d.state != "downloading");
                    self.parting.retain(|t| self.gx.downloads.busy(t.id));
                    self.save_downloads();
                    self.push_state();
                }
            }
            // Takes it off the list. The file stays.
            "remove-download" if from_drawer => {
                let p = PathBuf::from(s("path"));
                self.downloads.retain(|d| d.path != p || matches!(d.state, "downloading" | "scanning"));
                self.save_downloads();
                self.push_state();
            }
            "clear-downloads" if from_drawer => {
                self.downloads.retain(|d| matches!(d.state, "downloading" | "scanning"));
                self.save_downloads();
                self.push_state();
            }
            "zoom" => self.set_zoom(f("delta")),
            "peek" if !from_drawer => self.pointer_over(false, v.get("on").and_then(Value::as_bool).unwrap_or(false)),
            "focus-leave" if !from_drawer => self.set_focus_mode(false),
            "win-name" if !from_drawer => self.ask_window_name(),
            "power" => {
                let x = self.hang_x(self.button_right(f("right")), popups::MENU_WIDTH);
                let y = self.hang();
                self.power_menu(x, y);
            }
            "passwords" => {
                if self.button_opens("passwords") {
                    let x = self.hang_x(self.button_right(f("right")), popups::MENU_WIDTH);
                    let y = self.hang();
                    self.password_menu(x, y);
                    self.opened("passwords");
                }
            }
            "tabsearch" => {
                if self.button_opens("tabsearch") {
                    self.tab_search();
                }
            }
            _ => {}
        }
    }

    fn on_overlay(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        if cfg!(debug_assertions) {
            eprintln!("overlay: {msg}");
        }
        if self.kid_refused(&s("cmd")) {
            return;
        }
        match s("cmd").as_str() {
            "ready" => {
                self.overlay_ready = true;
                if let Some(js) = self.overlay_pending.take() {
                    if let Some(o) = &self.overlay {
                        let _ = o.evaluate_script(&js);
                        if !matches!(self.mode, Mode::Suggest | Mode::Tip | Mode::Notice | Mode::LinkTip) {
                            let _ = o.focus();
                        }
                    }
                }
            }
            "suggest-pick" => self.suggestion_clicked(v.get("i").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize, b("newtab")),
            "menu" if b("keep") => self.side_menu_tick(&s("act"), &s("arg")),
            "menu" => self.menu_action(&s("act"), &s("arg")),
            "menu-size" => self.resize_menu(v.get("h").and_then(Value::as_f64).unwrap_or(0.0)),
            "tab-volume" => self.set_tab_volume(v.get("id").and_then(Value::as_u64).unwrap_or(0) as u32, v.get("value").and_then(Value::as_u64).unwrap_or(100).min(100) as u8),
            "menu-zoom" => {
                self.set_zoom(v.get("delta").and_then(Value::as_f64).unwrap_or(0.0));
                let zoom = self.active_tab().map(|t| (t.zoom * 100.0).round()).unwrap_or(100.0);
                if let Some(o) = &self.overlay {
                    let _ = o.evaluate_script(&format!("window.setZoom && setZoom({zoom})"));
                }
            }
            "close" if v.get("splash").is_none_or(|n| n.as_u64() == Some(self.gx.splash)) => {
                if self.mode == Mode::Find {
                    if let Some(t) = self.active_tab() {
                        let _ = t.view.evaluate_script("window.getSelection().removeAllRanges()");
                    }
                }
                self.pw_offer = None;
                self.translate_offer = None;
                self.hide_overlay(true);
            }
            "find" => self.run_find(&s("text"), b("back"), b("fresh"), b("case")),
            "pw-save" | "pw-never" if self.mode == Mode::Notice => self.password_answer(&s("cmd")),
            "pw-trust" if self.mode == Mode::Notice => self.password_trust(),
            "dl-allow" | "dl-trust" | "dl-block" if self.mode == Mode::Notice => self.download_answer(&s("cmd"), b("check")),
            "pop-once" | "pop-trust" if self.mode == Mode::Notice => self.popup_answer(&s("cmd")),
            "ext-store-add" | "ext-store-settings" if self.mode == Mode::Notice => self.store_answer(&s("cmd")),
            "ext-add-yes" | "ext-add-no" | "ext-rm-yes" | "ext-rm-no" if self.mode == Mode::Notice => self.ext_answer(&s("cmd")),
            "cap-raise" | "cap-keep" if self.mode == Mode::Notice => self.cap_answer(&s("cmd"), b("check")),
            "layout-keep" | "layout-drop" | "layout-apply-close" | "layout-drop-close" if self.mode == Mode::Notice => self.layout_answer(&s("cmd")),
            "ocr-again" if self.mode == Mode::Notice => self.start_ocr(),
            "ocr-pick" if self.mode == Mode::Ocr => self.ocr_pick(&v),
            "ocr-mode" if self.mode == Mode::Ocr => {
                self.ocr_now = s("mode");
                self.change_setting("ocr_mode", &json!(s("mode")));
                self.settings.save();
            }
            "ocr-copy" | "ocr-search" | "ocr-link" | "ocr-translate" | "ocr-again" | "ocr-qr" | "ocr-lang" | "ocr-lens" if self.mode == Mode::Ocr => self.ocr_command(&s("cmd"), &v),
            // "qr-copy" is the first button of a QR code's card, "qr-copy-1" the second.
            c if c.starts_with("qr-copy") && self.mode == Mode::Notice => {
                let which = c["qr-copy".len()..].trim_start_matches('-').parse::<usize>().unwrap_or(0);
                if let Some(text) = self.qr_copies.get(which) {
                    pagemenu::set_clipboard(text);
                }
                self.hide_overlay(true);
            }
            "tr-yes" | "tr-always" | "tr-no" if self.mode == Mode::Notice => self.translate_answer(&s("cmd")),
            "site-yes" | "site-no" if self.mode == Mode::Notice => self.site_answer(&s("cmd")),
            "forget-yes" | "forget-no" if self.mode == Mode::Notice => self.forget_answer(&s("cmd")),
            "default-yes" | "default-never" if self.mode == Mode::Notice => self.main_browser_answer(&s("cmd")),
            "link-done" => self.end_link_tip(),
            "dl-open-now" | "dl-folder-now" if self.mode == Mode::Notice && self.dl_ready.is_some() => {
                if let Some(p) = self.dl_ready.take() {
                    self.hide_overlay(true);
                    if self.downloads.iter().any(|d| d.path == p && d.state == "done") {
                        if s("cmd") == "dl-folder-now" {
                            limits::spawn_outside(std::process::Command::new("explorer.exe").arg(format!("/select,{}", p.display())));
                        } else {
                            limits::spawn_outside(std::process::Command::new("explorer.exe").arg(&p));
                        }
                    }
                }
            }
            "crash-restore" if self.mode == Mode::Notice && self.crash_offer == 2 => {
                self.crash_offer = 0;
                self.hide_overlay(true);
                self.restore_after_crash();
            }
            "media-allow" | "media-block" if self.mode == Mode::Notice && self.media_ask.is_some() => self.media_answer(s("cmd") == "media-allow", &v),
            "notice-done" if self.mode == Mode::Notice => self.hide_overlay(false),
            "dl-open-anyway" if self.mode == Mode::Notice => {
                self.hide_overlay(true);
                if let Some(p) = self.open_anyway.take() {
                    limits::spawn_outside(std::process::Command::new("explorer.exe").arg(&p));
                }
            }
            "ask-height" => self.fit_notice(v.get("h").and_then(Value::as_f64).unwrap_or(0.0)),
            "update-now" | "update-notes" | "update-auto" if self.mode == Mode::Notice => self.update_command(&s("cmd"), b("value")),
            "safety-height" => self.fit_safety(v.get("h").and_then(Value::as_f64).unwrap_or(0.0)),
            "devtools-ok" => self.accept_devtools(v.get("never").and_then(Value::as_bool).unwrap_or(false)),
            "close-newtab" => self.close_to_new_tab(),
            "close-ok" => self.close_confirmed(v.get("never").and_then(Value::as_bool).unwrap_or(false)),
            "safety-deep" => self.deep_scan(None),
            "site-shields" | "site-clear" => self.site_command(&s("cmd")),
            "safety-open" => self.open_checked(v.get("private").and_then(Value::as_bool).unwrap_or(false)),
            "tab-pick" if self.mode == Mode::TabSearch => self.tab_search_pick(&v),
            "prompt-ok" => {
                let (orig, title, url) = (s("orig"), s("title"), s("url"));
                if orig == "window:" {
                    self.hide_overlay(true);
                    self.set_window_name(&title);
                    return;
                }
                if let Some(group) = orig.strip_prefix("group:").and_then(|g| g.parse().ok()) {
                    self.hide_overlay(true);
                    self.rename_group(group, &title);
                    return;
                }
                let url = if store::is_web_url(&url) { url } else if url.contains('.') && !url.contains(' ') { format!("https://{url}") } else { orig.clone() };
                if let Some(bm) = self.settings.bookmarks.iter_mut().find(|x| x.url == orig) {
                    bm.title = if title.trim().is_empty() { url.clone() } else { title.trim().chars().take(120).collect() };
                    bm.url = url;
                }
                self.settings.save();
                self.last_state.clear();
                self.push_state();
                self.hide_overlay(true);
            }
            _ => {}
        }
    }

    /// Messages from web pages. Ordinary sites may only ask for keyboard shortcuts; our own
    /// pages (new tab, settings, warnings) may do more.
    fn on_content(&mut self, id: u32, page: &str, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let cmd = s("cmd");
        let internal = |name: &str| page.starts_with(&format!("https://thoren.{name}/")) || page.starts_with(&format!("thoren://{name}/"));
        if internal("profiles") {
            // Only the screen's own buttons. The helpers in every tab also report what is in focus and
            // typed, and drawing the screen again for those emptied the box being typed in.
            if lobby::PAGE_CMDS.contains(&cmd.as_str()) {
                self.profiles_command(id, &cmd, msg);
            }
            return;
        }
        if internal("settings") {
            self.settings_command(id, &cmd, &v);
            return;
        }
        match cmd.as_str() {
            "file-show" | "file-open" if internal("player") => self.viewer_file(cmd == "file-open", &s("t")),
            // These may come from any page. Each is checked where it is handled.
            "pw-offer" => self.password_typed(id, page, &v),
            "pw-watch" => self.password_watch(id, page, &v),
            "notify-blocked" => self.notify_blocked(id),
            "pw-user" => self.password_name(id, page, &v),
            "pw-focus" => self.password_suggest(id, page, &v),
            "clarity-ask" if store::is_web_url(page) => self.clarity_for(id),
            "volume-ask" if store::is_web_url(page) => self.volume_for(id),
            "tr-go" if !pages::is_internal(page) => self.translate_words(id, &v),
            "media-ask" if store::is_web_url(page) => self.media_asked(id, &shields::host_of(page), &v),
            "pw-blur" => {
                if self.mode == Mode::Autofill {
                    self.hide_overlay(false);
                }
            }
            "link-check" => self.check_link(id, &v),
            "link-leave" => self.end_link_tip(),
            "page-ready" => self.page_ready(id, page, &v),
            // A click on the page, so the companion's card closes even when the page already had the keyboard.
            "page-press" => self.pal_away(),
            "glance" => self.open_glance(id, &s("url")),
            "scare-check" if store::is_web_url(page) => self.scare_check(id, page, &s("text")),
            // The warning page asks whether to show its report button, and uses it.
            "report-ask" if internal("warning") && self.settings.b("report_offer") => self.tab_script(id, "window.canReport && canReport()"),
            "report-site" if internal("warning") => {
                let u = s("url");
                if store::is_web_url(&u) && self.settings.b("report_offer") {
                    self.open_tab(&protect::report_address(&u), false);
                }
            }
            "block-element" => self.element_blocked(id, page, &v),
            // The Cast button on a video. It only opens the list of TVs.
            "cast-video" if id == self.active => self.open_cast(),
            // Class names and ids on the page, to be answered with what to hide.
            "cosmetic" => self.hide_ads(id, page, &v),
            // Sent by the click-trap remover; it only moves a counter.
            "trap-removed" => {
                if let Some(i) = self.tab_index(id) {
                    self.tabs[i].traps = self.tabs[i].traps.saturating_add(1);
                    self.push_state();
                }
            }
            "history-open" if internal("history") => {
                let u = s("url");
                if store::is_web_url(&u) {
                    if v.get("newtab").and_then(Value::as_bool).unwrap_or(false) {
                        self.open_tab_ex(&u, false, false, false);
                    } else {
                        self.navigate_active(&u);
                    }
                }
            }
            "history-remove" if internal("history") => history::remove(&s("url"), v.get("time").and_then(Value::as_u64).unwrap_or(0)),
            "history-clear" if internal("history") => history::clear(),
            "tasks-ask" if internal("tasks") => self.request_frames(),
            "tasks-close" if internal("tasks") => {
                let target = v.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                if target != id && self.tab_index(target).is_some() {
                    self.close_tab(target);
                }
            }
            "proceed" if (internal("warning") || internal("insecure")) && !family::window_is_kid() => {
                let u = s("url");
                if !store::is_web_url(&u) {
                    return;
                }
                let host = shields::host_of(&u);
                if internal("warning") {
                    // A tunnel address is allowed by itself and for as long as the user chose (days: 0 is for good).
                    if store::tunnel_service(&host).is_some() {
                        match v.get("days").and_then(Value::as_i64) {
                            Some(d) if d >= 0 => store::allow_tunnel(&host, d as u64),
                            _ => {}
                        }
                    }
                    self.nav.allowed.write().unwrap().insert(host.clone());
                    thoren_core::log::write(format!("Thoren Browser: opened {host} after a warning"));
                } else {
                    self.nav.http_ok.write().unwrap().insert(host);
                }
                self.load_in(id, &u);
            }
            "goback" if internal("warning") || internal("insecure") => {
                if let Some(i) = self.tab_index(id) {
                    let t = &self.tabs[i];
                    let fresh = v.get("fresh").and_then(Value::as_bool).unwrap_or(false);
                    if !fresh && t.view.can_go_back().unwrap_or(false) {
                        let _ = t.view.go_back();
                    } else {
                        self.load_in(id, if t.private { NEWTAB_PRIVATE } else { NEWTAB });
                    }
                }
            }
            "navigate" if internal("newtab") => self.navigate_active(&s("text")),
            "kid-game" if internal("newtab") || internal("kidstop") => self.open_game(&s("game")),
            // The profiles page asks for the family password before anything can be changed.
            "kid-adult" if internal("kidstop") => self.manage_profiles(),
            "open" if internal("newtab") => {
                let u = s("url");
                if store::is_web_url(&u) {
                    self.open_tab(&u, false);
                }
            }
            "nt-suggest" if internal("newtab") => {
                let seq = v.get("seq").and_then(Value::as_u64).unwrap_or(0);
                self.newtab_suggest(id, &s("text"), seq);
            }
            "nt-suggest-end" if internal("newtab") => self.forget_sources(),
            "voice" if internal("newtab") => self.voice_typing(Some(id)),
            "sc-save" if internal("newtab") => {
                if self.settings.save_shortcut(&s("orig"), &s("title"), &s("url")) {
                    self.lists_changed();
                }
            }
            "sc-remove" if internal("newtab") => {
                self.settings.remove_shortcut(&s("url"));
                self.lists_changed();
            }
            "sc-move" if internal("newtab") => {
                let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
                self.settings.move_shortcut(n("from"), n("to"));
                self.lists_changed();
            }
            "recent-remove" if internal("newtab") => {
                let u = s("url");
                self.recent.retain(|b| b.url != u);
                store::save_recent(&self.recent);
                self.lists_changed();
            }
            // The "Customize" panel on the new tab page may only change how that page looks.
            "tor-install" if internal("newtab") && tor::is_window() => tor::install(self.tor_notify()),
            "tor-retry" if internal("newtab") && tor::is_window() => tor::retry(self.tor_notify()),
            // Customize on the new tab page picks layouts and themes the way Settings does.
            "layout-apply" if internal("newtab") && self.kid_shown().is_null() => self.apply_layout(v["name"].as_str().unwrap_or("")),
            "theme-use" if internal("newtab") && self.kid_shown().is_null() => self.use_theme(v["name"].as_str().unwrap_or("")),
            "glass-live" if internal("newtab") && self.kid_shown().is_null() => self.glass_live(&s("key"), &v["value"]),
            "glass-done" if internal("newtab") => {
                self.settings.save();
                self.push_state();
            }
            "nt-set" if internal("newtab") => {
                let key = s("key");
                let gaming = key == "gx_background" && self.gaming_on();
                let widget = matches!(key.as_str(), "newtab_widgets" | "widgets" | "weather_place" | "weather_unit" | "news_sources" | "weather_country" | "holiday_country" | "weather_region" | "my_days");
                if gaming || widget || matches!(key.as_str(), "newtab_sites" | "newtab_clock" | "newtab_stats" | "newtab_companion" | "companion_overlay" | "newtab_background" | "newtab_dim" | "wallpaper_fps" | "home_layout" | "glass" | "glass_level" | "glass_tint" | "glass_blur" | "glass_scene" | "glass_solid_away" | "side_style" | "side_on" | "gx_autohide") {
                    if let Some(val) = v.get("value") {
                        self.change_setting(&key, val);
                        self.lists_changed();
                        if widget {
                            self.refresh_widgets();
                        }
                    }
                }
            }
            "companion-save" if internal("newtab") && self.kid_shown().is_null() => {
                store::save_companion(&s("data"));
            }
            "bg-choose" if internal("newtab") => self.choose_wallpaper(),
            "widgets" if internal("newtab") => self.refresh_widgets(),
            "place-search" if internal("newtab") => self.search_places(&s("text")),
            "drawer" if internal("newtab") => {
                let n = s("name");
                if n == "settings" {
                    self.open_settings("");
                } else if n == "arcade" {
                    self.open_arcade();
                } else {
                    self.set_drawer(Some(n));
                }
            }
            _ => {}
        }
    }

    fn on_event(&mut self, ev: Ev) {
        match ev {
            Ev::Chrome(m) => self.on_chrome(&m, false),
            Ev::Drawer(m) => self.on_chrome(&m, true),
            Ev::Overlay(m) => self.on_overlay(&m),
            Ev::Pal(m) => self.on_pal(&m),
            Ev::PdfSaved(name, ok) => self.pdf_saved(&name, ok),
            Ev::AppBlocked(kind) => {
                thoren_core::log::write(format!("Thoren Browser: stopped a page from opening a {kind} link"));
                self.ask_bar("Blocked a risky link", &format!("This page tried to open a Windows \"{kind}\" link. Attack pages use these, so Thoren stopped it."), &[("forget-no", "OK")]);
            }
            Ev::Side(m) => self.on_side(&m),
            Ev::Column(m) => self.on_column(&m),
            Ev::Frames(list) => {
                self.gx.frames = list;
                self.card_memory();
                self.push_side();
                self.push_tasks();
            }
            Ev::Cast(msg) => self.on_cast(&msg),
            Ev::CastEngine(msg) => self.on_cast_engine(&msg),
            Ev::CastNews(news) => self.cast_news(news),
            Ev::ClickedAway => {
                self.dismiss_menu();
                self.raise_pal();
                self.pal_away();
            }
            Ev::PageFocused(id) => {
                // A click on the page around a glance puts the glance away.
                if self.glance_shown().is_some_and(|(_, behind)| behind == id) {
                    self.close_glance();
                }
                self.split_focused(id);
                if id == self.active {
                    self.hide_suggestions();
                }
                self.page_focused(id);
                self.raise_pal();
                self.pal_away();
            }
            Ev::Cleaned(ok) => self.cleaned(ok),
            Ev::CacheSize(bytes) => self.cache_size(bytes),
            Ev::Content(id, page, m) => self.on_content(id, &page, &m),
            Ev::Title(id, title) => {
                if let Some(i) = self.tab_index(id) {
                    self.tabs[i].title = title;
                    // The title often arrives after the page was noted as visited.
                    self.note_visit(i);
                    self.push_state();
                } else {
                    self.side_app_titled(id, title);
                }
            }
            Ev::Loading(id, loading) => {
                self.side_app_changed(id);
                if let Some(i) = self.tab_index(id) {
                    let t = &mut self.tabs[i];
                    t.loading = loading;
                    if loading {
                        if self.picking == Some(id) {
                            self.picking = None;
                        }
                        t.stats.blocked.store(0, Ordering::Relaxed);
                        t.stats.blocked_hosts.write().unwrap().clear();
                        (t.redirects, t.traps) = (0, 0);
                        t.redirect.clear();
                    }
                    self.refresh_tab(i);
                    if !loading {
                        self.tighten(i);
                        self.note_visit(i);
                        self.new_site_check(id);
                        if id == self.active {
                            self.pal_tell();
                        }
                        self.pal_page_loaded(id);
                    }
                    self.push_state();
                }
            }
            Ev::Load(id, url) => self.load_in(id, &url),
            Ev::NewVersion(release) => self.found_update(release),
            Ev::UpdateAnswer(answer) => self.update_answer(answer),
            Ev::UpdateFetched(result) => self.update_fetched(result),
            Ev::Idle(id, typed) => self.tab_idle(id, typed),
            Ev::Home(id, m) => self.on_content(id, NEWTAB, &m),
            Ev::LeaveHome(id, url) => self.leave_home(id, &url),
            Ev::NoCertificate => self.no_certificate(),
            Ev::SearchIdeas(id, seq, items) => self.search_ideas(id, seq, items),
            Ev::Warn(id, url, reason, level) => {
                thoren_core::log::write(format!("Thoren Browser: warned before opening {}", shields::host_of(&url)));
                if self.tab_index(id).is_some_and(|i| !self.tabs[i].private) {
                    protect::note("Dangerous or suspicious site stopped", &shields::host_of(&url));
                }
                self.load_in(id, &pages::warning_url(&url, &reason, level));
            }
            Ev::Insecure(id, http) => self.load_in(id, &pages::insecure_url(&http)),
            Ev::PageOpened(from, u, background) => {
                // As private as the tab that asked for it, which is not always the one in front.
                let private = self.tab_index(from).map(|i| self.tabs[i].private).unwrap_or_else(|| self.side_app(from).is_none());
                self.open_tab_from(&u, private, false, !background, Some(from));
            }
            Ev::Shown(id) => {
                if let Some(i) = self.tab_index(id) {
                    self.refresh_tab(i);
                    self.push_state();
                }
            }
            Ev::Zoomed(id, factor) => {
                if let Some(i) = self.tab_index(id) {
                    self.tabs[i].zoom = factor;
                    self.push_state();
                }
            }
            Ev::PageFullscreen(id, on) => self.page_fullscreen(id, on),
            Ev::EngineDied => self.engine_died(),
            Ev::RedirectBlocked(id, url) => self.redirect_blocked(id, url),
            // A page may close its own tab, never the whole browser.
            Ev::PageClose(id) => {
                if self.side_app(id).is_some() {
                    self.unload_app(id);
                } else if self.tabs.len() > 1 {
                    self.close_tab(id);
                }
            }
            Ev::DownloadHeld(tab, url, refused) => self.download_held(tab, url, refused),
            Ev::OpenFile(tab, paths) if !family::window_is_kid() => self.open_media(tab, paths),
            Ev::OpenFile(..) => {}
            Ev::OcrShot(tab, png) => self.ocr_shot(tab, png),
            Ev::OcrDone(version, result) => self.ocr_done(version, result),
            Ev::OcrTranslated(version, result) => self.ocr_translated(version, result),
            Ev::OcrLens(version, result) => self.ocr_lens_ready(version, result),
            Ev::OcrPaste(tab) => self.ocr_paste(tab),
            Ev::NavList(tab, back, left, history) => self.show_nav_list(tab, back, left, &history),
            Ev::OcrRect(_, answer) => self.ocr_rect(&answer),
            Ev::CastVideo(device, answer) => self.cast_video(&device, &answer),
            Ev::TabIcon(site, bytes) => {
                self.keep_tile_icon(&site, &bytes);
                let mut icons = self.assets.tab_icons.write().unwrap();
                if icons.len() >= icons::TAB_ICONS_KEPT {
                    icons.clear();
                }
                icons.insert(icons::key(&site), bytes);
                drop(icons);
                self.last_state.clear();
                self.push_state();
            }
            Ev::DownloadStopped(url, path, why) => {
                let file = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                protect::note("Harmful download blocked", &file);
                self.downloads.insert(0, Download { url, path, state: "blocked", note: why.to_string(), progress: Progress::default(), started_at: None });
                self.downloads.truncate(500);
                self.save_downloads();
                if self.drawer_open.as_deref() != Some("downloads") && !self.fullscreen {
                    self.set_drawer(Some("downloads".into()));
                }
                self.push_state();
            }
            Ev::DownloadStarted(url, path) => {
                self.downloads.retain(|d| d.path != path || d.state == "scanning");
                self.downloads.insert(0, Download { url: url.clone(), path, state: "downloading", note: String::new(), progress: Progress::default(), started_at: Some(Instant::now()) });
                self.drop_replaced(&url, true);
                self.downloads.truncate(500);
                self.save_downloads();
                if self.drawer_open.is_none() && !self.fullscreen {
                    self.set_drawer(Some("downloads".into()));
                }
                self.push_state();
            }
            Ev::Scanned(was, now, state, why) => {
                let was_path = now.clone();
                if let Some(d) = self.downloads.iter_mut().find(|d| d.path == was && d.state == "scanning") {
                    d.path = now;
                    d.state = state;
                    d.note = why;
                }
                self.save_downloads();
                if state == "blocked" {
                    let file = was_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    protect::note("Harmful download blocked", &file);
                }
                if state != "done" && self.drawer_open.as_deref() != Some("downloads") && !self.fullscreen {
                    self.set_drawer(Some("downloads".into()));
                } else if state == "done" {
                    self.download_ready_notice(&self.downloads.iter().find(|d| d.state == "done" && d.path == was_path).map(|d| d.path.clone()));
                }
                self.push_state();
            }           Ev::Shortcut(name) => self.handle_key(name),
            Ev::SiteIcon(url, bytes) => self.icon_arrived(&url, &bytes),
            Ev::Leaks(tab, found) => self.leaks_arrived(tab, found),
            Ev::Permissions(tab, list) => self.tab_script(tab, &format!("if(location.hostname==='thoren.settings'){{window.permList && permList({list})}}")),
            Ev::DomainAge(domain, age) => self.domain_age_arrived(domain, age),
            Ev::AiPage(words, count) => self.ai_page_read(&words, count),
            Ev::AiWeb(question, found) => self.ai_web_done(&question, found),
            Ev::AiWords(req, words) => self.ai_words(req, &words),
            Ev::AiStream(req, piece) => self.ai_piece(req, piece),
            Ev::AiModels(models) => self.ai_models(models),
            Ev::AiAct(req, name, inputs, reply) => self.ai_act(req, &name, &inputs, reply),
            Ev::AiDid(req, what) => self.ai_did(req, &what),
            Ev::AiEngine(step) => self.ai_engine_news(step),
            Ev::AiRemoved(gone, failed) => self.ai_removed(gone, failed),
            Ev::AiPull(model, step) => self.ai_pulled(&model, step),
            Ev::PageSize(tab, size) => self.page_size_read(tab, &size),
            Ev::Torn(id, to) => self.torn_off(id, to),
            Ev::Spare(line) => self.show_spare(&line),
            Ev::PopOut(id, what) => self.popped_out(id, &what),
            Ev::LobbyHello(tab, yes) => {
                self.lobby_session.hello_ok = yes && family::Family::load(&store::root_dir()).hello;
                let said = (!self.lobby_session.hello_ok).then(|| "Windows Hello did not say yes.".to_string());
                self.show_profiles(tab, said);
            }
            Ev::PageMenu(id, action, arg) => self.page_menu(id, action, &arg),
            Ev::DeepScan(address, results) => self.deep_scanned(&address, &results),
            Ev::PageCode(id, url, html) => self.page_code(id, &url, html),
            Ev::SiteDrop(id, at, taken) => self.site_dropped(id, at, taken),
            Ev::MaxHover(on) => self.strip_script(&format!("window.maxHover && maxHover({on})")),
            Ev::MaxClick => self.on_chrome(r#"{"cmd":"maximize"}"#, false),
            Ev::Extensions(tab, list) => {
                self.extensions_arrived(tab, &list);
                if tab != 0 {
                    self.tab_script(tab, &format!("window.extList && extList({list})"));
                }
            }
            Ev::ExtPop(msg) => self.on_ext_pop(&msg),
            Ev::Tor => {
                self.last_state.clear();
                self.push_state();
                // The new tab page shows the progress.
                for t in self.tabs.iter().filter(|t| t.url.starts_with(NEWTAB)) {
                    let _ = t.view.evaluate_script("window.__refresh && __refresh()");
                }
            }
            Ev::ExtensionFile(tab, file) => self.extension_file_ready(tab, file),
            Ev::StoreInstall(tab, store, extension) => self.extension_from_store(tab, store, extension),
            Ev::Weather(key, value) => self.weather_arrived(key, value),
            Ev::News(key, value) => self.news_arrived(key, value),
            Ev::Places(found) => self.places_arrived(found),
            Ev::Hello(what, heard) => self.hello_answered(what, heard),
            Ev::Holidays(key, value) => self.holidays_arrived(key, value),
            Ev::Typed(kind) => self.typed(kind),
            Ev::Script(tab, js) => self.tab_script(tab, &js),
            Ev::MediaDevices(tab, id, host, mics, cams) => self.media_devices(tab, id, host, mics, cams),
            Ev::Dropped(tab, x) => self.tab_dropped(tab, x),
            // Another profile takes this window's place. A download or a cast keeps it open.
            Ev::Leave => {
                if !self.casting() && !self.downloads.iter().any(|d| d.state == "downloading") {
                    self.quit();
                }
            }
            Ev::KidBlocked(tab, url, why) => self.kid_blocked(tab, &url, why),
            Ev::Adopt(tab, before, group) => self.adopt(&tab, before, group),
            Ev::Hover(over) => self.tab_hover(over),
            Ev::Screenshot(path, ok) => {
                let state = if ok { "done" } else { "failed" };
                self.downloads.insert(0, Download { url: String::new(), path, state, note: String::new(), progress: Progress::default(), started_at: None });
                self.save_downloads();
                if self.drawer_open.is_none() && !self.fullscreen {
                    self.set_drawer(Some("downloads".into()));
                }
                self.push_state();
            }
            Ev::FindCount(n) => {
                self.find_count = n;
                if let Some(o) = &self.overlay {
                    let _ = o.evaluate_script(&format!("window.setCount && setCount({n})"));
                }
            }
        }
    }

    fn refresh_tab(&mut self, i: usize) {
        let from_home = self.from_home.contains(&self.tabs[i].id);
        let t = &mut self.tabs[i];
        let was_own = own_page(&t.url);
        if let Some(u) = t.view.url() {
            t.url = u;
        }
        // A web store page for an extension: offer to add it here.
        if t.url.contains("chromewebstore.google.com") || t.url.contains("chrome.google.com/webstore") || t.url.contains("microsoftedge.microsoft.com/addons") || !self.ext_seen.is_empty() {
            let (id, url) = (t.id, t.url.clone());
            self.offer_store_extension(id, &url);
        }
        let t = &mut self.tabs[i];
        t.can_back = t.view.can_go_back().unwrap_or(false) || from_home;
        t.can_fwd = t.view.can_go_forward().unwrap_or(false);
        let id = self.tabs[i].id;
        self.see_through_tab(id);
        let t = &mut self.tabs[i];
        // The tab went from Settings or History to a website, or back: the zoom follows.
        if own_page(&t.url) != was_own {
            let zoom = self.page_zoom(&self.tabs[i].url);
            self.zoom_tab(i, zoom);
        }
    }

    /// Animated backgrounds stop while another program is in front (Alt+Tab) or the window is
    /// minimised. Asked of Windows, because focus events also fire when focus moves inside us.
    fn watch_foreground(&mut self) {
        let awake = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } == hwnd_of(&self.window);
        if awake == self.awake {
            return;
        }
        self.awake = awake;
        if !awake {
            self.dismiss_menu();
            self.end_suggestions();
        }
        for t in self.tabs.iter().filter(|t| t.url.starts_with("https://thoren.newtab/")) {
            let _ = t.view.evaluate_script(&format!("window.__awake && __awake({awake})"));
        }
        self.push_state();
    }

    /// Turns the AI off once its panel has been closed for five minutes.
    fn ai_auto_off(&mut self) {
        let mut wait = Duration::from_secs(5 * 60);
        #[cfg(debug_assertions)]
        if let Some(secs) = std::env::var("THOREN_AI_OFF_SECS").ok().and_then(|s| s.parse().ok()) {
            wait = Duration::from_secs(secs);
        }
        let open = self.drawer_open.as_deref() == Some("ai");
        if open || (self.ai_left.is_some() && (ollama::busy() || self.ai.fetching())) {
            self.ai_left = Some(Instant::now());
        } else if self.ai_left.is_some_and(|t| t.elapsed() >= wait) {
            self.ai_left = None;
            if self.settings.b("thoren_ai") {
                self.change_setting("thoren_ai", &json!(false));
                self.refresh_pages();
            }
        }
    }

    /// A page that stops short of its area, or sits off to one side, is put back. Whatever moved it
    /// (a window that changed size while hidden, a view that missed a message), this notices.
    fn heal_layout(&mut self) {
        if self.window.is_minimized() || self.drawer_anim.is_some() || self.modes.slide.is_some() || self.modes.col_slide.is_some() || self.gx.side_anim.is_some() || self.gx.slide.is_some() {
            self.heal_misses = 0;
            return;
        }
        let (w, h) = self.size();
        if w < 2.0 || h < 2.0 {
            return;
        }
        let scale = self.window.scale_factor();
        let off = self.active_tab().and_then(|t| {
            let (now, want) = (t.view.bounds()?, self.page_rect(t.id));
            let (a, b) = (now.size.to_physical::<f64>(scale), want.size.to_physical::<f64>(scale));
            let (p, q) = (now.position.to_physical::<f64>(scale), want.position.to_physical::<f64>(scale));
            Some((a.width - b.width).abs().max((a.height - b.height).abs()).max((p.x - q.x).abs()).max((p.y - q.y).abs()))
        });
        // The toolbar too: a strip that has lost its width cannot be clicked.
        let chrome_off = self.chrome.bounds().ok().map(|now| {
            let (e, top) = (self.edge(), self.top_h());
            let (y, tall) = if self.clipped.get().is_some() { (0.0, h - 2.0 * e) } else { self.focus_bar().unwrap_or((0.0, top)) };
            let want = rect(e, e + y, w - 2.0 * e, tall);
            let (a, b) = (now.size.to_physical::<f64>(scale), want.size.to_physical::<f64>(scale));
            let (p, q) = (now.position.to_physical::<f64>(scale), want.position.to_physical::<f64>(scale));
            (a.width - b.width).abs().max((a.height - b.height).abs()).max((p.x - q.x).abs()).max((p.y - q.y).abs())
        });
        let off = match (off, chrome_off) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        match off {
            Some(d) if d > 3.0 => {
                self.heal_misses += 1;
                if self.heal_misses >= 2 {
                    self.heal_misses = 0;
                    thoren_core::log::write(format!("Thoren Browser: the page was {d:.0} px out of place; put back"));
                    self.layout();
                    self.refit_overlay();
                }
            }
            _ => self.heal_misses = 0,
        }
    }

    /// The engine behind every page stopped. Nothing in the window can answer, so Thoren starts
    /// again with the tabs back. Not within seconds of starting, so it can never go round for ever.
    fn engine_died(&mut self) {
        if self.engine_restarting || self.started.elapsed() < Duration::from_secs(20) {
            return;
        }
        self.engine_restarting = true;
        thoren_core::log::write("Thoren Browser: the page engine stopped; starting again with the tabs back");
        self.save_session(true);
        if let Ok(exe) = std::env::current_exe() {
            let mut again = std::process::Command::new(exe);
            again.arg("--restore").arg(format!("--after={}", std::process::id()));
            // A Tor window comes back as a Tor window, never as a plain one.
            if tor::is_window() {
                again.arg("--tor-window");
            }
            if again.spawn().is_ok() {
                std::process::exit(0);
            }
        }
    }

    fn tick(&mut self) {
        // The early window goes if the drag ended some other way.
        if self.spare.is_some() && self.ghost.is_none() {
            self.spare = None;
        }
        self.heal_layout();
        self.release_side();
        self.ai_auto_off();
        self.offer_main_browser();
        self.ai_reminders();
        self.kid_tick();
        self.watch_foreground();
        // A model takes memory and the graphics card: it is not kept while nobody is chatting.
        if !self.awake || self.window.is_minimized() || self.gx.game.is_some() {
            ollama::hurry(Duration::from_secs(20));
        }
        self.watch_power(false);
        self.pal_idle();
        self.check_stalled_downloads();
        if let Some(i) = self.tab_index(self.active) {
            self.refresh_tab(i);
            // Sites like YouTube change the address without loading a new page.
            self.note_visit(i);
        }
        self.save_session(false);
        self.gaming_tick();
        self.watch_audio();
        self.update_presence();
        self.save_blocked_total();
        self.offer_crash_restore();
        self.save_memory();
        // The menus and suggestions are made ready shortly after start, so they open at once. The side
        // panel is made when it is first opened: most visits never open it, and it costs memory.
        if !self.prewarmed && self.started.elapsed() > Duration::from_millis(1200) {
            self.prewarmed = true;
            self.ensure_overlay();
        }
        let title = match self.active_tab() {
            _ if !self.modes.name.is_empty() => format!("{} - Thoren Browser", self.modes.name),
            Some(t) if !t.title.is_empty() && !pages::is_internal(&t.url) => format!("{} - Thoren Browser", t.title),
            _ => "Thoren Browser".to_string(),
        };
        if title != self.last_title {
            self.window.set_title(&title);
            self.last_title = title;
        }
        self.push_state();
    }

    // ------------------------------------------------------------------ state for the pages

    /// Green, yellow or red for the site in front; None on Thoren's own pages or with the dot off.
    fn safety_score(&self, url: &str) -> Option<u8> {
        if !self.settings.b("safety_score") || pages::is_internal(url) || !store::is_web_url(url) {
            return None;
        }
        let mut last = self.verdict_cache.borrow_mut();
        if last.0 != url {
            *last = (url.to_string(), linkcheck::judge(url, "", &self.nav.blocked).level);
        }
        Some(security::score(last.1, url.starts_with("https://") || on_this_pc(url), self.age_of(url)))
    }

    fn state_json(&self) -> Value {
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| {
                let internal = pages::is_internal(&t.url);
                let secure = if internal { "thoren" } else if t.url.starts_with("https://") { "https" } else if on_this_pc(&t.url) { "local" } else { "http" };
                let fallback = if t.url.starts_with(SETTINGS) { "Settings" } else if t.url.starts_with(HISTORY) { "History" } else if t.url.starts_with(ARCADE) { "Arcade" } else if t.url.starts_with(TASKS) { "Task manager" } else if internal { "New tab" } else { "" };
                let title = if t.title.is_empty() || t.title.starts_with("https://thoren.") { if internal { fallback.to_string() } else { shields::host_of(&t.url) } } else { t.title.clone() };
                let display = if t.url.starts_with("https://thoren.warning/") {
                    warning_target(&t.url)
                } else if let Some(link) = own_link(&t.url) {
                    link
                } else if internal {
                    String::new()
                } else {
                    t.url.clone()
                };
                json!({
                    "id": t.id, "title": title, "url": t.url, "host": shields::host_of(&t.url), "display": display, "link": link_of(&t.url),
                    "private": t.private, "loading": t.loading, "secure": secure, "pinned": t.pinned, "group": t.group, "muted": t.muted, "audio": self.audio_ids.contains(&t.id), "internal": internal, "asleep": t.asleep, "split": self.partner_of(t.id).is_some(),
                    "warning": t.url.starts_with("https://thoren.warning/"), "icon": self.tab_icon(&t.url, t.private),
                    "score": (t.id == self.active).then(|| self.safety_score(&t.url)).flatten(),
                })
            })
            .collect();
        let active = self.active_tab();
        let host = active.map(|t| shields::host_of(&t.url)).unwrap_or_default();
        let web_page = active.map(|t| store::is_web_url(&t.url) && !pages::is_internal(&t.url)).unwrap_or(false);
        let blocked_hosts = active.map(|t| t.stats.blocked_hosts.read().unwrap().clone()).unwrap_or_default();
        json!({
            "tabs": tabs,
            "groups": self.groups_json(),
            "active": self.active,
            "canBack": active.map(|t| t.can_back).unwrap_or(false),
            "canFwd": active.map(|t| t.can_fwd).unwrap_or(false),
            "bookmarked": active.map(|t| self.settings.is_bookmarked(&t.url)).unwrap_or(false),
            "zoom": active.map(|t| (t.zoom * 100.0).round()).unwrap_or(100.0),
            "screenHz": screen_hz(&self.window),
            "discordPreview": self.discord_preview(),
            "drawer": self.drawer_open,
            "fullSide": self.full_side(),
            "frame": self.frame_json(),
            "sideRoom": self.side_room(),
            "maximized": self.window.is_maximized(),
            "settings": self.settings.shown_json(),
            "recent": store::list_json(&self.recent),
            "siteIcons": self.newtab_icons(),
            "engineName": self.settings.engine_name(),
            "themeShop": pages::themes_json(),
            "layouts": looks::layouts_json(),
            "wallpaper": wallpaper::version(),
            "awake": self.awake,
            "restartNeeded": self.restart_needed,
            "downloads": self.downloads.iter().map(|d| json!({
                "name": d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| shields::host_of(&d.url)),
                "path": d.path.display().to_string(), "state": d.state, "note": d.note, "host": shields::host_of(&d.url),
                "got": d.progress.got, "total": d.progress.total, "speed": d.progress.speed.round(), "paused": d.progress.paused,
            })).collect::<Vec<_>>(),
            "shields": {
                "host": host, "webPage": web_page, "on": self.shields_up(&host) && self.settings.b("block_ads"), "trust": self.trust_of(&host),
                "noScripts": self.settings.scripts_off.contains(&host), "adsOk": self.settings.ads_ok.contains(&sites::site_of(&host)), "forget": self.settings.forget_sites.contains(&sites::site_of(&host)),
                "blocked": active.map(|t| t.stats.blocked.load(Ordering::Relaxed)).unwrap_or(0),
                "hosts": blocked_hosts,
                "total": self.shared.total_blocked.load(Ordering::Relaxed),
                "allTime": self.blocked_before + self.shared.total_blocked.load(Ordering::Relaxed),
                "listSize": shields::list_size() + filters::rule_count(),
            },
            "engines": store::ENGINES.iter().map(|(id, name, _)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
            "threats": web::threat_count(),
            "privateTab": active.map(|t| t.private).unwrap_or(false),
            "redirects": active.map(|t| t.redirects).unwrap_or(0),
            "traps": active.map(|t| t.traps).unwrap_or(0),
            "logins": active.map(|t| vault::count_for(&t.url)).unwrap_or(0),
            "redirectGuard": active.map(|t| self.shared.guard.guards(&guard::site(&t.url))).unwrap_or(false),
            "version": updates::VERSION,
            "profile": self.profile_shown(),
            "tor": tor::state_json(),
            "downloadSites": self.download_sites_json(),
            "protection": self.protection_json(),
            "battery": self.power.map(|p| json!({"percent": p.percent, "plugged": p.plugged, "minutes": p.minutes, "saving": self.power_saving})),
            "newVersion": self.new_version,
            // The shared screens show Windows-only options only when this is set.
            "win": true,
            "kid": self.kid_shown(),
            "vertical": self.vertical(), "focusMode": self.modes.focus, "glance": self.glance_shown().is_some(), "windowName": self.modes.name, "casting": self.casting(),
            "gaming": self.gaming_on(), "sideOn": self.side_active(), "gxPanel": self.side_panel_open(), "extPins": self.pinned_extensions(),
            "tabCap": self.tab_cap().map(|(cap, _)| cap), "tabFull": !self.room_for_tab(),
        })
    }

    /// Who this window belongs to, for the button on the toolbar.
    fn profile_shown(&self) -> Value {
        let people = profiles::People::load(&store::root_dir());
        let Some(me) = people.get(profiles::current()) else { return Value::Null };
        let picture = if me.picture.is_empty() { String::new() } else { format!("face/{}", me.picture) };
        json!({"name": me.name, "colour": me.colour, "picture": picture})
    }

    fn push_state(&mut self) {
        if !self.ext_asked && self.extensions_on {
            // The toolbar shows the pinned extensions, so the list is read once at the start.
            self.ext_asked = true;
            self.refresh_extensions();
        }
        self.pal_update();
        self.grab_newtab_icons();
        let state = self.state_json().to_string();
        if state == self.last_state {
            return;
        }
        // For the new tab page and settings (fetched from /api/state).
        *self.assets.api.write().unwrap() = state.clone();
        let script = format!("window.__state && __state({state})");
        self.strip_script(&script);
        if self.drawer_open.is_some() {
            if let Some(d) = &self.drawer {
                let _ = d.evaluate_script(&script);
            }
        }
        self.last_state = state;
    }
}

/// Waits for the program that is stopping (the engine died, and a new Thoren starts in its place).
fn wait_for_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, 8000);
            let _ = CloseHandle(h);
        }
    }
}

fn main() {
    if let Some(pid) = std::env::args().find_map(|a| a.strip_prefix("--after=").and_then(|p| p.parse::<u32>().ok())) {
        wait_for_exit(pid);
    }
    // 1 ms timer resolution so animations step every few milliseconds instead of every 15.
    unsafe {
        windows::Win32::Media::timeBeginPeriod(1);
    }
    if switch("--uninstall") {
        uninstall_self();
        return;
    }
    if !store::carry_over() {
        message_box("Your old browser is still open.\n\nClose it, then open Thoren Browser again, so your bookmarks and passwords can move over.");
        return;
    }
    // Who is browsing. The lobby is a window of its own, and then this process is done.
    if !lobby::choose() {
        return;
    }
    // The browser runs with normal rights and cannot read Thoren's protected data folder, so
    // Thoren exports the dangerous-site list to this per-user folder.
    let feed = web::browser_feed_dir();
    thoren_core::paths::set_data_dir_override(Some(feed.clone()));
    let blocked: Vec<String> = std::fs::read_to_string(feed.join("blockedsites.txt")).unwrap_or_default().lines().filter_map(web::clean_host).collect();

    // Before the engine starts, so its processes are born inside the job the CPU limiter caps.
    limits::join_job();

    // A window where every page goes through Tor. Decided first: the engine starts with the proxy.
    if switch("--tor-window") && !family::window_is_kid() {
        tor::set_window();
    }
    tor::sweep_old();
    let mark = windows_host::WindowMark::new(profiles::current());
    // Started for a tab dragged out of another window. One started during the drag waits, hidden, to
    // be told which tab and where.
    let spare = switch("--spare");
    let torn = if spare { None } else { tearoff::receive() };
    let private_window = !family::window_is_kid() && (switch("--private-window") || tor::is_window() || torn.as_ref().is_some_and(|t| t.private));
    let settings = Settings::load();
    let profile = if tor::is_window() { tor::session_dir().join("Profile") } else { store::browser_dir().join("Profile") };
    if mark.first && settings.b("clear_on_exit") && profile.is_dir() && !thoren_core::paths::is_reparse_point(&profile) {
        let _ = std::fs::remove_dir_all(&profile); // in case clearing at exit did not finish
    }

    // Loads the ad-block lists, and in the first window keeps them and the phishing-site list
    // current (with or without the antivirus). The setting is read each time, so turning it off
    // stops the downloads.
    let first = mark.first;
    filters::set_cookie_banners(settings.b("block_cookie_banners"), false);
    std::thread::spawn(move || loop {
        filters::load();
        let update = first && Settings::load().b("update_lists");
        if update {
            filters::refresh_if_stale();
            filters::load();
            thoren_core::blocklist::refresh_if_stale();
        }
        // Try again soon while there are no lists yet (no connection at the first start).
        let wait = if filters::rule_count() == 0 { 60 } else { 3600 };
        std::thread::sleep(std::time::Duration::from_secs(wait));
    });

    BLOCK_POPUPS.store(settings.b("block_popups"), Ordering::Relaxed);
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    if !spare && (settings.b("check_updates") || settings.b("auto_update")) {
        updates::check(proxy.clone());
    }
    let window = WindowBuilder::new()
        .with_title(if tor::is_window() { "Thoren \u{d7} Tor" } else { "Thoren Browser" })
        .with_decorations(false)
        .with_inner_size(tao::dpi::LogicalSize::new(1320.0, 860.0))
        // Fills the screen from the start; a tab torn off keeps a window of its own size.
        .with_maximized(torn.is_none() && !spare)
        .with_visible(!spare)
        .with_min_inner_size(tao::dpi::LogicalSize::new(560.0, 420.0))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .build(&event_loop)
        .expect("window");
    pane::style(hwnd_of(&window), &window_look(&settings));
    if let Some(t) = &torn {
        tearoff::move_to(&window, t.at, Some(t.size));
    }
    // A hidden spare is not yet a window of its own for others to find.
    if !spare {
        tearoff::listen(hwnd_of(&window), private_window, proxy.clone());
    }

    let assets = Arc::new(Assets::new());
    *assets.theme.write().unwrap() = pages::theme_css(settings.s("theme"), settings.s("accent"), settings.b("animations"), settings.n("tab_width")) + &looks::css(&settings) + &pages::glass_css(settings.b("glass"), settings.s("theme"), settings.n("glass_level"));
    security::set_secure_dns(&profile, settings.s("secure_dns"));
    pagemenu::ai_rows(&settings);
    let args = shields::browser_args(&settings);
    let mut ctx = WebContext::new(Some(profile));
    let (br, bg, bb) = pages::theme_bg(settings.s("theme"));
    let (strip, bar) = looks::heights_of(&settings);
    let top = strip + bar + looks::marks_of(&settings);
    let chrome = {
        let (a1, a2) = (assets.clone(), proxy.clone());
        let built = WebViewBuilder::new_with_web_context(&mut ctx)
            .with_url("https://thoren.chrome/")
            .with_bounds(rect(EDGE, EDGE, 1320.0 - 2.0 * EDGE, top))
            .with_custom_protocol("thoren".into(), move |_, req| pages::serve(&req, &a1))
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let _ = a2.send_event(gaming::keys::message(req.body()).map_or_else(|| Ev::Chrome(req.into_body()), Ev::Typed));
            })
            .with_initialization_script(gaming::keys::SCRIPT)
            .with_navigation_handler(|u| pages::is_internal(&u))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_background_color((br, bg, bb, if settings.b("glass") { 0 } else { 255 }))
            .with_https_scheme(true)
            .with_additional_browser_args(args.clone())
            .with_browser_extensions_enabled(settings.b("extensions_on"))
            .with_browser_accelerator_keys(false)
            .with_hotkeys_zoom(false)
            .with_devtools(cfg!(debug_assertions))
            .build_as_child(&window);
        match built {
            Ok(v) => v,
            Err(e) => {
                message_box(&format!(
                    "Thoren Browser needs the Microsoft Edge WebView2 Runtime, which comes with Windows 11 and most Windows 10 PCs.\n\nGet it from Microsoft: https://go.microsoft.com/fwlink/p/?LinkId=2124703\n\n({e})"
                ));
                return;
            }
        }
    };

    windows_host::watch_focus(&chrome.controller(), proxy.clone());
    unreachable::watch_crashes(&chrome.webview(), proxy.clone());

    let shared = shields::Shared::new(settings.b("block_ads"), &settings.shields_off);
    shared.strict.store(settings.s("block_strength") == "strict", Ordering::Relaxed);
    *shared.no_scripts.write().unwrap() = settings.scripts_off.iter().cloned().collect();
    *shared.ads_ok.write().unwrap() = settings.ads_ok.iter().cloned().collect();
    shared.gpc.store(settings.b("send_gpc"), Ordering::Relaxed);
    shared.dnt.store(settings.b("send_dnt"), Ordering::Relaxed);
    shared.privacy.set(&settings);
    shared.set_guard(&settings);
    let nav = Arc::new(NavShared {
        https_only: AtomicBool::new(settings.b("https_only")),
        site_watch: AtomicBool::new(settings.b("site_watch")),
        block_camera: AtomicBool::new(settings.b("block_camera")),
        media_ok_until: std::sync::atomic::AtomicU64::new(0),
        block_location: AtomicBool::new(settings.b("block_location")),
        block_notifications: AtomicBool::new(settings.b("block_notifications")),
        block_clipboard: AtomicBool::new(settings.b("block_clipboard")),
        tunnel_warn: AtomicBool::new(settings.b("tunnel_warn")),
        download_dir: RwLock::new(settings.s("download_dir").to_string()),
        download_ask: AtomicBool::new(settings.b("download_ask")),
        download_sites: RwLock::new(dlguard::load()),
        download_once: Mutex::new(Default::default()),
        claimed: Mutex::new(HashSet::new()),
        tabs: guard::Paths::default(),
        allowed: RwLock::new(HashSet::new()),
        http_ok: RwLock::new(HashSet::new()),
        upgrades: guard::Upgrades::default(),
        blocked,
        kid: RwLock::new(family::window_kid().map(|k| {
            let (day, hour) = family::today();
            let stop = k.stop(&day, hour, family::now_secs());
            (k.rules, stop)
        })),
    });
    // Started in place of another profile's window. Changing profile is not a fresh start: the
    // tabs this one had come back.
    let replaced: Option<usize> = lobby::after("--replace").and_then(|w| w.parse().ok());
    let startup = if replaced.is_some() { "continue".to_string() } else { settings.s("startup").to_string() };
    let home = settings.home_url();
    let extensions_on = settings.b("extensions_on");
    history::forget_older(settings.s("history_keep"));
    let snap = snap::Snap::new(hwnd_of(&window), proxy.clone());
    let look = window_look(&settings);
    let mut app = App {
        window,
        ctx,
        proxy,
        chrome,
        drawer: None,
        overlay: None,
        overlay_ready: false,
        overlay_pending: None,
        overlay_at: [0.0; 6],
        pal: Default::default(),
        forget_offer: None,
        mode: Mode::None,
        tabs: Vec::new(),
        active: 0,
        next_id: 1,
        settings,
        shared,
        nav,
        assets,
        args,
        restart_needed: false,
        open_anyway: None,
        look,
        fade: None,
        clear_tabs: Default::default(),
        drawer_open: None,
        dl_held: None,
        power: power::read(),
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
        menu_from_right: popups::GAP,
        menu_bottom: None,
        clipped: Default::default(),
        layout_dirty: None,
        layout_closing: None,
        drawer_anim: None,
        downloads: Vec::new(),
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
        last_session: String::new(),
        last_title: String::new(),
        started: Instant::now(),
        prewarmed: false,
        find_count: 0,
        mark,
        private_window,
        fullscreen: false,
        page_full: None,
        app_menu_open: false,
        awake: true,
        menu_at: (0.0, 0.0, 0.0),
        menu_dismissed: None,
        popup: "",
        safety_url: String::new(),
        safety_card: Value::Null,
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
        tearing: HashSet::new(),
        spare: None,
        site_offer: None,
        kid_watch: Default::default(),
        lobby_session: Default::default(),
        pw_view: None,
        pw_user: None,
        snap,
        trusted_once: HashSet::new(),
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
        translate_no: HashSet::new(),
        translate_from: String::new(),
        media_ask: None,
        dl_ready: None,
        blocked_before: store::load_blocked_total(),
        crash_offer: 0,
        heal_misses: 0,
        engine_restarting: false,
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
        extensions_on,
        modes: Default::default(),
    };
    app.load_downloads();
    app.ensure_column();
    if tor::is_window() {
        tor::begin(app.tor_notify());
    } else if !family::window_is_kid() && app.settings.b("tor_prefetch") {
        tor::prefetch();
    }
    if app.settings.s("newtab_sites") == "recent" && !app.settings.b("clear_on_exit") {
        app.recent = store::load_recent();
    } else if app.mark.first {
        store::save_recent(&[]);
    }
    if app.mark.first {
        if app.settings.b("clear_on_exit") {
            history::clear(); // in case clearing at exit did not finish
        } else {
            history::trim();
        }
    }
    app.layout();
    // In case the browser was closed before a site chosen for forgetting was cleared.
    app.forget_chosen_sites();

    let start: Vec<String> = std::env::args().skip(1).filter(|a| store::is_web_url(a) && !pages::is_internal(a)).collect();
    app.restoring = true;
    let crashed = app.mark.first && !tor::is_window() && store::started_after_crash();
    app.crash_offer = u8::from(crashed && torn.is_none() && start.is_empty() && !store::load_crash_session().0.is_empty());
    if let Some(t) = torn {
        app.open_tab_ex(&t.url, t.private, t.pinned, true);
        if !app.tabs.is_empty() {
            if t.muted {
                app.toggle_mute(app.active);
            }
            app.zoom_tab(0, t.zoom);
            tearoff::raise(hwnd_of(&app.window)); // in front of the window it came from
            tearoff::confirm(hwnd_of(&app.window));
        }
    } else if spare {
        // Its tab arrives as Ev::Spare.
    } else if !start.is_empty() {
        for u in start {
            app.open_tab(&u, false);
        }
    } else if !app.mark.first || tor::is_window() {
        app.open_tab(NEWTAB, false);
    } else if startup == "continue" && app.crash_offer != 1 {
        let (tabs, _titles, active, saved) = store::load_session();
        if tabs.is_empty() {
            app.open_tab(NEWTAB, false);
        } else {
            let groups: Vec<u32> = saved.iter().map(|(name, colour, folded)| app.add_group(name, groups::color(colour), *folded)).collect();
            for (i, (u, pinned, group)) in tabs.iter().enumerate() {
                let before = app.next_id;
                let front = i == active.min(tabs.len() - 1);
                // Every tab gets its page at once: none waits, so none looks asleep.
                app.open_tab_ex(u, false, *pinned, front);
                if let (Some(&g), Some(t)) = (group.checked_sub(1).and_then(|n| groups.get(n)), app.tab_index(before)) {
                    app.tabs[t].group = g;
                }
            }
            app.tidy_groups();
            app.select(app.active); // opens the group of the tab in front
        }
    } else if startup == "page" && home != NEWTAB {
        app.open_tab(&home, false);
    } else {
        app.open_tab(NEWTAB, false);
    }
    // Started again by itself after the engine stopped: the tabs come back without asking.
    if std::env::args().any(|a| a == "--restore") {
        thoren_core::log::write(format!("Thoren Browser: started again after the engine stopped (crash offer {}, first window {}, saved tabs {})", app.crash_offer, app.mark.first, store::load_crash_session().0.len()));
    }
    if app.crash_offer == 1 && std::env::args().any(|a| a == "--restore") {
        app.crash_offer = 0;
        app.restore_after_crash();
    }
    app.restoring = false;
    app.layout();
    if let Some(old) = replaced {
        // Once this window has had a moment to draw, so that there is no gap between the two.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(900));
            tearoff::leave(old);
        });
    }
    // Development only: open a side panel at start, for screenshots.
    let mut debug_drawer = if cfg!(debug_assertions) { std::env::var("THOREN_DRAWER").ok() } else { None };

    if spare {
        let proxy = app.proxy.clone();
        let told = Arc::new(AtomicBool::new(false));
        let heard = told.clone();
        std::thread::spawn(move || match tearoff::wait_for_tab() {
            Some(line) => {
                heard.store(true, Ordering::Relaxed);
                let _ = proxy.send_event(Ev::Spare(line));
            }
            None => std::process::exit(0), // the drag ended another way
        });
        // Never left behind: one that hears nothing for a few minutes goes by itself.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(180));
            if !told.load(Ordering::Relaxed) {
                std::process::exit(0);
            }
        });
    }

    let started = Instant::now();
    let mut last_frame = Instant::now();
    let mut last_pace = Instant::now();
    let mut next_tick = Instant::now() + Duration::from_millis(250);
    let mut fine_timer = false;
    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if Instant::now() >= next_tick {
                    app.tick();
                    app.watch_page_sizes();
                    if debug_drawer.is_some() && (started.elapsed() > Duration::from_secs(4) || debug_drawer.as_deref() == Some("settings")) { let d = debug_drawer.take().unwrap();
                        if d == "settings" {
                            app.open_settings("");
                        } else if let Some(sec) = d.strip_prefix("settings:") {
                            app.open_settings(sec);
                        } else if d == "tabmenu" {
                            let id = app.tabs.first().map(|t| t.id).unwrap_or(0);
                            app.tab_menu(id, 80.0, 40.0);
                        } else if d == "bmmenu" {
                            let u = app.settings.bookmarks.first().map(|b| b.url.clone()).unwrap_or_default();
                            app.bookmark_menu(&u, 60.0, 100.0);
                        } else if let Some(page) = d.strip_prefix("appmenu") {
                            app.app_menu(page.trim_start_matches(':'));
                        } else if d == "find" {
                            app.open_find();
                        } else {
                            app.set_drawer(Some(d));
                        }
                    }
                    app.end_visits();
                    next_tick = Instant::now() + Duration::from_millis(250);
                }
            }
            Event::WindowEvent { event: WindowEvent::Focused(on), .. } => {
                app.pal_focus(on);
                if on {
                    app.sync_from_disk();
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.ask_close(),
            Event::WindowEvent { event: WindowEvent::CursorMoved { position, .. }, .. } => app.pointer_moved(position),
            Event::WindowEvent { event: WindowEvent::MouseInput { state, button, .. }, .. } => app.pointer_button(state, button),
            Event::WindowEvent { event: WindowEvent::Moved(_), .. } => app.window_moved(),
            Event::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }, .. } => {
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
            Event::UserEvent(ev) => app.on_event(ev),
            _ => {}
        }
        // Stepped on every loop turn: mouse and page events keep arriving while the panel slides,
        // and a timer that restarts on each of them would stall the animation.
        let mut wake = next_tick;
        let tucking = app.tuck();
        let moving = app.drawer_anim.is_some() || app.modes.slide.is_some() || app.modes.col_slide.is_some() || app.gx.side_anim.is_some() || app.gx.slide.is_some() || app.fade.is_some() || app.gx.rail_anim.is_some() || tucking || app.pal_flying();
        // Windows wakes a program only every 16 ms or so unless asked for finer, which makes a slide
        // judder. Finer only while something is moving, as it costs a little power.
        if moving != fine_timer {
            fine_timer = moving;
            unsafe {
                if moving {
                    windows::Win32::Media::timeBeginPeriod(1);
                } else {
                    windows::Win32::Media::timeEndPeriod(1);
                }
            }
        }
        if moving {
            if last_frame.elapsed() >= Duration::from_millis(7) {
                app.step_anim();
                app.step_focus();
                app.step_side();
                app.step_splash();
                app.step_tuck();
                app.step_pal();
                app.step_fade();
                app.step_rail();
                last_frame = Instant::now();
            }
            wake = wake.min(last_frame + Duration::from_millis(8));
        }
        if app.gx.downloads.running() {
            let every = app.pace_every();
            if last_pace.elapsed() >= every {
                app.pace();
                last_pace = Instant::now();
            }
            wake = wake.min(last_pace + every);
        }
        *control_flow = ControlFlow::WaitUntil(wake);
    });
}

impl App {
    /// The key of the icon the engine found for the site of this address, or "" when it has none.
    fn tab_icon(&self, url: &str, private: bool) -> String {
        if private || !store::is_web_url(url) {
            return String::new();
        }
        let Some(site) = url::Url::parse(url).ok().map(|u| u.origin().ascii_serialization()) else { return String::new() };
        let key = icons::key(&site);
        if self.assets.tab_icons.read().unwrap().contains_key(&key) { key } else { String::new() }
    }
}
/// One side of an overlay after the window went from `was` wide (or tall) to `now`: something that
/// filled it still does, something in the middle stays there, and otherwise it keeps its distance
/// from the nearer edge. Returns where it starts and how long it is.
fn refit(at: f64, len: f64, was: f64, now: f64) -> (f64, f64) {
    let after = was - at - len;
    let (at, len) = if len >= was - 1.0 {
        (0.0, now)
    } else if (at - after).abs() <= 3.0 {
        ((now - len) / 2.0, len)
    } else if after < at {
        (now - len - after, len)
    } else {
        (at, len)
    };
    (at.min(now - len - 4.0).max(0.0), len.min(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popups_keep_their_side_when_the_window_grows() {
        // In the middle stays in the middle.
        assert_eq!(refit(310.0, 380.0, 1000.0, 1920.0), (770.0, 380.0));
        // Ten from the right edge stays ten from it.
        assert_eq!(refit(630.0, 360.0, 1000.0, 1920.0), (1550.0, 360.0));
        // Near the left or the top stays put.
        assert_eq!(refit(20.0, 200.0, 800.0, 1079.0), (20.0, 200.0));
        // The whole window stays the whole window.
        assert_eq!(refit(0.0, 1000.0, 1000.0, 1920.0), (0.0, 1920.0));
        // And it is never pushed outside a smaller one.
        let (at, len) = refit(1550.0, 360.0, 1920.0, 700.0);
        assert!(at >= 0.0 && at + len <= 700.0);
    }

    #[test]
    fn each_finished_download_finds_its_own_entry() {
        let entry = |path: &str| Download { url: "https://x.test/f".into(), path: path.into(), state: "downloading", note: String::new(), progress: Progress::default(), started_at: None };
        // Newest first, both from the same address.
        let list = vec![entry("b (1).exe"), entry("b.exe")];
        assert_eq!(finished_entry(&list, "https://x.test/f", Some(Path::new("b.exe"))), Some(1));
        assert_eq!(finished_entry(&list, "https://x.test/f", Some(Path::new("b (1).exe"))), Some(0));
        assert_eq!(finished_entry(&list, "https://x.test/f", None), Some(1)); // the oldest one
        assert_eq!(finished_entry(&list, "https://other.test/", None), None);
    }
}
