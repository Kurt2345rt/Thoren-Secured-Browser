//! Thoren Shields' block lists: the default set Brave ships (EasyList and EasyPrivacy, uBlock
//! Origin's lists, Brave's own, and URLhaus's malware sites), matched with Brave's ad-block engine,
//! with uBlock Origin's and Brave's page scripts. The lists are downloaded from their publishers,
//! kept in the browser's folder and refreshed when they are due. Until they arrive, Shields still
//! works from its small built-in list. The scripts are built into the program (third_party/).
//!
//! The engine does not act on the lists' `$popup` rules, so they get an engine of their own.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::{PermissionMask, Resource};
use adblock::Engine;
use base64::Engine as _;
use thoren_core::{fileio, log, updater};

use crate::store;

/// One block list.
#[derive(Clone, Copy)]
struct List {
    file: &'static str,
    url: &'static str,
    /// uBlock Origin's and Brave's own lists may use the scripts that change what a site sends or
    /// shows; the others may not.
    trusted: bool,
    /// A list of places that spread malware or scams: a page there is warned about before it opens.
    harmful: bool,
    /// How long a copy is used before a new one is fetched.
    hours: u64,
}

const fn list(file: &'static str, url: &'static str, trusted: bool, hours: u64) -> List {
    List { file, url, trusted, harmful: false, hours }
}

const LISTS: &[List] = &[
    list("easylist.txt", "https://easylist.to/easylist/easylist.txt", false, 24),
    list("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt", false, 24),
    list("ubo-filters.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt", true, 12),
    list("ubo-filters-2020.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2020.txt", true, 72),
    list("ubo-filters-2021.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2021.txt", true, 72),
    list("ubo-filters-2022.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2022.txt", true, 72),
    list("ubo-filters-2023.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2023.txt", true, 72),
    list("ubo-filters-2024.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2024.txt", true, 72),
    list("ubo-filters-2025.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2025.txt", true, 72),
    list("ubo-filters-2026.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2026.txt", true, 12),
    list("ubo-filters-general.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-general.txt", true, 24),
    List { file: "ubo-badware.txt", url: "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/badware.txt", trusted: true, harmful: true, hours: 12 },
    list("ubo-resource-abuse.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/resource-abuse.txt", true, 24),
    list("ubo-unbreak.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/unbreak.txt", true, 12),
    list("ubo-quick-fixes.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/quick-fixes.txt", true, 6),
    list("ubo-link-shorteners.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/ubo-link-shorteners.txt", true, 24),
    list("ubo-privacy.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt", true, 24),
    list("brave-unbreak-main.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt", true, 12),
    list("brave-unbreak.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-unbreak.txt", true, 12),
    list("brave-specific.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt", true, 24),
    list("brave-social.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-social.txt", true, 24),
    list("brave-firstparty.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty.txt", true, 24),
    list("brave-firstparty-regional.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty-regional.txt", true, 24),
    list("brave-sugarcoat.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-sugarcoat.txt", true, 72),
    List { file: "urlhaus.txt", url: "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-agh-online.txt", trusted: false, harmful: true, hours: 12 },
];

/// Hides "accept cookies" boxes. EasyList Cookie (CC BY 3.0) with uBlock Origin's and Brave's
/// additions.
const COOKIE_LISTS: &[List] = &[
    list("cookies.txt", "https://secure.fanboy.co.nz/fanboy-cookiemonster_ubo.txt", false, 24),
    list("cookies-ubo.txt", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/annoyances-cookies.txt", true, 24),
    list("cookies-brave.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-cookie-specific.txt", true, 24),
    list("cookies-brave-resources.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-elc-resources.txt", true, 24),
    list("cookies-brave-exceptions.txt", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-cookie-notice-blocker-exceptions.txt", true, 24),
];
static COOKIE_BANNERS: AtomicBool = AtomicBool::new(false);

/// uBlock Origin's page scripts and stand-ins and Brave's resources, packed by
/// third_party/make-shields-scripts.mjs and compressed by build.rs.
static SCRIPTS: LazyLock<Vec<Resource>> = LazyLock::new(|| {
    let packed: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shields-scripts.json.gz"));
    let mut text = String::new();
    if flate2::read::GzDecoder::new(packed).read_to_string(&mut text).is_err() {
        return Vec::new();
    }
    serde_json::from_str(&text).unwrap_or_default()
});
struct Loaded {
    engine: Engine,
    /// Hosts the lists name as pop-up advertising.
    popup_hosts: HashSet<String>,
    /// All the lists' pop-up rules, with their paths, sites and exceptions.
    popups: Engine,
    /// The malware and scam lists alone.
    harmful: Engine,
    rules: usize,
}

static LOADED: LazyLock<RwLock<Option<Loaded>>> = LazyLock::new(Default::default);
/// When the files behind `LOADED` were written, so a window notices another window's update.
static STAMP: Mutex<Option<(SystemTime, bool)>> = Mutex::new(None);

fn dir() -> PathBuf {
    store::browser_dir().join("lists")
}

/// The lists in use now.
fn wanted() -> Vec<List> {
    let mut lists = LISTS.to_vec();
    if COOKIE_BANNERS.load(Ordering::Relaxed) {
        lists.extend_from_slice(COOKIE_LISTS);
    }
    lists
}

/// The setting for cookie pop-ups. A change is acted on at once, away from the window.
pub fn set_cookie_banners(on: bool, may_download: bool) {
    if COOKIE_BANNERS.swap(on, Ordering::Relaxed) != on {
        std::thread::spawn(move || {
            if may_download {
                refresh_if_stale();
            }
            load();
        });
    }
}

/// A downloaded list is only used if it looks like one, so a captive portal's page cannot replace
/// it: every one of these starts with a comment or the Adblock header.
fn looks_like_list(text: &str) -> bool {
    let start = text.trim_start_matches('\u{feff}').trim_start();
    text.len() > 100 && (start.starts_with('!') || start.starts_with("[Adblock"))
}

/// Whether a `!#if` condition holds for this browser: a Chromium browser on a computer.
fn holds(condition: &str) -> bool {
    fn any(t: &mut std::iter::Peekable<std::vec::IntoIter<String>>) -> bool {
        let mut value = all(t);
        while t.peek().is_some_and(|w| w == "||") {
            t.next();
            value |= all(t);
        }
        value
    }
    fn all(t: &mut std::iter::Peekable<std::vec::IntoIter<String>>) -> bool {
        let mut value = one(t);
        while t.peek().is_some_and(|w| w == "&&") {
            t.next();
            value &= one(t);
        }
        value
    }
    fn one(t: &mut std::iter::Peekable<std::vec::IntoIter<String>>) -> bool {
        match t.next().as_deref() {
            Some("!") => !one(t),
            Some("(") => {
                let value = any(t);
                t.next();
                value
            }
            Some(word) => matches!(word, "env_chromium" | "cap_user_stylesheet" | "ext_ublock" | "true"),
            None => false,
        }
    }
    let mut words = Vec::new();
    let mut word = String::new();
    let mut chars = condition.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        match c {
            '!' | '(' | ')' => words.push(c.to_string()),
            '&' | '|' if chars.peek() == Some(&c) => {
                chars.next();
                words.push(format!("{c}{c}"));
            }
            _ => {}
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    any(&mut words.into_iter().peekable())
}

/// uBlock Origin and Brave mark parts of a list for one browser or another (`!#if`). The parts for
/// other browsers are left out, as their own programs do.
fn for_this_browser(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // Whether each open `!#if` keeps its lines; a line is used when all of them do.
    let mut keep: Vec<bool> = Vec::new();
    for line in text.lines() {
        if let Some(condition) = line.strip_prefix("!#if ") {
            keep.push(holds(condition));
        } else if line.starts_with("!#else") {
            if let Some(last) = keep.last_mut() {
                *last = !*last;
            }
        } else if line.starts_with("!#endif") {
            keep.pop();
        } else if keep.iter().all(|k| *k) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The host of a `||host^$popup` rule. Rules limited to some sites or paths are left out.
fn popup_host(line: &str) -> Option<&str> {
    let (host, options) = line.strip_prefix("||")?.split_once("^$")?;
    let mut popup = false;
    for option in options.split(',') {
        match option {
            "popup" => popup = true,
            "third-party" | "3p" | "document" => {}
            _ => return None,
        }
    }
    let plain = host.contains('.') && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    (popup && plain).then_some(host)
}

/// A `$popup` rule written so the engine can check it: the same pattern and sites, asked about as a
/// request of one made-up kind (xmlhttprequest), which no other rule of this engine uses.
fn popup_rule(line: &str) -> Option<String> {
    if line.starts_with('!') || line.contains("##") || line.contains("#@#") || line.contains("#?#") {
        return None;
    }
    let (pattern, options) = line.rsplit_once('$')?;
    if !options.split(',').any(|o| o == "popup") {
        return None;
    }
    let mut keep = Vec::new();
    for option in options.split(',') {
        match option {
            "third-party" | "3p" | "~third-party" | "first-party" | "1p" | "match-case" | "important" => keep.push(option),
            o if o.starts_with("domain=") => keep.push(o),
            // The other kinds a rule may name do not matter to a pop-up.
            "popup" | "document" | "doc" | "subdocument" | "script" | "other" => {}
            _ => return None,
        }
    }
    keep.push("xmlhttprequest");
    let pattern = if pattern.is_empty() || pattern == "@@" { format!("{pattern}*") } else { pattern.to_string() };
    Some(format!("{pattern}${}", keep.join(",")))
}

/// Each list's text, whether it is trusted, and whether it is a malware list.
fn build(texts: Vec<(String, bool, bool)>) -> Loaded {
    let mut set = FilterSet::new(false);
    let mut harmful = FilterSet::new(false);
    let mut popup_hosts = HashSet::new();
    let mut popup_rules = String::new();
    let mut rules = 0;
    for (text, trusted, is_harmful) in texts {
        let text = for_this_browser(&text);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
                continue;
            }
            rules += 1;
            if let Some(h) = popup_host(line) {
                popup_hosts.insert(h.to_ascii_lowercase());
            }
            if let Some(rule) = popup_rule(line) {
                popup_rules.push_str(&rule);
                popup_rules.push('\n');
            }
        }
        if is_harmful {
            harmful.add_filter_list(text.clone(), ParseOptions::default());
        }
        let permissions = PermissionMask::from_bits(u8::from(trusted));
        set.add_filter_list(text, ParseOptions { permissions, ..ParseOptions::default() });
    }
    let mut popups = FilterSet::new(false);
    popups.add_filter_list(popup_rules, ParseOptions::default());
    let mut engine = Engine::new_with_filter_set(set);
    engine.use_resources(SCRIPTS.iter().cloned());
    Loaded { engine, popup_hosts, popups: Engine::new_with_filter_set(popups), harmful: Engine::new_with_filter_set(harmful), rules }
}

/// Loads the saved lists if they changed since the last time. Takes a second or two, so it is
/// never called from the window's thread.
pub fn load() {
    let dir = dir();
    let lists = wanted();
    let stamp = lists.iter().filter_map(|l| modified(&dir.join(l.file))).max().map(|t| (t, COOKIE_BANNERS.load(Ordering::Relaxed)));
    let mut last = STAMP.lock().unwrap();
    if stamp.is_none() || *last == stamp {
        return;
    }
    let texts: Vec<(String, bool, bool)> = lists.iter().filter_map(|l| Some((std::fs::read_to_string(dir.join(l.file)).ok()?, l.trusted, l.harmful))).filter(|(t, ..)| looks_like_list(t)).collect();
    if texts.is_empty() {
        return;
    }
    let loaded = build(texts);
    log::write(format!("Thoren Browser: {} ad-block rules loaded", loaded.rules));
    *LOADED.write().unwrap() = Some(loaded);
    *last = stamp;
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Downloads any list that is missing or due.
pub fn refresh_if_stale() {
    let dir = dir();
    for l in wanted() {
        let path = dir.join(l.file);
        if modified(&path).and_then(|t| t.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(l.hours * 3600)) {
            continue;
        }
        let saved = updater::download(l.url).and_then(|bytes| {
            if !std::str::from_utf8(&bytes).is_ok_and(looks_like_list) {
                return Err("The answer was not a block list.".to_string());
            }
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fileio::write_atomic(&path, &bytes).map_err(|e| e.to_string())
        });
        if let Err(e) = saved {
            log::write(format!("Thoren Browser: could not update {}: {e}", l.file));
        }
    }
}

/// How many rules are loaded (0 until the lists are there).
pub fn rule_count() -> usize {
    LOADED.read().unwrap().as_ref().map(|l| l.rules).unwrap_or(0)
}

/// Do the lists block this request? `kind` is "script", "image", "sub_frame" and so on.
pub fn blocks(url: &str, page: &str, kind: &str) -> bool {
    let loaded = LOADED.read().unwrap();
    let Some(loaded) = loaded.as_ref() else { return false };
    let Ok(request) = Request::new(url, page, kind, "get") else { return false };
    loaded.engine.check_network_request(&request).should_block()
}

/// What a blocked request gets instead, where a list names a stand-in for it: its type and bytes.
pub fn stand_in(url: &str, page: &str, kind: &str) -> Option<(String, Vec<u8>)> {
    let loaded = LOADED.read().unwrap();
    let request = Request::new(url, page, kind, "get").ok()?;
    let data = loaded.as_ref()?.engine.check_network_request(&request).redirect?;
    let (mime, body) = data.strip_prefix("data:")?.split_once(";base64,")?;
    Some((mime.to_string(), base64::engine::general_purpose::STANDARD.decode(body).ok()?))
}

/// Is this page listed as spreading malware or scams?
pub fn harmful(url: &str) -> bool {
    let loaded = LOADED.read().unwrap();
    loaded.as_ref().is_some_and(|l| Request::new(url, url, "document", "get").is_ok_and(|r| l.harmful.check_network_request(&r).should_block()))
}

/// The page scripts the lists name for this address, as one piece of JavaScript ("" for none).
pub fn page_fixes(url: &str) -> String {
    let loaded = LOADED.read().unwrap();
    loaded.as_ref().map(|l| l.engine.url_cosmetic_resources(url).injected_script).unwrap_or_default()
}

/// Is this host listed as pop-up advertising?
pub fn is_popup_host(host: &str) -> bool {
    let loaded = LOADED.read().unwrap();
    let Some(loaded) = loaded.as_ref() else { return false };
    let mut d = host;
    loop {
        if loaded.popup_hosts.contains(d) {
            return true;
        }
        match d.split_once('.') {
            Some((_, rest)) if rest.contains('.') => d = rest,
            _ => return false,
        }
    }
}

/// Do the lists' pop-up rules name a window the page at `page` is opening to `url`?
pub fn is_popup(url: &str, page: &str) -> bool {
    let loaded = LOADED.read().unwrap();
    loaded.as_ref().is_some_and(|l| popup_listed(&l.popups, url, page))
}

fn popup_listed(popups: &Engine, url: &str, page: &str) -> bool {
    Request::new(url, page, "xmlhttprequest", "get").is_ok_and(|r| popups.check_network_request(&r).should_block())
}

/// What to hide on a page: the CSS selectors for it, and what the generic rules must skip there.
/// The last value is false when the lists say to leave generic hiding off for this site.
pub fn hidden_on(page: &str) -> (Vec<String>, HashSet<String>, bool) {
    let loaded = LOADED.read().unwrap();
    let Some(loaded) = loaded.as_ref() else { return Default::default() };
    let r = loaded.engine.url_cosmetic_resources(page);
    (r.hide_selectors.into_iter().collect(), r.exceptions, !r.generichide)
}

/// The generic rules that apply to these class names and ids.
pub fn hidden_for(classes: &[&str], ids: &[&str], exceptions: &HashSet<String>) -> Vec<String> {
    let loaded = LOADED.read().unwrap();
    let Some(loaded) = loaded.as_ref() else { return Vec::new() };
    loaded.engine.hidden_class_id_selectors(classes, ids, exceptions)
}

/// One CSS rule per selector, so a selector the browser cannot read only loses itself.
pub fn css(selectors: &[String]) -> String {
    selectors.iter().filter(|s| !s.contains(['{', '}'])).map(|s| format!("{s}{{display:none!important}}\n")).collect()
}

#[cfg(test)]
pub fn load_for_test(list: &str) {
    *LOADED.write().unwrap() = Some(build(vec![(list.to_string(), true, false)]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_rules_are_read() {
        assert_eq!(popup_host("||popunder.test^$popup"), Some("popunder.test"));
        assert_eq!(popup_host("||ads.test^$popup,third-party"), Some("ads.test"));
        assert_eq!(popup_host("||ads.test^$popup,domain=one.test"), None);
        assert_eq!(popup_host("||ads.test^$script"), None);
        assert_eq!(popup_host("||ads.test/path^$popup"), None);
        assert_eq!(popup_host("@@||ads.test^$popup"), None);
    }

    #[test]
    fn pop_up_rules_with_paths_and_sites_are_used() {
        assert_eq!(popup_rule("||ads.test^$popup").as_deref(), Some("||ads.test^$xmlhttprequest"));
        assert_eq!(popup_rule("$popup,third-party,domain=movies.test").as_deref(), Some("*$third-party,domain=movies.test,xmlhttprequest"));
        assert_eq!(popup_rule("@@||login.test^$popup").as_deref(), Some("@@||login.test^$xmlhttprequest"));
        for not in ["||ads.test^$script", "example.com##.ad", "||a.test^$popup,csp=default-src", "! $popup"] {
            assert_eq!(popup_rule(not), None, "{not}");
        }
        let lists = build(vec![("/popunder.$popup\n$popup,third-party,domain=movies.test\n@@||ok.test^$popup\n||tracker.test^".to_string(), false, false)]);
        let named = |url: &str, page: &str| popup_listed(&lists.popups, url, page);
        assert!(named("https://any.test/popunder.html", "https://site.test/"));
        assert!(named("https://somewhere.test/offer", "https://movies.test/watch"));
        assert!(!named("https://ok.test/help", "https://movies.test/watch"));
        assert!(!named("https://somewhere.test/offer", "https://news.test/"));
        // Ordinary blocking rules are not pop-up rules.
        assert!(!named("https://tracker.test/x", "https://news.test/"));
    }

    #[test]
    fn parts_for_other_browsers_are_left_out() {
        assert!(holds("env_chromium"));
        assert!(holds("!env_firefox && (env_chromium || env_edge)"));
        assert!(!holds("env_mobile"));
        assert!(!holds("env_chromium && cap_html_filtering"));
        let text = "a\n!#if env_firefox\nb\n!#if env_chromium\nc\n!#endif\n!#else\nd\n!#endif\ne\n";
        assert_eq!(for_this_browser(text), "a\nd\ne\n");
    }

    #[test]
    fn the_page_scripts_are_built_in() {
        assert!(SCRIPTS.len() > 200, "{} scripts", SCRIPTS.len());
        for name in ["json-prune.js", "set-constant.js", "trusted-replace-fetch-response.js", "trusted-edit-inbound-object.js", "prevent-window-open.js", "noop.js", "1x1.gif", "google-ima.js", "doubleclick_instream_ad_status.js"] {
            assert!(SCRIPTS.iter().any(|r| r.name == name), "{name}");
        }
        let lists = build(vec![("fixes.test##+js(set, adSettings.show, false)\nfixes.test##+js(trusted-set, a.b, c)\n".to_string(), false, false), ("fixes.test##+js(set, trusted.one, true)\n".to_string(), true, false)]);
        let script = lists.engine.url_cosmetic_resources("https://fixes.test/").injected_script;
        assert!(script.contains("adSettings.show") && script.contains("function setConstant"), "{script}");
        // A list that is not trusted cannot use the scripts that need trust.
        assert!(!script.contains("trustedSetConstant(\"a.b\""));
        assert!(lists.engine.url_cosmetic_resources("https://other.test/").injected_script.is_empty());
    }

    #[test]
    fn blocked_requests_get_the_listed_stand_in() {
        load_for_test_apart("||ads.test^$script,redirect=noopjs\n||pix.test^$image,redirect=1x1.gif\n||plain.test^\n", |lists| {
            let redirected = |url: &str, kind: &str| Request::new(url, "https://news.test/", kind, "get").ok().and_then(|r| lists.engine.check_network_request(&r).redirect);
            assert!(redirected("https://ads.test/a.js", "script").is_some_and(|d| d.starts_with("data:application/javascript;base64,")));
            assert!(redirected("https://pix.test/p.gif", "image").is_some_and(|d| d.starts_with("data:image/gif;base64,")));
            assert!(redirected("https://plain.test/x.js", "script").is_none());
        });
    }

    fn load_for_test_apart(list: &str, check: impl FnOnce(&Loaded)) {
        check(&build(vec![(list.to_string(), false, false)]));
    }

    #[test]
    fn malware_lists_stop_whole_pages() {
        let lists = build(vec![("||evil.test^\n||bad.test^$all\n".to_string(), false, true), ("||tracker.test^\n".to_string(), false, false)]);
        let named = |url: &str| Request::new(url, url, "document", "get").is_ok_and(|r| lists.harmful.check_network_request(&r).should_block());
        assert!(named("https://evil.test/payload") && named("https://bad.test/") && !named("https://tracker.test/") && !named("https://fine.test/"));
    }

    // One test for everything that needs loaded lists, because they are shared.
    #[test]
    fn the_lists_block_and_hide() {
        load_for_test("[Adblock Plus 2.0]\n! comment\n||tracker.test^\n/banner-ad/*\n@@||tracker.test/allowed.js\n||popunder.test^$popup\n##.ad-box\n##.promo\nnews.test###sponsor\nshop.test#@#.promo\n");
        assert_eq!(rule_count(), 8);
        assert!(blocks("https://tracker.test/t.js", "https://news.test/", "script"));
        assert!(!blocks("https://tracker.test/allowed.js", "https://news.test/", "script"));
        assert!(blocks("https://cdn.news.test/banner-ad/1.png", "https://news.test/", "image"));
        assert!(!blocks("https://cdn.news.test/photo.png", "https://news.test/", "image"));
        assert!(is_popup_host("go.popunder.test"));
        assert!(!is_popup_host("news.test"));

        let (selectors, exceptions, generic) = hidden_on("https://news.test/a");
        assert!(selectors.contains(&"#sponsor".to_string()) && generic);
        assert_eq!(hidden_for(&["ad-box", "story"], &[], &exceptions), vec![".ad-box".to_string()]);
        let (_, shop, _) = hidden_on("https://shop.test/");
        assert!(hidden_for(&["promo"], &[], &shop).is_empty());
        assert_eq!(css(&[".a".into(), "x{}".into()]), ".a{display:none!important}\n");
    }
}
