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

pub fn serve(req: &Request<Vec<u8>>, assets: &Assets) -> Response<Cow<'static, [u8]>> {
    let uri = req.uri().to_string();
    let rest = uri.strip_prefix("thoren://").or_else(|| uri.strip_prefix("https://thoren.")).unwrap_or("");
    let (page, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = path.split(['?', '#']).next().unwrap_or("");
    let html = |s: &'static str| respond(200, "text/html; charset=utf-8", Cow::Borrowed(s.as_bytes()));
    match (page, path) {
        (_, "logo.png") => respond(200, "image/png", Cow::Borrowed(LOGO)),
        (_, "legal.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(LEGAL_JS.as_bytes())),
        (_, "privacy.md") => respond(200, "text/plain; charset=utf-8", Cow::Borrowed(PRIVACY.as_bytes())),
        (_, "terms.md") => respond(200, "text/plain; charset=utf-8", Cow::Borrowed(TERMS.as_bytes())),
        (_, "common.css") => respond(200, "text/css; charset=utf-8", Cow::Borrowed(COMMON_CSS.as_bytes())),
        (_, "theme.css") => respond(200, "text/css; charset=utf-8", Cow::Owned(assets.theme.read().unwrap().clone().into_bytes())),
        ("newtab" | "settings" | "history", "api/state") => respond(200, "application/json", Cow::Owned(assets.api.read().unwrap().clone().into_bytes())),
        // Only the history page's own origin may read it: no cross-origin headers are sent.
        ("history", "api/history") => respond(200, "application/json", Cow::Owned(crate::history::json_newest_first().into_bytes())),
        ("newtab", "api/widgets") => respond(200, "application/json", Cow::Owned(assets.widgets.read().unwrap().clone().into_bytes())),
        ("newtab", "widgets.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(WIDGETS_JS.as_bytes())),
        ("newtab" | "pal", "companion.js") => respond(200, "text/javascript; charset=utf-8", Cow::Borrowed(COMPANION_JS.as_bytes())),
        ("newtab" | "pal", "companion.css") => respond(200, "text/css; charset=utf-8", Cow::Borrowed(COMPANION_CSS.as_bytes())),
        // Only the new tab page and the companion on websites may read it; it is kept in this profile only.
        ("newtab" | "pal", "api/companion") => respond(200, "application/json", Cow::Owned(crate::store::load_companion().into_bytes())),
        ("newtab", "widgets.css") => respond(200, "text/css; charset=utf-8", Cow::Borrowed(WIDGETS_CSS.as_bytes())),
        ("newtab", "wallpaper") => match crate::wallpaper::read() {
            Some((mime, bytes)) => respond(200, mime, Cow::Owned(bytes)),
            None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
        },
        ("chrome" | "overlay" | "profiles", p) if p.starts_with("face/") =>match crate::profiles::picture_file(&crate::store::root_dir(), &p["face/".len()..]).and_then(|f| std::fs::read(f).ok()) {
            Some(bytes) => respond(200, "image/png", Cow::Owned(bytes)),
            None => respond(404, "text/plain", Cow::Borrowed(b"Not found")),
        },
        ("chrome" | "tasks", p) if p.starts_with("tab-icon/") => match assets.tab_icons.read().unwrap().get(&p["tab-icon/".len()..]).cloned() {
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
        _ => Palette { bg: "#070a13", side: "#0a0e1a", panel: "#10162a", raised: "#18213a", hover: "#1f2a48", line: "#222d4a", line_soft: "#1a2340", text: "#e9eef9", sub: "#b4bfd8", muted: "#7d89a8", field: "#070a13", deep: "#0b1020", scheme: "dark" },
    }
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
        ":root{{--bg:{};--side:{};--panel:{};--raised:{};--hover:{};--line:{};--line-soft:{};--text:{};--sub:{};--muted:{};--field:{};--deep:{};\
         --accent:{accent};--accent-2:{accent2};--on-accent:{on_accent};--grad:linear-gradient(135deg,{accent},{accent2});\
         --accent-soft:{accent}26;--dur:{};--tab-w:{tab_width}px;color-scheme:{};}}",
        p.bg, p.side, p.panel, p.raised, p.hover, p.line, p.line_soft, p.text, p.sub, p.muted, p.field, p.deep,
        if animations { ".18s" } else { "0s" },
        p.scheme
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_our_own_pages_are_internal() {
        assert!(super::is_internal("https://thoren.newtab/?private=1"));
        assert!(super::is_internal("https://thoren.settings/#privacy"));
        assert!(!super::is_internal("https://thoren.com/"));
        assert!(!super::is_internal("https://thoren.newtab.evil.com/"));
        assert!(!super::is_internal("https://thoren.newtab@evil.com/"));
    }
}
