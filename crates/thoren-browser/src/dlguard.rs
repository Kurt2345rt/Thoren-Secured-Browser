//! Downloads a page starts by itself.
//!
//! A file you asked for starts a moment after you clicked, pressed a key, or typed an address. A
//! download that starts with none of these was not asked for: some sites push a file at you as the
//! page opens, or after a timer. Thoren stops it first and asks, with the file's address and the site
//! that sent it:
//! * Allow: this one file (and any file of that site for the next two minutes, so a retry works).
//! * Trust this site: its downloads are never questioned again. Settings lists these sites.
//! * Block, and "Don't ask again for this site" to keep refusing without a question.
//!
//! The browser learns of a click from a script of its own with a secret a page cannot read, so a page
//! cannot say that you clicked.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use thoren_core::fileio;

use crate::{guard, store, App, NavShared};

/// How long after a click or key press a download still counts as asked for.
const ASKED_FOR: Duration = Duration::from_secs(15);
/// How long "Allow" stays open for the site, so the same download can be tried again.
const ALLOW_FOR: Duration = Duration::from_secs(120);

/// Added to every page and frame. Reports a real click or key press, at most once a second.
pub fn script() -> String {
    r#"
(() => {
  const w = window.chrome && window.chrome.webview;
  if (!w) return;
  const send = w.postMessage.bind(w), token = '__THOREN_TOKEN__';
  let last = 0;
  const act = (e) => {
    if (!e.isTrusted) return;
    const now = Date.now();
    if (now - last < 1000) return;
    last = now;
    try { send(JSON.stringify({ cmd: 'gesture', t: token })); } catch (error) {}
  };
  for (const kind of ['pointerdown', 'keydown', 'touchstart']) addEventListener(kind, act, true);
})();
"#
    .replace("__THOREN_TOKEN__", guard::token())
}

/// What to do with a download.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    /// Ask first. The site it came from.
    Ask(String),
    /// You chose to block this site.
    Refuse(String),
}

/// The sites you trusted (true) or blocked (false).
pub type Sites = HashMap<String, bool>;

fn file() -> PathBuf {
    store::browser_dir().join("download_sites.json")
}

pub fn load() -> Sites {
    let Ok(raw) = std::fs::read_to_string(file()) else { return Sites::new() };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) else { return Sites::new() };
    map.into_iter().filter_map(|(k, v)| Some((k, v.as_bool()?))).collect()
}

fn save(sites: &Sites) {
    let _ = std::fs::create_dir_all(store::browser_dir());
    if let Ok(text) = serde_json::to_string_pretty(sites) {
        let _ = fileio::write_atomic(&file(), text.as_bytes());
    }
}

/// The decision, from what is known. `acted`: you clicked or typed in the tab a moment ago.
pub fn decide(ask: bool, site: &str, sites: &Sites, once: &HashMap<String, Instant>, acted: bool) -> Verdict {
    if !ask || site.is_empty() {
        return Verdict::Allow;
    }
    match sites.get(site) {
        Some(true) => return Verdict::Allow,
        // Blocking is for downloads you did not ask for: a file you click on still comes.
        Some(false) if !acted => return Verdict::Refuse(site.to_string()),
        Some(false) => return Verdict::Allow,
        None => {}
    }
    if acted || once.get(site).is_some_and(|t| t.elapsed() < ALLOW_FOR) {
        return Verdict::Allow;
    }
    Verdict::Ask(site.to_string())
}

impl NavShared {
    /// Called when the engine starts a download in tab `id` (a download of `url`).
    pub fn download_verdict(&self, id: u32, url: &str) -> Verdict {
        let page = self.tabs.source(id);
        let site = guard::site(if page.is_empty() { url } else { &page });
        let acted = self.tabs.acted_within(id, ASKED_FOR);
        decide(self.download_ask.load(std::sync::atomic::Ordering::Relaxed), &site, &self.download_sites.read().unwrap(), &self.download_once.lock().unwrap(), acted)
    }
}

/// A download waiting for your answer.
pub struct Held {
    pub tab: u32,
    pub url: String,
    pub site: String,
}

impl App {
    /// A download nobody asked for was stopped.
    pub(crate) fn download_held(&mut self, tab: u32, url: String, refused: bool) {
        let page = self.nav.tabs.source(tab);
        let site = guard::site(if page.is_empty() { &url } else { &page });
        let name = url.rsplit('/').next().unwrap_or("").split(['?', '#']).next().unwrap_or("");
        let name = if name.is_empty() { "a file".to_string() } else { format!("\"{}\"", name.chars().take(60).collect::<String>()) };
        if refused {
            // You chose to block this site. Said once, with a way back.
            self.dl_held = Some(Held { tab, url, site: site.clone() });
            self.ask_box("Download blocked", &format!("{site} tried to download {name}. You blocked downloads from this site."), &[("dl-allow", "Allow this time"), ("close", "OK")], None);
            return;
        }
        self.dl_held = Some(Held { tab, url, site: site.clone() });
        let text = format!("{site} started downloading {name} without you clicking anything. Only allow it if you were expecting a file.");
        self.ask_box("Allow this download?", &text, &[("dl-allow", "Allow"), ("dl-trust", "Trust this site"), ("dl-block", "Block")], Some("Don't ask again for this site"));
    }

    /// The answer to the question above. `again`: the box "Don't ask again for this site".
    pub(crate) fn download_answer(&mut self, answer: &str, again: bool) {
        let Some(held) = self.dl_held.take() else { return };
        self.hide_overlay(true);
        let mut sites = self.nav.download_sites.write().unwrap();
        match answer {
            "dl-trust" => {
                sites.insert(held.site.clone(), true);
                save(&sites);
            }
            "dl-allow" => {
                if again {
                    sites.insert(held.site.clone(), true);
                    save(&sites);
                }
            }
            _ => {
                if again {
                    sites.insert(held.site.clone(), false);
                    save(&sites);
                }
            }
        }
        drop(sites);
        if answer != "dl-block" {
            self.nav.download_once.lock().unwrap().insert(held.site.clone(), Instant::now());
            // Tried again from inside the tab: a download starts, a page would only open in a hidden frame.
            let script = format!(
                "(()=>{{const f=document.createElement('iframe');f.style.display='none';f.src={};document.body&&document.body.appendChild(f);setTimeout(()=>f.remove(),120000)}})()",
                json!(held.url)
            );
            if store::is_web_url(&held.url) {
                self.tab_script(held.tab, &script);
            }
        }
        self.push_state();
    }

    /// Settings: forget one site, or all of them.
    pub(crate) fn download_sites_command(&mut self, cmd: &str, v: &Value) {
        let mut sites = self.nav.download_sites.write().unwrap();
        match cmd {
            "dl-forget" => {
                if let Some(site) = v.get("site").and_then(Value::as_str) {
                    sites.remove(site);
                }
            }
            "dl-forget-all" => sites.clear(),
            _ => {}
        }
        save(&sites);
        drop(sites);
        self.last_state.clear();
        self.push_state();
    }

    /// The remembered sites, for the settings page.
    pub(crate) fn download_sites_json(&self) -> Value {
        let sites = self.nav.download_sites.read().unwrap();
        let mut list: Vec<(&String, &bool)> = sites.iter().collect();
        list.sort();
        Value::Array(list.into_iter().map(|(s, t)| json!({"site": s, "trusted": t})).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> HashMap<String, Instant> {
        HashMap::new()
    }

    #[test]
    fn a_download_after_a_click_is_let_through() {
        assert_eq!(decide(true, "files.test", &Sites::new(), &none(), true), Verdict::Allow);
    }

    #[test]
    fn a_download_nobody_asked_for_is_questioned() {
        assert_eq!(decide(true, "files.test", &Sites::new(), &none(), false), Verdict::Ask("files.test".into()));
    }

    #[test]
    fn turning_the_question_off_lets_everything_through() {
        assert_eq!(decide(false, "files.test", &Sites::new(), &none(), false), Verdict::Allow);
    }

    #[test]
    fn a_trusted_site_is_not_questioned_and_a_blocked_one_is_refused() {
        let mut sites = Sites::new();
        sites.insert("good.test".into(), true);
        sites.insert("bad.test".into(), false);
        assert_eq!(decide(true, "good.test", &sites, &none(), false), Verdict::Allow);
        assert_eq!(decide(true, "bad.test", &sites, &none(), false), Verdict::Refuse("bad.test".into()));
        // A file you clicked on still comes from a blocked site.
        assert_eq!(decide(true, "bad.test", &sites, &none(), true), Verdict::Allow);
        assert_eq!(decide(true, "other.test", &sites, &none(), false), Verdict::Ask("other.test".into()));
    }

    #[test]
    fn allow_this_time_covers_a_retry_for_a_little_while() {
        let mut once = none();
        once.insert("files.test".into(), Instant::now());
        assert_eq!(decide(true, "files.test", &Sites::new(), &once, false), Verdict::Allow);
        assert_eq!(decide(true, "elsewhere.test", &Sites::new(), &once, false), Verdict::Ask("elsewhere.test".into()));
    }
}
