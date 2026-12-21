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
    "animations", "rounded_content", "corner_radius", "vertical_small", "vertical_right", "vertical_width", "toolbar_order", "show_shields_btn", "show_bookmarks_btn", "show_downloads_btn", "show_gaming_btn", "show_profile_btn", "show_cast_btn", "show_extensions_btn", "show_home", "newtab_background", "newtab_dim", "rgb_lights",
];

const MOST_LOOKS: usize = 12;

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
        let light = s.s("theme") == "light";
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
    let mut out = if vars.is_empty() { String::new() } else { format!(":root{{{vars}}}") };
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
        out.push_str(":focus-visible{outline:2px solid var(--accent)!important;outline-offset:1px}.tab.active{outline:1px solid var(--text)}");
    }
    let (strip, bar) = heights(s.s("density"));
    if s.s("density") != "comfortable" {
        out.push_str(&format!(
            "html body:not(.column) #strip{{height:{strip}px}}html body:not(.column) .tab,html body:not(.column) .slot{{height:{}px}}html body #toolbar{{height:{bar}px}}",
            strip - 6.0
        ));
    }
    // A shorter toolbar needs smaller things in it, or their edges and glow are cut off.
    if s.s("density") == "compact" {
        out.push_str("html body #toolbar .icon{width:30px;height:30px}html body #omni{height:30px}html body #omni .icon{width:26px;height:26px}html body #omni #lock{height:22px}html body.gaming #gx{box-shadow:0 0 5px #ff2d7880}html body:not(.column) #strip #newtab{width:26px;height:26px}");
    }
    // The gaps between the movable buttons and the rest stay as they were.
    out.push_str("#toolbar>.sep{order:9}#toolbar>#gxside,#toolbar>#bat{order:20}#toolbar>#unfocus,#toolbar>#menu{order:30}#toolbar>#movegrip{order:35}#toolbar>#wc{order:40}html body.vtabs #toolbar>#wc{align-self:stretch;height:auto}");
    for (at, name) in order(s.s("toolbar_order")).iter().enumerate() {
        let id = if *name == "cast" { "castbtn" } else { name };
        out.push_str(&format!("#toolbar>#{id}{{order:{}}}", 10 + at));
        // The pinned extensions travel with the puzzle button (same place, drawn just before it).
        if *name == "ext" {
            out.push_str(&format!("#toolbar>#extpins{{order:{}}}", 10 + at));
        }
    }
    if !s.b("rgb_lights") {
        out.push_str("html body #neon{display:none!important}html body.gaming #gx{background:var(--hover);color:var(--accent-2);box-shadow:none}body .gxwolf .rgb,body .tagline b,body.gaming .brand h1 .gx{animation:none!important}body .tagline i{box-shadow:none}");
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

#[cfg(test)]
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
        assert!(!css(&s).contains("#neon"));
        s.set_any("rgb_lights", &json!(false));
        assert!(css(&s).contains("#neon{display:none"));
        let light = crate::pages::theme_css("light", "#3d7bff", true, 232);
        assert!(!light.contains("logo.png") && !light.contains("--accent-2:#22c5eb"));
    }

    #[test]
    fn the_close_button_stays_in_the_corner() {
        assert!(css(&Settings::default()).contains("#toolbar>#wc{order:40}"));
    }

    #[test]
    fn toolbar_order_keeps_every_button() {
        assert_eq!(order("dl,shields,nonsense,dl"), ["dl", "shields", "gx", "bmk", "cast", "ext", "who"]);
        // Saved before the newer buttons existed: they come in before the profile picture.
        assert_eq!(order("shields,gx,bmk,dl,who"), ["shields", "gx", "bmk", "dl", "cast", "ext", "who"]);
        assert_eq!(order(""), BUTTONS);
        assert_eq!(heights("compact"), (36.0, 38.0));
    }
}
