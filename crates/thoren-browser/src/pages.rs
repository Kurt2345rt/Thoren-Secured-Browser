//! Thoren's own pages, served from thoren:// (shown as https://thoren.<page>/): the browser
//! interface, the new tab page, settings and the warning pages. Nothing is loaded from the internet.

use std::borrow::Cow;
use std::sync::{Arc, RwLock};

use thoren_engine::http::{HeaderValue, Request, Response};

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
    /// The icons of the sites open in tabs, by icons::key of the site. Kept in memory only, and
    /// shared by all windows.
    pub tab_icons: Arc<RwLock<std::collections::HashMap<String, Vec<u8>>>>,
    /// The pictures, videos and songs you opened from this PC (media.rs).
    pub media: crate::media::Files,
    /// The picture Screenshot to text is drawn on, while it is.
    pub ocr: RwLock<Vec<u8>>,
}

impl Assets {
    pub fn new() -> Assets {
        Assets::sharing(Default::default())
    }

    /// For one window of several: the site icons are theirs together.
    pub fn sharing(tab_icons: Arc<RwLock<std::collections::HashMap<String, Vec<u8>>>>) -> Assets {
        Assets { api: RwLock::new("{}".into()), theme: RwLock::new(String::new()), widgets: RwLock::new("{}".into()), tab_icons, media: Default::default(), ocr: RwLock::new(Vec::new()) }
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

use crate::thumbs::THUMBS;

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
                    reply.headers_mut().insert("Cache-Control", thoren_engine::http::HeaderValue::from_static("max-age=3600"));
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

pub use crate::themes::{is_glass, is_light, theme_bg, theme_css, themes_json, EXTRA_THEMES};
use crate::themes::{mix, palette};

/// "#10162a" as a see-through colour.
fn see_through(hex: &str, alpha: f32) -> String {
    let v = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    format!("rgba({},{},{},{alpha})", v(1), v(3), v(5))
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
    // For what covers its own page's words: nothing may show through at all.
    let panel = p.panel;
    let chip = if light { "rgba(255,255,255,.70)" } else { "rgba(255,255,255,.11)" };
    // Glass edges catch the light: a fine rim and a bright line along the top. Shadows stay tiny:
    // a wide one reads as a dark box behind the words over glass, and was cut into hard edges
    // wherever a list is masked.
    let (rim, shine, shade, halo) = if light {
        ("rgba(0,0,0,.09)", "rgba(255,255,255,.75)", "rgba(20,30,50,.08)", "rgba(255,255,255,.45)")
    } else {
        ("rgba(255,255,255,.11)", "rgba(255,255,255,.08)", "rgba(0,0,0,.14)", "rgba(0,0,0,.26)")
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
         html body .tab.active,html body.column.full .tab.pinned,html body.column.full #newtab{{background:{chip}!important;box-shadow:inset 0 1px 0 {shine},0 1px 3px {shade}!important;border-color:transparent!important}}\
         html body #omni{{background:{field}!important}}html body #omni:not(.focus){{border-color:transparent!important;box-shadow:inset 0 0 0 1px {rim},inset 0 1px 0 {shine}!important}}\
         html.thorenpage .card:not(.flat){{border-color:{rim}!important;box-shadow:inset 0 1px 0 {shine},0 1px 3px {shade}!important}}\
         html.homeview #clock,html.homeview #greet,html.homeview .brand h1,html.homeview .motto,html.homeview .tile{{text-shadow:0 1px 8px {halo}}}\
         html.homeview .brand h1 span{{text-shadow:none;filter:drop-shadow(0 1px 6px {halo})}}\
         html.thorenpage .searchbar,html.thorenpage .search{{background:transparent!important}}\
         html.thorenpage #page.under,html.thorenpage main>#list.under{{-webkit-mask-image:linear-gradient(transparent calc(var(--cut,-40px) - 6px),#000 calc(var(--cut,-40px) + 14px));mask-image:linear-gradient(transparent calc(var(--cut,-40px) - 6px),#000 calc(var(--cut,-40px) + 14px));margin-left:-6px!important;margin-right:-6px!important;padding-left:6px!important;padding-right:6px!important}}\
         html.homeview #custom,html.homeview #sg,html.thorenpage #ask .box,html.thorenpage #sure .box,html.thorenpage #toast,html.thorenpage #legal>div{{background:{sheet}!important}}\
         html.homeview .chelpbox,html.homeview .ctabs{{background:{panel}!important}}\
         html.homeview .pop:not(#custom){{background:{}!important}}\
         html.homeview #scene{{opacity:{scene}}}\
         html.homeview form,html.homeview .stat,html.homeview #wtoggle,html.homeview .tile .ic,html.homeview .wcard{{background:{card}!important;border-color:{rim}!important;box-shadow:inset 0 1px 0 {shine},0 2px 10px {shade}!important;transition:background-color .3s ease}}\
         @media (min-width:1000px) and (min-height:820px){{html.homeview .stats{{background:{card}!important;border-color:{rim}!important;box-shadow:inset 0 1px 0 {shine},0 2px 10px {shade}!important}}html.homeview .stat{{box-shadow:none!important}}html.homeview .stat{{background:none!important;border-color:transparent!important;backdrop-filter:none!important}}}}\
         html.homeview #custom,html.homeview .cpanel{{--panel:{sheet};--raised:{raised};--field:{field};--hover:{chip}}}\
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
