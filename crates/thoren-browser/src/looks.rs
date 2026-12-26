//! Personalization Studio: your own colours, how roomy the toolbar is, the font, the mark on the
//! tab in front, high contrast, the order of the toolbar's buttons, and saved looks. It adds a few
//! CSS rules to /theme.css, which every page of the browser already reads, so changes show at once.

use serde_json::{json, Map, Value};

use crate::store::Settings;

/// Toolbar buttons that can be moved, by their ids in chrome.html.
const BUTTONS: &[&str] = &["shields", "gx", "bmk", "dl", "cast", "ext", "who"];

/// What a saved look remembers, and what "Restore default look" puts back.
pub const KEYS: &[&str] = &[
    "theme", "accent", "c_bg", "c_bar", "c_tab", "c_line", "c_text", "density", "ui_font", "tab_mark", "high_contrast", "tab_style", "tab_width", "close_button",
    "animations", "rounded_content", "corner_radius", "vertical_small", "vertical_right", "vertical_width", "vertical_full", "tabs_height", "bar_height", "marks_height", "page_gap", "tabs_bottom", "bar_bottom", "bar_edge", "marks_place", "wc_left", "url_center", "side_right", "drawer_left", "toolbar_left", "show_back_btn", "show_fwd_btn", "show_reload_btn", "toolbar_order", "show_shields_btn", "show_bookmarks_btn", "show_downloads_btn", "show_gaming_btn", "show_profile_btn", "show_cast_btn", "show_extensions_btn", "show_home", "newtab_background", "home_layout", "url_display", "glass", "glass_level", "glass_tint", "glass_blur", "newtab_dim", "rgb_lights",
];

const MOST_LOOKS: usize = 12;

/// Ready-made arrangements of the browser, picked in Settings: name, title, a line about it, and
/// the settings it sets. Nothing else is touched, so the theme and colours stay.
pub const LAYOUTS: &[(&str, &str, &str, &[(&str, &str)])] = &[
    ("classic", "Classic", "Tabs on top, with your bookmarks under the address bar", &[("vertical_tabs", "false"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "comfortable"), ("show_bookmarks_bar", "true"), ("show_home", "true"), ("rounded_content", "false"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "232"), ("tab_style", "rounded"), ("vertical_width", "220")]),
    ("soft", "Soft tabs", "Separate, rounded tabs with room to breathe and your bookmarks below", &[("vertical_tabs", "false"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "comfortable"), ("show_bookmarks_bar", "true"), ("show_home", "true"), ("rounded_content", "false"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "232"), ("tab_style", "floating"), ("vertical_width", "220")]),
    ("sidebar", "Full sidebar", "A tall sidebar holds your tabs and tools, the page gets the rest", &[("vertical_tabs", "true"), ("vertical_full", "true"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "comfortable"), ("show_bookmarks_bar", "false"), ("show_home", "true"), ("rounded_content", "true"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "232"), ("tab_style", "rounded"), ("vertical_width", "256")]),
    ("side", "Side tabs", "Tabs in a list on the left, a rounded page", &[("vertical_tabs", "true"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "comfortable"), ("show_bookmarks_bar", "false"), ("show_home", "true"), ("rounded_content", "true"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "232"), ("tab_style", "rounded"), ("vertical_width", "220")]),
    ("right", "Side tabs, right", "The same list on the right", &[("vertical_tabs", "true"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "true"), ("density", "comfortable"), ("show_bookmarks_bar", "false"), ("show_home", "true"), ("rounded_content", "true"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "232"), ("tab_style", "rounded"), ("vertical_width", "220")]),
    ("rail", "Slim rail", "Only site icons down the side, for the most room", &[("vertical_tabs", "true"), ("vertical_full", "false"), ("vertical_small", "true"), ("vertical_right", "false"), ("density", "compact"), ("show_bookmarks_bar", "false"), ("show_home", "true"), ("rounded_content", "true"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "232"), ("tab_style", "rounded"), ("vertical_width", "220")]),
    ("floating", "Floating", "Roomy, soft corners, short addresses", &[("vertical_tabs", "true"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "spacious"), ("show_bookmarks_bar", "false"), ("show_home", "false"), ("rounded_content", "true"), ("corner_radius", "16"), ("url_display", "domain"), ("tab_width", "232"), ("tab_style", "rounded"), ("vertical_width", "220")]),
    ("compact", "Compact", "Thin bars so the page gets the space", &[("vertical_tabs", "false"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "compact"), ("show_bookmarks_bar", "false"), ("show_home", "false"), ("rounded_content", "false"), ("corner_radius", "10"), ("url_display", "domain"), ("tab_width", "190"), ("tab_style", "rounded"), ("vertical_width", "220")]),
    ("comfy", "Big and easy", "Tall bars and wide tabs that are easy to hit", &[("vertical_tabs", "false"), ("vertical_full", "false"), ("vertical_small", "false"), ("vertical_right", "false"), ("density", "spacious"), ("show_bookmarks_bar", "true"), ("show_home", "true"), ("rounded_content", "false"), ("corner_radius", "10"), ("url_display", "full"), ("tab_width", "280"), ("tab_style", "rounded"), ("vertical_width", "220")]),
];

/// The settings of an arrangement, ready to set.
pub fn layout(name: &str) -> Vec<(&'static str, Value)> {
    let found = LAYOUTS.iter().find(|l| l.0 == name);
    found.map(|l| l.3.iter().map(|(key, value)| (*key, serde_json::from_str(value).unwrap_or_else(|_| json!(value)))).collect()).unwrap_or_default()
}

/// What Settings needs to draw the arrangements and to mark the one in use.
pub fn layouts_json() -> Value {
    LAYOUTS
        .iter()
        .map(|(id, title, line, _)| {
            let values: Map<String, Value> = places().into_iter().chain(layout(id)).map(|(k, v)| (k.to_string(), v)).collect();
            json!({"id": id, "name": title, "note": line, "values": values})
        })
        .collect()
}

/// Where the rows and panels usually are.
pub fn places() -> Vec<(&'static str, Value)> {
    vec![("tabs_bottom", json!(false)), ("bar_bottom", json!(false)), ("bar_edge", json!(false)), ("marks_place", json!("with")), ("wc_left", json!(false)), ("url_center", json!(false)), ("side_right", json!(false)), ("drawer_left", json!(false))]
}

/// What the layout editor may set when you press Apply.
pub const LAYOUT_KEYS: &[&str] = &[
    "vertical_tabs", "vertical_full", "vertical_small", "vertical_right", "vertical_width", "density", "tabs_height", "bar_height", "marks_height", "page_gap", "tab_width",
    "show_bookmarks_bar", "rounded_content", "corner_radius", "toolbar_order", "show_home", "show_shields_btn", "show_gaming_btn", "show_bookmarks_btn", "show_downloads_btn",
    "show_cast_btn", "show_extensions_btn", "show_profile_btn", "side_on", "side_style", "drawer_width", "home_layout",
    "tabs_bottom", "bar_bottom", "bar_edge", "marks_place", "wc_left", "url_center", "side_right", "drawer_left", "toolbar_left", "show_back_btn", "show_fwd_btn", "show_reload_btn",
    "newtab_clock", "newtab_stats", "newtab_sites", "newtab_widgets", "newtab_companion",
];
/// The sizes a ready-made arrangement or the density sets back to their own.
pub const OWN_SIZES: &[&str] = &["tabs_height", "bar_height", "marks_height", "page_gap"];

/// The rows as they are now: the tab strip and the toolbar, the density's unless set by hand.
pub fn heights_of(s: &Settings) -> (f64, f64) {
    let (strip, bar) = heights(s.s("density"));
    let own = |key: &str, least: f64, else_: f64| Some(s.n(key) as f64).filter(|h| *h >= least).unwrap_or(else_);
    (own("tabs_height", 30.0, strip), own("bar_height", 36.0, bar))
}

/// The bookmarks bar.
pub fn marks_of(s: &Settings) -> f64 {
    Some(s.n("marks_height") as f64).filter(|h| *h >= 26.0).unwrap_or(32.0)
}

/// Height of the tab strip and of the toolbar under it.
pub fn heights(density: &str) -> (f64, f64) {
    match density {
        "compact" => (36.0, 38.0),
        "spacious" => (44.0, 50.0),
        _ => (40.0, 44.0),
    }
}

/// "#1a2b3c", and nothing else, may reach the style sheet.
fn colour(text: &str) -> Option<&str> {
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(text)
}

/// Back, forward, reload and home: before the address bar unless you move them.
const NAV: &[&str] = &["back", "fwd", "reload", "home"];

/// The buttons before the address bar and after it, in your order. Any you left out keep their
/// usual place; the menu always stays at the end, so it can never be lost.
pub fn sides(left: &str, right: &str) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut seen: Vec<&'static str> = Vec::new();
    let mut take = |list: &str| -> Vec<&'static str> {
        let mut out = Vec::new();
        for name in list.split(',') {
            if let Some(&b) = NAV.iter().chain(BUTTONS).find(|b| **b == name) {
                if !seen.contains(&b) {
                    seen.push(b);
                    out.push(b);
                }
            }
        }
        out
    };
    let (mut before, mut after) = (take(left), take(right));
    for b in NAV {
        if !seen.contains(b) {
            before.push(b);
        }
    }
    for b in order("") {
        if !seen.contains(&b) {
            // A button added later sits before the profile picture, where it is meant to be.
            match after.iter().position(|x| *x == "who") {
                Some(at) if matches!(b, "cast" | "ext") => after.insert(at, b),
                _ => after.push(b),
            }
        }
    }
    (before, after)
}

/// The buttons in your order; any you left out keep their usual place at the end.
pub fn order(saved: &str) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = Vec::new();
    for name in saved.split(',') {
        if let Some(b) = BUTTONS.iter().find(|b| **b == name) {
            if !all.contains(b) {
                all.push(b);
            }
        }
    }
    for b in BUTTONS {
        if all.contains(b) {
            continue;
        }
        // A button added later sits before the profile picture, where it is meant to be.
        match all.iter().position(|x| *x == "who") {
            Some(at) if matches!(*b, "cast" | "ext") => all.insert(at, b),
            _ => all.push(b),
        }
    }
    all
}

pub fn css(s: &Settings) -> String {
    let mut vars = String::new();
    let mut set = |names: &[&str], value: &str| names.iter().for_each(|n| vars.push_str(&format!("{n}:{value};")));
    if s.b("high_contrast") {
        let light = crate::pages::is_light(s.s("theme"));
        let (back, front) = if light { ("#ffffff", "#000000") } else { ("#000000", "#ffffff") };
        set(&["--bg", "--side", "--panel", "--deep", "--field"], back);
        set(&["--text", "--sub", "--muted", "--line", "--line-soft"], front);
    } else {
        let mut own = |key: &str, names: &[&str]| {
            if let Some(c) = colour(s.s(key)) {
                set(names, c);
            }
        };
        own("c_bg", &["--bg", "--side", "--deep"]);
        own("c_bar", &["--panel", "--field"]);
        own("c_line", &["--line", "--line-soft"]);
        own("c_text", &["--text"]);
    }
    let mut out = if vars.is_empty() { String::new() } else { format!(":root,#custom{{{vars}}}") };
    if let Some(c) = colour(s.s("c_tab")).filter(|_| !s.b("high_contrast")) {
        out.push_str(&format!("html body .tab.active{{background:{c}}}"));
    }
    out.push_str(match s.s("tab_mark") {
        "line" => "html body .tab.active{box-shadow:inset 0 2px 0 var(--accent)}",
        "underline" => "html body .tab.active{box-shadow:inset 0 -2px 0 var(--accent)}",
        "glow" => "html body .tab.active{box-shadow:inset 0 0 0 1px var(--accent),0 0 10px var(--accent-soft)}",
        _ => "",
    });
    let font = match s.s("ui_font") {
        "bahnschrift" => Some("Bahnschrift"),
        "verdana" => Some("Verdana"),
        "georgia" => Some("Georgia"),
        "consolas" => Some("Consolas"),
        _ => None,
    };
    if let Some(f) = font {
        out.push_str(&format!("html,body,button,input,select,textarea{{font-family:{f},'Segoe UI',sans-serif}}"));
    }
    if s.b("high_contrast") {
        // The tab's own border: a line drawn outside it was cut off by the tab strip. Open at the
        // bottom, where the tab joins the toolbar, and closed on tabs that stand on their own.
        out.push_str(":focus-visible{outline:2px solid var(--accent)!important;outline-offset:1px}html body .tab.active{border:1px solid var(--text);border-bottom:0;box-sizing:border-box}html body.column .tab.active,html body[data-tabs=floating] .tab.active{border-bottom:1px solid var(--text)}");
        // A text box without its own edge, inside a rounded bar: the bar lights up, not a square
        // inside it. A flat bar gets a line under the words.
        out.push_str("#addr:focus-visible,#q:focus-visible,#hq:focus-visible,.aibar textarea:focus-visible{outline:0!important}\
            html body #omni:has(#addr:focus-visible),html body :is(.searchbar .in,.box,form):has(> #q:focus-visible),html body .aibar:has(textarea:focus-visible),html body #hq:focus-visible{border-color:var(--accent)!important;box-shadow:0 0 0 2px var(--accent)!important}\
            #find input:focus-visible,#note:focus-visible{outline:0!important;box-shadow:inset 0 -2px 0 var(--accent)!important}");
    }
    let (strip, bar) = heights_of(s);
    if (strip, bar) != (40.0, 44.0) {
        out.push_str(&format!(
            "html body:not(.column) #strip{{height:{strip}px}}html body:not(.column) .tab,html body:not(.column) .slot{{height:{}px}}html body #toolbar{{height:{bar}px}}",
            strip - 6.0
        ));
    }
    let marks = marks_of(s);
    if marks != 32.0 {
        out.push_str(&format!("html body #bookmarks{{height:{marks}px}}"));
    }
    // A shorter toolbar needs smaller things in it, or their edges and glow are cut off.
    if bar < 40.0 {
        out.push_str("html body #toolbar .icon{width:30px;height:30px}html body #omni{height:30px}html body #omni .icon{width:26px;height:26px}html body #omni #lock{height:22px}html body:not(.column) #strip #newtab{width:26px;height:26px}");
    }
    // Your buttons before the address bar, the address bar, then the rest; the menu stays last.
    out.push_str("#toolbar>#omni{order:30}#toolbar>.sep{order:40}#toolbar>#tor{order:45}#toolbar>#gxside,#toolbar>#bat{order:70}#toolbar>#unfocus,#toolbar>#menu{order:80}#toolbar>#movegrip{order:85}#toolbar>#wc{order:90}html body.wc-bar #toolbar>#wc{align-self:stretch;height:auto}");
    let (before, after) = sides(s.s("toolbar_left"), s.s("toolbar_order"));
    for (at, name) in before.iter().enumerate().map(|(i, n)| (1 + i, n)).chain(after.iter().enumerate().map(|(i, n)| (50 + i, n))) {
        let id = if *name == "cast" { "castbtn" } else { name };
        out.push_str(&format!("#toolbar>#{id}{{order:{at}}}"));
        // The pinned extensions travel with the puzzle button (same place, drawn just before it).
        if *name == "ext" {
            out.push_str(&format!("#toolbar>#extpins{{order:{at}}}"));
        }
    }
    if s.b("url_center") {
        out.push_str("html body:not(.column) #omni{max-width:760px;margin-left:auto;margin-right:auto}");
    }
    if s.b("wc_left") {
        out.push_str("#toolbar>#wc{order:0}#strip>#wc,#title>#wc{order:-1}html body.wc-bar #wc{margin:0 4px 0 -8px}html body #title{flex-direction:row}");
    }
    // RGB lights: the rainbow look of gaming mode. Without them it keeps to the theme's colour.
    if s.b("rgb_lights") {
        let rainbow = "linear-gradient(90deg,#ff3d9a,#b45cff,#22e5ff,#ff3d9a) 0 0/200% 100%";
        out.push_str("html body.gaming #neon{display:block}");
        out.push_str("html body{--gx:#ff2d6f;--gx2:#8b5cff}html body #neon{background:linear-gradient(90deg,#ff2d78,#8b5cff,#22c5eb,#8b5cff,#ff2d78);background-size:200% 100%;opacity:1;animation:neon 4s linear infinite}");
        let glow = if bar < 40.0 { "0 0 5px #ff2d7880" } else { "0 0 12px #ff2d7880" };
        out.push_str(&format!("html body.gaming #gx{{color:#fff;background:linear-gradient(135deg,#ff2d78,#8b5cff);box-shadow:{glow}}}"));
        out.push_str(&format!("html body .tagline b,html body.gaming .brand h1 .gx{{background:{rainbow};-webkit-background-clip:text;background-clip:text;-webkit-text-fill-color:transparent;text-shadow:none;animation:neon 5s linear infinite}}"));
        out.push_str("html body #splash:not(.off){background:radial-gradient(70% 60% at 50% 45%,#2a0f3d 0%,#0b0714 60%,#05040a 100%)}html body #splash:not(.off)::after{background:linear-gradient(90deg,#ff2d78,#8b5cff,#22c5eb);box-shadow:0 0 26px 6px #8b5cff99}html body #splash:not(.off) .load i{background:linear-gradient(90deg,#ff2d78,#8b5cff,#22c5eb)}html body #splash:not(.off) .wolfface{filter:drop-shadow(0 0 12px #ff2d7899) drop-shadow(0 0 30px #8b5cff99)}html body #splash:not(.off) .ring{border-color:#ff2d78}html body #splash:not(.off) .ring+.ring{border-color:#22c5eb}html body #splash:not(.off) .state{color:#ff7aac}");
        out.push_str("html body .tagline i{background:linear-gradient(90deg,transparent,#ff3d9a);box-shadow:0 0 10px #ff3d9a}html body.gaming .gxwolf{filter:drop-shadow(0 0 7px #ff2d7888) drop-shadow(0 0 16px #8b5cff88)}");
    } else {
        out.push_str("body .gxwolf .rgb{animation:none!important}");
    }
    if !s.b("show_gaming_btn") {
        out.push_str("#toolbar>#gx{display:none!important}");
    }
    if !s.b("show_profile_btn") {
        out.push_str("#toolbar>#who{display:none!important}");
    }
    out
}

fn saved(s: &Settings) -> Vec<Value> {
    serde_json::from_str(s.s("looks")).unwrap_or_default()
}

fn keep(s: &mut Settings, all: &[Value]) -> bool {
    s.set_any("looks", &json!(Value::from(all.to_vec()).to_string()))
}

/// Saves the look in use under a name, replacing one of the same name.
pub fn save_look(s: &mut Settings, name: &str) -> bool {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(30).collect();
    if name.is_empty() {
        return false;
    }
    let all = s.to_json();
    let values: Map<String, Value> = KEYS.iter().filter_map(|k| all.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    let mut looks = saved(s);
    looks.retain(|l| l["name"] != name.as_str());
    looks.insert(0, json!({"name": name, "values": values}));
    looks.truncate(MOST_LOOKS);
    keep(s, &looks)
}

pub fn apply_look(s: &mut Settings, name: &str) -> bool {
    let Some(look) = saved(s).into_iter().find(|l| l["name"] == name) else { return false };
    let Some(values) = look["values"].as_object() else { return false };
    for (key, value) in values {
        // Only the keys of a look, each checked the way any setting is.
        if KEYS.contains(&key.as_str()) {
            s.set_any(key, value);
        }
    }
    true
}

pub fn delete_look(s: &mut Settings, name: &str) {
    let mut looks = saved(s);
    looks.retain(|l| l["name"] != name);
    keep(s, &looks);
}

/// Puts the look back the way Thoren comes. Saved looks are kept.
pub fn restore(s: &mut Settings) {
    let fresh = Settings::default().to_json();
    for key in KEYS {
        if let Some(value) = fresh.get(*key) {
            s.set_any(key, value);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Writes the defaults and a sample theme, to look at the pages outside the browser.
    #[test]
    #[ignore]
    fn write_for_a_look() {
        let out = std::env::var("THOREN_OUT").unwrap();
        let mut s = Settings::default();
        std::fs::write(format!("{out}/defaults.json"), s.shown_json().to_string()).unwrap();
        std::fs::write(format!("{out}/theme.css"), crate::pages::theme_css("graphite", "#3d7bff", true, 232) + &css(&s)).unwrap();
        for (k, v) in [("density", "compact"), ("tab_mark", "glow"), ("c_bg", "#1b1030"), ("c_bar", "#2a1b47"), ("toolbar_order", "who,dl,bmk,gx,shields")] {
            s.set_any(k, &json!(v));
        }
        std::fs::write(format!("{out}/light.css"), crate::pages::theme_css("light", "#3d7bff", true, 232) + &css(&Settings::default())).unwrap();
        let mut roomy = Settings::default();
        roomy.set_any("density", &json!("spacious"));
        std::fs::write(format!("{out}/roomy.css"), crate::pages::theme_css("light", "#3d7bff", true, 232) + &css(&roomy)).unwrap();
        std::fs::write(format!("{out}/custom.css"), crate::pages::theme_css("graphite", "#3d7bff", true, 232) + &css(&s)).unwrap();
    }

    #[test]
    fn only_real_colours_reach_the_style_sheet() {
        let mut s = Settings::default();
        s.set_any("c_bg", &json!("#102030"));
        s.set_any("c_text", &json!("red}body{"));
        let out = css(&s);
        assert!(out.contains("--bg:#102030;") && !out.contains("body{}") && !out.contains("red"));
    }

    #[test]
    fn compact_rules_beat_the_toolbars_own() {
        let mut s = Settings::default();
        s.set_any("density", &json!("compact"));
        let out = css(&s);
        assert!(out.contains("html body #toolbar{height:38px}") && out.contains("html body #omni{height:30px}"));
    }

    #[test]
    fn a_look_can_be_saved_applied_and_undone() {
        let mut s = Settings::default();
        s.set_any("density", &json!("compact"));
        s.set_any("tab_mark", &json!("line"));
        assert!(save_look(&mut s, "Small"));
        restore(&mut s);
        assert_eq!((s.s("density"), s.s("tab_mark")), ("comfortable", "none"));
        assert!(apply_look(&mut s, "Small"));
        assert_eq!((s.s("density"), s.s("tab_mark")), ("compact", "line"));
        delete_look(&mut s, "Small");
        assert!(!apply_look(&mut s, "Small"));
    }

    #[test]
    fn rgb_lights_can_be_off_and_light_is_readable() {
        let mut s = Settings::default();
        // Off to start with: gaming mode keeps to the theme's colour.
        assert!(!css(&s).contains("#neon"));
        s.set_any("rgb_lights", &json!(true));
        assert!(css(&s).contains("#neon{background:linear-gradient"));
        let light = crate::pages::theme_css("light", "#3d7bff", true, 232);
        assert!(!light.contains("logo.png") && !light.contains("--accent-2:#22c5eb"));
    }

    #[test]
    fn the_close_button_stays_in_the_corner() {
        assert!(css(&Settings::default()).contains("#toolbar>#wc{order:90}"));
    }

    #[test]
    fn row_heights_set_by_hand_win_over_the_density() {
        let mut s = Settings::default();
        assert_eq!((heights_of(&s), marks_of(&s)), ((40.0, 44.0), 32.0));
        for (key, value) in [("tabs_height", 48), ("bar_height", 52), ("marks_height", 28)] {
            assert!(s.set_any(key, &serde_json::json!(value)));
        }
        assert_eq!((heights_of(&s), marks_of(&s)), ((48.0, 52.0), 28.0));
        assert!(css(&s).contains("#toolbar{height:52px}") && css(&s).contains("#bookmarks{height:28px}"));
        // Zero is "as the density has it", and so is anything too small to click.
        s.set_any("tabs_height", &serde_json::json!(0));
        s.set_any("bar_height", &serde_json::json!(5));
        assert_eq!(heights_of(&s), (40.0, 44.0));
    }

    #[test]
    fn everything_the_editor_may_set_is_a_setting() {
        for key in LAYOUT_KEYS.iter().chain(OWN_SIZES) {
            assert!(crate::store::SCHEMA.iter().any(|(k, _, _)| k == key), "{key}");
        }
    }

    #[test]
    fn buttons_can_sit_on_either_side_of_the_address_bar() {
        let (before, after) = sides("back,fwd,reload,home", "");
        assert_eq!((before, after), (vec!["back", "fwd", "reload", "home"], vec!["shields", "gx", "bmk", "dl", "cast", "ext", "who"]));
        let (before, after) = sides("who,back", "home,dl,menu,who,nonsense");
        assert_eq!(before, ["who", "back", "fwd", "reload"]); // the ones left out stay where they belong
        assert_eq!(after, ["home", "dl", "shields", "gx", "bmk", "cast", "ext"]);
        let css = css(&Settings::default());
        assert!(css.contains("#toolbar>#back{order:1}") && css.contains("#toolbar>#omni{order:30}") && css.contains("#toolbar>#shields{order:50}"));
    }

    #[test]
    fn toolbar_order_keeps_every_button() {
        assert_eq!(order("dl,shields,nonsense,dl"), ["dl", "shields", "gx", "bmk", "cast", "ext", "who"]);
        // Saved before the newer buttons existed: they come in before the profile picture.
        assert_eq!(order("shields,gx,bmk,dl,who"), ["shields", "gx", "bmk", "dl", "cast", "ext", "who"]);
        assert_eq!(order(""), BUTTONS);
        assert_eq!(heights("compact"), (36.0, 38.0));
    }

    #[test]
    fn every_arrangement_sets_real_settings() {
        for (id, title, _, values) in super::LAYOUTS {
            let mut s = crate::store::Settings::default();
            assert!(!title.is_empty() && super::layout(id).len() == values.len());
            for (key, value) in super::layout(id) {
                assert!(s.set_any(key, &value), "{id}: {key} does not take {value}");
            }
        }
        assert!(super::layout("nonsense").is_empty());
    }
}
