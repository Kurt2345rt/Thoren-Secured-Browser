//! Starting and stopping Chromium.
//!
//! Chromium runs pages, graphics and the network in helper processes, which are this same program
//! started again with extra arguments: `run_helper_process` must be the very first thing `main`
//! does.

use crate::{pump, renderer, view, Error, Result};
use cef::{args::Args, rc::Rc as _, *};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct Options {
    /// The folder everything of one profile is kept in. Only one running copy of the program can
    /// use it at a time.
    pub root_dir: PathBuf,
    /// Where the profile's sites keep their things (cookies, storage, cache): inside `root_dir`.
    pub profile_dir: PathBuf,
    /// Chromium switches, "--name" or "--name=value".
    pub switches: Vec<String>,
    /// Chromium settings of every profile, e.g. ("credentials_enable_service", false).
    pub preferences: Vec<(String, serde_json::Value)>,
    /// Test builds only: lets test tools drive the engine on this port of this PC.
    pub debugging_port: Option<u16>,
    /// Another copy of the program was started for the same folder: these were its arguments.
    pub on_relaunch: Option<Box<dyn Fn(Vec<String>)>>,
    /// Switches (without "--") the program reads itself. Any other switch it was started with is
    /// taken off before Chromium sees it (see `foreign_switches`).
    pub own_switches: &'static [&'static str],
}

/// Chromium's own features Thoren does not use, switched off in every profile: they keep or send
/// things the program does not know about.
const OWN_PREFERENCES: &[(&str, &str)] = &[
    // Thoren keeps its own history, which it can show and clear.
    ("history.saving_disabled", "true"),
    // ...and its own passwords and form filling.
    ("credentials_enable_service", "false"),
    ("autofill.profile_enabled", "false"),
    ("autofill.credit_card_enabled", "false"),
    // Nothing typed or visited is sent to ask for suggestions, spelling or error help.
    ("search.suggest_enabled", "false"),
    ("spellcheck.use_spelling_service", "false"),
    ("alternate_error_pages.enabled", "false"),
    ("translate.enabled", "false"),
    ("signin.allowed", "false"),
    ("url_keyed_anonymized_data_collection.enabled", "false"),
    // Google's Safe Browsing needs a Google key, and without one only sends failing requests. The
    // browser turns it on when the person has given their own (thoren-browser, safebrowsing.rs).
    ("safebrowsing.enabled", "false"),
];

/// Chromium features switched off for the whole engine: each would contact Google, or look around
/// the local network, on its own; or (the second line) is Google's advertising in the browser:
/// Topics, ad auctions, ad measurement and error reports to sites. Brave removes these too.
/// FedCm (the third) is the browser's own "Sign in with" box, which this engine has no window for:
/// a site asking for it took the whole browser down.
const OWN_FEATURES_OFF: &str = "Glic,GlicRollout,AimEnabled,AimServerEligibilityEnabled,AimServerRequestOnStartupEnabled,AimServerRequestOnIdentityChangeEnabled,MediaRouter,OptimizationHints,AutofillServerCommunication,\
BrowsingTopics,PrivacySandboxAdsAPIs,AttributionReporting,Fledge,InterestGroupStorage,SharedStorageAPI,FencedFrames,NetworkErrorLogging,\
FedCm";

const OFF: u8 = 0;
const RUNNING: u8 = 1;
const STOPPED: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(OFF);
static READY: AtomicBool = AtomicBool::new(false);
static SANDBOX: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());

thread_local! {
    static RELAUNCH: RefCell<Option<Rc<dyn Fn(Vec<String>)>>> = const { RefCell::new(None) };
    static PROFILE_DIR: RefCell<PathBuf> = RefCell::new(PathBuf::new());
    static HELLO: Cell<bool> = const { Cell::new(false) };
    static PREFERENCES: RefCell<Vec<(String, serde_json::Value)>> = const { RefCell::new(Vec::new()) };
    static PRELOAD: Cell<bool> = const { Cell::new(false) };
}

/// Sets the program's Chromium settings on one profile.
pub(crate) fn apply_preferences(context: &RequestContext, private: bool) {
    let own = OWN_PREFERENCES.iter().filter_map(|(n, v)| Some((n.to_string(), serde_json::from_str(v).ok()?)));
    PREFERENCES.with_borrow(|theirs| {
        for (name, value) in own.chain(theirs.iter().cloned()) {
            set_preference(context, &name, &value);
        }
    });
    apply_preload(context, private);
}

/// Chromium's "Preload pages": whether it acts when a page asks for a link to be loaded before it is
/// clicked, or for a connection to be opened ahead. 0 is yes, 2 is never. Never in private browsing.
fn apply_preload(context: &RequestContext, private: bool) {
    let value = if PRELOAD.get() && !private { 0 } else { 2 };
    set_preference(context, "net.network_prediction_options", &value.into());
}

/// Turns preloading on or off (off until this is called) in every profile but private browsing's,
/// the ones open now and the ones made later.
pub fn set_preload(on: bool) {
    if PRELOAD.replace(on) == on || !running() {
        return;
    }
    for context in request_context_get_global_context().into_iter().chain(view::normal_contexts()) {
        apply_preload(&context, false);
    }
}

fn set_preference(manager: &impl ImplPreferenceManager, name: &str, value: &serde_json::Value) {
    let json = CefString::from(value.to_string().as_str());
    let Some(mut value) = parse_json(Some(&json), Default::default()) else { return };
    // CEF refuses the call if it is given no place to write an error: an empty string in this
    // library is no place.
    let mut error = CefString::from(" ");
    if manager.set_preference(Some(&CefString::from(name)), Some(&mut value), Some(&mut error)) != 1 && cfg!(debug_assertions) {
        eprintln!("engine setting {name} not set: {error}");
    }
}

/// Given by CEF's bootstrap program (RunWinMain): the sandbox pages are run in. Without it, the
/// engine runs without a sandbox, which is for development only.
pub fn use_sandbox(sandbox_info: *mut u8) {
    SANDBOX.store(sandbox_info, Ordering::Release);
}

pub(crate) fn running() -> bool {
    STATE.load(Ordering::Acquire) == RUNNING
}

pub(crate) fn profile_dir() -> PathBuf {
    PROFILE_DIR.with_borrow(|d| d.clone())
}

/// The first call into CEF: it fixes which version of CEF's interface is used.
fn hello() {
    if !HELLO.replace(true) {
        let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    }
}

/// The command line exactly as Chromium reads it. (The cef crate's own helper glues the arguments
/// back together without their quotes, so a quoted link could look like a switch.)
fn command_line_as_read() -> Option<CommandLine> {
    let line = command_line_create()?;
    let raw = unsafe { windows::Win32::System::Environment::GetCommandLineW().to_string() }.ok()?;
    line.init_from_string(Some(&CefString::from(raw.as_str())));
    Some(line)
}

/// The switches this program was started with that it does not use itself. Password stealers start
/// browsers with switches that open a debugging port, load their add-on, turn the sandbox off or run
/// their own program, so none of them reach Chromium.
fn foreign_switches(own: &[&str], sandboxed: bool) -> Vec<String> {
    let Some(line) = command_line_as_read() else { return Vec::new() };
    let mut all = CefStringMap::new();
    line.switches(Some(&mut all));
    // CEF adds these back from our own settings once the command line has been read.
    let kept = |name: &str| own.contains(&name) || name == "log-file" || name == "log-severity" || (!sandboxed && name == "no-sandbox");
    all.into_iter().map(|(name, _)| name).filter(|name| !kept(name)).collect()
}

/// If this process is one of Chromium's helpers, runs it to the end and returns its exit code.
pub fn run_helper_process() -> Option<i32> {
    hello();
    let args = Args::new();
    if command_line_as_read()?.has_switch(Some(&CefString::from("type"))) != 1 {
        return None;
    }
    let mut app = EngineApp::new(Arc::new(Vec::new()), Arc::new(Vec::new()));
    Some(execute_process(Some(args.as_main_args()), Some(&mut app), SANDBOX.load(Ordering::Acquire)))
}

/// Starts Chromium and waits until it is ready to make views.
pub fn init(options: Options) -> Result<()> {
    if STATE.load(Ordering::Acquire) != OFF {
        return Err(Error::NotStarted);
    }
    hello();
    pump::start()?;
    RELAUNCH.with_borrow_mut(|r| *r = options.on_relaunch.map(Rc::from));
    PROFILE_DIR.with_borrow_mut(|d| *d = options.profile_dir.clone());
    PREFERENCES.with_borrow_mut(|p| *p = options.preferences);

    // No extensions yet: without this, the engine also looks for ones other programs registered
    // for Google Chrome.
    // Error pages are not loaded again by themselves: Thoren shows its own.
    let own = [
        "--disable-extensions".to_string(),
        // Chromium's own built-in add-ons (Gemini among them). The PDF viewer is not one of these.
        "--disable-component-extensions-with-background-pages".to_string(),
        "--disable-auto-reload".to_string(),
        format!("--disable-features={OWN_FEATURES_OFF}"),
        // Ad-click measurement has no feature of its own; only the page engine's switch turns it off.
        "--disable-blink-features=AttributionReporting".to_string(),
    ];
    // Unless the program loads extensions of its own, and then only those.
    let loads = options.switches.iter().any(|s| s.starts_with("--load-extension="));
    let own = own.iter().filter(|s| !(loads && *s == "--disable-extensions"));
    let switches = own.chain(&options.switches).map(|s| parse_switch(s)).filter(|(name, _)| !name.is_empty()).collect();
    let sandbox = SANDBOX.load(Ordering::Acquire);
    let mut app = EngineApp::new(Arc::new(switches), Arc::new(foreign_switches(options.own_switches, !sandbox.is_null())));
    let text = |p: &std::path::Path| CefString::from(p.to_string_lossy().as_ref());
    let settings = Settings {
        no_sandbox: sandbox.is_null() as _,
        external_message_pump: 1,
        // For see-through views (osr.rs).
        windowless_rendering_enabled: 1,
        root_cache_path: text(&options.root_dir),
        cache_path: text(&options.profile_dir),
        log_file: text(&options.root_dir.join("engine.log")),
        // Chromium's log can hold page addresses, so a release writes none.
        log_severity: if cfg!(debug_assertions) { LogSeverity::WARNING } else { LogSeverity::DISABLE },
        remote_debugging_port: options.debugging_port.map_or(0, i32::from),
        ..Default::default()
    };
    let args = Args::new();
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox) != 1 {
        pump::stop();
        // With a second copy on the same folder, the first one has been told (see on_relaunch).
        return Err(Error::AlreadyRunning);
    }
    STATE.store(RUNNING, Ordering::Release);
    if !pump::run_until(|| READY.load(Ordering::Acquire), Duration::from_secs(30)) {
        return Err(Error::Timeout);
    }
    if let Some(context) = request_context_get_global_context() {
        apply_preferences(&context, false);
    }
    // Settings of the whole engine rather than of one profile.
    if let Some(global) = preference_manager_get_global() {
        set_preference(&global, "network_time.network_time_queries_enabled", &serde_json::Value::Bool(false));
    }
    Ok(())
}

/// Closes every view, lets Chromium write out what it keeps, and stops it. Call this before the
/// program ends; no view can be used after.
pub fn shutdown() {
    if !running() {
        return;
    }
    pump::run_until(view::idle, Duration::from_secs(2));
    view::close_all();
    pump::run_until(view::all_closed, Duration::from_secs(5));
    view::forget_contexts();
    STATE.store(STOPPED, Ordering::Release);
    pump::stop();
    cef::shutdown();
}

/// "--name=value" to ("name", Some("value")).
fn parse_switch(s: &str) -> (String, Option<String>) {
    let s = s.trim().trim_start_matches('-');
    match s.split_once('=') {
        Some((n, v)) => (n.to_string(), Some(v.trim_matches('"').to_string())),
        None => (s.to_string(), None),
    }
}

/// Adds a switch, keeping the feature lists Chromium already has.
fn add_switch(command_line: &mut CommandLine, name: &str, value: Option<&str>) {
    let key = CefString::from(name);
    match value {
        None => command_line.append_switch(Some(&key)),
        Some(value) => {
            let mut value = value.to_string();
            if name == "enable-features" || name == "disable-features" {
                let already = CefString::from(&command_line.switch_value(Some(&key))).to_string();
                if !already.is_empty() {
                    value = format!("{already},{value}");
                }
            }
            command_line.append_switch_with_value(Some(&key), Some(&CefString::from(value.as_str())));
        }
    }
}

wrap_app! {
    pub struct EngineApp {
        switches: Arc<Vec<(String, Option<String>)>>,
        remove: Arc<Vec<String>>,
    }

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let main = process_type.map(|p| p.to_string()).unwrap_or_default().is_empty();
            let Some(command_line) = command_line.filter(|_| main) else { return };
            // Before ours are added: a foreign "disable-features" must not be merged into them.
            for name in self.remove.iter() {
                command_line.remove_switch(Some(&CefString::from(name.as_str())));
            }
            for (name, value) in self.switches.iter() {
                add_switch(command_line, name, value.as_deref());
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(Browsing::new())
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(renderer::handler())
        }
    }
}

wrap_browser_process_handler! {
    struct Browsing;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            READY.store(true, Ordering::Release);
        }

        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            pump::schedule(delay_ms);
        }

        fn on_already_running_app_relaunch(&self, command_line: Option<&mut CommandLine>, _current_directory: Option<&CefString>) -> ::std::os::raw::c_int {
            let mut argv = CefStringList::new();
            if let Some(command_line) = command_line {
                command_line.argv(Some(&mut argv));
            }
            let arguments: Vec<String> = argv.into_iter().collect();
            let handler = RELAUNCH.with_borrow(|r| r.clone());
            if let Some(handler) = handler {
                handler(arguments);
            }
            // Handled, always: the engine must not open a window of its own.
            1
        }
    }
}
