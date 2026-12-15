//! Extra protections. Each has its own switch; the ones that send anything off this PC are off until
//! you turn them on.
//! * Password leak check: only the first five characters of a password's SHA-1 are sent.
//! * New website warning: the site's name is looked up in the public registry (rdap.org).
//! * Secure DNS: site names are looked up over an encrypted connection.
//! * Notification trick blocker and permission check-up: all on this PC.

use std::path::Path;

use serde_json::{json, Value};
use thoren_core::web;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, GetNonDefaultPermissionSettingsCompletedHandler, SetPermissionStateCompletedHandler};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCryptHash, BCRYPT_SHA1_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

use crate::{pages, store, App, Ev, Mode};

/// A site registered fewer days ago than this is called new.
pub const NEW_DAYS: i64 = 30;

/// Stops the "press Allow to continue" trick: a page may only ask to send notifications after you
/// clicked something, and never while its own words tell you to press Allow to get on.
pub const NOTIFY_SCRIPT: &str = r#"
(() => {
  const N = window.Notification;
  if (!N || !N.requestPermission) return;
  const real = N.requestPermission.bind(N);
  const top = window === window.top;
  const w = window.chrome && window.chrome.webview, send = w && w.postMessage.bind(w);
  const TRICK = /(click|press|tap|hit|select)\s+(on\s+)?(the\s+)?["'“”«»]?allow["'“”«»]?\s+(button\s+)?(to|if|and)\b/i;
  const trick = () => TRICK.test(((document.body && document.body.innerText) || '').slice(0, 20000));
  let told = false;
  const tell = () => { if (!told && top && send) { told = true; try { send(JSON.stringify({ cmd: 'notify-blocked' })); } catch (e) {} } };
  N.requestPermission = function requestPermission(done) {
    const bad = trick();
    if (bad || (navigator.userActivation && !navigator.userActivation.isActive)) {
      if (bad) tell();
      const answer = bad ? 'denied' : 'default';
      if (typeof done === 'function') done(answer);
      return Promise.resolve(answer);
    }
    return real(done);
  };
  if (top) addEventListener('load', () => setTimeout(() => { if (N.permission !== 'granted' && trick()) tell(); }, 1500));
})();
"#;

/// The SHA-1 of a password, in capital hex: what the leak list is sorted by.
fn sha1_hex(text: &str) -> Option<String> {
    let mut out = [0u8; 20];
    unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, text.as_bytes(), &mut out).ok().ok()? };
    Some(out.iter().map(|b| format!("{b:02X}")).collect())
}

/// How often the list says this hash ending was seen in leaks.
fn seen_in(body: &str, suffix: &str) -> u64 {
    body.lines()
        .filter_map(|l| l.trim().split_once(':'))
        .find(|(s, _)| s.eq_ignore_ascii_case(suffix))
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(0)
}

/// Asks the public leak list about one password. Only five characters of its hash leave this PC.
pub fn leaked(password: &str) -> Result<u64, String> {
    let hash = sha1_hex(password).ok_or("This PC could not work out the check.")?;
    let (head, tail) = hash.split_at(5);
    let body = thoren_core::updater::download(&format!("https://api.pwnedpasswords.com/range/{head}"))?;
    Ok(seen_in(&String::from_utf8_lossy(&body), tail))
}

/// A new password: 18 characters with at least one of every kind, from Windows' own random numbers.
pub fn strong_password() -> Option<String> {
    const SETS: [&[u8]; 4] = [b"abcdefghijkmnpqrstuvwxyz", b"ABCDEFGHJKLMNPQRSTUVWXYZ", b"23456789", b"!#$%*+-=?@_"];
    let all: Vec<u8> = SETS.concat();
    let limit = 256 - 256 % all.len();
    for _ in 0..50 {
        let mut bytes = [0u8; 96];
        unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok()? };
        let made: Vec<u8> = bytes.iter().filter(|b| (**b as usize) < limit).map(|b| all[*b as usize % all.len()]).take(18).collect();
        if made.len() == 18 && SETS.iter().all(|set| made.iter().any(|c| set.contains(c))) {
            return String::from_utf8(made).ok();
        }
    }
    None
}

/// Days since a domain was registered, from the registry's answer.
fn age_days(body: &[u8], today: chrono::NaiveDate) -> Option<i64> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let date = v["events"].as_array()?.iter().find(|e| e["eventAction"] == "registration")?["eventDate"].as_str()?;
    let day = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    Some((today - day).num_days()).filter(|d| *d >= 0)
}

fn look_up_age(domain: &str) -> Option<i64> {
    let body = thoren_core::updater::download(&format!("https://rdap.org/domain/{domain}")).ok()?;
    age_days(&body, chrono::Local::now().date_naive())
}

/// The domain worth looking up: a public name, never a number or a name inside your home.
fn public_domain(url: &str) -> Option<String> {
    if pages::is_internal(url) || !store::is_web_url(url) {
        return None;
    }
    let host = crate::shields::host_of(url);
    if host.parse::<std::net::IpAddr>().is_ok() || thoren_core::webcheck::is_local_host(&host) {
        return None;
    }
    let domain = web::registrable(&host);
    (domain.contains('.') && domain.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')).then_some(domain)
}

/// 0 green, 1 yellow, 2 red.
pub fn score(verdict: u8, secure: bool, age: Option<i64>) -> u8 {
    if verdict >= 2 {
        2
    } else if verdict == 1 || !secure || age.is_some_and(|d| d < NEW_DAYS) {
        1
    } else {
        0
    }
}

/// The address Chromium sends lookups to, for each choice.
fn dns_template(choice: &str) -> Option<&'static str> {
    match choice {
        "quad9" => Some("https://dns.quad9.net/dns-query"),
        "cloudflare" => Some("https://security.cloudflare-dns.com/dns-query"),
        // Kids profiles: no adult sites, and safe search on Google, Bing and YouTube.
        "family" => Some("https://doh.cleanbrowsing.org/doh/family-filter/"),
        _ => None,
    }
}

/// The engine reads this from its own file when it starts, so it is written before that.
pub fn set_secure_dns(profile: &Path, choice: &str) {
    let dir = profile.join("EBWebView");
    let file = dir.join("Local State");
    let old = std::fs::read(&file).ok();
    let mut state: Value = match &old {
        Some(b) => match serde_json::from_slice(b) {
            Ok(v) => v,
            Err(_) => return, // never write over a file we cannot read
        },
        None => json!({}),
    };
    let Some(map) = state.as_object_mut() else { return };
    match dns_template(choice) {
        Some(t) => {
            map.insert("dns_over_https".into(), json!({"mode": "secure", "templates": t}));
        }
        None => {
            if map.remove("dns_over_https").is_none() {
                return;
            }
        }
    }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(file, state.to_string());
}

fn permission_name(kind: i32) -> &'static str {
    match COREWEBVIEW2_PERMISSION_KIND(kind) {
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "Microphone",
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "Camera",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "Location",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "Notifications",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "Read what you copied",
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "Several downloads",
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "Change files",
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => "Play by itself",
        _ => "Something else",
    }
}

fn profile(core: &ICoreWebView2) -> Option<ICoreWebView2Profile4> {
    unsafe { core.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast().ok() }
}

/// What each site has been allowed or refused, handed to the settings tab that asked.
fn list_permissions(core: &ICoreWebView2, tab: u32, proxy: tao::event_loop::EventLoopProxy<Ev>) {
    let Some(profile) = profile(core) else {
        let _ = proxy.send_event(Ev::Permissions(tab, json!({"error": "This PC's web engine is too old for the check-up."})));
        return;
    };
    let done = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |result, found| {
        result?;
        let Some(found) = found else { return Ok(()) };
        let mut out = Vec::new();
        unsafe {
            let mut count = 0u32;
            found.Count(&mut count)?;
            for i in 0..count {
                let p = found.GetValueAtIndex(i)?;
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
                let mut origin = PWSTR::null();
                p.PermissionKind(&mut kind)?;
                p.PermissionState(&mut state)?;
                p.PermissionOrigin(&mut origin)?;
                let origin = take_pwstr(origin);
                if origin.starts_with("https://thoren.") || state == COREWEBVIEW2_PERMISSION_STATE_DEFAULT {
                    continue;
                }
                out.push(json!({"origin": origin, "kind": kind.0, "name": permission_name(kind.0), "allowed": state == COREWEBVIEW2_PERMISSION_STATE_ALLOW}));
            }
        }
        let _ = proxy.send_event(Ev::Permissions(tab, json!({"list": out})));
        Ok(())
    }));
    unsafe {
        let _ = profile.GetNonDefaultPermissionSettings(&done);
    }
}

impl App {
    /// The "Site permissions" list on the settings page, and its Remove buttons.
    pub(crate) fn permission_command(&mut self, tab: u32, cmd: &str, v: &Value) {
        let Some(core) = self.tab_index(tab).and_then(|i| self.tabs[i].view.webview()) else { return };
        let proxy = self.proxy.clone();
        if cmd == "perm-list" {
            list_permissions(&core, tab, proxy);
            return;
        }
        let (Some(origin), Some(kind), Some(profile)) = (v["origin"].as_str(), v["kind"].as_i64(), profile(&core)) else { return };
        let again = core.clone();
        let done = SetPermissionStateCompletedHandler::create(Box::new(move |_| {
            list_permissions(&again, tab, proxy.clone());
            Ok(())
        }));
        let origin = HSTRING::from(origin);
        unsafe {
            let _ = profile.SetPermissionState(COREWEBVIEW2_PERMISSION_KIND(kind as i32), PCWSTR(origin.as_ptr()), COREWEBVIEW2_PERMISSION_STATE_DEFAULT, &done);
        }
    }

    /// A page finished loading: when the switch is on, ask how old its address is (once a day is
    /// plenty; here once per run), and speak up if it is new.
    pub(crate) fn new_site_check(&mut self, tab: u32) {
        if !self.settings.b("new_site_warn") {
            return;
        }
        let Some(i) = self.tab_index(tab) else { return };
        if self.tabs[i].private {
            return;
        }
        let Some(domain) = public_domain(&self.tabs[i].url) else { return };
        if self.domain_ages.contains_key(&domain) {
            self.new_site_warning(tab);
            return;
        }
        self.domain_ages.insert(domain.clone(), (None, false));
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let age = look_up_age(&domain);
            let _ = proxy.send_event(Ev::DomainAge(domain, age));
        });
    }

    pub(crate) fn domain_age_arrived(&mut self, domain: String, age: Option<i64>) {
        self.domain_ages.insert(domain, (age, false));
        self.last_state.clear();
        self.push_state();
        self.new_site_warning(self.active);
    }

    /// How old the address of this page is, when it has been looked up.
    pub(crate) fn age_of(&self, url: &str) -> Option<i64> {
        self.domain_ages.get(&public_domain(url)?).and_then(|a| a.0)
    }

    fn new_site_warning(&mut self, tab: u32) {
        if tab != self.active || self.mode != Mode::None {
            return;
        }
        let Some(domain) = self.tab_index(tab).and_then(|i| public_domain(&self.tabs[i].url)) else { return };
        let Some((Some(days), warned)) = self.domain_ages.get_mut(&domain) else { return };
        if *days >= NEW_DAYS || *warned {
            return;
        }
        *warned = true;
        let when = match *days {
            0 => "today".to_string(),
            1 => "yesterday".to_string(),
            n => format!("{n} days ago"),
        };
        let text = format!("{domain} was registered {when}. Scam sites are often this new. Be careful with passwords and money.");
        self.ask_bar("New website", &text, &[("close", "OK")]);
    }

    /// The notification trick was stopped: say so, once per site.
    pub(crate) fn notify_blocked(&mut self, tab: u32) {
        if tab != self.active || self.mode != Mode::None || !self.settings.b("notify_guard") {
            return;
        }
        let Some(host) = self.tab_index(tab).map(|i| crate::shields::host_of(&self.tabs[i].url)) else { return };
        if !self.notify_told.insert(host.clone()) {
            return;
        }
        let text = format!("{host} asks you to press Allow to continue. That is a common trick to fill your screen with spam. You do not need to press it.");
        self.ask_bar("Notification trick stopped", &text, &[("close", "OK")]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leak_lists_are_read_by_the_end_of_the_hash() {
        assert_eq!(sha1_hex("password").as_deref(), Some("5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8"));
        let body = "0018A45C4D1DEF81644B54AB7F969B88D65:3\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:9545824\r\n";
        assert_eq!(seen_in(body, "1E4C9B93F3F0682250B6CF8331B7EE68FD8"), 9545824);
        assert_eq!(seen_in(body, "FFFF"), 0);
    }

    #[test]
    fn new_passwords_have_every_kind_and_differ() {
        let (a, b) = (strong_password().unwrap(), strong_password().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 18);
        assert!(a.chars().any(|c| c.is_ascii_lowercase()) && a.chars().any(|c| c.is_ascii_uppercase()) && a.chars().any(|c| c.is_ascii_digit()) && a.chars().any(|c| c.is_ascii_punctuation()));
    }

    #[test]
    fn a_domains_age_comes_from_its_registration() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let body = br#"{"events":[{"eventAction":"expiration","eventDate":"2030-01-01T00:00:00Z"},{"eventAction":"registration","eventDate":"2026-12-10T08:00:00Z"}]}"#;
        assert_eq!(age_days(body, today), Some(4));
        assert_eq!(age_days(b"{}", today), None);
        assert_eq!(public_domain("https://login.example.co.uk/x").as_deref(), Some("example.co.uk"));
        for none in ["http://192.168.1.1/", "http://localhost:80/", "https://thoren.newtab/"] {
            assert_eq!(public_domain(none), None, "{none}");
        }
    }

    #[test]
    fn the_score_is_green_yellow_or_red() {
        assert_eq!(score(0, true, None), 0);
        assert_eq!(score(0, false, None), 1);
        assert_eq!(score(0, true, Some(2)), 1);
        assert_eq!(score(1, true, None), 1);
        assert_eq!(score(2, true, Some(900)), 2);
    }

    #[test]
    fn secure_dns_is_added_and_taken_out_again() {
        let dir = std::env::temp_dir().join(format!("thoren-dns-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("EBWebView")).unwrap();
        let file = dir.join("EBWebView").join("Local State");
        std::fs::write(&file, r#"{"kept":1}"#).unwrap();
        set_secure_dns(&dir, "quad9");
        let v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(v["kept"], 1);
        assert_eq!(v["dns_over_https"]["mode"], "secure");
        set_secure_dns(&dir, "off");
        let v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert!(v.get("dns_over_https").is_none());
        assert_eq!(v["kept"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
