//! Kids profiles. A grown-up gives the family one password; while a kids profile has the browser,
//! nothing else opens without it, also after the browser is closed and started again. It is all kept
//! in family.json beside the list of profiles, not in the kid's own folder.
//!
//! This locks Thoren, not the PC: someone who may delete files or install another browser gets
//! around it. Windows' own family settings are for that.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};
use std::time::{Duration, Instant};
use thoren_core::web;
use windows::Win32::Security::Cryptography::{BCryptDeriveKeyPBKDF2, BCryptGenRandom, BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

use crate::profiles::People;
use crate::{pages, App};

/// How much work checking a password takes (PBKDF2 with SHA-256, as OWASP advises).
const ROUNDS: u64 = 600_000;
/// What passwords saved by earlier versions were stretched with.
const OLD_ROUNDS: u64 = 210_000;
pub const PASSWORD_LEAST: usize = 4;
/// Wrong tries before there is a wait.
const TRIES: u32 = 5;
/// Letters and numbers that are not mistaken for each other.
const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Sites on a list, at most.
const SITES_MOST: usize = 200;
/// Websites made for children by publishers well known for it, offered on a kid's new tab page.
/// In name order.
pub(crate) const KID_SITES: &[(&str, &str)] = &[
    ("BBC Bitesize", "https://www.bbc.co.uk/bitesize"),
    ("CBeebies", "https://www.bbc.co.uk/cbeebies"),
    ("Code.org", "https://code.org/"),
    ("Funbrain", "https://www.funbrain.com/"),
    ("Khan Academy", "https://www.khanacademy.org/"),
    ("NASA Space Place", "https://spaceplace.nasa.gov/"),
    ("Nat Geo Kids", "https://kids.nationalgeographic.com/"),
    ("PBS Kids", "https://pbskids.org/"),
    ("Sesame Street", "https://www.sesamestreet.org/"),
    ("Starfall", "https://www.starfall.com/"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// Minutes a day; 0 for no limit.
    pub minutes: u32,
    /// The hours the browser may be used, from and up to. The same number twice means all day.
    pub from: u8,
    pub to: u8,
    /// Adult sites blocked and safe search locked, by the family filter's name lookups.
    pub filter: bool,
    pub downloads: bool,
    pub blocked: Vec<String>,
    /// Only the sites in `allowed` open.
    pub only: bool,
    pub allowed: Vec<String>,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { minutes: 0, from: 0, to: 0, filter: true, downloads: false, blocked: Vec::new(), only: false, allowed: Vec::new() }
    }
}

/// Website names out of what was typed, one a line or separated by spaces and commas.
pub fn sites(typed: &str) -> Vec<String> {
    let mut list: Vec<String> = typed.split(|c: char| c.is_whitespace() || c == ',').filter_map(web::clean_host).collect();
    list.sort();
    list.dedup();
    list.truncate(SITES_MOST);
    list
}

impl Rules {
    pub fn from_json(v: &Value) -> Rules {
        let d = Rules::default();
        let n = |k: &str, most: u64| v.get(k).and_then(Value::as_u64).map(|n| n.min(most));
        let b = |k: &str, or: bool| v.get(k).and_then(Value::as_bool).unwrap_or(or);
        let list = |k: &str| match v.get(k) {
            Some(Value::Array(a)) => sites(&a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
            Some(Value::String(s)) => sites(s),
            _ => Vec::new(),
        };
        Rules { minutes: n("minutes", 24 * 60).unwrap_or(0) as u32, from: n("from", 24).unwrap_or(0) as u8, to: n("to", 24).unwrap_or(0) as u8, filter: b("filter", d.filter), downloads: b("downloads", d.downloads), blocked: list("blocked"), only: b("only", d.only), allowed: list("allowed") }
    }

    pub fn to_json(&self) -> Value {
        json!({"minutes": self.minutes, "from": self.from, "to": self.to, "filter": self.filter, "downloads": self.downloads, "blocked": self.blocked, "only": self.only, "allowed": self.allowed})
    }

    /// Whether this website may be opened.
    pub fn site_ok(&self, host: &str) -> bool {
        let on = |list: &[String]| list.iter().any(|d| web::is_within(host, d));
        !on(&self.blocked) && (!self.only || on(&self.allowed))
    }

    pub fn open_at(&self, hour: u8) -> bool {
        match (self.from, self.to) {
            (a, b) if a == b => true,
            (a, b) if a < b => hour >= a && hour < b,
            (a, b) => hour >= a || hour < b,
        }
    }
}

/// Why a kid cannot go on now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    /// Today's minutes are used up.
    Time,
    /// Outside the allowed hours.
    Hours,
}

impl Stop {
    pub fn word(self) -> &'static str {
        match self {
            Stop::Time => "time",
            Stop::Hours => "hours",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kid {
    pub rules: Rules,
    /// The day `used` belongs to.
    pub day: String,
    /// Seconds used that day.
    pub used: u64,
    /// When time was last counted, so that two windows do not count twice.
    pub seen: u64,
    /// Seconds an adult added to that day.
    pub extra: u64,
    /// Until this time neither the daily limit nor the browser hours stop anything.
    pub free_until: u64,
    /// The day an adult turned the limits off for.
    pub off: String,
}

impl Kid {
    /// Counts the time since the last call. A long gap is time the browser was not open.
    pub fn spend(&mut self, now: u64, day: &str) {
        self.start_day(day);
        let gap = now.saturating_sub(self.seen);
        if gap <= 30 {
            self.used += gap;
        }
        self.seen = now;
    }

    fn start_day(&mut self, day: &str) {
        if self.day != day {
            self.day = day.to_string();
            self.used = 0;
            self.extra = 0;
        }
    }

    /// The seconds allowed on `day`, or None for no limit.
    fn allowed(&self, day: &str) -> Option<u64> {
        let extra = if self.day == day { self.extra } else { 0 };
        (self.rules.minutes > 0 && self.off != day).then(|| u64::from(self.rules.minutes) * 60 + extra)
    }

    pub fn stop(&self, day: &str, hour: u8, now: u64) -> Option<Stop> {
        if self.off == day || now < self.free_until {
            None
        } else if !self.rules.open_at(hour) {
            Some(Stop::Hours)
        } else if self.day == day && self.allowed(day).is_some_and(|most| self.used >= most) {
            Some(Stop::Time)
        } else {
            None
        }
    }

    pub fn minutes_left(&self, day: &str) -> Option<u64> {
        let used = if self.day == day { self.used } else { 0 };
        self.allowed(day).map(|most| most.saturating_sub(used).div_ceil(60))
    }

    /// An adult adds time: it counts on top of today's limit, and outside the browser hours too.
    pub fn give(&mut self, day: &str, now: u64, secs: u64) {
        self.start_day(day);
        let secs = secs.min(12 * 3600);
        // Someone already over the limit still gets the whole of what was added.
        let over = self.allowed(day).map_or(0, |most| self.used.saturating_sub(most));
        self.extra += over + secs;
        self.free_until = self.free_until.max(now) + secs;
    }

    /// No limits for the rest of `day`.
    pub fn free_today(&mut self, day: &str) {
        self.start_day(day);
        self.off = day.to_string();
    }

    /// Takes back whatever was added: the usual rules again.
    pub fn take_back(&mut self) {
        (self.extra, self.free_until) = (0, 0);
        self.off.clear();
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Secret {
    salt: String,
    hash: String,
    rounds: u64,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    Some(bytes)
}

fn stretch(text: &str, salt: &str, rounds: u64) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(text.as_bytes()), Some(salt.as_bytes()), rounds, &mut out, 0) }.ok().ok()?;
    Some(hex(&out))
}

impl Secret {
    fn of(text: &str) -> Option<Secret> {
        let salt = hex(&random::<16>()?);
        let hash = stretch(text, &salt, ROUNDS)?;
        Some(Secret { salt, hash, rounds: ROUNDS })
    }

    fn matches(&self, text: &str) -> bool {
        stretch(text, &self.salt, self.rounds).is_some_and(|h| h.len() == self.hash.len() && h.bytes().zip(self.hash.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0)
    }
}

/// A recovery code as it is compared: what was typed without the dashes and in capitals.
fn plain(code: &str) -> String {
    code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Family {
    password: Option<Secret>,
    code: Option<Secret>,
    /// The password may also be set again after Windows Hello says yes.
    pub hello: bool,
    /// The kids profile that has the browser, or nothing.
    pub locked: String,
    pub kids: BTreeMap<String, Kid>,
    wrong: u32,
    wait_until: u64,
}

fn file(root: &Path) -> PathBuf {
    root.join("family.json")
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Today and the hour, by the PC's clock.
pub fn today() -> (String, u8) {
    let now = chrono::Local::now();
    (now.format("%Y-%m-%d").to_string(), chrono::Timelike::hour(&now) as u8)
}

impl Family {
    pub fn load(root: &Path) -> Family {
        let read = |f: PathBuf| std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        // The copy made at the last save stands in for a file that cannot be read.
        let Some(v) = read(file(root)).or_else(|| read(file(root).with_extension("bak"))) else { return Family::default() };
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        let secret = |k: &str| v.get(k).map(|s| Secret { salt: text(s, "salt"), hash: text(s, "hash"), rounds: s.get("rounds").and_then(Value::as_u64).filter(|r| (OLD_ROUNDS..=ROUNDS * 10).contains(r)).unwrap_or(OLD_ROUNDS) }).filter(|s| !s.hash.is_empty());
        let kids = v.get("kids").and_then(Value::as_object).into_iter().flatten().filter(|(id, _)| crate::profiles::valid_id(id)).map(|(id, k)| {
            let rules = Rules::from_json(k.get("rules").unwrap_or(&Value::Null));
            (id.clone(), Kid { rules, day: text(k, "day"), used: n(k, "used"), seen: n(k, "seen"), extra: n(k, "extra"), free_until: n(k, "free_until"), off: text(k, "off") })
        });
        Family { password: secret("password"), code: secret("code"), hello: v.get("hello").and_then(Value::as_bool).unwrap_or(false), locked: text(&v, "locked"), kids: kids.collect(), wrong: n(&v, "wrong") as u32, wait_until: n(&v, "wait_until") }
    }

    pub fn save(&self, root: &Path) {
        let _ = std::fs::create_dir_all(root);
        let secret = |s: &Option<Secret>| s.as_ref().map_or(Value::Null, |s| json!({"salt": s.salt, "hash": s.hash, "rounds": s.rounds}));
        let kids: serde_json::Map<String, Value> = self.kids.iter().map(|(id, k)| (id.clone(), json!({"rules": k.rules.to_json(), "day": k.day, "used": k.used, "seen": k.seen, "extra": k.extra, "free_until": k.free_until, "off": k.off}))).collect();
        let text = json!({"password": secret(&self.password), "code": secret(&self.code), "hello": self.hello, "locked": self.locked, "kids": kids, "wrong": self.wrong, "wait_until": self.wait_until}).to_string();
        let tmp = file(root).with_extension("tmp");
        if std::fs::write(&tmp, &text).is_ok() && std::fs::rename(&tmp, file(root)).is_ok() {
            let _ = std::fs::write(file(root).with_extension("bak"), text);
        }
    }

    pub fn has_password(&self) -> bool {
        self.password.is_some()
    }

    pub fn is_kid(&self, id: &str) -> bool {
        self.kids.contains_key(id)
    }

    /// The kids profile that holds the browser, when it is still one of the profiles.
    pub fn holder(&self, people: &People) -> Option<String> {
        (self.has_password() && self.is_kid(&self.locked) && people.get(&self.locked).is_some()).then(|| self.locked.clone())
    }

    /// A new password, and the recovery code that goes with it. The code is shown once.
    pub fn set_password(&mut self, password: &str) -> Result<String, &'static str> {
        const FAILED: &str = "Windows could not lock the password away. Try again.";
        if password.chars().count() < PASSWORD_LEAST {
            return Err("Use at least 4 letters or numbers.");
        }
        let picked = random::<12>().ok_or(FAILED)?;
        let code: String = picked.iter().map(|b| LETTERS[*b as usize % LETTERS.len()] as char).collect();
        self.password = Some(Secret::of(password).ok_or(FAILED)?);
        self.code = Some(Secret::of(&code).ok_or(FAILED)?);
        self.wrong = 0;
        self.wait_until = 0;
        Ok(format!("{}-{}-{}", &code[..4], &code[4..8], &code[8..]))
    }

    /// Checks a password or a recovery code; five wrong ones in a row mean a wait that grows.
    fn check(&mut self, typed: &str, recovery: bool, now: u64) -> Result<(), String> {
        if now < self.wait_until {
            return Err(format!("Too many wrong tries. Wait {} seconds.", self.wait_until - now));
        }
        let secret = if recovery { &self.code } else { &self.password };
        let typed = if recovery { plain(typed) } else { typed.to_string() };
        if secret.as_ref().is_some_and(|s| s.matches(&typed)) {
            self.wrong = 0;
            // One stretched less hard by an earlier version is done again, now that it is known.
            if secret.as_ref().is_some_and(|s| s.rounds < ROUNDS) {
                let fresh = Secret::of(&typed);
                let slot = if recovery { &mut self.code } else { &mut self.password };
                if fresh.is_some() {
                    *slot = fresh;
                }
            }
            return Ok(());
        }
        self.wrong += 1;
        if self.wrong >= TRIES {
            self.wait_until = now + (30u64 << (self.wrong - TRIES).min(5));
        }
        Err(if recovery { "That recovery code is not right.".into() } else { "That password is not right.".into() })
    }

    pub fn check_password(&mut self, typed: &str, now: u64) -> Result<(), String> {
        self.check(typed, false, now)
    }

    pub fn check_code(&mut self, typed: &str, now: u64) -> Result<(), String> {
        self.check(typed, true, now)
    }

    /// The last kids profile gone, there is nothing left to lock.
    pub fn forget(&mut self, id: &str) {
        self.kids.remove(id);
        if self.locked == id {
            self.locked.clear();
        }
        if self.kids.is_empty() {
            *self = Family::default();
        }
    }
}

/// The kids profile this window belongs to, set once at the start.
static WINDOW: OnceLock<String> = OnceLock::new();

pub fn set_window(kid: &str) {
    let _ = WINDOW.set(kid.to_string());
}

pub fn window_is_kid() -> bool {
    WINDOW.get().is_some()
}

/// This window's kid as the file has them now: a grown-up may have changed the rules.
pub fn window_kid() -> Option<Kid> {
    let id = WINDOW.get()?;
    // A kid whose entry is gone keeps the safest rules until the window closes.
    Some(Family::load(&crate::store::root_dir()).kids.get(id).cloned().unwrap_or_default())
}

/// What a kids window does not do, by the names the menus, buttons and keys use.
pub fn refuses(act: &str) -> bool {
    const GROWN_UPS: &[&str] = &[
        "newprivate", "tab-newprivate", "win-private", "win-tor", "tor-newid", "tor-about", "tab-private", "bm-private", "private", "cleardata", "clear-data", "clear", "devtools", "devtools-ok", "openfile", "open-file", "gaming", "gaming-side", "gaming-on",
        "settings", "set", "pw-manage", "engine", "ai", "antivirus", "tab-shields", "tab-shieldsview", "tab-forget", "redir-allow", "site-shields", "site-clear", "site-trust", "site-ads", "site-scripts", "site-forget", "site-redirects",
    ];
    GROWN_UPS.contains(&act) || act.starts_with("ai-") || act.starts_with("gx-") || act.starts_with("ext-")
}

/// Takes out of a menu what a kids window does not do, and any sub menu left empty.
pub fn trim_menu(items: &mut Vec<Value>) {
    items.retain_mut(|item| {
        if ["act", "id"].iter().any(|k| item.get(*k).and_then(Value::as_str).is_some_and(refuses)) {
            return false;
        }
        match item.get_mut("sub").and_then(Value::as_array_mut) {
            Some(sub) => {
                trim_menu(sub);
                !sub.is_empty()
            }
            None => true,
        }
    });
}

/// Why this address may not open in a kids window, if it may not.
pub fn refuses_address(gate: &Option<(Rules, Option<Stop>)>, url: &str) -> Option<&'static str> {
    let (rules, stop) = gate.as_ref()?;
    if pages::is_internal(url) {
        // When time is up the games stop too.
        return stop.filter(|_| url.starts_with(crate::ARCADE)).map(Stop::word);
    }
    let lower = url.to_ascii_lowercase();
    // The disk is not for browsing.
    if lower.starts_with("file:") || lower.starts_with("view-source:") || lower.starts_with("chrome-extension:") {
        return Some("site");
    }
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    stop.map(Stop::word).or_else(|| (!rules.site_ok(&crate::shields::host_of(url))).then_some("site"))
}

/// What a kids window keeps an eye on.
#[derive(Default)]
pub struct Watch {
    looked: Option<Instant>,
    left: Option<u64>,
    warned: bool,
    /// Why this window was last seen to be stopped. Each window moves its own tabs.
    stopped: Option<Stop>,
}

impl Watch {
    /// For a window that opens while things are already `stopped`.
    pub fn new(stopped: Option<Stop>) -> Watch {
        Watch { stopped, ..Default::default() }
    }
}

impl App {
    /// Says why, where the user is looking.
    fn kid_note(&mut self, head: &str, line: &str) {
        let items = vec![json!({"head": head}), json!({"note": line})];
        let (width, top) = (self.size().0, self.edge() + self.top_h());
        self.show_menu(items, (width - 244.0) / 2.0, top + 8.0);
    }

    /// True, with a word why, when this is not for a kids window.
    pub(crate) fn kid_refused(&mut self, act: &str) -> bool {
        let no = window_is_kid() && refuses(act);
        if no {
            self.kid_note("For adults only", "Press the profile button to switch.");
        }
        no
    }

    pub(crate) fn kid_blocked(&mut self, tab: u32, url: &str, why: &str) {
        if why == "download" {
            self.kid_note("Downloads are off", "Ask an adult if you need this file.");
        } else {
            self.load_in(tab, &pages::kid_url(url, why));
        }
    }

    pub(crate) fn open_game(&mut self, game: &str) {
        let game: String = game.chars().filter(char::is_ascii_lowercase).collect();
        self.open_tab(&format!("{}#{game}", crate::ARCADE), false);
    }

    /// Counts the time, picks up rules a grown-up changed, and stops when it is time.
    pub(crate) fn kid_tick(&mut self) {
        let Some(me) = WINDOW.get() else { return };
        if self.kid_watch.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.kid_watch.looked = Some(Instant::now());
        let root = crate::store::root_dir();
        let mut family = Family::load(&root);
        let minimized = self.window.is_minimized();
        let Some(kid) = family.kids.get_mut(me) else { return };
        let (day, hour) = today();
        if !minimized {
            kid.spend(now_secs(), &day);
        }
        let (stop, left, rules) = (kid.stop(&day, hour, now_secs()), kid.minutes_left(&day), kid.rules.clone());
        if !minimized {
            family.save(&root);
        }
        let was = std::mem::replace(&mut self.kid_watch.stopped, stop);
        *self.nav.kid.write().unwrap() = Some((rules, stop));
        self.kid_watch.left = left;
        if stop != was {
            if let Some(why) = stop {
                self.stop_cast();
                // The profiles page stays: an adult may be on it, adding time.
                let tabs: Vec<(u32, String)> = self.tabs.iter().filter(|t| !t.url.starts_with(crate::PROFILES)).map(|t| (t.id, t.url.clone())).collect();
                for (tab, url) in tabs {
                    let back = if pages::is_internal(&url) { "" } else { url.as_str() };
                    self.load_in(tab, &pages::kid_url(back, why.word()));
                }
            }
        }
        if left.is_none_or(|m| m > 5) {
            self.kid_watch.warned = false;
        }
        if stop.is_none() && left.is_some_and(|m| m <= 5) && !self.kid_watch.warned {
            self.kid_watch.warned = true;
            self.kid_note("5 minutes left today", "Finish what you are doing.");
        }
    }

    /// The rules may have just changed: looks again at the next tick.
    pub(crate) fn kid_look_again(&mut self) {
        self.kid_watch.looked = None;
    }

    /// For the screens: nothing, or the minutes left today and why it is stopped.
    pub(crate) fn kid_shown(&self) -> Value {
        match self.nav.kid.read().unwrap().as_ref() {
            Some((rules, stop)) => {
                // Only the sites this kid's rules let through.
                let sites: Vec<Value> = KID_SITES.iter().filter(|(_, url)| rules.site_ok(&crate::shields::host_of(url))).map(|(name, url)| json!([name, url, crate::icons::address(url)])).collect();
                json!({"left": self.kid_watch.left, "stop": stop.map(Stop::word), "sites": sites})
            }
            None => Value::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_password_still_opens_and_is_stretched_harder_after() {
        let salt = "00112233445566778899aabbccddeeff".to_string();
        let hash = stretch("open sesame", &salt, OLD_ROUNDS).unwrap();
        let mut f = Family { password: Some(Secret { salt, hash, rounds: OLD_ROUNDS }), ..Family::default() };
        assert!(f.check_password("wrong", 1000).is_err());
        assert!(f.check_password("open sesame", 1000).is_ok());
        assert_eq!(f.password.as_ref().unwrap().rounds, ROUNDS);
        assert!(f.check_password("open sesame", 1001).is_ok());
    }

    #[test]
    fn password_and_recovery_code() {
        let mut f = Family::default();
        assert!(f.set_password("abc").is_err() && !f.has_password());
        let code = f.set_password("wolf-pup").unwrap();
        assert_eq!(code.len(), 14);
        assert!(f.check_password("wolf-pup", 10).is_ok() && f.check_password("Wolf-pup", 10).is_err());
        // Typed in small letters and without dashes is still the code.
        assert!(f.check_code(&code.to_lowercase().replace('-', ""), 10).is_ok() && f.check_code("AAAA-AAAA-AAAA", 10).is_err());
        for _ in 0..TRIES {
            let _ = f.check_password("guess", 100);
        }
        assert!(f.check_password("wolf-pup", 101).unwrap_err().contains("Wait"), "even the right one waits");
        assert!(f.check_password("wolf-pup", 200).is_ok());
    }

    #[test]
    fn kept_and_read_again() {
        let root = std::env::temp_dir().join(format!("thoren-family-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut f = Family::default();
        f.set_password("1234").unwrap();
        let rules = Rules { minutes: 60, from: 7, to: 20, blocked: sites("https://Bad.example/x, other.example"), ..Rules::default() };
        f.kids.insert("0a1b2c3d".into(), Kid { rules, ..Kid::default() });
        f.locked = "0a1b2c3d".into();
        f.save(&root);
        assert_eq!(Family::load(&root), f);
        std::fs::write(file(&root), "not this").unwrap();
        assert_eq!(Family::load(&root), f, "the copy stands in");
        f.forget("0a1b2c3d");
        assert_eq!(f, Family::default());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rules_time_and_sites() {
        let mut r = Rules { minutes: 1, from: 7, to: 20, blocked: sites("bad.example"), ..Rules::default() };
        assert!(r.open_at(7) && r.open_at(19) && !r.open_at(20) && !r.open_at(6));
        assert!(!r.site_ok("www.bad.example") && r.site_ok("good.example"));
        r.only = true;
        r.allowed = sites("school.example");
        assert!(r.site_ok("lessons.school.example") && !r.site_ok("good.example"));
        let mut kid = Kid { rules: r, ..Kid::default() };
        kid.spend(1000, "d1");
        kid.spend(1030, "d1");
        kid.spend(5000, "d1"); // closed in between
        assert_eq!((kid.used, kid.stop("d1", 8, 5000)), (30, None));
        kid.spend(5030, "d1");
        assert_eq!(kid.stop("d1", 8, 5030), Some(Stop::Time));
        assert_eq!((kid.stop("d2", 8, 5030), kid.stop("d1", 23, 5030), kid.minutes_left("d2")), (None, Some(Stop::Hours), Some(1)));
        // Time added works at night too, and runs out.
        kid.give("d1", 5030, 600);
        assert_eq!((kid.stop("d1", 23, 5031), kid.minutes_left("d1")), (None, Some(10)));
        assert_eq!(kid.stop("d1", 23, 9000), Some(Stop::Hours));
        kid.free_today("d1");
        assert_eq!((kid.stop("d1", 23, 9000), kid.minutes_left("d1")), (None, None));
        kid.take_back();
        assert_eq!(kid.stop("d1", 8, 9000), Some(Stop::Time));
    }
}
