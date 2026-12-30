//! Browser settings, bookmarks and the saved session, as JSON in the user's own profile folder.
//! Browsing history has its own file (history.rs).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde_json::{json, Map, Value};

/// How often the settings have changed since the start, and what was saved last.
static SAVED: AtomicU64 = AtomicU64::new(0);
static WRITTEN: Mutex<String> = Mutex::new(String::new());

/// Goes up each time a window saves different settings, so the other windows read them again.
pub fn settings_saved() -> u64 {
    SAVED.load(Ordering::Relaxed)
}

/// Nothing to move here: the official build reads the installed Thoren's data where it is, and
/// websites' data moves to the new engine as each profile starts (migrate.rs).
pub fn carry_over() -> bool {
    true
}

/// The folder of the profile this window belongs to (profiles.rs).
pub fn browser_dir() -> PathBuf {
    crate::profiles::folder(&root_dir(), crate::profiles::current())
}

/// Where the engine keeps this profile's sites' things (cookies, storage, cache). A Tor window's are
/// in its own throwaway folder.
pub fn engine_dir() -> PathBuf {
    // The Edge edition's is the folder WebView2 has always made, so sign-ins are where they were.
    let name = if cfg!(feature = "edge") { "EBWebView" } else { "Engine" };
    if crate::tor::is_window() { crate::tor::session_dir() } else { browser_dir() }.join(name)
}

/// The engine's profile itself.
pub fn engine_profile() -> PathBuf {
    engine_dir().join("Default")
}

/// The browser's own folder: the first profile's things, and what all profiles share.
pub fn root_dir() -> PathBuf {
    // Development builds only: test with a throwaway profile instead of your own.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("THOREN_BROWSER_DIR") {
        return dir.into();
    }
    // A development build's own folder, apart from the installed Thoren's (identity.rs).
    thoren_core::paths::local_app_data().join(crate::identity::DATA_FOLDER).join("Browser")
}

fn file() -> PathBuf {
    browser_dir().join("browser.json")
}

fn session_file() -> PathBuf {
    browser_dir().join("session.json")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

pub enum Kind {
    Bool,
    Choice(&'static [&'static str]),
    /// Any number of these, separated by commas.
    List(&'static [&'static str]),
    Text(usize),
    Num(i64, i64),
    Color,
}

/// New tab backgrounds. The "live-" ones move.
pub const BACKGROUNDS: &[&str] = &["aurora", "mountains", "space", "sunset", "image", "grid", "plain", "live-lights", "live-stars", "live-waves", "live-snow", "live-flies", "live-petals", "live-bubbles", "live-rain", "live-night", "live-sky", "live-sunset", "live-clouds", "live-balloons", "live-embers", "fx-forest", "fx-ocean", "fx-aurora", "fx-space", "fx-embers", "fx-sky", "fx-mint", "fx-synthwave", "fx-rain", "fx-sakura", "fx-snow", "fx-glass", "fx-frost", "fx-aqua", "fx-rose", "fx-pearl", "fx-tint"];
/// Apps the gaming sidebar can show, in the order they appear.
pub const GAMING_APPS: &[&str] = &["messenger", "whatsapp", "discord", "telegram", "facebook", "instagram", "x", "twitch", "youtube", "spotify", "tiktok", "reddit", "steam"];
/// New tab backgrounds for gaming mode; "image" is your own picture.
pub const GAMING_BACKGROUNDS: &[&str] = &["gx-grid", "gx-city", "gx-rain", "gx-warp", "gx-hex", "gx-embers", "gx-rgb", "gx-arcade", "gx-vortex", "gx-aliens", "gx-circuit", "gx-meteor", "live-night", "image"];
/// News sites the new tab page can show (their feeds are in widgets.rs), and its widgets.
pub const NEWS: &[&str] = &["bbc", "aljazeera", "npr", "guardian", "verge", "ars", "bleeping", "ign", "pcgamer", "gamespot", "bbcsport", "espn"];
pub const WIDGETS: &[&str] = &["weather", "calendar", "news"];
pub const THEMES: &[&str] = &["thoren", "midnight", "graphite", "light", "nord", "forest", "rosewood", "ocean", "ember", "aurora", "violet", "mono", "paper", "sky", "mint", "glass", "smoke", "frost", "synthwave", "rain", "sakura", "snow", "aqua", "rose", "pearl", "tint"];
pub const STARTUP: &[&str] = &["newtab", "continue", "page"];


/// Every AI feature of the browser. A new one is added here, and gated with `Settings::ai_may`.
pub const AI_FEATURES: &[&str] = &["assistant", "models", "web_answers", "translate", "picture_search"];

/// key, kind, default (as text). The only settings the pages can change.
pub const SCHEMA: &[(&str, Kind, &str)] = &[
    // appearance
    ("theme", Kind::Choice(THEMES), "graphite"),
    // The themes added in Settings, as ids with commas between (pages::EXTRA_THEMES).
    ("themes_added", Kind::Text(200), ""),
    ("accent", Kind::Color, "#f5a524"),
    ("animations", Kind::Bool, "true"),
    ("tab_width", Kind::Num(120, 320), "232"),
    ("show_bookmarks_bar", Kind::Bool, "true"),
    ("show_home", Kind::Bool, "true"),
    // tabs in a column on the left, and that column narrowed to icons
    ("vertical_tabs", Kind::Bool, "false"),
    // With the tabs down the side: a full-height sidebar with its own tools.
    ("vertical_full", Kind::Bool, "false"),
    ("vertical_small", Kind::Bool, "false"),
    ("vertical_right", Kind::Bool, "false"),
    ("vertical_width", Kind::Num(160, 320), "220"),
    // Heights of the browser's own rows in pixels, set in the layout editor; 0 takes the density's.
    ("tabs_height", Kind::Num(0, 56), "0"),
    ("bar_height", Kind::Num(0, 60), "0"),
    ("marks_height", Kind::Num(0, 44), "0"),
    // A margin around the page, so it sits on the window like a card.
    ("page_gap", Kind::Num(0, 16), "0"),
    // Where the rows and panels sit (frame.rs); the usual places are all false or "with".
    ("tabs_bottom", Kind::Bool, "false"),
    ("bar_bottom", Kind::Bool, "false"),
    ("bar_edge", Kind::Bool, "false"),
    ("marks_place", Kind::Choice(&["with", "top", "bottom"]), "with"),
    ("wc_left", Kind::Bool, "false"),
    ("url_center", Kind::Bool, "false"),
    ("side_right", Kind::Bool, "false"),
    ("drawer_left", Kind::Bool, "false"),
    // The toolbar buttons before the address bar; the others follow it in "toolbar_order".
    ("toolbar_left", Kind::Text(80), "back,fwd,reload,home"),
    ("show_back_btn", Kind::Bool, "true"),
    ("show_fwd_btn", Kind::Bool, "true"),
    ("show_reload_btn", Kind::Bool, "true"),
    // Layouts you saved in the editor, as [{"name": .., "values": {..}}].
    ("my_layouts", Kind::Text(8000), ""),
    ("rounded_content", Kind::Bool, "false"),
    ("corner_radius", Kind::Num(4, 18), "10"),
    ("newtab_sites", Kind::Choice(&["shortcuts", "bookmarks", "recent", "off"]), "shortcuts"),
    ("home_layout", Kind::Choice(&["center", "minimal", "left", "right", "top", "split", "corner", "tiles", "dock", "dashboard"]), "center"),
    // How see-through the glass themes are.
    // See-through window: any theme. The Glass themes switch it on.
    ("glass", Kind::Bool, "false"),
    ("glass_level", Kind::Num(0, 100), "55"),
    // Whether Windows blurs what shows through, or it shows sharp.
    ("glass_blur", Kind::Bool, "true"),
    // How much of the theme's colour is in the glass.
    ("glass_tint", Kind::Num(0, 100), "20"),
    // The see-through choice made for each theme, as "theme:1" or "theme:0" with commas between.
    ("glass_by_theme", Kind::Text(600), ""),
    // Whether see-through goes solid while another window is in front, as Windows does by itself.
    ("glass_solid_away", Kind::Bool, "false"),
    // Whether the new tab page keeps its background picture while the window is see-through.
    ("glass_scene", Kind::Bool, "false"),
    // Whether an added theme's own scene is shown in gaming mode too: until a gaming background is picked.
    ("theme_scene", Kind::Bool, "true"),
    ("newtab_stats", Kind::Bool, "true"),
    ("newtab_companion", Kind::Bool, "true"),
    // The companion on websites: on or off, hidden on full-screen videos, on the left, and sites it stays off.
    ("companion_overlay", Kind::Bool, "false"),
    ("companion_overlay_fs", Kind::Bool, "true"),
    ("companion_overlay_left", Kind::Bool, "false"),
    ("companion_overlay_top", Kind::Bool, "false"),
    // Thoren AI keeps past chats on this PC, so you can go back to them.
    ("ai_memory", Kind::Bool, "false"),
    ("companion_overlay_hidden", Kind::Text(2000), ""),
    ("drawer_width", Kind::Num(300, 640), "372"),
    ("tab_style", Kind::Choice(&["rounded", "square", "floating"]), "rounded"),
    ("close_button", Kind::Choice(&["hover", "always"]), "hover"),
    ("show_shields_btn", Kind::Bool, "true"),
    ("show_bookmarks_btn", Kind::Bool, "true"),
    ("show_downloads_btn", Kind::Bool, "true"),
    ("url_display", Kind::Choice(&["full", "domain"]), "full"),
    ("newtab_clock", Kind::Bool, "true"),
    // widgets under the search box; the place is "latitude,longitude,name"
    ("newtab_widgets", Kind::Bool, "false"),
    ("widgets", Kind::List(WIDGETS), "weather,calendar,news"),
    ("weather_place", Kind::Text(90), ""),
    ("weather_unit", Kind::Choice(&["c", "f"]), "c"),
    ("news_sources", Kind::List(NEWS), ""),
    // two letters such as "PH"; the holiday one may also be "off"
    ("weather_country", Kind::Text(2), ""),
    ("holiday_country", Kind::Text(3), ""),
    // the city's region as "DE-BY|Bavaria", and days of your own as "06-24 Manila Day;..."
    ("weather_region", Kind::Text(60), ""),
    ("my_days", Kind::Text(1200), ""),
    ("newtab_background", Kind::Choice(BACKGROUNDS), "live-night"),
    // frames a second of a moving background; "max" follows the screen
    ("wallpaper_fps", Kind::Choice(&["15", "30", "60", "90", "120", "144", "165", "240", "max"]), "max"),
    ("newtab_dim", Kind::Num(0, 80), "20"),
    // start and search
    ("startup", Kind::Choice(STARTUP), "continue"),
    ("home_page", Kind::Text(300), ""),
    ("search", Kind::Choice(&["google", "duckduckgo", "brave", "startpage", "bing", "custom"]), "google"),
    ("custom_search", Kind::Text(300), ""),
    // shields and privacy
    ("block_ads", Kind::Bool, "true"),
    // Strict also stops other sites' requests that look like tracking or adverts, even when no list knows them.
    ("block_strength", Kind::Choice(&["standard", "strict"]), "standard"),
    ("hide_cursor_typing", Kind::Bool, "true"),
    ("thin_scrollbars", Kind::Bool, "true"),
    // cut YouTube's video ads out, remove its \"ad blockers not allowed\" box, skip what is left (guard.rs)
    ("youtube_skip", Kind::Bool, "true"),
    ("copy_guard", Kind::Bool, "true"),
    ("block_cookie_banners", Kind::Bool, "true"),
    ("clean_links", Kind::Bool, "true"),
    ("block_3p_cookies", Kind::Bool, "true"),
    ("check_updates", Kind::Bool, "true"),
    ("auto_update", Kind::Bool, "false"),
    ("redirect_guard", Kind::Bool, "true"),
    ("overlay_guard", Kind::Bool, "true"),
    ("https_only", Kind::Bool, "true"),
    ("fingerprint", Kind::Bool, "true"),
    ("site_watch", Kind::Bool, "true"),
    ("send_gpc", Kind::Bool, "true"),
    ("send_dnt", Kind::Bool, "false"),
    ("webrtc_protect", Kind::Bool, "true"),
    // privacy.rs
    ("skip_redirects", Kind::Bool, "true"),
    ("amp_redirect", Kind::Bool, "true"),
    ("language_privacy", Kind::Bool, "true"),
    ("block_recall", Kind::Bool, "true"),
    ("clear_on_exit", Kind::Bool, "false"),
    ("save_history", Kind::Bool, "true"),
    ("update_lists", Kind::Bool, "true"),
    // Our own vault (vault.rs), which asks every time.
    ("save_passwords", Kind::Bool, "true"),
    // ask for Windows Hello before filling or showing one (hello.rs)
    ("password_lock", Kind::Bool, "false"),
    // warn about risky links under the pointer (linkcheck.rs)
    ("link_check", Kind::Bool, "true"),
    ("devtools_warning", Kind::Bool, "true"),
    ("ask_before_close", Kind::Bool, "true"),
    ("ai_web", Kind::Bool, "true"),
    // translating (pagemenu.rs); "always" is a list of languages such as "fr,ja"
    ("translate_offer", Kind::Bool, "true"),
    ("translate_to", Kind::Choice(crate::pagemenu::LANGUAGE_CODES), "en"),
    ("translate_always", Kind::Text(120), ""),
    // takes effect after a restart (extensions.rs)
    ("extensions_on", Kind::Bool, "false"),
    ("history_keep", Kind::Choice(&["forever", "3months", "month", "week", "day"]), "forever"),
    ("swipe_nav", Kind::Bool, "true"),
    ("block_camera", Kind::Bool, "false"),
    ("block_location", Kind::Bool, "false"),
    ("block_notifications", Kind::Bool, "true"),
    // a page cannot read what you copied (it can still paste what you give it)
    ("block_clipboard", Kind::Bool, "true"),
    // stop at free tunnel addresses such as trycloudflare.com (see TUNNELS)
    ("tunnel_warn", Kind::Bool, "true"),
    // Off until asked for: tells the Discord program on this PC what is open (discord.rs).
    ("discord_presence", Kind::Bool, "false"),
    // What may be added to the card, each on its own switch. The site names can be turned off too.
    ("discord_sites", Kind::Bool, "true"),
    ("discord_stats", Kind::Bool, "true"),
    ("discord_gaming", Kind::Bool, "true"),
    ("discord_tabs", Kind::Bool, "false"),
    ("discord_timer", Kind::Bool, "true"),
    ("discord_button", Kind::Bool, "true"),
    // Gets Tor ready in the background, so a Tor window opens at once. Nothing runs until one is opened.
    ("tor_prefetch", Kind::Bool, "true"),
    // all traffic goes through this proxy: http://host:port or socks5://host:port. Empty is none
    ("proxy_server", Kind::Text(120), ""),
    // ask before a download a page starts by itself (dlguard.rs)
    ("download_ask", Kind::Bool, "true"),
    // sharpen videos and large pictures on websites (clarity.rs)
    ("clarity", Kind::Choice(&["off", "soft", "sharp", "ultra"]), "off"),
    // a site on the internet may not reach this PC or the home network (shields.rs)
    ("lan_guard", Kind::Bool, "true"),
    // offer saved accounts under a sign-in box (vault.rs)
    ("autofill_offer", Kind::Bool, "true"),
    ("autofill_enter", Kind::Bool, "true"),
    // laptops: calm the pages while on battery (power.rs)
    ("power_saving", Kind::Choice(&["auto", "on", "off"]), "auto"),
    // downloads
    ("download_dir", Kind::Text(300), ""),
    // performance and accessibility
    ("hardware_accel", Kind::Bool, "true"),
    ("memory_saver", Kind::Bool, "false"),
    ("search_suggestions", Kind::Bool, "false"),
    ("smooth_scroll", Kind::Bool, "true"),
    // The next page on a site starts loading while you point at its link.
    ("preload_links", Kind::Bool, "true"),
    ("force_dark_sites", Kind::Bool, "false"),
    ("autoplay_block", Kind::Bool, "false"),
    ("block_popups", Kind::Bool, "false"),
    ("popup_guard", Kind::Bool, "true"),
    ("disable_webgl", Kind::Bool, "false"),
    ("default_zoom", Kind::Num(50, 250), "100"),
    // gaming mode: CPU in percent of the processor, memory in MB, network in KB per second
    ("gaming_mode", Kind::Bool, "false"),
    // The sidebar of gaming mode, without the games: chat and social sites, tabs, notes, the cleaner.
    ("side_on", Kind::Bool, "false"),
    // How the sidebar looks: icons, icons with labels, a list with names, app tiles, or floating.
    ("side_style", Kind::Choice(&["icons", "labels", "names", "grid", "float"]), "icons"),
    // The floating dock opened wide, with names (its arrow).
    ("side_float_wide", Kind::Bool, "false"),
    // The style the sidebar's arrow goes back to.
    ("side_swap", Kind::Choice(&["icons", "labels", "names", "grid", "float"]), "names"),
    // Extra protections (security.rs, vault.rs). The ones that go online are off until asked for.
    ("password_health", Kind::Bool, "true"),
    ("wrong_site_stop", Kind::Bool, "true"),
    ("safety_score", Kind::Bool, "true"),
    ("notify_guard", Kind::Bool, "true"),
    ("leak_check", Kind::Bool, "false"),
    ("new_site_warn", Kind::Bool, "false"),
    // Quad9 by default: it does not look up addresses it knows to be dangerous.
    ("secure_dns", Kind::Choice(&["off", "quad9", "cloudflare", "family"]), "quad9"),
    // AI Controls: the one switch for every AI feature, those blocked one by one, and those let through.
    ("ai_block", Kind::Bool, "false"),
    ("ai_off", Kind::List(AI_FEATURES), ""),
    ("ai_allowed", Kind::List(AI_FEATURES), ""),
    // Personalization Studio. An empty colour means the theme's own.
    ("c_bg", Kind::Text(7), ""),
    ("c_bar", Kind::Text(7), ""),
    ("c_tab", Kind::Text(7), ""),
    ("c_line", Kind::Text(7), ""),
    ("c_text", Kind::Text(7), ""),
    ("density", Kind::Choice(&["compact", "comfortable", "spacious"]), "comfortable"),
    ("ui_font", Kind::Choice(&["segoe", "bahnschrift", "verdana", "georgia", "consolas"]), "segoe"),
    ("tab_mark", Kind::Choice(&["none", "line", "underline", "glow"]), "none"),
    ("high_contrast", Kind::Bool, "false"),
    ("toolbar_order", Kind::Text(60), ""),
    ("show_gaming_btn", Kind::Bool, "true"),
    ("rgb_lights", Kind::Bool, "false"),
    ("default_ask", Kind::Bool, "true"),
    ("default_later", Kind::Text(8), ""),
    ("show_profile_btn", Kind::Bool, "true"),
    ("looks", Kind::Text(16000), ""),
    ("scare_guard", Kind::Bool, "true"),
    ("defender_downloads", Kind::Bool, "true"),
    ("report_offer", Kind::Bool, "true"),
    // Thoren AI, the helper that runs on this PC (ai.rs).
    ("thoren_ai", Kind::Bool, "false"),
    // Yes was said to the AI in the welcome: the panel opens at the next start.
    ("ai_setup_due", Kind::Bool, "false"),
    // what answers it (brain.rs): "auto" takes a free model on this PC once there is one, else
    // its own simple rules; or Claude with your key
    ("ai_engine", Kind::Choice(&["auto", "basic", "claude", "local"]), "auto"),
    ("ai_model", Kind::Text(80), ""),
    // Screenshot to text (ocr.rs): the letter after Ctrl+Shift
    // While casting: does this PC go quiet ("pc") or keep playing ("off")? (cast/process.rs)
    ("cast_mute", Kind::Choice(&["pc", "off"]), "pc"),
    // how far behind the TV plays: fast, balanced or smooth (cast/live.rs)
    ("cast_delay", Kind::Choice(&["lowest", "fast", "balanced", "smooth"]), "balanced"),
    // toolbar buttons that can be shown, hidden and moved (looks.rs)
    ("show_cast_btn", Kind::Bool, "true"),
    ("show_extensions_btn", Kind::Bool, "true"),
    // What a box drawn with the OCR tool does.
    ("ocr_mode", Kind::Choice(&["select", "copy", "qr", "translate", "lens"]), "select"),
    ("ocr_key", Kind::Choice(&["X", "E", "S", "Y", "Z", "K", "U", "M"]), "X"),
    // volume booster for every tab, in percent (volume.rs)
    ("gx_boost", Kind::Num(100, 300), "100"),
    ("gx_apps", Kind::List(GAMING_APPS), "messenger,whatsapp,discord"),
    // an open panel makes the page narrower (multitask) or floats over it (overlay)
    ("gx_mode", Kind::Choice(&["multitask", "overlay"]), "multitask"),
    ("gx_apps_place", Kind::Choice(&["top", "middle", "bottom"]), "middle"),
    ("gx_icon_size", Kind::Choice(&["small", "medium", "large"]), "medium"),
    ("gx_panel", Kind::Choice(&["", "control", "tabs", "cleaner", "themes", "notes", "ambient", "keys"]), ""),
    ("gx_panel_width", Kind::Num(300, 700), "400"),
    // eases the limits while a video plays or a page struggles (gaming/tune.rs)
    ("gx_auto_tune", Kind::Bool, "true"),
    ("gx_perf", Kind::Bool, "false"),
    ("gx_perf_fps", Kind::Choice(&["15", "24", "30", "60"]), "30"),
    ("gx_perf_res", Kind::Choice(&["auto", "1080", "720", "480", "360"]), "auto"),
    ("gx_cpu_on", Kind::Bool, "false"),
    ("gx_cpu", Kind::Num(5, 100), "50"),
    ("gx_ram_on", Kind::Bool, "false"),
    ("gx_ram", Kind::Num(512, 131072), "4096"),
    ("gx_net_on", Kind::Bool, "false"),
    ("gx_net_down", Kind::Num(64, 102400), "5120"),
    ("gx_net_up", Kind::Num(0, 102400), "0"),
    ("gx_only_away", Kind::Bool, "false"),
    // asks once whether the limit was forgotten, when a limiter keeps hitting it (gaming.rs)
    ("gx_cap_ask", Kind::Bool, "true"),
    ("gx_auto", Kind::Bool, "false"),
    ("gx_mute", Kind::Bool, "false"),
    ("gx_tab_cap", Kind::Bool, "true"),
    // the sidebar shrinks to a thin edge until the pointer is on it
    ("gx_autohide", Kind::Bool, "false"),
    ("gx_side_hidden", Kind::Bool, "false"),
    // typing sounds (gaming/keys.rs)
    ("gx_keys", Kind::Bool, "true"),
    ("gx_keys_sound", Kind::Choice(&["soft", "clicky", "thock", "blue", "typewriter", "bubble", "wood", "arcade", "cream", "linear", "glass", "marble", "droplet", "kalimba", "bamboo"]), "soft"),
    ("gx_click_sound", Kind::Choice(&["tick", "soft", "pop", "snap", "clack", "glass"]), "tick"),
    ("gx_clicks", Kind::Bool, "true"),
    ("gx_keys_volume", Kind::Num(5, 100), "60"),
    ("gx_background", Kind::List(GAMING_BACKGROUNDS), "live-night"),
];

/// Settings that only take effect after the browser restarts (they are Chromium start-up switches).

fn default_for(kind: &Kind, text: &str) -> Value {
    match kind {
        Kind::Bool => json!(text == "true"),
        Kind::Num(..) => json!(text.parse::<i64>().unwrap_or(0)),
        _ => json!(text),
    }
}

fn valid(kind: &Kind, v: &Value) -> Option<Value> {
    match kind {
        Kind::Bool => v.as_bool().map(|b| json!(b)),
        Kind::Choice(list) => v.as_str().filter(|s| list.contains(s)).map(|s| json!(s)),
        Kind::List(list) => v.as_str().map(|s| {
            let mut chosen: Vec<&str> = Vec::new();
            for part in s.split(',') {
                if list.contains(&part) && !chosen.contains(&part) {
                    chosen.push(part);
                }
            }
            json!(chosen.join(","))
        }),
        Kind::Text(max) => v.as_str().filter(|s| s.chars().count() <= *max && !s.chars().any(|c| c.is_control())).map(|s| json!(s.trim())),
        Kind::Num(lo, hi) => v.as_f64().map(|n| json!((n.round() as i64).clamp(*lo, *hi))),
        Kind::Color => v.as_str().filter(|s| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())).map(|s| json!(s.to_lowercase())),
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    map: Map<String, Value>,
    /// Sites where the user turned Shields off.
    pub shields_off: Vec<String>,
    /// Sites where the user lets ads through (the rest of the protection stays on).
    pub ads_ok: Vec<String>,
    /// Sites whose scripts are blocked, and sites forgotten when closed.
    pub scripts_off: Vec<String>,
    pub forget_sites: Vec<String>,
    /// Sites where redirects are always blocked, and sites where they are allowed.
    pub redirect_block: Vec<String>,
    pub redirect_allow: Vec<String>,
    pub bookmarks: Vec<Bookmark>,
    /// The user's own quick access sites on the new tab page.
    pub shortcuts: Vec<Bookmark>,
    /// Websites the user added to the gaming sidebar.
    pub side_sites: Vec<Bookmark>,
    /// Pages saved to read later: not read yet, and already read. Newest first.
    pub reading: Vec<Bookmark>,
    pub read: Vec<Bookmark>,
}

pub const MAX_SHORTCUTS: usize = 48;
pub const MAX_SIDE_SITES: usize = 8;
const MAX_RECENT: usize = 24;
const MAX_READING: usize = 300;

fn read_list(v: &Value) -> Option<Vec<Bookmark>> {
    Some(
        v.as_array()?
            .iter()
            .filter_map(|b| {
                let url = b.get("url")?.as_str()?.to_string();
                let title = b.get("title").and_then(Value::as_str).unwrap_or(&url).to_string();
                is_web_url(&url).then_some(Bookmark { title, url })
            })
            .collect(),
    )
}

pub fn list_json(list: &[Bookmark]) -> Value {
    json!(list.iter().map(|b| json!({"title": b.title, "url": b.url})).collect::<Vec<_>>())
}

/// The sites the browser used to come with. It starts with none now.
const OLD_BUILT_IN: &[(&str, &str)] = &[
    ("YouTube", "https://www.youtube.com/"),
    ("Wikipedia", "https://www.wikipedia.org/"),
    ("GitHub", "https://github.com/"),
    ("Reddit", "https://www.reddit.com/"),
    ("Gmail", "https://mail.google.com/"),
    ("Outlook", "https://outlook.live.com/"),
];

impl Default for Settings {
    fn default() -> Self {
        Settings { map: SCHEMA.iter().map(|(k, kind, d)| (k.to_string(), default_for(kind, d))).collect(), shields_off: Vec::new(), ads_ok: Vec::new(), scripts_off: Vec::new(), forget_sites: Vec::new(), redirect_block: Vec::new(), redirect_allow: Vec::new(), bookmarks: Vec::new(), shortcuts: Vec::new(), side_sites: Vec::new(), reading: Vec::new(), read: Vec::new() }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::load_from(&file());
        s.hold_for_kid();
        s
    }

    /// In a kids window the protections stay on and the ways round them stay shut, whatever the
    /// settings file says.
    pub fn hold_for_kid(&mut self) {
        let Some(kid) = crate::family::window_kid() else { return };
        for key in ["thoren_ai", "ai_setup_due", "gaming_mode", "side_on", "extensions_on", "search_suggestions", "clear_on_exit"] {
            self.set_any(key, &json!(false));
        }
        for key in ["block_ads", "block_popups", "site_watch", "tunnel_warn", "overlay_guard", "download_ask", "save_history"] {
            self.set_any(key, &json!(true));
        }
        for (key, value) in [("search", "google"), ("history_keep", "forever"), ("proxy_server", "")] {
            self.set_any(key, &json!(value));
        }
        if kid.rules.filter {
            self.set_any("secure_dns", &json!("family"));
        }
        // The news is written for grown-ups.
        let widgets: Vec<&str> = self.s("widgets").split(',').filter(|w| *w != "news").collect();
        let widgets = widgets.join(",");
        self.set_any("widgets", &json!(widgets));
        self.shields_off.clear();
        self.ads_ok.clear();
        self.forget_sites.clear();
    }

    pub fn load_from(file: &std::path::Path) -> Settings {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(file) else { return s };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return s };
        for (k, kind, _) in SCHEMA {
            if let Some(x) = v.get(*k).and_then(|x| valid(kind, x)) {
                s.map.insert(k.to_string(), x);
            }
        }
        s.upgrade(&v);
        let names = |key: &str| -> Vec<String> { v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default() };
        s.shields_off = names("shields_off");
        s.ads_ok = names("ads_ok");
        s.scripts_off = names("scripts_off");
        s.forget_sites = names("forget_sites");
        s.redirect_block = names("redirect_block");
        s.redirect_allow = names("redirect_allow");
        if let Some(list) = v.get("bookmarks").and_then(read_list) {
            s.bookmarks = list;
        }
        // Settings from before quick access existed start with the bookmarks that were shown then.
        s.shortcuts = v.get("shortcuts").and_then(read_list).unwrap_or_else(|| s.bookmarks.iter().take(12).cloned().collect());
        s.drop_built_in(&v);
        s.side_sites = v.get("side_sites").and_then(read_list).unwrap_or_default();
        s.side_sites.truncate(MAX_SIDE_SITES);
        s.reading = v.get("reading").and_then(read_list).unwrap_or_default();
        s.read = v.get("read").and_then(read_list).unwrap_or_default();
        if v.get("newtab_sites").is_none() && v.get("newtab_tiles") == Some(&json!(false)) {
            s.map.insert("newtab_sites".into(), json!("off"));
        }
        s
    }

    /// An earlier version saved its own defaults along with your choices. Move those on once; a
    /// choice made after that is kept.
    fn upgrade(&mut self, saved: &Value) {
        // See-through used to come only with a Glass theme.
        if saved.get("glass").is_none() && crate::pages::is_glass(self.s("theme")) {
            self.map.insert("glass".into(), json!(true));
        }
        // The see-through themes have no scene of their own any more: the glass is the picture.
        if ["fx-glass", "fx-frost", "fx-aqua", "fx-rose", "fx-pearl", "fx-tint"].contains(&self.s("newtab_background")) {
            self.map.insert("newtab_background".into(), json!("plain"));
        }
        let version = saved.get("settings_version").and_then(Value::as_u64).unwrap_or(1);
        // Memory Saver used to be on by default.
        if version < 2 {
            self.map.insert("memory_saver".into(), json!(false));
        }
        // The gaming sidebar used to start with ten apps.
        if version < 3 && self.s("gx_apps") == "messenger,whatsapp,discord,telegram,facebook,instagram,x,twitch,youtube,spotify" {
            self.map.insert("gx_apps".into(), Settings::default().map["gx_apps"].clone());
        }
        // The search engine used to be DuckDuckGo by default.
        if version < 5 && self.s("search") == "duckduckgo" {
            self.map.insert("search".into(), json!("google"));
        }
        // Keep open tabs across restarts by default.
        if version < 6 && self.s("startup") == "newtab" {
            self.map.insert("startup".into(), json!("continue"));
        }
        // The sidebar's icons used to sit at the top.
        if version < 7 && self.s("gx_apps_place") == "top" {
            self.map.insert("gx_apps_place".into(), json!("middle"));
        }
        // The home page starts clean: the widgets are one button away.
        if version < 9 {
            self.map.insert("newtab_widgets".into(), json!(false));
        }
        // See-through is kept per theme now; it used to stay on for whatever theme came next.
        if version < 11 && !crate::pages::is_glass(self.s("theme")) {
            self.map.insert("glass".into(), json!(false));
        }
        // Gaming mode keeps to the theme's colour now; the rainbow is a choice under RGB lights.
        if version < 10 {
            self.map.insert("rgb_lights".into(), json!(false));
        }
        // The night sky is the background now. Whoever still has the old one gets it once.
        if version < 8 {
            for (key, old) in [("newtab_background", "aurora"), ("gx_background", "gx-grid")] {
                if self.s(key) == old {
                    self.map.insert(key.into(), json!("live-night"));
                }
            }
        }
    }

    /// Takes out once the built-in bookmarks and new tab sites an earlier version saved. Anything
    /// renamed, changed or added by you stays.
    fn drop_built_in(&mut self, saved: &Value) {
        if saved.get("settings_version").and_then(Value::as_u64).unwrap_or(1) < 4 {
            let built_in = |b: &Bookmark| OLD_BUILT_IN.contains(&(b.title.as_str(), b.url.as_str()));
            self.bookmarks.retain(|b| !built_in(b));
            self.shortcuts.retain(|b| !built_in(b));
        }
    }

    /// Adds a quick access site, or changes the one at `orig`. False when the address is not usable.
    pub fn save_shortcut(&mut self, orig: &str, title: &str, url: &str) -> bool {
        let Some(url) = typed_address(url) else { return false };
        let title = title.trim();
        let title: String = if title.is_empty() {
            url.split("//").nth(1).unwrap_or(&url).split('/').next().unwrap_or("").trim_start_matches("www.").to_string()
        } else {
            title.chars().take(80).collect()
        };
        let item = Bookmark { title, url };
        if let Some(i) = self.shortcuts.iter().position(|b| !orig.is_empty() && b.url == orig) {
            self.shortcuts[i] = item;
        } else if !self.is_shortcut(&item.url) && self.shortcuts.len() < MAX_SHORTCUTS {
            self.shortcuts.push(item);
        }
        true
    }

    pub fn is_shortcut(&self, url: &str) -> bool {
        self.shortcuts.iter().any(|b| same_page(&b.url, url))
    }

    pub fn remove_shortcut(&mut self, url: &str) {
        self.shortcuts.retain(|b| !same_page(&b.url, url));
    }

    pub fn move_shortcut(&mut self, from: usize, to: usize) {
        if from < self.shortcuts.len() {
            let b = self.shortcuts.remove(from);
            self.shortcuts.insert(to.min(self.shortcuts.len()), b);
        }
    }

    /// Adds a website to the sidebar; the error says why not, in words for the user. With no title
    /// it is named after its address.
    pub fn add_side_site(&mut self, title: &str, address: &str) -> Result<(), &'static str> {
        const NOT_ONE: &str = "That does not look like a web address.";
        let url = typed_address(address).filter(|u| !crate::pages::is_internal(u)).ok_or(NOT_ONE)?;
        let host = crate::shields::host_of(&url);
        if host.is_empty() {
            return Err(NOT_ONE);
        }
        if self.side_sites.iter().any(|b| same_page(&b.url, &url)) {
            return Err("That site is already on the sidebar.");
        }
        if self.side_sites.len() >= MAX_SIDE_SITES {
            return Err("The sidebar holds up to 8 websites of your own. Remove one first.");
        }
        let title: String = title.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        let title = if title.is_empty() { host.trim_start_matches("www.").to_string() } else { title };
        self.side_sites.push(Bookmark { title, url });
        Ok(())
    }

    pub fn remove_side_site(&mut self, url: &str) {
        self.side_sites.retain(|b| b.url != url);
    }

    pub fn save(&self) {
        self.save_to(&file());
        // The other windows are told only when something is different.
        let text = self.to_json().to_string();
        let mut last = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        if *last != text {
            *last = text;
            SAVED.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Also used for a profile that is not the one running.
    pub fn save_to(&self, file: &std::path::Path) {
        let _ = file.parent().map(std::fs::create_dir_all);
        let text = serde_json::to_string_pretty(&self.to_json()).unwrap_or_default();
        let tmp = file.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, file);
        }
    }

    pub fn to_json(&self) -> Value {
        let mut m = self.map.clone();
        m.insert("settings_version".into(), json!(11));
        m.insert("shields_off".into(), json!(self.shields_off));
        m.insert("ads_ok".into(), json!(self.ads_ok));
        m.insert("scripts_off".into(), json!(self.scripts_off));
        m.insert("forget_sites".into(), json!(self.forget_sites));
        m.insert("redirect_block".into(), json!(self.redirect_block));
        m.insert("redirect_allow".into(), json!(self.redirect_allow));
        m.insert("bookmarks".into(), list_json(&self.bookmarks));
        m.insert("shortcuts".into(), list_json(&self.shortcuts));
        m.insert("side_sites".into(), list_json(&self.side_sites));
        m.insert("reading".into(), list_json(&self.reading));
        m.insert("read".into(), list_json(&self.read));
        Value::Object(m)
    }

    /// Whether an AI feature may run. With "Block AI Enhancements" on, only the ones you let through
    /// by name; a feature added later is in no list, so it starts blocked.
    pub fn ai_may(&self, feature: &str) -> bool {
        let named = |key: &str| self.map.get(key).and_then(Value::as_str).is_some_and(|list| list.split(',').any(|f| f == feature));
        if self.map.get("ai_block").and_then(Value::as_bool).unwrap_or(false) {
            named("ai_allowed")
        } else {
            !named("ai_off")
        }
    }

    /// The AI feature a setting belongs to. Blocked, the setting reads as off; what you chose is kept.
    fn behind(key: &str) -> Option<&'static str> {
        match key {
            "thoren_ai" | "ai_setup_due" => Some("assistant"),
            "ai_web" => Some("web_answers"),
            "translate_offer" => Some("translate"),
            "ai_engine" => Some("models"),
            _ => None,
        }
    }

    pub fn b(&self, key: &str) -> bool {
        if crate::tor::is_window() {
            if let Some(v) = crate::tor::forced_bool(key) {
                return v;
            }
        }
        if Self::behind(key).is_some_and(|f| !self.ai_may(f)) {
            return false;
        }
        self.map.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn s(&self, key: &str) -> &str {
        if crate::tor::is_window() {
            if let Some(v) = crate::tor::forced_str(key) {
                return v;
            }
        }
        if key == "ai_engine" && !self.ai_may("models") {
            return "basic";
        }
        self.map.get(key).and_then(Value::as_str).unwrap_or("")
    }

    /// The settings as the browser's own pages should show them.
    pub fn shown_json(&self) -> Value {
        let mut all = self.to_json();
        for key in ["thoren_ai", "ai_setup_due", "ai_web", "translate_offer"] {
            all[key] = json!(self.b(key));
        }
        all["ai_engine"] = json!(self.s("ai_engine"));
        all
    }
    /// The theme changed: see-through is what you last chose for this theme, else on for a Glass
    /// theme and off for the others.
    pub fn glass_follows_theme(&mut self) {
        let theme = self.s("theme").to_string();
        let chosen = self.s("glass_by_theme").split(',').find_map(|part| part.split_once(':').filter(|(t, _)| *t == theme).map(|(_, on)| on == "1"));
        self.map.insert("glass".into(), json!(chosen.unwrap_or_else(|| crate::pages::is_glass(&theme))));
    }

    /// You switched see-through on or off: this theme keeps that.
    pub fn remember_glass(&mut self) {
        let theme = self.s("theme").to_string();
        let now = format!("{theme}:{}", u8::from(self.b("glass")));
        let mut kept: Vec<String> = self.s("glass_by_theme").split(',').filter(|part| part.split_once(':').is_some_and(|(t, _)| t != theme)).map(str::to_string).collect();
        kept.push(now);
        self.set_any("glass_by_theme", &json!(kept.join(",")));
    }

    /// Without see-through, a new tab left empty by a Glass theme gets the night sky back.
    pub fn refill_empty_scene(&mut self) {
        if !self.b("glass") && self.s("newtab_background") == "plain" && self.b("theme_scene") {
            self.set_any("newtab_background", &json!("live-night"));
        }
    }

    pub fn n(&self, key: &str) -> i64 {
        self.map.get(key).and_then(Value::as_i64).unwrap_or(0)
    }

    /// Changes one setting by name; false when the name or the value is not allowed.
    pub fn set_any(&mut self, key: &str, value: &Value) -> bool {
        let Some((_, kind, _)) = SCHEMA.iter().find(|(k, _, _)| *k == key) else { return false };
        let Some(v) = valid(kind, value) else { return false };
        self.map.insert(key.to_string(), v);
        true
    }

    /// Puts every setting back to its default (bookmarks are kept, and so is the password lock,
    /// which only Windows Hello may remove).
    pub fn reset(&mut self) {
        let d = Settings::default();
        let lock = self.b("password_lock");
        self.map = d.map;
        self.map.insert("password_lock".into(), json!(lock));
        self.shields_off.clear();
        self.ads_ok.clear();
        self.scripts_off.clear();
        self.forget_sites.clear();
        self.redirect_block.clear();
        self.redirect_allow.clear();
    }

    /// Puts a page first on the reading list; one already read goes back to unread.
    pub fn read_later(&mut self, title: &str, url: &str) -> bool {
        if !is_web_url(url) || crate::pages::is_internal(url) {
            return false;
        }
        self.forget_reading(url);
        let title: String = title.trim().chars().filter(|c| !c.is_control()).take(120).collect();
        let title = if title.is_empty() { crate::shields::host_of(url).trim_start_matches("www.").to_string() } else { title };
        self.reading.insert(0, Bookmark { title, url: url.to_string() });
        self.reading.truncate(MAX_READING);
        true
    }

    pub fn in_reading(&self, url: &str) -> bool {
        self.reading.iter().any(|b| same_page(&b.url, url))
    }

    pub fn forget_reading(&mut self, url: &str) {
        self.reading.retain(|b| !same_page(&b.url, url));
        self.read.retain(|b| !same_page(&b.url, url));
    }

    /// Moves a page between "unread" and "read".
    pub fn set_read(&mut self, url: &str, read: bool) {
        let (from, to) = if read { (&mut self.reading, &mut self.read) } else { (&mut self.read, &mut self.reading) };
        if let Some(i) = from.iter().position(|b| same_page(&b.url, url)) {
            let page = from.remove(i);
            to.insert(0, page);
            to.truncate(MAX_READING);
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| same_page(&b.url, url))
    }

    pub fn shields_on(&self, host: &str) -> bool {
        !self.shields_off.iter().any(|h| h == host)
    }

    pub fn search_url(&self, query: &str) -> String {
        let q: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        if self.s("search") == "custom" {
            let t = self.s("custom_search");
            if is_web_url(t) && t.contains("%s") {
                return t.replace("%s", &q);
            }
        }
        let base = ENGINES.iter().find(|(n, _, _)| *n == self.s("search")).map(|(_, _, u)| *u).unwrap_or(ENGINES[0].2);
        format!("{base}{q}")
    }

    pub fn engine_name(&self) -> String {
        if self.s("search") == "custom" {
            return "your search engine".into();
        }
        ENGINES.iter().find(|(n, _, _)| *n == self.s("search")).map(|(_, name, _)| name.to_string()).unwrap_or_else(|| "Google".into())
    }

    pub fn home_url(&self) -> String {
        let h = self.s("home_page");
        if is_web_url(h) { h.to_string() } else { crate::NEWTAB.to_string() }
    }
}

/// (id, name, query URL prefix)
pub const ENGINES: &[(&str, &str, &str)] = &[
    ("google", "Google", "https://www.google.com/search?q="),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    ("brave", "Brave Search", "https://search.brave.com/search?q="),
    ("startpage", "Startpage", "https://www.startpage.com/do/search?q="),
    ("bing", "Bing", "https://www.bing.com/search?q="),
];

pub fn is_web_url(u: &str) -> bool {
    u.starts_with("https://") || u.starts_with("http://")
}

fn same_page(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Turns what the user typed in the address bar into a URL: a web address, or a search.
pub fn resolve_input(text: &str, settings: &Settings) -> String {
    let t = text.trim();
    if t.is_empty() {
        return crate::NEWTAB.to_string();
    }
    if is_web_url(t) {
        return t.to_string();
    }
    let lower = t.to_lowercase();
    if let Some(page) = lower.strip_prefix("thoren://") {
        let (name, frag) = match page.split_once('#') {
            Some((n, f)) => (n, Some(f)),
            None => (page, None),
        };
        // "settings/privacy/shields": the page, then the part of it.
        let (name, part) = match name.trim_end_matches('/').split_once('/') {
            Some((n, p)) => (n, Some(p)),
            None => (name.trim_end_matches('/'), frag),
        };
        return match name {
            "settings" => match part {
                Some(f) if !f.is_empty() && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/') => format!("{}#{f}", crate::SETTINGS),
                _ => crate::SETTINGS.to_string(),
            },
            "history" => crate::HISTORY.to_string(),
            "arcade" | "games" => crate::ARCADE.to_string(),
            _ => crate::NEWTAB.to_string(),
        };
    }
    // Looks like a host name (with optional port and path) and has no spaces.
    let host_part = t.split(['/', '?', '#']).next().unwrap_or("");
    let host_only = host_part.split(':').next().unwrap_or("");
    let looks_like_host = !t.contains(' ')
        && (host_only.eq_ignore_ascii_case("localhost")
            || host_only.parse::<std::net::Ipv4Addr>().is_ok()
            || (host_only.contains('.')
                && !host_only.starts_with('.')
                && !host_only.ends_with('.')
                && host_only.rsplit('.').next().map(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())).unwrap_or(false)));
    if looks_like_host {
        let local = host_only.eq_ignore_ascii_case("localhost") || host_only.parse::<std::net::Ipv4Addr>().map(|ip| ip.is_private() || ip.is_loopback()).unwrap_or(false);
        return format!("{}://{t}", if local { "http" } else { "https" });
    }
    settings.search_url(t)
}

/// An address typed into a form ("youtube.com" becomes https://youtube.com), or None.
pub fn typed_address(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 2000 || t.contains(char::is_whitespace) {
        None
    } else if is_web_url(t) {
        Some(t.to_string())
    } else if t.contains("://") || !t.contains('.') {
        None
    } else {
        Some(format!("https://{t}"))
    }
}

// ---------------------------------------------------------------- recently visited
// Kept only while the user has chosen "Recently visited" for the new tab page.

fn recent_file() -> PathBuf {
    browser_dir().join("recent.json")
}

pub fn load_recent() -> Vec<Bookmark> {
    std::fs::read_to_string(recent_file()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| read_list(&v)).unwrap_or_default()
}

pub fn save_recent(list: &[Bookmark]) {
    if list.is_empty() {
        let _ = std::fs::remove_file(recent_file());
    } else {
        let _ = std::fs::create_dir_all(browser_dir());
        let _ = std::fs::write(recent_file(), list_json(list).to_string());
    }
}

/// Puts a visited page first; one entry per site.
pub fn add_recent(list: &mut Vec<Bookmark>, title: &str, url: &str) {
    let host = crate::shields::host_of(url);
    if host.is_empty() {
        return;
    }
    list.retain(|b| crate::shields::host_of(&b.url) != host);
    let title = if title.trim().is_empty() { host.trim_start_matches("www.").to_string() } else { title.trim().chars().take(80).collect() };
    list.insert(0, Bookmark { title, url: url.to_string() });
    list.truncate(MAX_RECENT);
}

// ---------------------------------------------------------------- free tunnel addresses

/// Services that hand out a free public address for a program on someone's own computer. Crooks
/// use them for fake login pages and malware because they cost nothing, need no sign-up and vanish.
const TUNNELS: &[&str] = &["trycloudflare.com", "ngrok-free.app", "ngrok-free.dev", "ngrok.io", "ngrok.app", "loca.lt", "localtunnel.me", "serveo.net", "lhr.life", "localhost.run", "pinggy.link", "pinggy.io"];

/// The service behind a host, when it is one of the free tunnel ones.
pub fn tunnel_service(host: &str) -> Option<&'static str> {
    TUNNELS.iter().copied().find(|t| thoren_core::webcheck::is_within(host, t))
}

fn tunnel_file() -> PathBuf {
    browser_dir().join("tunnels.json")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Whether the user said this exact address is fine and the time they gave has not run out.
pub fn tunnel_allowed(host: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(tunnel_file()) else { return false };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return false };
    // 0 means always
    v.get(host).and_then(Value::as_u64).is_some_and(|until| until == 0 || until > now_secs())
}

/// The tunnel addresses trusted right now.
pub fn tunnels() -> Vec<String> {
    let map = std::fs::read_to_string(tunnel_file()).ok().and_then(|t| serde_json::from_str::<serde_json::Map<String, Value>>(&t).ok()).unwrap_or_default();
    map.keys().filter(|host| tunnel_allowed(host)).cloned().collect()
}

/// Stops trusting one tunnel address, or all of them.
pub fn forget_tunnels(host: Option<&str>) {
    let mut map = std::fs::read_to_string(tunnel_file()).ok().and_then(|t| serde_json::from_str::<serde_json::Map<String, Value>>(&t).ok()).unwrap_or_default();
    match host {
        Some(h) => {
            map.remove(h);
        }
        None => map.clear(),
    }
    let _ = std::fs::write(tunnel_file(), Value::Object(map).to_string());
}

/// Remembers an address for `days` days, or for good when `days` is 0. Old entries are dropped.
pub fn allow_tunnel(host: &str, days: u64) {
    let mut map = std::fs::read_to_string(tunnel_file()).ok().and_then(|t| serde_json::from_str::<serde_json::Map<String, Value>>(&t).ok()).unwrap_or_default();
    let now = now_secs();
    map.retain(|_, v| v.as_u64().is_some_and(|until| until == 0 || until > now));
    map.insert(host.to_string(), json!(if days == 0 { 0 } else { now + days * 86_400 }));
    let _ = std::fs::create_dir_all(browser_dir());
    let _ = std::fs::write(tunnel_file(), Value::Object(map).to_string());
}

// ---------------------------------------------------------------- closed the wrong way

fn crash_session_file() -> PathBuf {
    browser_dir().join("session.crash.json")
}

fn running_file() -> PathBuf {
    browser_dir().join("running.flag")
}

/// Called when the first window starts. True when the last run never said it was closing, which
/// means it crashed or was ended from outside. The flag is set again for this run.
pub fn started_after_crash() -> bool {
    let crashed = running_file().exists();
    let _ = std::fs::create_dir_all(browser_dir());
    // The tabs of the run that crashed are kept apart, so new changes do not overwrite them.
    let _ = std::fs::remove_file(crash_session_file());
    if crashed {
        let _ = std::fs::copy(session_file(), crash_session_file());
    }
    let _ = std::fs::write(running_file(), b"1");
    crashed
}

/// Called when the browser closes on purpose.
pub fn closed_on_purpose() {
    let _ = std::fs::remove_file(running_file());
}

// ---------------------------------------------------------------- lifetime counts

fn stats_file() -> PathBuf {
    browser_dir().join("stats.json")
}

/// How many ads and trackers were blocked in all the earlier runs of the browser.
pub fn load_blocked_total() -> u64 {
    std::fs::read_to_string(stats_file()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("blocked").and_then(Value::as_u64)).unwrap_or(0)
}

/// The companion (Cub) on the new tab page: one small file per profile, written by the page itself.
fn companion_file() -> PathBuf {
    browser_dir().join("companion.json")
}

pub fn load_companion() -> String {
    std::fs::read_to_string(companion_file()).ok().filter(|t| serde_json::from_str::<Value>(t).map_or(false, |v| v.is_object())).unwrap_or_else(|| "{}".into())
}

/// Keeps only a JSON object of a sensible size, so a page cannot fill the disk.
pub fn save_companion(text: &str) -> bool {
    if text.len() > 96_000 || !serde_json::from_str::<Value>(text).map_or(false, |v| v.is_object()) {
        return false;
    }
    let _ = std::fs::create_dir_all(browser_dir());
    thoren_core::fileio::write_atomic(&companion_file(), text.as_bytes()).is_ok()
}

pub fn save_blocked_total(total: u64) {
    let _ = std::fs::create_dir_all(browser_dir());
    let _ = std::fs::write(stats_file(), json!({"blocked": total}).to_string());
}

// ---------------------------------------------------------------- session

/// Where a window was on the screen, as Windows keeps it (see SetWindowPlacement).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

/// One window's tabs, as they are saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedWindow {
    /// (address, pinned, group): which of the groups counted from 1, or 0.
    pub tabs: Vec<(String, bool, usize)>,
    pub titles: Vec<String>,
    pub active: usize,
    /// (name, colour, collapsed)
    pub groups: Vec<(String, String, bool)>,
    pub place: Option<Place>,
}

impl SavedWindow {
    fn to_json(&self) -> Value {
        let mut v = json!({
            "active": self.active,
            "tabs": self.tabs.iter().zip(&self.titles).map(|((u, p, g), t)| json!({"u": u, "p": p, "g": g, "t": t})).collect::<Vec<_>>(),
            "groups": self.groups.iter().map(|(n, c, f)| json!({"n": n, "c": c, "f": f})).collect::<Vec<_>>(),
        });
        if let Some(p) = self.place {
            v["place"] = json!([p.left, p.top, p.right, p.bottom, p.maximized]);
        }
        v
    }

    fn from_json(v: &Value) -> SavedWindow {
        let (tabs, titles): (Vec<(String, bool, usize)>, Vec<String>) = v
            .get("tabs")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|t| {
                        let u = t.get("u")?.as_str()?.to_string();
                        let title = t.get("t").and_then(Value::as_str).unwrap_or("").to_string();
                        (is_web_url(&u) || u.starts_with("https://thoren.")).then(|| ((u, t.get("p").and_then(Value::as_bool).unwrap_or(false), t.get("g").and_then(Value::as_u64).unwrap_or(0) as usize), title))
                    })
                    .take(500)
                    .unzip()
            })
            .unwrap_or_default();
        let groups = v
            .get("groups")
            .and_then(Value::as_array)
            .map(|a| {
                let text = |g: &Value, k: &str| g.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                a.iter().take(60).map(|g| (text(g, "n"), text(g, "c"), g.get("f").and_then(Value::as_bool).unwrap_or(false))).collect()
            })
            .unwrap_or_default();
        let place = v.get("place").and_then(Value::as_array).filter(|p| p.len() == 5).and_then(|p| {
            let n = |i: usize| p[i].as_i64().and_then(|n| i32::try_from(n).ok());
            let (left, top, right, bottom) = (n(0)?, n(1)?, n(2)?, n(3)?);
            (right > left && bottom > top).then(|| Place { left, top, right, bottom, maximized: p[4].as_bool().unwrap_or(false) })
        });
        SavedWindow { tabs, titles, active: v.get("active").and_then(Value::as_u64).unwrap_or(0) as usize, groups, place }
    }
}

/// The most windows that are saved and brought back.
const MOST_WINDOWS: usize = 30;

/// The first window is written where the only one always was, any others under "more".
fn session_json(windows: &[SavedWindow]) -> Value {
    let mut v = windows.first().map_or_else(|| SavedWindow::default().to_json(), SavedWindow::to_json);
    if windows.len() > 1 {
        v["more"] = json!(windows.iter().skip(1).take(MOST_WINDOWS - 1).map(SavedWindow::to_json).collect::<Vec<_>>());
    }
    v
}

fn session_of(v: &Value) -> Vec<SavedWindow> {
    let more = v.get("more").and_then(Value::as_array).into_iter().flatten().take(MOST_WINDOWS - 1);
    std::iter::once(v).chain(more).map(SavedWindow::from_json).filter(|w| !w.tabs.is_empty()).collect()
}

/// Every open window, the one in front first.
pub fn save_session(windows: &[SavedWindow]) {
    let _ = std::fs::create_dir_all(browser_dir());
    let _ = std::fs::write(session_file(), session_json(windows).to_string());
}

/// The windows that were open when the browser was last closed.
pub fn load_session() -> Vec<SavedWindow> {
    read_session(&session_file())
}

/// The windows that were open when the last run crashed.
pub fn load_crash_session() -> Vec<SavedWindow> {
    read_session(&crash_session_file())
}

fn read_session(path: &std::path::Path) -> Vec<SavedWindow> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    session_of(&v)
}

// ---------------------------------------------------------------- bookmark import

fn collect(node: &Value, out: &mut Vec<Bookmark>) {
    match node.get("type").and_then(Value::as_str) {
        Some("url") => {
            if let Some(url) = node.get("url").and_then(Value::as_str).filter(|u| is_web_url(u)) {
                let title = node.get("name").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(url).to_string();
                out.push(Bookmark { title, url: url.to_string() });
            }
        }
        _ => {
            if let Some(kids) = node.get("children").and_then(Value::as_array) {
                for k in kids {
                    collect(k, out);
                }
            }
        }
    }
}

/// Reads the bookmarks of Brave, Chrome or Edge on this PC (only when the user asks for it).
pub fn read_bookmarks_of(browser: &str) -> Result<Vec<Bookmark>, String> {
    let local = thoren_core::paths::local_app_data();
    let (name, path) = match browser {
        "brave" => ("Brave", local.join(r"BraveSoftware\Brave-Browser\User Data\Default\Bookmarks")),
        "chrome" => ("Chrome", local.join(r"Google\Chrome\User Data\Default\Bookmarks")),
        "edge" => ("Edge", local.join(r"Microsoft\Edge\User Data\Default\Bookmarks")),
        _ => return Err("Unknown browser.".into()),
    };
    let text = std::fs::read_to_string(&path).map_err(|_| format!("No {name} bookmarks were found on this PC."))?;
    let v: Value = serde_json::from_str(&text).map_err(|_| format!("The {name} bookmarks file could not be read."))?;
    let mut out = Vec::new();
    if let Some(roots) = v.get("roots").and_then(Value::as_object) {
        for key in ["bookmark_bar", "other", "synced"] {
            if let Some(r) = roots.get(key) {
                collect(r, &mut out);
            }
        }
    }
    Ok(out)
}

impl Settings {
    /// Adds bookmarks that are not saved yet. Returns how many were new.
    pub fn merge_bookmarks(&mut self, list: Vec<Bookmark>) -> usize {
        let mut added = 0;
        for b in list {
            if self.bookmarks.len() >= 500 {
                break;
            }
            if !self.is_bookmarked(&b.url) {
                self.bookmarks.push(b);
                added += 1;
            }
        }
        added
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_is_saved_and_brought_back() {
        let window = |url: &str, place: Option<Place>| SavedWindow {
            tabs: vec![(url.into(), true, 1), ("https://thoren.newtab/".into(), false, 0)],
            titles: vec!["A".into(), "New tab".into()],
            active: 1,
            groups: vec![("Work".into(), "blue".into(), false)],
            place,
        };
        let two = [window("https://a.example/", Some(Place { left: 10, top: 20, right: 900, bottom: 700, maximized: true })), window("https://b.example/", None)];
        assert_eq!(session_of(&session_json(&two)), two);
        // The one-window file of before is still read, and written the same way.
        let old = json!({"active": 0, "tabs": [{"u": "https://c.example/", "p": false, "g": 0, "t": "C"}], "groups": []});
        let read = session_of(&old);
        assert_eq!((read.len(), read[0].tabs[0].0.as_str(), read[0].place), (1, "https://c.example/", None));
        assert!(session_json(&read).get("more").is_none());
        // A window with nothing to open, and a place that cannot be, are left out.
        let odd = json!({"tabs": [], "more": [{"tabs": [{"u": "javascript:alert(1)"}]}, {"tabs": [{"u": "https://d.example/"}], "place": [50, 0, 10, 5, false]}]});
        let read = session_of(&odd);
        assert_eq!((read.len(), read[0].place), (1, None));
    }
    #[test]
    fn one_switch_blocks_every_ai_feature() {
        let mut s = Settings::default();
        assert!(AI_FEATURES.iter().all(|f| s.ai_may(f)));
        s.set_any("thoren_ai", &json!(true));
        s.set_any("ai_engine", &json!("claude"));
        s.set_any("ai_block", &json!(true));
        assert!(AI_FEATURES.iter().all(|f| !s.ai_may(f)) && !s.ai_may("something_new"));
        assert!(!s.b("thoren_ai") && !s.b("translate_offer") && s.s("ai_engine") == "basic");
        // What was chosen is kept for when the switch goes off again.
        assert_eq!(s.to_json()["thoren_ai"], json!(true));
        s.set_any("ai_allowed", &json!("translate"));
        assert!(s.ai_may("translate") && !s.ai_may("assistant"));
        s.set_any("ai_block", &json!(false));
        s.set_any("ai_off", &json!("models"));
        assert!(s.ai_may("assistant") && !s.ai_may("models") && s.b("thoren_ai") && s.s("ai_engine") == "basic");
    }

    #[test]
    fn companion_save_refuses_junk() {
        assert!(!save_companion("not json"));
        assert!(!save_companion("[1,2]"));
        assert!(!save_companion(&format!("{{\"x\":\"{}\"}}", "a".repeat(120_000))));
    }

    #[test]
    fn address_bar() {
        let s = Settings::default();
        assert_eq!(resolve_input("example.com", &s), "https://example.com");
        assert_eq!(resolve_input("example.com/a b", &s), s.search_url("example.com/a b"));
        assert_eq!(resolve_input("localhost:8080", &s), "http://localhost:8080");
        assert_eq!(resolve_input("192.168.1.1", &s), "http://192.168.1.1");
        assert!(resolve_input("rust language", &s).starts_with("https://www.google.com/search?q=rust+language"));
        assert_eq!(resolve_input("http://x.org", &s), "http://x.org");
        assert_eq!(resolve_input("thoren://settings", &s), crate::SETTINGS);
        assert_eq!(resolve_input("thoren://history", &s), crate::HISTORY);
        assert_eq!(resolve_input("thoren://arcade", &s), crate::ARCADE);
        assert_eq!(resolve_input("thoren://settings#shields", &s), format!("{}#shields", crate::SETTINGS));
        assert_eq!(resolve_input("thoren://settings/privacy/shields", &s), format!("{}#privacy/shields", crate::SETTINGS));
        assert_eq!(resolve_input("Thoren://Settings/appearance/", &s), format!("{}#appearance", crate::SETTINGS));
        assert_eq!(resolve_input("thoren://settings/<script>", &s), crate::SETTINGS);
    }
    #[test]
    fn quick_access_and_recent() {
        let mut s = Settings::default();
        s.shortcuts.clear();
        assert!(s.save_shortcut("", "", "youtube.com"));
        assert_eq!(s.shortcuts[0], Bookmark { title: "youtube.com".into(), url: "https://youtube.com".into() });
        assert!(s.save_shortcut("", "again", "https://youtube.com/"));
        assert_eq!(s.shortcuts.len(), 1);
        assert!(s.save_shortcut("https://youtube.com", "Tube", "youtube.com"));
        assert_eq!(s.shortcuts[0].title, "Tube");
        assert!(!s.save_shortcut("", "x", "javascript:alert(1)"));
        assert!(!s.save_shortcut("", "x", "file://c/x.txt"));
        let mut r = Vec::new();
        add_recent(&mut r, "A", "https://a.com/1");
        add_recent(&mut r, "B", "https://b.com/");
        add_recent(&mut r, "A2", "https://a.com/2");
        assert_eq!(r.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["A2", "B"]);
    }
    #[test]
    fn reading_list() {
        let mut s = Settings::default();
        assert!(s.read_later("One", "https://a.test/1"));
        assert!(s.read_later("", "https://www.b.test/"));
        assert!(!s.read_later("x", "javascript:alert(1)"));
        assert!(!s.read_later("x", "https://thoren.settings/"));
        assert_eq!(s.reading.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["b.test", "One"]);
        s.set_read("https://a.test/1", true);
        assert!(!s.in_reading("https://a.test/1"));
        assert_eq!(s.read[0].title, "One");
        // Saving it again makes it unread, once.
        assert!(s.read_later("One again", "https://a.test/1"));
        assert!(s.read.is_empty());
        assert_eq!(s.reading.len(), 2);
        s.forget_reading("https://www.b.test");
        assert_eq!(s.to_json()["reading"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn settings_validation() {
        let mut s = Settings::default();
        assert!(s.set_any("accent", &json!("#ff00aa")));
        assert!(!s.set_any("accent", &json!("red")));
        assert!(!s.set_any("theme", &json!("neon")));
        assert!(s.set_any("tab_width", &json!(9999)));
        assert_eq!(s.n("tab_width"), 320);
        assert!(!s.set_any("not_a_setting", &json!(true)));
        assert!(!s.b("memory_saver"));
        assert!(s.set_any("newtab_background", &json!("live-snow")));
        assert!(s.set_any("search", &json!("custom")));
        s.set_any("custom_search", &json!("https://example.com/?q=%s"));
        assert_eq!(s.search_url("a b"), "https://example.com/?q=a+b");
    }

    #[test]
    fn own_sidebar_sites_are_checked_and_limited() {
        let mut s = Settings::default();
        assert!(s.add_side_site("", "www.example.com").is_ok());
        assert_eq!(s.side_sites[0], Bookmark { title: "example.com".into(), url: "https://www.example.com".into() });
        assert!(s.add_side_site("Again", "https://www.example.com/").is_err());
        for bad in ["", "two words", "nodot", "file:///c:/x.txt", "https://thoren.settings/"] {
            assert!(s.add_side_site("", bad).is_err(), "{bad}");
        }
        for i in 1..MAX_SIDE_SITES {
            assert!(s.add_side_site("x", &format!("site{i}.test")).is_ok());
        }
        assert!(s.add_side_site("", "onemore.test").is_err());
        s.remove_side_site("https://www.example.com");
        assert_eq!(s.side_sites.len(), MAX_SIDE_SITES - 1);
        assert_eq!(s.to_json()["side_sites"].as_array().unwrap().len(), MAX_SIDE_SITES - 1);
    }

    #[test]
    fn built_in_bookmarks_are_gone() {
        let fresh = Settings::default();
        assert!(fresh.bookmarks.is_empty() && fresh.shortcuts.is_empty());
        let mark = |t: &str, u: &str| Bookmark { title: t.into(), url: u.into() };
        let saved = vec![mark("YouTube", "https://www.youtube.com/"), mark("My videos", "https://www.youtube.com/"), mark("Gmail", "https://mail.google.com/"), mark("News", "https://news.test/")];
        let kept = |version: u64| {
            let mut s = Settings::default();
            s.bookmarks = saved.clone();
            s.shortcuts = saved.clone();
            s.drop_built_in(&json!({"settings_version": version}));
            assert_eq!(s.bookmarks, s.shortcuts);
            s.bookmarks.iter().map(|b| b.title.clone()).collect::<Vec<_>>()
        };
        assert_eq!(kept(3), ["My videos", "News"]);
        assert_eq!(kept(4), ["YouTube", "My videos", "Gmail", "News"], "added again afterwards, so they stay");
    }

    #[test]
    fn the_night_sky_replaces_the_old_backgrounds_once() {
        let upgraded = |key: &str, value: &str, version: u64| {
            let mut s = Settings::default();
            assert!(s.set_any(key, &json!(value)));
            s.upgrade(&json!({"settings_version": version}));
            s.s(key).to_string()
        };
        assert_eq!(Settings::default().s("newtab_background"), "live-night");
        assert_eq!(Settings::default().s("gx_background"), "live-night");
        assert_eq!(upgraded("newtab_background", "aurora", 7), "live-night");
        assert_eq!(upgraded("gx_background", "gx-grid", 7), "live-night");
        assert_eq!(upgraded("gx_background", "gx-grid", 8), "gx-grid", "chosen afterwards, so it stays");
        assert_eq!(upgraded("gx_background", "gx-grid,gx-city", 7), "gx-grid,gx-city", "your own list stays");
        assert_eq!(upgraded("newtab_background", "live-snow", 7), "live-snow");
    }

    #[test]
    fn google_replaces_the_old_default_search_once() {
        let upgraded = |engine: &str, version: u64| {
            let mut s = Settings::default();
            s.set_any("search", &json!(engine));
            s.upgrade(&json!({"settings_version": version}));
            s.s("search").to_string()
        };
        assert_eq!(Settings::default().s("search"), "google");
        assert_eq!(upgraded("duckduckgo", 4), "google");
        assert_eq!(upgraded("duckduckgo", 5), "duckduckgo", "chosen afterwards, so it stays");
        assert_eq!(upgraded("brave", 4), "brave", "an engine you picked stays");
    }

    #[test]
    fn old_default_apps_are_replaced_once() {
        let old = "messenger,whatsapp,discord,telegram,facebook,instagram,x,twitch,youtube,spotify";
        let upgraded = |apps: &str, version: u64| {
            let mut s = Settings::default();
            s.set_any("gx_apps", &json!(apps));
            s.upgrade(&json!({"settings_version": version}));
            s.s("gx_apps").to_string()
        };
        assert_eq!(upgraded(old, 2), "messenger,whatsapp,discord");
        assert_eq!(upgraded(old, 3), old, "chosen again afterwards, so it stays");
        assert_eq!(upgraded("steam,x", 2), "steam,x", "a list you picked stays");
    }
}
