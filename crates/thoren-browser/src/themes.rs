//! The themes: their colours, the add-on themes and the CSS every screen reads. No Windows here, so
//! the Linux browser builds this same file and the two can never drift apart.

pub(crate) struct Palette {
    pub(crate) bg: &'static str,
    pub(crate) side: &'static str,
    pub(crate) panel: &'static str,
    pub(crate) raised: &'static str,
    pub(crate) hover: &'static str,
    pub(crate) line: &'static str,
    pub(crate) line_soft: &'static str,
    pub(crate) text: &'static str,
    pub(crate) sub: &'static str,
    pub(crate) muted: &'static str,
    pub(crate) field: &'static str,
    pub(crate) deep: &'static str,
    pub(crate) scheme: &'static str,
}

pub(crate) fn palette(theme: &str) -> Palette {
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

/// The colour of words on an accent-coloured button: dark on a light accent such as amber, white on the rest.
fn on_accent_for(accent: &str) -> &'static str {
    let v = |i: usize| accent.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0) as f64;
    if 0.299 * v(1) + 0.587 * v(3) + 0.114 * v(5) > 160.0 { "#1a1300" } else { "#ffffff" }
}

pub(crate) fn mix(hex: &str, with: (u8, u8, u8), t: f64) -> String {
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
