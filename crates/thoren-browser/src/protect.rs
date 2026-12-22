//! The Security Center: what is not covered elsewhere. Scareware pages are recognised as they load,
//! a site can be reported, the certificate of the page in front can be shown in Windows' own viewer,
//! sites you allowed can be taken back, and what Thoren stopped is listed. All of it runs on this PC
//! and costs nothing; nothing is sent anywhere unless you report a site yourself.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use thoren_core::web;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::HSTRING;

use crate::{shields, store, App};

/// Looks for the words scare pages use, and asks only when they are there.
pub const SCRIPT: &str = r#"
(() => {
  if (!location.protocol.startsWith('http')) return;
  const ALARM = /(your (computer|pc|device|system|windows) (is|has been|may be) (infected|blocked|locked|compromised|at risk)|virus(es)? (has been |have been )?(detected|found) (on|in) your|windows defender (security )?(alert|warning)|do not (close|shut ?down|restart) (this|your)|(call|contact) (microsoft|windows|apple) (support|technician)|trojan (spyware )?alert|\d+ viruses)/i;
  let asked = 0;
  const look = () => {
    if (asked > 2 || !document.body) return;
    const text = (document.title + '\n' + document.body.innerText).slice(0, 7000);
    if (!ALARM.test(text)) return;
    asked++;
    try { window.ipc.postMessage(JSON.stringify({ cmd: 'scare-check', text })); } catch (e) {}
  };
  addEventListener('DOMContentLoaded', () => { look(); setTimeout(look, 2500); setTimeout(look, 7000); });
  addEventListener('fullscreenchange', look);
})();
"#;

const ALARMS: &[&str] = &[
    "is infected", "has been infected", "has been blocked", "has been locked", "has been compromised", "is at risk", "virus detected", "virus has been detected", "viruses detected", "viruses found", "virus found",
    "windows defender alert", "windows defender security warning", "windows defender warning", "trojan spyware alert", "trojan alert", "may be infected",
];

/// Something the page wants done about it: ringing a number, or fetching a "cleaner".
const ACTIONS: &[&str] = &[
    "call microsoft", "call windows", "call apple", "call support", "call now", "call immediately", "call us", "toll free", "toll-free", "contact microsoft", "contact support", "helpline",
    "download now", "install now", "remove virus now", "clean now", "scan now", "do not close", "do not shut", "do not restart",
];

fn phone_number(text: &str) -> bool {
    let mut digits = 0;
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits >= 9 {
                return true;
            }
        } else if !matches!(c, ' ' | '-' | '(' | ')' | '+' | '.') {
            digits = 0;
        }
    }
    false
}

/// Why a page looks like scareware, or None. It takes both a scare and something to do about it,
/// on a short page: an article about these scams is long, and a scare page is not.
pub fn scareware(host: &str, text: &str) -> Option<&'static str> {
    const TALKS_ABOUT_IT: &[&str] = &["google.com", "bing.com", "duckduckgo.com", "youtube.com", "microsoft.com", "apple.com", "wikipedia.org", "reddit.com", "facebook.com", "github.com", "startpage.com", "brave.com"];
    if TALKS_ABOUT_IT.iter().any(|s| web::is_within(host, s)) || text.chars().count() > 4000 {
        return None;
    }
    let low = text.to_lowercase();
    if !ALARMS.iter().any(|a| low.contains(a)) {
        return None;
    }
    if ACTIONS.iter().any(|a| low.contains(a)) && phone_number(&low) {
        return Some("It shows a fake virus warning and asks you to call a phone number. That is a tech support scam: do not call, and do not install anything it offers.");
    }
    let hold = ["do not close", "do not shut", "do not restart"].iter().any(|a| low.contains(a));
    let fetch = ["download now", "install now", "remove virus now", "clean now"].iter().any(|a| low.contains(a));
    (hold || fetch).then_some("It shows a fake virus warning to frighten you into installing something or staying on the page. Websites cannot scan your PC. Close it.")
}

/// Microsoft's own free form for reporting a dangerous site. Only the address you send is sent.
pub fn report_address(url: &str) -> String {
    format!("https://safebrowsing.google.com/safebrowsing/report_phish/?url={}", url::form_urlencoded::byte_serialize(url.as_bytes()).collect::<String>())
}

/// The engine sends the certificate as base64. None when it is not that.
fn unbase64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut have) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    (!out.is_empty()).then_some(out)
}

// ---------------------------------------------------------------- what was stopped

fn log_file() -> std::path::PathBuf {
    store::browser_dir().join("security-log.json")
}

pub fn activity() -> Vec<Value> {
    std::fs::read(log_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Notes something Thoren stopped: when, what, and the site. Never the full address.
pub fn note(what: &str, site: &str) {
    let mut all = activity();
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    all.insert(0, json!({"at": at, "what": what, "site": site}));
    all.truncate(100);
    let _ = std::fs::create_dir_all(store::browser_dir());
    let _ = thoren_core::fileio::write_atomic(&log_file(), Value::Array(all).to_string().as_bytes());
}

pub fn clear_activity() {
    let _ = std::fs::remove_file(log_file());
}

impl App {
    /// A page showed the words scare pages use. Decided here, not by the page.
    pub(crate) fn scare_check(&mut self, id: u32, page: &str, text: &str) {
        let host = shields::host_of(page);
        if !self.settings.b("scare_guard") || host.is_empty() || self.nav.allowed.read().unwrap().iter().any(|a| web::is_within(&host, a)) {
            return;
        }
        let Some(why) = scareware(&host, text) else { return };
        let Some(i) = self.tab_index(id) else { return };
        if !self.tabs[i].private {
            note("Fake virus warning blocked", &host);
        }
        self.load_in(id, &crate::pages::warning_url(page, why, 2));
    }

    /// What the Security Center page shows.
    pub(crate) fn protection_json(&self) -> Value {
        let secure: Vec<Value> = self.tabs.iter().filter(|t| !t.private && t.url.starts_with("https://") && !crate::pages::is_internal(&t.url)).map(|t| json!({"id": t.id, "site": shields::host_of(&t.url)})).collect();
        json!({"allowed": self.allowed_sites(), "activity": activity(), "secureTabs": secure, "mainBrowser": crate::mainbrowser::is_main(), "level": crate::levels::current(&self.settings)})
    }

    /// Every site you let through, by what you let it do.
    pub(crate) fn allowed_sites(&self) -> Vec<Value> {
        let mut all = Vec::new();
        let mut add = |kind: &str, label: &str, host: &str| all.push(json!({"kind": kind, "label": label, "host": host}));
        for h in self.nav.allowed.read().unwrap().iter() {
            add("warning", "Opened after a warning, until you close Thoren", h);
        }
        for h in self.nav.http_ok.read().unwrap().iter() {
            add("http", "Opened without encryption, until you close Thoren", h);
        }
        for h in store::tunnels() {
            add("tunnel", "Tunnel address you trust", &h);
        }
        for h in &self.settings.shields_off {
            add("shields", "Shields turned off", h);
        }
        for h in &self.settings.ads_ok {
            add("ads", "Ads allowed", h);
        }
        for h in &self.settings.redirect_allow {
            add("redirect", "Redirects allowed", h);
        }
        all
    }

    /// Takes one permission back, or all of them when `kind` is empty.
    pub(crate) fn allow_remove(&mut self, kind: &str, host: &str) {
        let every = kind.is_empty();
        let is = |k: &str| every || kind == k;
        let gone = |h: &str| every || h == host;
        if is("warning") {
            self.nav.allowed.write().unwrap().retain(|h| !gone(h));
        }
        if is("http") {
            self.nav.http_ok.write().unwrap().retain(|h| !gone(h));
        }
        if is("tunnel") {
            store::forget_tunnels(if every { None } else { Some(host) });
        }
        if is("shields") {
            self.settings.shields_off.retain(|h| !gone(h));
        }
        if is("ads") {
            self.settings.ads_ok.retain(|h| !gone(h));
        }
        if is("redirect") {
            self.settings.redirect_allow.retain(|h| !gone(h));
        }
        self.apply_settings();
        self.push_state();
    }

    /// The certificate of a tab's site, shown in Windows' own certificate window.
    pub(crate) fn show_certificate(&mut self, id: u32) {
        let Some(i) = self.tab_index(id) else { return };
        let Ok(address) = url::Url::parse(&self.tabs[i].url) else { return };
        if address.scheme() != "https" {
            return self.ask_bar("No certificate", "This page is not on an encrypted connection, so it has no certificate.", &[("close", "OK")]);
        }
        let Some(core) = self.tabs[i].view.webview() else { return self.no_certificate() };
        let origin = address.origin().ascii_serialization();
        let proxy = self.proxy.clone();
        // The engine only keeps a site's certificate while it is watching the traffic. So it is asked
        // to watch, one small file of the site is asked for again, and then it has the certificate.
        let (c1, c2, c3) = (core.clone(), core.clone(), core.clone());
        devtools(&core, "Network.enable", json!({}), move |_| {
            devtools(&c1, "Runtime.evaluate", json!({"expression": ASK_AGAIN, "awaitPromise": true}), move |_| {
                devtools(&c2, "Network.getCertificate", json!({ "origin": origin }), move |answer| {
                    devtools(&c3, "Network.disable", json!({}), |_| {});
                    let first = serde_json::from_str::<Value>(&answer).ok().and_then(|v| v["tableNames"][0].as_str().map(str::to_string));
                    let file = std::env::temp_dir().join("thoren-site-certificate.cer");
                    let written = first.and_then(|c| unbase64(&c)).is_some_and(|der| std::fs::write(&file, der).is_ok());
                    if written {
                        // Windows' viewer: it shows who it was issued to, by whom, and until when.
                        let _ = std::process::Command::new("rundll32.exe").arg("cryptext.dll,CryptExtOpenCER").arg(&file).spawn();
                    } else {
                        let _ = proxy.send_event(crate::Ev::NoCertificate);
                    }
                });
            });
        });
    }

    pub(crate) fn no_certificate(&mut self) {
        self.ask_bar("Could not get the certificate", "Reload that page, then press View certificate again.", &[("close", "OK")]);
    }
}

/// Asks the site for one small file, past the cache. A page's own rules may forbid one way of
/// asking, so a picture is tried as well. Never waits longer than a few seconds.
const ASK_AGAIN: &str = "Promise.race([fetch(location.origin + '/favicon.ico', {cache: 'reload'}).catch(() => new Promise((done) => { const i = new Image(); i.onload = i.onerror = done; i.src = location.origin + '/favicon.ico?thoren=' + Date.now(); })), new Promise((done) => setTimeout(done, 4000))]).then(() => 1)";

/// One command to the engine's developer protocol, and what to do with its answer.
fn devtools(core: &ICoreWebView2, method: &str, args: Value, then: impl FnOnce(String) + 'static) {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer: String| {
        then(answer);
        Ok(())
    }));
    unsafe {
        let _ = core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(args.to_string()), &done);
    }
}

/// Windows' list of the certificates this PC trusts. It asks for permission first, so it is opened
/// the way Explorer opens it: starting it directly fails without a word on an administrator account.
pub fn open_certificate_manager() {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let windows = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let file = HSTRING::from(windows.join("System32\\certmgr.msc").as_os_str());
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scare_pages_are_caught_and_articles_are_not() {
        let call = "Windows Defender Alert\nYour computer is infected. Do not close this window. Call Microsoft support now: +1 (888) 555-0142";
        assert!(scareware("alert-helpdesk.example", call).is_some());
        assert!(scareware("free-clean.example", "WARNING! 5 viruses detected on your phone. Virus found. Download now to remove them.").is_some());
        assert!(scareware("google.com", call).is_none());
        assert!(scareware("news.example", &format!("{call} {}", "Police warn about this scam. ".repeat(200))).is_none());
        assert!(scareware("antivirus.example", "Our product tells you if your computer is infected.").is_none());
        assert!(scareware("shop.example", "Call now: 0917 555 0142. Free delivery.").is_none());
    }

    #[test]
    fn certificates_are_read_from_base64() {
        assert_eq!(unbase64("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(unbase64("not base64!"), None);
    }

    #[test]
    fn a_report_carries_only_the_address() {
        assert_eq!(report_address("https://bad.example/a?b=1"), "https://safebrowsing.google.com/safebrowsing/report_phish/?url=https%3A%2F%2Fbad.example%2Fa%3Fb%3D1");
    }
}
