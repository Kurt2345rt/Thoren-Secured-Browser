//! The list under the address bar. It comes only from this PC (history, bookmarks, quick access
//! sites and a short built-in list of well-known sites): nothing typed is sent anywhere before the
//! user opens something.
//!
//! The search box on the new tab page shows the same list in the page itself. Only there, and only
//! if switched on in Settings, what is typed is also sent to the search engine for ideas.
//!
//! The list is drawn by the overlay view, but the keyboard stays in the address bar. What is
//! highlighted is always what Enter opens.

use serde_json::{json, Value};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::history::{self, Visit};
use crate::shields::host_of;
use crate::store::{self, Bookmark};
use crate::{bring_to_front, pages, App, Mode};

const MAX_ROWS: usize = 8;
const ROW_H: f64 = 34.0;
const HEAD_H: f64 = 26.0;

/// (what people type for it, host, name)
const KNOWN: &[(&str, &str, &str)] = &[
    ("yt youtube", "youtube.com", "YouTube"),
    ("fb facebook", "facebook.com", "Facebook"),
    ("msg messenger", "messenger.com", "Messenger"),
    ("ig insta instagram", "instagram.com", "Instagram"),
    ("wa whatsapp", "web.whatsapp.com", "WhatsApp"),
    ("dc discord", "discord.com", "Discord"),
    ("tg telegram", "web.telegram.org", "Telegram"),
    ("tt tiktok", "tiktok.com", "TikTok"),
    ("twitter", "x.com", "X"),
    ("reddit", "reddit.com", "Reddit"),
    ("ttv twitch", "twitch.tv", "Twitch"),
    ("nf netflix", "netflix.com", "Netflix"),
    ("spotify", "open.spotify.com", "Spotify"),
    ("steam", "store.steampowered.com", "Steam"),
    ("roblox", "roblox.com", "Roblox"),
    ("google", "google.com", "Google"),
    ("gm gmail", "mail.google.com", "Gmail"),
    ("drive", "drive.google.com", "Google Drive"),
    ("docs", "docs.google.com", "Google Docs"),
    ("maps", "maps.google.com", "Google Maps"),
    ("translate", "www.bing.com/translator", "Bing Translator"),
    ("outlook hotmail", "outlook.live.com", "Outlook"),
    ("yahoo", "yahoo.com", "Yahoo"),
    ("gh github", "github.com", "GitHub"),
    ("wiki wikipedia", "wikipedia.org", "Wikipedia"),
    ("amazon", "amazon.com", "Amazon"),
    ("linkedin", "linkedin.com", "LinkedIn"),
    ("pinterest", "pinterest.com", "Pinterest"),
    ("canva", "canva.com", "Canva"),
    ("gpt chatgpt", "chatgpt.com", "ChatGPT"),
    ("claude", "claude.ai", "Claude"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// "go", "search", "site", "bookmark" or "history".
    pub kind: &'static str,
    pub title: String,
    /// What opening the row loads.
    pub url: String,
    /// The text shown for it, and put in the box when the row is arrowed to.
    pub show: String,
}

struct Page {
    url: String,
    title: String,
    visits: u32,
    last: u64,
    saved: bool,
}

/// Everything known about where the user goes, gathered once per use of the address bar.
pub struct Sources {
    pages: Vec<Page>,
}

/// The address without what makes no difference to the reader.
fn plain(url: &str) -> &str {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    u.strip_prefix("www.").unwrap_or(u).trim_end_matches('/')
}

fn bare_host(url: &str) -> String {
    let h = host_of(url);
    h.strip_prefix("www.").or_else(|| h.strip_prefix("m.")).map(str::to_string).unwrap_or(h)
}

/// True when `word` starts a word somewhere in `text`.
fn starts_a_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, _)| !text[..i].chars().next_back().is_some_and(char::is_alphanumeric))
}

impl Sources {
    pub fn new(visits: &[Visit], saved: &[Bookmark]) -> Sources {
        let mut pages: Vec<Page> = Vec::new();
        let mut at = std::collections::HashMap::<String, usize>::new();
        let mut add = |url: &str, title: &str, time: u64, saved: bool| {
            if !store::is_web_url(url) {
                return;
            }
            let i = *at.entry(plain(url).to_string()).or_insert_with(|| {
                pages.push(Page { url: url.to_string(), title: String::new(), visits: 0, last: 0, saved: false });
                pages.len() - 1
            });
            let p = &mut pages[i];
            if !title.is_empty() {
                p.title = title.to_string();
            }
            if saved {
                p.saved = true;
            } else {
                p.visits += 1;
                p.last = p.last.max(time);
                p.url = url.to_string();
            }
        };
        for v in visits {
            add(&v.url, &v.title, v.time, false);
        }
        for b in saved {
            add(&b.url, &b.title, 0, true);
        }
        Sources { pages }
    }

    /// Often and lately counts for more; saving a page counts too.
    fn weight(p: &Page, now: u64) -> f64 {
        let days = if p.last == 0 { 30.0 } else { now.saturating_sub(p.last) as f64 / 86_400_000.0 };
        (p.visits as f64 + if p.saved { 2.0 } else { 0.0 }) / (1.0 + days / 14.0)
    }

    fn recent(&self) -> Vec<Row> {
        let mut seen: Vec<&Page> = self.pages.iter().filter(|p| p.last > 0).collect();
        seen.sort_by(|a, b| b.last.cmp(&a.last));
        let mut hosts = std::collections::HashSet::new();
        seen.into_iter().filter(|p| hosts.insert(bare_host(&p.url))).take(MAX_ROWS).map(page_row).collect()
    }

    /// Sites whose address (or usual short name) begins with `typed`, best first, and whether the
    /// first is sure enough to be what Enter opens.
    fn sites(&self, typed: &str, now: u64) -> (Vec<Row>, bool) {
        struct Site {
            host: String,
            origin: String,
            name: String,
            weight: f64,
            used: u64,
            own: bool,
            exact: bool,
        }
        let mut list: Vec<Site> = Vec::new();
        for p in &self.pages {
            let host = bare_host(&p.url);
            if !host.starts_with(typed) {
                continue;
            }
            let origin = url::Url::parse(&p.url).map(|u| format!("{}/", u.origin().ascii_serialization())).unwrap_or_else(|_| p.url.clone());
            let weight = Self::weight(p, now);
            let root = url::Url::parse(&p.url).is_ok_and(|u| u.path() == "/" && u.query().is_none());
            let name = if root { p.title.clone() } else { String::new() };
            match list.iter_mut().find(|s| s.host == host) {
                Some(s) => {
                    s.weight += weight;
                    if p.last > s.used {
                        (s.used, s.origin) = (p.last, origin);
                    }
                    if !name.is_empty() {
                        s.name = name;
                    }
                }
                None => list.push(Site { host, origin, name, weight, used: p.last, own: true, exact: false }),
            }
        }
        list.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        for (short, host, name) in KNOWN {
            let exact = typed.len() >= 2 && short.split(' ').any(|s| s == typed);
            let begins = host.starts_with(typed) || (typed.len() >= 2 && short.split(' ').any(|s| s.starts_with(typed)));
            if !exact && !begins {
                continue;
            }
            match list.iter_mut().find(|s| s.host == *host) {
                Some(s) => {
                    s.exact = exact;
                    s.name = name.to_string();
                }
                // Visited, but listed here under a short name rather than its address.
                None => {
                    let visited = self.pages.iter().find(|p| bare_host(&p.url) == *host);
                    let origin = visited.and_then(|p| url::Url::parse(&p.url).ok()).map(|u| format!("{}/", u.origin().ascii_serialization()));
                    list.push(Site { host: host.to_string(), own: origin.is_some(), origin: origin.unwrap_or_else(|| format!("https://{host}/")), name: name.to_string(), weight: 0.0, used: 0, exact });
                }
            }
        }
        // A short name typed in full ("yt") comes first, then the user's own sites.
        list.sort_by_key(|s| (!s.exact, !s.own));
        // A guess takes more letters for a site never visited than for one that was.
        let sure = list.first().is_some_and(|s| s.exact || typed.len() >= if s.own { 2 } else { 3 });
        let rows = list.into_iter().take(3).map(|s| Row { kind: "site", title: s.name, url: s.origin, show: s.host }).collect();
        (rows, sure)
    }

    /// Pages whose address or title has every word typed.
    fn matches(&self, typed: &str, now: u64) -> Vec<Row> {
        let words: Vec<&str> = typed.split_whitespace().collect();
        let mut found: Vec<&Page> = self
            .pages
            .iter()
            .filter(|p| {
                let text = format!("{} {}", plain(&p.url), p.title).to_lowercase();
                words.iter().all(|w| starts_a_word(&text, w))
            })
            .collect();
        found.sort_by(|a, b| Self::weight(b, now).total_cmp(&Self::weight(a, now)).then(b.last.cmp(&a.last)));
        found.into_iter().take(MAX_ROWS).map(page_row).collect()
    }
}

/// The answer to a sum such as "12*(3+4)" or "15% * 80"; None when the text is not a sum.
pub fn calculate(typed: &str) -> Option<String> {
    let s: Vec<char> = typed.chars().filter(|c| !c.is_whitespace() && *c != ',').map(|c| match c { 'x' | 'X' | '×' => '*', '÷' => '/', c => c }).collect();
    if s.len() > 60 || !s.iter().all(|c| c.is_ascii_digit() || "+-*/().^%".contains(*c)) || !s.windows(2).any(|w| "+-*/^%".contains(w[1]) && (w[0].is_ascii_digit() || w[0] == ')')) {
        return None;
    }
    let mut at = 0;
    let v = sum(&s, &mut at, 0)?;
    if at != s.len() || !v.is_finite() || v.abs() >= 1e15 {
        return None;
    }
    let text = format!("{v:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    Some(if text == "-0" { "0".into() } else { text.into() })
}

/// Units that can be changed into each other: the family, the names typed, how much of the
/// family's base one is, and how the answer is written.
const UNITS: &[(u8, &[&str], f64, &str)] = &[
    (0, &["mm"], 0.001, "mm"),
    (0, &["cm"], 0.01, "cm"),
    (0, &["m", "meter", "meters", "metre", "metres"], 1.0, "m"),
    (0, &["km", "kilometer", "kilometers", "kilometre", "kilometres"], 1000.0, "km"),
    (0, &["in", "inch", "inches"], 0.0254, "in"),
    (0, &["ft", "foot", "feet"], 0.3048, "ft"),
    (0, &["yd", "yard", "yards"], 0.9144, "yd"),
    (0, &["mi", "mile", "miles"], 1609.344, "miles"),
    (1, &["g", "gram", "grams"], 0.001, "g"),
    (1, &["kg", "kilo", "kilos"], 1.0, "kg"),
    (1, &["lb", "lbs", "pound", "pounds"], 0.45359237, "lb"),
    (1, &["oz", "ounce", "ounces"], 0.028349523125, "oz"),
    (2, &["kb"], 1.0, "KB"),
    (2, &["mb"], 1024.0, "MB"),
    (2, &["gb"], 1048576.0, "GB"),
    (2, &["tb"], 1073741824.0, "TB"),
    (3, &["ml"], 0.001, "ml"),
    (3, &["l", "liter", "liters", "litre", "litres"], 1.0, "L"),
    (3, &["gal", "gallon", "gallons"], 3.785411784, "gal"),
    (4, &["kmh", "km/h", "kph"], 1.0, "km/h"),
    (4, &["mph"], 1.609344, "mph"),
    (5, &["sec", "second", "seconds"], 1.0, "seconds"),
    (5, &["min", "mins", "minute", "minutes"], 60.0, "minutes"),
    (5, &["h", "hr", "hour", "hours"], 3600.0, "hours"),
    (5, &["day", "days"], 86400.0, "days"),
];

/// "5 km to miles" or "100f in c": worked out here, nothing is looked up.
pub fn convert(typed: &str) -> Option<String> {
    let lower = typed.trim().to_lowercase().replace('\u{b0}', "");
    if lower.len() > 40 {
        return None;
    }
    let end = lower.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-')))?;
    let n: f64 = lower[..end].replace(',', "").parse().ok()?;
    let mut words = lower[end..].split_whitespace();
    let (from, between, to) = (words.next()?, words.next()?, words.next()?);
    if words.next().is_some() || !matches!(between, "to" | "in" | "as") {
        return None;
    }
    let degrees = |u: &str| match u {
        "c" | "celsius" => Some('C'),
        "f" | "fahrenheit" => Some('F'),
        "k" | "kelvin" => Some('K'),
        _ => None,
    };
    let (value, name) = if let (Some(a), Some(b)) = (degrees(from), degrees(to)) {
        let c = match a {
            'F' => (n - 32.0) / 1.8,
            'K' => n - 273.15,
            _ => n,
        };
        let v = match b {
            'F' => c * 1.8 + 32.0,
            'K' => c + 273.15,
            _ => c,
        };
        (v, if b == 'K' { "K".to_string() } else { format!("\u{b0}{b}") })
    } else {
        let find = |u: &str| UNITS.iter().find(|x| x.1.contains(&u));
        let (a, b) = (find(from)?, find(to)?);
        if a.0 != b.0 {
            return None;
        }
        (n * a.2 / b.2, b.3.to_string())
    };
    if !value.is_finite() || value.abs() >= 1e15 {
        return None;
    }
    let text = if value.abs() >= 1.0 || value == 0.0 { format!("{value:.4}") } else { format!("{value:.8}") };
    let text = text.trim_end_matches('0').trim_end_matches('.');
    Some(format!("{text} {name}"))
}

/// Tabs already open that match what is typed, offered so the page is not opened twice.
fn open_tab_rows<'a>(typed: &str, tabs: impl Iterator<Item = (u32, &'a str, &'a str)>) -> Vec<Row> {
    let lower = typed.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    if lower.len() < 2 || words.is_empty() {
        return Vec::new();
    }
    tabs.filter(|(_, title, url)| {
        let text = format!("{} {}", plain(url), title).to_lowercase();
        words.iter().all(|w| starts_a_word(&text, w))
    })
    .take(2)
    .map(|(id, title, url)| Row { kind: "tab", title: if title.is_empty() { plain(url).to_string() } else { title.to_string() }, url: format!("{TAB_ROW}{id}"), show: plain(url).to_string() })
    .collect()
}

/// How the row for an open tab says which one it is.
const TAB_ROW: &str = "thoren-tab:";

/// Reads a sum: `floor` is how tightly the sign before it holds (0 adding, 1 multiplying, 2 powers).
fn sum(s: &[char], at: &mut usize, floor: u8) -> Option<f64> {
    if *at > s.len() {
        return None;
    }
    let mut left = match *s.get(*at)? {
        '-' => {
            *at += 1;
            -sum(s, at, 2)?
        }
        '(' => {
            *at += 1;
            let v = sum(s, at, 0)?;
            if s.get(*at) != Some(&')') {
                return None;
            }
            *at += 1;
            v
        }
        _ => {
            let from = *at;
            while s.get(*at).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                *at += 1;
            }
            s[from..*at].iter().collect::<String>().parse().ok()?
        }
    };
    loop {
        if s.get(*at) == Some(&'%') {
            *at += 1;
            left /= 100.0;
            continue;
        }
        let Some(&sign) = s.get(*at) else { break };
        let strength = match sign {
            '+' | '-' => 0,
            '*' | '/' => 1,
            '^' => 2,
            _ => break,
        };
        if strength < floor {
            break;
        }
        *at += 1;
        // Powers group from the right, the others from the left.
        let right = sum(s, at, if sign == '^' { 2 } else { strength + 1 })?;
        left = match sign {
            '+' => left + right,
            '-' => left - right,
            '*' => left * right,
            '/' => left / right,
            _ => left.powf(right),
        };
    }
    Some(left)
}

fn page_row(p: &Page) -> Row {
    let title = if p.title.is_empty() { plain(&p.url).to_string() } else { p.title.clone() };
    Row { kind: if p.saved { "bookmark" } else { "history" }, title, url: p.url.clone(), show: plain(&p.url).to_string() }
}

/// The rows for what is in the box. `address` is set when the text is itself a web address;
/// `search` is where searching for it goes. With nothing typed, the pages visited last.
pub fn rows(typed: &str, from: &Sources, address: Option<&str>, search: &str, now: u64) -> Vec<Row> {
    let text = typed.trim();
    if text.is_empty() {
        return from.recent();
    }
    let lower = text.to_lowercase();
    let short = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")).unwrap_or(&lower);
    let short = short.strip_prefix("www.").unwrap_or(short);
    let (sites, sure) = if short.is_empty() || short.contains([' ', '/']) { (Vec::new(), false) } else { from.sites(short, now) };
    let mut sites = sites.into_iter();
    let answer = calculate(text).or_else(|| convert(text));
    let mut list = Vec::new();
    let searching = Row { kind: "search", title: String::new(), url: search.to_string(), show: text.to_string() };
    match address {
        Some(a) => list.push(Row { kind: "go", title: String::new(), url: a.to_string(), show: text.to_string() }),
        None => {
            if sure {
                list.extend(sites.next());
            }
            list.push(searching);
        }
    }
    // A sum is answered as it is typed; a click on the answer copies it.
    if let Some(a) = answer {
        list.push(Row { kind: "calc", title: "Click to copy".into(), url: search.to_string(), show: format!("= {a}") });
    }
    for row in sites.chain(from.matches(short, now)) {
        if list.len() < MAX_ROWS && !list.iter().any(|r| r.kind != "search" && plain(&r.url) == plain(&row.url)) {
            list.push(row);
        }
    }
    list
}

#[derive(Default)]
pub struct State {
    from: Option<Sources>,
    typed: String,
    rows: Vec<Row>,
    /// The highlighted row. None in the list of recent pages until an arrow key is used.
    picked: Option<usize>,
    /// Where the list is on screen: x, y, width, height.
    at: (f64, f64, f64, f64),
}

impl App {
    /// The text in the address bar changed, or the user asked for the list. `x`, `y` and `w` are
    /// the box under which it opens, measured in the toolbar.
    pub(crate) fn suggest(&mut self, typed: &str, x: f64, y: f64, w: f64) {
        if self.mode == Mode::Splash || self.fullscreen {
            return;
        }
        if self.sugg.from.is_none() {
            let saved: Vec<Bookmark> = self.settings.bookmarks.iter().chain(&self.settings.shortcuts).cloned().collect();
            self.sugg.from = Some(Sources::new(&history::all(), &saved));
        }
        let text = typed.trim();
        let search = self.settings.search_url(text);
        let address = Some(store::resolve_input(text, &self.settings)).filter(|a| !text.is_empty() && *a != search);
        let Some(from) = &self.sugg.from else { return };
        let mut list = rows(typed, from, address.as_deref(), &search, history::now());
        let private = self.active_tab().is_some_and(|t| t.private);
        let open = self.tabs.iter().filter(|t| t.id != self.active && t.private == private && store::is_web_url(&t.url)).map(|t| (t.id, t.title.as_str(), t.url.as_str()));
        for (n, row) in open_tab_rows(text, open).into_iter().enumerate() {
            // The open tab stands in for the same page out of history.
            list.retain(|r| matches!(r.kind, "search" | "go" | "tab") || plain(&r.url) != row.show);
            list.insert((n + 1).min(list.len()), row);
        }
        list.truncate(MAX_ROWS);
        if list.is_empty() {
            self.hide_suggestions();
            return;
        }
        self.sugg.picked = (!text.is_empty()).then_some(0);
        self.sugg.typed = typed.to_string();
        let head = if text.is_empty() { "Recent" } else { "" };
        let engine = self.settings.engine_name();
        let shown: Vec<Value> = list.iter().map(|r| json!({"kind": r.kind, "title": if r.kind == "search" { format!("{engine} search") } else if r.kind == "go" { "Open this address".to_string() } else { r.title.clone() }, "show": r.show})).collect();
        let js = format!("showSuggest({})", json!({"rows": shown, "picked": self.sugg.picked, "head": head}));
        let height = list.len() as f64 * ROW_H + if head.is_empty() { 0.0 } else { HEAD_H } + 10.0;
        self.sugg.rows = list;

        self.ensure_overlay();
        let e = self.edge();
        let (_, wh) = self.size();
        // Under the address box, or above it when the box is at the bottom of the window.
        let up = std::mem::take(&mut self.hang_up);
        let tall = height.min(if up { e + y - 4.0 } else { wh - e - y - 4.0 });
        self.sugg.at = (e + x, if up { e + y - tall } else { e + y }, w, tall);
        self.mode = Mode::Suggest;
        self.app_menu_open = false;
        if self.overlay.is_none() {
            return;
        }
        let (x, y, w, h) = self.sugg.at;
        self.place_overlay(x, y, w, h);
        let Some(o) = &self.overlay else { return };
        // Shown without being given the keyboard: the typing goes on in the address bar.
        let _ = o.set_visible(true);
        bring_to_front(o);
        if self.overlay_ready {
            let _ = o.evaluate_script(&js);
        } else {
            self.overlay_pending = Some(js);
        }
        let _ = self.chrome.evaluate_script("window.suggestOpen && suggestOpen(true)");
    }

    /// Up and Down.
    pub(crate) fn suggest_move(&mut self, by: i64) {
        if self.mode != Mode::Suggest {
            return;
        }
        let n = self.sugg.rows.len() as i64;
        // The recent list has one more stop: nothing highlighted.
        let none = i64::from(self.sugg.typed.trim().is_empty());
        let now = self.sugg.picked.map(|i| i as i64).unwrap_or(n);
        let next = (now + by).rem_euclid(n + none);
        self.sugg.picked = (next < n).then_some(next as usize);
        // The first row of a typed list stands for the typed text itself.
        let fill = self.sugg.picked.filter(|i| *i > 0 || none == 1).and_then(|i| self.sugg.rows.get(i)).map(|r| r.show.clone());
        if let Some(o) = &self.overlay {
            let _ = o.evaluate_script(&format!("window.suggestPick && suggestPick({})", json!(self.sugg.picked)));
        }
        let _ = self.chrome.evaluate_script(&format!("window.suggestFill && suggestFill({})", json!(fill)));
    }

    /// Enter was pressed in the address bar: what it should open.
    pub(crate) fn suggestion_for(&mut self, text: &str) -> String {
        let stale = |i: usize| i == 0 && !self.sugg.typed.trim().is_empty() && text != self.sugg.typed;
        let hit = self.sugg.picked.filter(|i| self.mode == Mode::Suggest && !stale(*i)).and_then(|i| self.sugg.rows.get(i)).map(|r| r.url.clone());
        self.end_suggestions();
        if let Some(id) = hit.as_deref().and_then(|u| u.strip_prefix(TAB_ROW)).and_then(|n| n.parse().ok()) {
            self.select(id);
            return String::new();
        }
        hit.unwrap_or_else(|| text.to_string())
    }

    /// A row was clicked; the middle button opens it in a new tab.
    pub(crate) fn suggestion_clicked(&mut self, i: usize, new_tab: bool) {
        if self.mode != Mode::Suggest {
            return;
        }
        if let Some(answer) = self.sugg.rows.get(i).filter(|r| r.kind == "calc").map(|r| r.show.trim_start_matches("= ").to_string()) {
            crate::pagemenu::set_clipboard(&answer);
            self.end_suggestions();
            return;
        }
        let Some(url) = self.sugg.rows.get(i).map(|r| r.url.clone()) else { return };
        self.end_suggestions();
        if let Some(id) = url.strip_prefix(TAB_ROW).and_then(|n| n.parse().ok()) {
            return self.select(id);
        }
        if new_tab {
            let private = self.active_tab().is_some_and(|t| t.private);
            self.open_tab(&url, private);
        } else {
            self.navigate_active(&url);
        }
    }

    /// The search box on the new tab page: the same rows, drawn by the page, and the search engine's
    /// ideas too if that is switched on. Never in a private tab.
    pub(crate) fn newtab_suggest(&mut self, id: u32, typed: &str, seq: u64) {
        let Some(i) = self.tab_index(id) else { return };
        if !pages::is_internal(&self.tabs[i].url) {
            return;
        }
        if self.sugg.from.is_none() {
            let saved: Vec<Bookmark> = self.settings.bookmarks.iter().chain(&self.settings.shortcuts).cloned().collect();
            self.sugg.from = Some(Sources::new(&history::all(), &saved));
        }
        let text = typed.trim();
        let search = self.settings.search_url(text);
        let address = Some(store::resolve_input(text, &self.settings)).filter(|a| !text.is_empty() && *a != search);
        let Some(from) = &self.sugg.from else { return };
        let list = rows(typed, from, address.as_deref(), &search, history::now());
        let engine = self.settings.engine_name();
        let shown: Vec<Value> = list
            .iter()
            .map(|r| json!({"kind": r.kind, "title": if r.kind == "search" { format!("{engine} search") } else if r.kind == "go" { "Open this address".to_string() } else { r.title.clone() }, "show": r.show, "url": r.url, "host": host_of(&r.url)}))
            .collect();
        let head = if text.is_empty() { "Recent" } else { "" };
        let picked = (!text.is_empty()).then_some(0);
        let js = format!("window.ntSuggest && ntSuggest({})", json!({"seq": seq, "text": typed, "rows": shown, "head": head, "picked": picked}));
        let _ = self.tabs[i].view.evaluate_script(&js);
        // Ideas from the search engine: only when asked for, and never for an address or in private.
        let endpoint = suggest_endpoint(&self.settings.s("search"));
        if let (true, false, true, false, Some(base)) = (self.settings.b("search_suggestions"), self.tabs[i].private, !text.is_empty() && text.len() <= 100, address.is_some(), endpoint) {
            let (proxy, query) = (self.proxy.clone(), text.to_string());
            std::thread::spawn(move || {
                let Ok(body) = thoren_core::updater::download(&format!("{base}{}", encode_query(&query))) else { return };
                let items = parse_ideas(&String::from_utf8_lossy(&body), &query);
                let _ = proxy.send_event(crate::Ev::SearchIdeas(id, seq, items));
            });
        }
    }

    /// The new tab page's box lost the keyboard: the next use reads the history afresh.
    pub(crate) fn forget_sources(&mut self) {
        self.sugg.from = None;
    }

    /// Ideas from the search engine arrived.
    pub(crate) fn search_ideas(&mut self, id: u32, seq: u64, items: Vec<String>) {
        let Some(i) = self.tab_index(id) else { return };
        let _ = self.tabs[i].view.evaluate_script(&format!("window.ntOnline && ntOnline({})", json!({"seq": seq, "items": items})));
    }

    /// The address bar lost the keyboard. A click on the list does that too, and must not close it
    /// before the click is heard.
    pub(crate) fn address_left(&mut self) {
        if self.mode != Mode::Suggest || !self.pointer_on_suggestions() {
            self.end_suggestions();
        }
    }

    fn pointer_on_suggestions(&self) -> bool {
        let mut p = POINT::default();
        let (Ok(()), Ok(origin)) = (unsafe { GetCursorPos(&mut p) }, self.window.inner_position()) else { return false };
        let scale = self.window.scale_factor();
        let (px, py) = ((p.x - origin.x) as f64 / scale, (p.y - origin.y) as f64 / scale);
        let (x, y, w, h) = self.sugg.at;
        px >= x && px < x + w && py >= y && py < y + h
    }

    /// Takes the list off the screen.
    pub(crate) fn hide_suggestions(&mut self) {
        if self.mode == Mode::Suggest {
            self.hide_overlay(false);
        }
    }

    /// Done with the address bar: the next use reads the history afresh.
    pub(crate) fn end_suggestions(&mut self) {
        self.hide_suggestions();
        self.sugg.from = None;
    }

    /// The overlay is about to show something else, or nothing.
    pub(crate) fn forget_suggestions(&mut self) {
        if self.mode == Mode::Suggest {
            self.sugg.rows.clear();
            self.sugg.picked = None;
            let _ = self.chrome.evaluate_script("window.suggestOpen && suggestOpen(false)");
        }
    }
}

/// Where each search engine answers "what might this person be looking for". None for the ones
/// that have no such page.
fn suggest_endpoint(engine: &str) -> Option<&'static str> {
    match engine {
        "google" => Some("https://suggestqueries.google.com/complete/search?client=firefox&q="),
        "duckduckgo" => Some("https://duckduckgo.com/ac/?type=list&q="),
        "brave" => Some("https://search.brave.com/api/suggest?q="),
        "bing" => Some("https://api.bing.com/osjson.aspx?query="),
        _ => None,
    }
}

fn encode_query(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The answer is `["what was asked", ["idea", "idea", ...]]`.
fn parse_ideas(body: &str, asked: &str) -> Vec<String> {
    let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(body) else { return Vec::new() };
    let Some(Value::Array(ideas)) = parts.get(1) else { return Vec::new() };
    ideas
        .iter()
        .filter_map(Value::as_str)
        .map(|s| s.trim().chars().take(120).collect::<String>())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(asked.trim()))
        .take(6)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_answered() {
        for (typed, want) in [("12*(3+4)", "84"), ("2 + 3 x 4", "14"), ("2^3^2", "512"), ("15% * 80", "12"), ("10/4", "2.5"), ("-3+1", "-2")] {
            assert_eq!(super::calculate(typed).as_deref(), Some(want), "{typed}");
        }
        for typed in ["rust", "42", "-5", "1/0", "2+", "(1+2", "192.168.1.1", "youtube.com/x"] {
            assert_eq!(super::calculate(typed), None, "{typed}");
        }
    }

    #[test]
    fn ideas_from_the_search_engine() {
        assert_eq!(parse_ideas(r#"["git",["git","github","github login","gitlab"]]"#, "git"), ["github", "github login", "gitlab"]);
        assert!(parse_ideas("not json", "git").is_empty());
        assert!(parse_ideas(r#"{"a":1}"#, "git").is_empty());
        assert_eq!(encode_query("a b&c/é"), "a%20b%26c%2F%C3%A9");
        assert!(suggest_endpoint("google").is_some() && suggest_endpoint("custom").is_none() && suggest_endpoint("startpage").is_none());
    }
    const DAY: u64 = 86_400_000;

    fn visit(url: &str, title: &str, day: u64) -> Visit {
        Visit { time: day * DAY, url: url.into(), title: title.into() }
    }

    fn list(typed: &str, from: &Sources) -> Vec<Row> {
        rows(typed, from, None, "https://search.test/?q=x", 100 * DAY)
    }

    #[test]
    fn short_names_find_their_site_with_no_history() {
        let empty = Sources::new(&[], &[]);
        let yt = list("yt", &empty);
        assert_eq!((yt[0].url.as_str(), yt[0].show.as_str()), ("https://youtube.com/", "youtube.com"));
        assert_eq!(yt[1].kind, "search");
        assert_eq!(list("YT ", &empty)[0].show, "youtube.com");
        assert_eq!(list("fb", &empty)[0].show, "facebook.com");
        assert_eq!(list("face", &empty)[0].show, "facebook.com");
        // Two letters of a site never visited are only offered, not taken for what Enter means.
        let re = list("re", &empty);
        assert_eq!(re[0].kind, "search");
        assert!(re.iter().any(|r| r.show == "reddit.com"));
        assert_eq!(list("how to cook rice", &empty).len(), 1);
        assert!(list("", &empty).is_empty());
    }

    #[test]
    fn own_history_comes_first() {
        let from = Sources::new(
            &[
                visit("https://www.youtube.com/", "YouTube", 90),
                visit("https://www.youtube.com/watch?v=abc", "Cat video - YouTube", 99),
                visit("https://yarnshop.example/", "Yarn", 10),
                visit("https://news.example/today", "Morning news", 98),
            ],
            &[Bookmark { title: "My bank".into(), url: "https://bank.example/".into() }],
        );
        let y = list("y", &from);
        assert_eq!(y[0].kind, "search"); // one letter is not enough to leave the search
        assert_eq!(y[1].show, "youtube.com");
        let yo = list("yo", &from);
        assert_eq!(yo[0].url, "https://www.youtube.com/"); // the address as visited
        assert_eq!(yo.iter().filter(|r| plain(&r.url) == "youtube.com").count(), 1);
        assert_eq!(list("yt", &from)[0].url, "https://www.youtube.com/");
        assert_eq!(list("cat vid", &from)[1].url, "https://www.youtube.com/watch?v=abc");
        assert_eq!(list("news", &from)[0].show, "news.example");
        assert!(list("ews", &from).iter().all(|r| r.kind == "search")); // only starts of words
        assert!(list("bank", &from).iter().any(|r| r.kind == "bookmark" || r.show == "bank.example"));
        let recent = list("", &from);
        assert_eq!(recent.iter().map(|r| r.url.as_str()).collect::<Vec<_>>(), ["https://www.youtube.com/watch?v=abc", "https://news.example/today", "https://yarnshop.example/"]);
    }

    #[test]
    fn a_typed_address_stays_what_enter_opens() {
        let from = Sources::new(&[visit("https://youtube.com/", "YouTube", 99)], &[]);
        let l = rows("youtube.co", &from, Some("https://youtube.co"), "https://search.test/", 100 * DAY);
        assert_eq!((l[0].kind, l[0].url.as_str()), ("go", "https://youtube.co"));
        assert_eq!(l[1].url, "https://youtube.com/");
        let same = rows("youtube.com", &from, Some("https://youtube.com"), "https://search.test/", 100 * DAY);
        assert_eq!(same.len(), 1);
    }

    #[test]
    fn changes_units() {
        assert_eq!(convert("5 km to miles").as_deref(), Some("3.1069 miles"));
        assert_eq!(convert("100f in c").as_deref(), Some("37.7778 \u{b0}C"));
        assert_eq!(convert("2 gb to mb").as_deref(), Some("2048 MB"));
        assert_eq!(convert("5 km to kg"), None);
        assert_eq!(convert("how to cook rice"), None);
        assert_eq!(convert("7 days in hours").as_deref(), Some("168 hours"));
    }
}
