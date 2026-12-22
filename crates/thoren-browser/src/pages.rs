//! Thoren's own pages, served from thoren:// (shown as https://thoren.<page>/): the browser
//! interface, the new tab page, settings and the warning pages. Nothing is loaded from the internet.

use std::borrow::Cow;
use std::sync::RwLock;

use wry::http::{HeaderValue, Request, Response};

const CHROME: &str = include_str!("../ui/chrome.html");
const DRAWER: &str = include_str!("../ui/drawer.html");
const OVERLAY: &str = include_str!("../ui/overlay.html");
const GAMING: &str = include_str!("../ui/gaming.html");
const NEWTAB: &str = include_str!("../ui/newtab.html");
const SETTINGS: &str = include_str!("../ui/settings.html");
const HISTORY: &str = include_str!("../ui/history.html");
const WARNING: &str = include_str!("../ui/warning.html");
const INSECURE: &str = include_str!("../ui/insecure.html");
const ARCADE: &str = include_str!("../ui/arcade.html");
const KIDSTOP: &str = include_str!("../ui/kidstop.html");
const CAST: &str = include_str!("../ui/cast.html");
const CASTCAM: &str = include_str!("../ui/castcam.html");
const PLAYER: &str = include_str!("../ui/player.html");
const TASKS_PAGE: &str = include_str!("../ui/tasks.html");
const WIDGETS_JS: &str = include_str!("../ui/widgets.js");
const WIDGETS_CSS: &str = include_str!("../ui/widgets.css");
const COMPANION_JS: &str = include_str!("../ui/companion.js");
const COMPANION_CSS: &str = include_str!("../ui/companion.css");
const PAL: &str = include_str!("../ui/pal.html");
const COMMON_CSS: &str = include_str!("../ui/common.css");
const LOGO: &[u8] = include_bytes!("../../../assets/logo.png");
const LEGAL_JS: &str = include_str!("../ui/legal.js");
const SCENES_JS: &str = include_str!("../ui/scenes.js");
const LAYOUTS_JS: &str = include_str!("../ui/layouts.js");
const LAYOUT_EDITOR_JS: &str = include_str!("../ui/layouteditor.js");
const SWITCHES_JS: &str = include_str!("../ui/switches.js");
const FLUID_JS: &str = include_str!("../ui/fluid.js");
const PRIVACY: &str = include_str!("../../../PRIVACY.md");
const TERMS: &str = include_str!("../../../TERMS.md");

const CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data:; connect-src 'self'; frame-ancestors 'none'";

const PAGES: &[&str] = &["chrome", "drawer", "overlay", "newtab", "settings", "history", "warning", "insecure", "gaming", "arcade", "cast", "castcam", "player", "tasks", "kidstop", "profiles", "pal"];

/// True only for Thoren's own pages. A website named like "thoren.example" is not one.
pub fn is_internal(url: &str) -> bool {
    url.strip_prefix("https://thoren.").and_then(|r| r.split(['/', '?', '#']).next()).is_some_and(|p| PAGES.contains(&p))
}

/// What the pages read: the state for the new tab page and settings, and the theme variables.
pub struct Assets {
    pub api: RwLock<String>,
    pub theme: RwLock<String>,
    /// Weather and news for the new tab page.
    pub widgets: RwLock<String>,
    /// The icons of the sites open in tabs, by icons::key of the site. Kept in memory only.
    pub tab_icons: RwLock<std::collections::HashMap<String, Vec<u8>>>,
    /// The pictures, videos and songs you opened from this PC (media.rs).
    pub media: crate::media::Files,
    /// The picture Screenshot to text is drawn on, while it is.
    pub ocr: RwLock<Vec<u8>>,
}

impl Assets {
    pub fn new() -> Assets {
        Assets { api: RwLock::new("{}".into()), theme: RwLock::new(String::new()), widgets: RwLock::new("{}".into()), tab_icons: RwLock::new(Default::default()), media: Default::default(), ocr: RwLock::new(Vec::new()) }
    }
}

fn respond(status: u16, mime: &str, body: Cow<'static, [u8]>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", CSP)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(body)
        .unwrap()
}

/// Pictures of the background scenes, taken from the new tab page itself.
const THUMBS: &[(&str, &[u8])] = &[
    ("aurora", include_bytes!("../ui/thumbs/aurora.jpg")),
    ("fx-aurora", include_bytes!("../ui/thumbs/fx-aurora.jpg")),
    ("fx-embers", include_bytes!("../ui/thumbs/fx-embers.jpg")),
    ("fx-forest", include_bytes!("../ui/thumbs/fx-forest.jpg")),
    ("fx-mint", include_bytes!("../ui/thumbs/fx-mint.jpg")),
    ("fx-ocean", include_bytes!("../ui/thumbs/fx-ocean.jpg")),
    ("fx-rain", include_bytes!("../ui/thumbs/fx-rain.jpg")),
    ("fx-sakura", include_bytes!("../ui/thumbs/fx-sakura.jpg")),
    ("fx-sky", include_bytes!("../ui/thumbs/fx-sky.jpg")),
    ("fx-snow", include_bytes!("../ui/thumbs/fx-snow.jpg")),
    ("fx-space", include_bytes!("../ui/thumbs/fx-space.jpg")),
    ("fx-synthwave", include_bytes!("../ui/thumbs/fx-synthwave.jpg")),
    ("grid", include_bytes!("../ui/thumbs/grid.jpg")),
    ("gx-aliens", include_bytes!("../ui/thumbs/gx-aliens.jpg")),
    ("gx-arcade", include_bytes!("../ui/thumbs/gx-arcade.jpg")),
    ("gx-circuit", include_bytes!("../ui/thumbs/gx-circuit.jpg")),
    ("gx-city", include_bytes!("../ui/thumbs/gx-city.jpg")),
    ("gx-embers", include_bytes!("../ui/thumbs/gx-embers.jpg")),
    ("gx-grid", include_bytes!("../ui/thumbs/gx-grid.jpg")),
    ("gx-hex", include_bytes!("../ui/thumbs/gx-hex.jpg")),
    ("gx-meteor", include_bytes!("../ui/thumbs/gx-meteor.jpg")),
    ("gx-rain", include_bytes!("../ui/thumbs/gx-rain.jpg")),
    ("gx-rgb", include_bytes!("../ui/thumbs/gx-rgb.jpg")),
    ("gx-vortex", include_bytes!("../ui/thumbs/gx-vortex.jpg")),
    ("gx-warp", include_bytes!("../ui/thumbs/gx-warp.jpg")),
    ("live-balloons", include_bytes!("../ui/thumbs/live-balloons.jpg")),
    ("live-bubbles", include_bytes!("../ui/thumbs/live-bubbles.jpg")),
    ("live-clouds", include_bytes!("../ui/thumbs/live-clouds.jpg")),
    ("live-embers", include_bytes!("../ui/thumbs/live-embers.jpg")),
    ("live-flies", include_bytes!("../ui/thumbs/live-flies.jpg")),
    ("live-lights", include_bytes!("../ui/thumbs/live-lights.jpg")),
    ("live-night", include_bytes!("../ui/thumbs/live-night.jpg")),
    ("live-petals", include_bytes!("../ui/thumbs/live-petals.jpg")),
    ("live-rain", include_bytes!("../ui/thumbs/live-rain.jpg")),
    ("live-sky", include_bytes!("../ui/thumbs/live-sky.jpg")),
    ("live-snow", include_bytes!("../ui/thumbs/live-snow.jpg")),
    ("live-stars", include_bytes!("../ui/thumbs/live-stars.jpg")),
    ("live-sunset", include_bytes!("../ui/thumbs/live-sunset.jpg")),
    ("live-waves", include_bytes!("../ui/thumbs/live-waves.jpg")),
    ("mountains", include_bytes!("../ui/thumbs/mountains.jpg")),
    ("space", include_bytes!("../ui/thumbs/space.jpg")),
    ("sunset", include_bytes!("../ui/thumbs/sunset.jpg")),
];

pub fn serve(req: &Request<Vec<u8>>, assets: &Assets) -> Response<Cow<'static, [u8]>> {
    let uri = req.uri().to_string();
    let rest = uri.strip_prefix("thoren://").or_else(|| uri.strip_prefix("https://thoren.")).unwrap_or("");
    let (page, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = path.split(['?', '#']).next().unwrap_or("");
    let html = |s: &'static str| respond(200, "text/html; charset=utf-8", Cow::Borrowed(s.as_bytes()));
    match (page, path) {
        (_, "logo.png") => respond(200, "image/png", Cow::Borrowed(LOGO)),
        // Sliding switches, and no text highlighted by a double-click: every page shares them.
        (_, "switches.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(SWITCHES_JS.as_bytes())),
        (_, "legal.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(LEGAL_JS.as_bytes())),
        (_, "privacy.md") => respond(200, "text/plain; charset=utf-8", Cow::Borrowed(PRIVACY.as_bytes())),
        (_, "terms.md") => respond(200, "text/plain; charset=utf-8", Cow::Borrowed(TERMS.as_bytes())),
        (_, "common.css") => respond(200, "text/css; charset=utf-8", Cow::Borrowed(COMMON_CSS.as_bytes())),
        (_, "theme.css") => respond(200, "text/css; charset=utf-8", Cow::Owned(assets.theme.read().unwrap().clone().into_bytes())),
        ("newtab" | "settings" | "history", "api/state") => respond(200, "application/json", Cow::Owned(assets.api.read().unwrap().clone().into_bytes())),
        // Only the history page's own origin may read it: no cross-origin headers are sent.
        ("history", "api/history") => respond(200, "application/json", Cow::Owned(crate::history::json_newest_first().into_bytes())),
        ("newtab", "api/widgets") => respond(200, "application/json", Cow::Owned(assets.widgets.read().unwrap().clone().into_bytes())),
        // The moving scenes: the new tab page shows them, and Settings shows the same ones small.
        ("newtab" | "settings", "fluid.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(FLUID_JS.as_bytes())),
        ("newtab" | "settings", "layouts.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(LAYOUTS_JS.as_bytes())),
        ("settings", "layouteditor.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(LAYOUT_EDITOR_JS.as_bytes())),
        ("newtab" | "settings", "scenes.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(SCENES_JS.as_bytes())),
        ("newtab", "widgets.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(WIDGETS_JS.as_bytes())),
        ("newtab" | "pal", "companion.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(COMPANION_JS.as_bytes())),
        ("newtab" | "pal", "companion.css") => respond(200, "text/css; charset=utf-8", Cow::Borrowed(COMPANION_CSS.as_bytes())),
        // Only the new tab page and the companion on websites may read it; it is kept in this profile only.
        ("newtab" | "pal", "api/companion") => respond(200, "application/json", Cow::Owned(crate::store::load_companion().into_bytes())),
        ("newtab", "widgets.css") => respond(200, "text/css; charset=utf-8", Cow::Borrowed(WIDGETS_CSS.as_bytes())),
        // Pictures of the background scenes, for the picker on the new tab page and in Settings.
        ("newtab" | "settings" | "gaming", thumb) if thumb.starts_with("thumbs/") => {
            let name = thumb.strip_prefix("thumbs/").and_then(|f| f.strip_suffix(".jpg")).unwrap_or("");
            match THUMBS.iter().find(|(n, _)| *n == name) {
                // Kept a while: the picker is drawn again on every click and must not flicker.
                Some((_, jpg)) => {
                    let mut reply = respond(200, "image/jpeg", Cow::Borrowed(jpg));
                    reply.headers_mut().insert("Cache-Control", wry::http::HeaderValue::from_static("max-age=3600"));
                    reply
                }
                None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
            }
        }
        ("newtab" | "settings" | "gaming", "wallpaper") => match crate::wallpaper::read() {
            Some((mime, bytes)) => respond(200, mime, Cow::Owned(bytes)),
            None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
        },
        ("chrome" | "overlay" | "profiles", p) if p.starts_with("face/") =>match crate::profiles::picture_file(&crate::store::root_dir(), &p["face/".len()..]).and_then(|f| std::fs::read(f).ok()) {
            Some(bytes) => respond(200, "image/png", Cow::Owned(bytes)),
            None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
        },
        ("chrome" | "tasks" | "overlay", p) if p.starts_with("tab-icon/") => match assets.tab_icons.read().unwrap().get(&p["tab-icon/".len()..]).cloned() {
            // A picture from a website: even an SVG may run nothing.
            Some(bytes) => {
                let mut r = respond(200, crate::icons::kind(&bytes).unwrap_or("image/png"), Cow::Owned(bytes));
                r.headers_mut().insert("Content-Security-Policy", HeaderValue::from_static("sandbox; default-src 'none'; style-src 'unsafe-inline'"));
                r.headers_mut().insert("Cache-Control", HeaderValue::from_static("max-age=3600"));
                r
            }
            None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
        },
        ("gaming" | "newtab", p) if p.starts_with("site-icon/") => match crate::icons::read(&p["site-icon/".len()..]) {
            // A picture from a website: even an SVG may run nothing.
            Some((mime, bytes)) => {
                let mut r = respond(200, mime, Cow::Owned(bytes));
                r.headers_mut().insert("Content-Security-Policy", HeaderValue::from_static("sandbox; default-src 'none'; style-src 'unsafe-inline'"));
                r
            }
            None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
        },
        // A kids window has no settings: they hold the passwords and the protections.
        ("settings", "") if crate::family::window_is_kid() => respond(200, "text/html; charset=utf-8", Cow::Borrowed(b"<!DOCTYPE html><meta charset=utf-8><title>Settings</title><link rel=stylesheet href=theme.css><body style='margin:0;display:grid;place-items:center;height:100vh;background:var(--bg);color:var(--text);font:15px Segoe UI,sans-serif'><p>Settings are for adults. Press the profile button to switch.</p>")),
        // The profiles page shows a chosen picture before it is saved, from a blob: address.
        ("profiles", "") => {
            let mut r = html(crate::lobby::PAGE);
            r.headers_mut().insert("Content-Security-Policy", HeaderValue::from_static("default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; frame-ancestors 'none'"));
            r
        }
        ("kidstop", "") => html(KIDSTOP),
        ("history", "") => html(HISTORY),
        ("chrome", "") => html(CHROME),
        ("drawer", "") => html(DRAWER),
        ("overlay", "") => html(OVERLAY),
        ("pal", "") => html(PAL),
        ("gaming", "") => html(GAMING),
        ("newtab", "") => html(NEWTAB),
        ("settings", "") => html(SETTINGS),
        ("warning", "") => html(WARNING),
        ("insecure", "") => html(INSECURE),
        ("arcade", "") => html(ARCADE),
        ("cast", "") => html(CAST),
        ("castcam", "") => html(CASTCAM),
        ("player", "") => html(PLAYER),
        ("overlay", p) if p.starts_with("ocr.png") => {
            let mut r = respond(200, "image/png", Cow::Owned(assets.ocr.read().unwrap().clone()));
            r.headers_mut().insert("Cache-Control", HeaderValue::from_static("no-store"));
            r
        }
        ("tasks", "") => html(TASKS_PAGE),
        ("player", p) if p.starts_with("file/") => crate::media::serve(req, &assets.media, &p["file/".len()..]),
        _ => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
    }
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// The page shown instead of a dangerous site.
pub fn warning_url(target: &str, reason: &str, level: u8) -> String {
    format!("https://thoren.warning/?u={}&r={}&l={level}", enc(target), enc(reason))
}

/// The page shown in a kids window instead of what may not be opened now.
pub fn kid_url(target: &str, why: &str) -> String {
    format!("https://thoren.kidstop/?why={why}&u={}", enc(target))
}

/// The page shown when a site has no secure (HTTPS) version.
pub fn insecure_url(http: &str) -> String {
    format!("https://thoren.insecure/?u={}", enc(http))
}

// ---------------------------------------------------------------- themes

struct Palette {
    bg: &'static str,
    side: &'static str,
    panel: &'static str,
    raised: &'static str,
    hover: &'static str,
    line: &'static str,
    line_soft: &'static str,
    text: &'static str,
    sub: &'static str,
    muted: &'static str,
    field: &'static str,
    deep: &'static str,
    scheme: &'static str,
}

fn palette(theme: &str) -> Palette {
    match theme {
        "midnight" => Palette { bg: "#000000", side: "#050506", panel: "#0d0d10", raised: "#17171c", hover: "#212128", line: "#2a2a32", line_soft: "#1b1b21", text: "#f2f2f6", sub: "#b9b9c4", muted: "#80808c", field: "#000000", deep: "#08080a", scheme: "dark" },
        "graphite" => Palette { bg: "#16171a", side: "#1b1c20", panel: "#232529", raised: "#2c2f34", hover: "#373b42", line: "#3b3f47", line_soft: "#2f3239", text: "#eceef2", sub: "#b9bdc7", muted: "#868b97", field: "#17181b", deep: "#1c1d21", scheme: "dark" },
        "light" => Palette { bg: "#d9dee7", side: "#e3e7ee", panel: "#f3f4f7", raised: "#e9ecf1", hover: "#dce1ea", line: "#bcc4d2", line_soft: "#d3d8e2", text: "#1a2030", sub: "#363f55", muted: "#566079", field: "#e6e9ef", deep: "#eaedf2", scheme: "light" },
        // The themes that can be added in Settings (see EXTRA_THEMES).
        "nord" => Palette { bg: "#2e3440", side: "#292e39", panel: "#3b4252", raised: "#434c5e", hover: "#4c566a", line: "#4c566a", line_soft: "#3b4252", text: "#eceff4", sub: "#d8dee9", muted: "#9aa5b8", field: "#2b303b", deep: "#323845", scheme: "dark" },
        "forest" => Palette { bg: "#0f1a14", side: "#121f18", panel: "#172a20", raised: "#1e3629", hover: "#264535", line: "#2b4a3a", line_soft: "#1f362a", text: "#e6f1ea", sub: "#b3cabb", muted: "#7f9a89", field: "#0c1511", deep: "#13221a", scheme: "dark" },
        "rosewood" => Palette { bg: "#1a1214", side: "#1f1518", panel: "#2a1b1f", raised: "#36242a", hover: "#432e35", line: "#4a3239", line_soft: "#36242a", text: "#f4e9ea", sub: "#cdb5b9", muted: "#98797f", field: "#150e10", deep: "#20161a", scheme: "dark" },
        "ocean" => Palette { bg: "#07161f", side: "#0a1c27", panel: "#0f2937", raised: "#16374a", hover: "#1d455b", line: "#234c63", line_soft: "#183a4c", text: "#e5f3f8", sub: "#aacbd8", muted: "#7498a8", field: "#05111a", deep: "#0b202c", scheme: "dark" },
        "ember" => Palette { bg: "#17110d", side: "#1c1511", panel: "#261b15", raised: "#33241b", hover: "#422f23", line: "#4a352a", line_soft: "#33241b", text: "#f6ece4", sub: "#d1bdac", muted: "#9b8472", field: "#120c09", deep: "#1e1510", scheme: "dark" },
        "aurora" => Palette { bg: "#0a0f1f", side: "#0d1326", panel: "#131a33", raised: "#1b2442", hover: "#243055", line: "#2a3760", line_soft: "#1d2748", text: "#e8edfb", sub: "#b4bfe0", muted: "#7f8bb3", field: "#080c19", deep: "#0e1530", scheme: "dark" },
        "violet" => Palette { bg: "#120d1f", side: "#161025", panel: "#1f1735", raised: "#2a2046", hover: "#362b59", line: "#3d3163", line_soft: "#2b2147", text: "#efeaf9", sub: "#c3b8de", muted: "#8d80b0", field: "#0e0a19", deep: "#19122b", scheme: "dark" },
        "mono" => Palette { bg: "#0e0e0e", side: "#121212", panel: "#1a1a1a", raised: "#232323", hover: "#2e2e2e", line: "#333333", line_soft: "#262626", text: "#f0f0f0", sub: "#bdbdbd", muted: "#8a8a8a", field: "#0a0a0a", deep: "#151515", scheme: "dark" },
        "paper" => Palette { bg: "#e9e4d9", side: "#efeadf", panel: "#f8f5ee", raised: "#eee9dd", hover: "#e2dccd", line: "#cdc5b2", line_soft: "#ddd6c6", text: "#2a2620", sub: "#4d463a", muted: "#76705f", field: "#f1ede2", deep: "#f1ede3", scheme: "light" },
        "sky" => Palette { bg: "#dbe7f4", side: "#e5eef8", panel: "#f4f8fc", raised: "#e8f0f8", hover: "#d9e5f2", line: "#b7c9de", line_soft: "#d0deec", text: "#14233a", sub: "#34506f", muted: "#5b7694", field: "#e9f0f8", deep: "#ecf3fa", scheme: "light" },
        "synthwave" => Palette { bg: "#120426", side: "#160630", panel: "#1d0a3a", raised: "#27104b", hover: "#33165f", line: "#3b1d6b", line_soft: "#29124d", text: "#f4eaff", sub: "#d3bdf0", muted: "#9d84c4", field: "#0f0320", deep: "#18072f", scheme: "dark" },
        "sakura" => Palette { bg: "#21121f", side: "#291728", panel: "#331d31", raised: "#41263f", hover: "#52304f", line: "#583754", line_soft: "#3e2439", text: "#fdeef4", sub: "#e5c3d2", muted: "#b38ca0", field: "#1b0f19", deep: "#2a1728", scheme: "dark" },
        "rain" => Palette { bg: "#0a0f1d", side: "#0d1324", panel: "#121a30", raised: "#19233f", hover: "#21305a", line: "#273655", line_soft: "#1a2440", text: "#e6efff", sub: "#b4c4e4", muted: "#7b8cb0", field: "#070b15", deep: "#0e1527", scheme: "dark" },
        "snow" => Palette { bg: "#101a2e", side: "#132038", panel: "#192844", raised: "#223354", hover: "#2c4069", line: "#33486f", line_soft: "#233456", text: "#edf3ff", sub: "#bfd0ec", muted: "#8ea3c6", field: "#0c1424", deep: "#152139", scheme: "dark" },
        "glass" => Palette { bg: "#12141d", side: "#161925", panel: "#1c202e", raised: "#262b3c", hover: "#31374b", line: "#3a4157", line_soft: "#2a3043", text: "#f1f3fa", sub: "#c4cade", muted: "#939bb5", field: "#0f111a", deep: "#171a26", scheme: "dark" },
        "smoke" => Palette { bg: "#0e0e10", side: "#131316", panel: "#1a1a1e", raised: "#242429", hover: "#2f2f36", line: "#393941", line_soft: "#28282e", text: "#f4f4f5", sub: "#c9c9cf", muted: "#94949c", field: "#0b0b0d", deep: "#151518", scheme: "dark" },
        "frost" => Palette { bg: "#e6ecf6", side: "#edf1f9", panel: "#f7f9fd", raised: "#ecf0f8", hover: "#dfe6f3", line: "#c2cde0", line_soft: "#d8dfec", text: "#18213a", sub: "#3a4663", muted: "#5c6883", field: "#e9eef7", deep: "#eff2f9", scheme: "light" },
        "aqua" => Palette { bg: "#06181b", side: "#092024", panel: "#0d2a30", raised: "#123840", hover: "#19464f", line: "#1f525c", line_soft: "#143a42", text: "#e6fbf9", sub: "#b0dcd8", muted: "#74a7a4", field: "#041215", deep: "#0a2126", scheme: "dark" },
        "rose" => Palette { bg: "#1a0d14", side: "#211019", panel: "#2b1521", raised: "#381c2b", hover: "#472436", line: "#502a3d", line_soft: "#371d2b", text: "#fdeef2", sub: "#e3c0cc", muted: "#ae8796", field: "#14090f", deep: "#220f18", scheme: "dark" },
        "pearl" => Palette { bg: "#e9e8ef", side: "#efeef4", panel: "#faf9fc", raised: "#f0eef5", hover: "#e4e1ec", line: "#c9c5d5", line_soft: "#dcd9e5", text: "#1e1b27", sub: "#444059", muted: "#68637c", field: "#edebf2", deep: "#f2f1f7", scheme: "light" },
        "tint" => Palette { bg: "#171008", side: "#1c140a", panel: "#241a0e", raised: "#2f2313", hover: "#3b2d18", line: "#48371d", line_soft: "#342815", text: "#fbf2e4", sub: "#dfcbaa", muted: "#a9936e", field: "#110c06", deep: "#1d160c", scheme: "dark" },
        "mint" => Palette { bg: "#dcebe4", side: "#e6f2ec", panel: "#f4faf7", raised: "#e8f3ee", hover: "#d9eae1", line: "#b6d1c4", line_soft: "#d0e4d9", text: "#14281f", sub: "#35574a", muted: "#5a7d6e", field: "#e8f2ed", deep: "#ecf5f0", scheme: "light" },
        _ => Palette { bg: "#070a13", side: "#0a0e1a", panel: "#10162a", raised: "#18213a", hover: "#1f2a48", line: "#222d4a", line_soft: "#1a2340", text: "#e9eef9", sub: "#b4bfd8", muted: "#7d89a8", field: "#070a13", deep: "#0b1020", scheme: "dark" },
    }
}

/// Themes people can add in Settings, Themes, like add-on themes in Firefox: id, name, accent
/// colour, the moving new-tab scene that goes with it ("" for none), and a line about it.
/// The four that come with Thoren are not here, they are always installed.
pub const EXTRA_THEMES: &[(&str, &str, &str, &str, &str)] = &[
    ("glass", "Glass", "#8ab4ff", "plain", "See-through toolbar: your desktop shows softly through it"),
    ("smoke", "Smoked Glass", "#f5a524", "plain", "See-through black with Thoren's amber"),
    ("frost", "Frost Glass", "#4f6ef7", "plain", "A pale see-through glass"),
    ("aqua", "Aqua Glass", "#2dd4bf", "plain", "See-through sea green"),
    ("rose", "Rose Glass", "#fb7185", "plain", "See-through rose"),
    ("pearl", "Pearl", "#8a74f0", "plain", "See-through pearl white with a soft shimmer"),
    ("tint", "Thoren Tint", "#f5a524", "plain", "See-through, tinted with Thoren's amber"),
    ("synthwave", "Synthwave", "#ff3ea5", "fx-synthwave", "A neon sunset over an endless grid"),
    ("rain", "Neon Rain", "#38bdf8", "fx-rain", "City lights, rain and the odd flash of lightning"),
    ("sakura", "Sakura Night", "#ff8fb1", "fx-sakura", "Blossom falling under a full moon"),
    ("snow", "Snowfall", "#9ec9ff", "fx-snow", "Quiet mountains under falling snow"),
    ("nord", "Nord", "#88c0d0", "", "Calm blue-grey with frost-blue highlights"),
    ("forest", "Forest", "#6fcf97", "fx-forest", "Deep green, with fireflies in the pines"),
    ("rosewood", "Rosewood", "#e07a8f", "", "Warm dark wood with a rose accent"),
    ("ocean", "Deep Ocean", "#3ec6e0", "fx-ocean", "Dark teal, with the moon on rolling water"),
    ("ember", "Ember", "#ff8a3d", "fx-embers", "Charcoal and orange, with rising sparks"),
    ("aurora", "Aurora", "#5eead4", "fx-aurora", "Night blue with northern lights"),
    ("violet", "Violet Night", "#a78bfa", "fx-space", "Deep purple space, with a ringed planet"),
    ("mono", "Mono", "#e5e5e5", "", "Neutral greys, no colour at all"),
    ("paper", "Paper", "#b45309", "", "Warm off-white, easy on the eyes"),
    ("sky", "Sky", "#1d6fe0", "fx-sky", "Light and cool, with clouds and birds"),
    ("mint", "Mint", "#0f9d6e", "fx-mint", "Light and fresh green, with drifting leaves"),
];

/// Themes through which Windows' own blur shows: the toolbar, the tab strip and the new tab page.
pub const GLASS_THEMES: &[&str] = &["glass", "smoke", "frost", "aqua", "rose", "pearl", "tint"];

pub fn is_glass(theme: &str) -> bool {
    GLASS_THEMES.contains(&theme)
}

/// "#10162a" as a see-through colour.
fn see_through(hex: &str, alpha: f32) -> String {
    let v = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    format!("rgba({},{},{},{alpha})", v(1), v(3), v(5))
}

/// Whether a theme is a light one (dark text on pale colours).
pub fn is_light(theme: &str) -> bool {
    palette(theme).scheme == "light"
}

/// What Settings needs to draw the themes that can be added.
pub fn themes_json() -> serde_json::Value {
    serde_json::Value::Array(
        EXTRA_THEMES
            .iter()
            .map(|(id, name, accent, scene, note)| {
                let p = palette(id);
                serde_json::json!({"id": id, "name": name, "accent": accent, "scene": scene, "note": note, "bg": p.bg, "panel": p.panel, "raised": p.raised, "text": p.text, "light": p.scheme == "light", "glass": is_glass(id)})
            })
            .collect(),
    )
}

pub fn theme_bg(theme: &str) -> (u8, u8, u8) {
    let p = palette(theme).bg;
    let v = |i: usize| u8::from_str_radix(&p[i..i + 2], 16).unwrap_or(0);
    (v(1), v(3), v(5))
}

/// The colours of the card that floats with a dragged tab.
pub fn card_colours(theme: &str, accent: &str) -> crate::ghost::Colours {
    let p = palette(theme);
    let rgb = |hex: &str| {
        let v = |i: usize| hex.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0);
        [v(1), v(3), v(5)]
    };
    crate::ghost::Colours { head: rgb(p.raised), body: rgb(p.panel), text: rgb(p.text), accent: rgb(accent) }
}

/// The colour of words on an accent-coloured button: dark on a light accent such as amber, white on the rest.
fn on_accent_for(accent: &str) -> &'static str {
    let v = |i: usize| accent.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0) as f64;
    if 0.299 * v(1) + 0.587 * v(3) + 0.114 * v(5) > 160.0 { "#1a1300" } else { "#ffffff" }
}

fn mix(hex: &str, with: (u8, u8, u8), t: f64) -> String {
    let v = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f64;
    let m = |a: f64, b: u8| (a + (b as f64 - a) * t).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", m(v(1), with.0), m(v(3), with.1), m(v(5), with.2))
}

/// The CSS variables every Thoren page uses (served as /theme.css).
pub fn theme_css(theme: &str, accent: &str, animations: bool, tab_width: i64) -> String {
    let p = palette(theme);
    // The second accent is used for words and icons, so on a light theme it is darker, not brighter.
    let accent2 = match p.scheme {
        "light" => mix(accent, (0, 0, 0), 0.34),
        _ if accent == "#3d7bff" => "#22c5eb".to_string(),
        _ => mix(accent, (255, 255, 255), 0.38),
    };
    let on_accent = on_accent_for(accent);
    format!(
        ":root,#custom{{--solid-bg:{};--solid-text:{};--bg:{};--side:{};--panel:{};--raised:{};--hover:{};--line:{};--line-soft:{};--text:{};--sub:{};--muted:{};--field:{};--deep:{};\
         --accent:{accent};--accent-2:{accent2};--on-accent:{on_accent};--grad:linear-gradient({accent},{accent});\
         --accent-soft:{accent}26;--dur:{};--tab-w:{tab_width}px;color-scheme:{};}}",
        p.bg, p.text, p.bg, p.side, p.panel, p.raised, p.hover, p.line, p.line_soft, p.text, p.sub, p.muted, p.field, p.deep,
        if animations { ".18s" } else { "0s" },
        p.scheme
    )
}

/// The pane behind a see-through window: red, green, blue and how solid it is. None when see-through
/// is off. `see` is how see-through (0 to 100), `tint` how much of the accent is in it (0 to 100).
pub fn glass_pane(on: bool, theme: &str, accent: &str, see: i64, tint: i64) -> Option<(u8, u8, u8, u8)> {
    if !on {
        return None;
    }
    let p = palette(theme);
    let v = |hex: &str, i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    let color = mix(p.bg, (v(accent, 1), v(accent, 3), v(accent, 5)), tint.clamp(0, 100) as f64 / 100.0 * 0.6);
    // Never quite nothing, so the window can still be clicked everywhere.
    let solid = ((100 - see.clamp(0, 100)) * 255 / 100).max(4) as u8;
    Some((v(&color, 1), v(&color, 3), v(&color, 5), solid))
}

/// See-through: the window paints one tinted pane behind everything (pane.rs), so Thoren's own parts
/// only have to be clear. This clears them, takes the borders away, makes words stand out more, and
/// gives what sits on the glass (panels, the address box, cards) a little body of its own. Nothing
/// when see-through is off.
pub fn glass_css(on: bool, theme: &str, see: i64) -> String {
    if !on {
        return String::new();
    }
    let p = palette(theme);
    let solid = (100 - see.clamp(0, 100)) as f32 / 100.0;
    let light = p.scheme == "light";
    let field = see_through(p.field, 0.30 + solid * 0.45);
    let card = see_through(p.panel, 0.32 + solid * 0.45);
    let raised = see_through(p.raised, 0.40 + solid * 0.45);
    // For what floats over other things. The engine cannot blur behind a see-through page, so only
    // a nearly solid colour keeps what is underneath from showing through.
    let sheet = see_through(p.panel, 0.96);
    let chip = if light { "rgba(255,255,255,.70)" } else { "rgba(255,255,255,.11)" };
    // Glass edges catch the light: a fine rim, a bright line along the top and a soft shadow below.
    let (rim, shine, shade, halo) = if light {
        ("rgba(0,0,0,.08)", "rgba(255,255,255,.75)", "rgba(20,30,50,.12)", "rgba(255,255,255,.45)")
    } else {
        ("rgba(255,255,255,.09)", "rgba(255,255,255,.08)", "rgba(0,0,0,.24)", "rgba(0,0,0,.40)")
    };
    // A picture or a moving scene picked for the new tab lets the glass show through it.
    let scene = solid.max(0.10);
    let words = ":root,#custom{--sub:color-mix(in srgb,var(--text) 90%,transparent);--muted:color-mix(in srgb,var(--text) 72%,transparent);--line:color-mix(in srgb,var(--text) 18%,transparent);--line-soft:color-mix(in srgb,var(--text) 10%,transparent)}";
    let clear = "html:has(#strip),html:has(#strip) body,html:has(#rail),html:has(#rail) body,html.homeview,html.homeview body,html.thorenpage,html.thorenpage body,html:has(body>header>#title),html:has(body>header>#title) body{background:transparent!important}";
    let frame = "html body #strip,html body #title,html body #toolbar,html body #bookmarks,html body #rail{background:transparent!important;box-shadow:none!important;border-color:transparent!important}\
         html body.float #rail{background:var(--panel)!important;border-color:var(--line-soft)!important}html:has(#rail) body::after{display:none}html:has(#rail) .rb{color:var(--sub)}html:has(#rail) .sep{background:var(--line)}\
         html body.column.full #sidetools,html body header{border-color:transparent!important}";
    format!(
        "{words}{clear}{frame}\
         html:has(#rail),html:has(body>header>#title),html.thorenpage{{--panel:{card};--raised:{raised};--field:{field};--hover:{chip}}}\
         html body .tab.active,html body.column.full .tab.pinned,html body.column.full #newtab{{background:{chip}!important;box-shadow:inset 0 1px 0 {shine},0 1px 5px {shade}!important;border-color:transparent!important}}\
         html body #omni{{background:{field}!important}}html body #omni:not(.focus){{border-color:transparent!important;box-shadow:inset 0 0 0 1px {rim},inset 0 1px 0 {shine}!important}}\
         html.thorenpage .card:not(.flat){{border-color:{rim}!important;box-shadow:inset 0 1px 0 {shine},0 8px 26px {shade}!important}}\
         html.homeview #clock,html.homeview #greet,html.homeview .brand h1,html.homeview .motto,html.homeview .tile{{text-shadow:0 1px 12px {halo}}}\
         html.homeview .brand h1 span{{text-shadow:none;filter:drop-shadow(0 1px 8px {halo})}}\
         html.thorenpage .searchbar,html.thorenpage .search{{background:transparent!important}}\
         html.thorenpage #page.under,html.thorenpage main>#list.under{{-webkit-mask-image:linear-gradient(transparent calc(var(--cut,-40px) - 6px),#000 calc(var(--cut,-40px) + 14px));mask-image:linear-gradient(transparent calc(var(--cut,-40px) - 6px),#000 calc(var(--cut,-40px) + 14px));margin-left:-6px!important;margin-right:-6px!important;padding-left:6px!important;padding-right:6px!important}}\
         html.homeview #custom,html.homeview #sg,html.thorenpage #ask .box,html.thorenpage #sure .box,html.thorenpage #toast{{background:{sheet}!important}}\
         html.homeview .pop:not(#custom){{background:{}!important}}\
         html.homeview #scene{{opacity:{scene}}}\
         html.homeview form,html.homeview .stat,html.homeview #wtoggle,html.homeview .tile .ic,html.homeview .wcard{{background:{card}!important;border-color:{rim}!important;box-shadow:inset 0 1px 0 {shine},0 10px 30px {shade}!important;transition:background-color .3s ease}}\
         @media (min-width:1000px) and (min-height:820px){{html.homeview .stats{{background:{card}!important;border-color:{rim}!important;box-shadow:inset 0 1px 0 {shine},0 10px 30px {shade}!important}}html.homeview .stat{{box-shadow:none!important}}html.homeview .stat{{background:none!important;border-color:transparent!important;backdrop-filter:none!important}}}}\
         html.homeview #custom{{--panel:{sheet};--raised:{raised};--field:{field};--hover:{chip}}}\
         html.homeview{{--panel:{card};--raised:{raised};--field:{field};--hover:{chip}}}",
        p.raised
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_added_theme_is_known_and_distinct() {
        let mut seen = std::collections::HashSet::new();
        for (id, name, accent, scene, _) in super::EXTRA_THEMES {
            assert!(crate::store::THEMES.contains(id), "{id} is not an allowed theme setting");
            assert!(seen.insert(*id), "{id} twice");
            assert!(!name.is_empty() && accent.len() == 7 && accent.starts_with('#'));
            assert!(scene.is_empty() || crate::store::BACKGROUNDS.contains(scene), "{id} wants a missing scene {scene}");
            // a real palette, not the fallback one
            assert_ne!(super::theme_bg(id), super::theme_bg("nonsense"), "{id} has no palette");
            // dark text on pale colours, or the other way round, never too close
            let p = super::palette(id);
            let lum = |hex: &str| (1..7).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64).sum::<f64>();
            assert!((lum(p.text) - lum(p.panel)).abs() > 400.0, "{id} text is hard to read");
            assert_eq!(super::is_light(id), lum(p.panel) > lum(p.text));
        }
        assert_eq!(crate::store::THEMES.len(), 4 + super::EXTRA_THEMES.len());
    }

    /// The new tab page decides light or dark by its own list; it must match the palettes.
    #[test]
    fn the_new_tab_page_knows_which_themes_are_light() {
        let page = include_str!("../ui/newtab.html");
        let line = page.lines().find(|l| l.starts_with("const LIGHT_THEMES")).expect("the list");
        for id in crate::store::THEMES {
            assert_eq!(line.contains(&format!("'{id}'")), super::is_light(id), "{id}");
        }
    }

    #[test]
    fn only_our_own_pages_are_internal() {
        assert!(super::is_internal("https://thoren.newtab/?private=1"));
        assert!(super::is_internal("https://thoren.settings/#privacy"));
        assert!(!super::is_internal("https://thoren.com/"));
        assert!(!super::is_internal("https://thoren.newtab.evil.com/"));
        assert!(!super::is_internal("https://thoren.newtab@evil.com/"));
    }
}
