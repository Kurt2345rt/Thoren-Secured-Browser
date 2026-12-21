//! Page translation that does not go through Google.
//!
//! The page's own words are collected in the page, the words you can see first, and sent in
//! small pieces to MyMemory, a free translation service that needs no account. They are put
//! back as they arrive, so the page fills in from the top. Only words leave the browser, never
//! the page's address, cookies or forms. The free service has a daily limit, so a page is
//! cut at about 4,000 letters, and when the limit is used up the page says so. A selected
//! piece of text is translated on Bing Translator, which is Microsoft's.

use std::time::Duration;

use serde_json::{json, Value};

use crate::{pagemenu, Ev, App};

/// How many letters one page may send.
const BUDGET: usize = 4000;
/// Longest piece sent in one request (the service takes 500).
const PIECE: usize = 450;

/// Runs in the page. `__TO__` and `__NAME__` are filled in.
pub const PAGE_JS: &str = r#"
(() => {
  if (window.__thorenTr && window.__thorenTr.busy) return;
  const old = document.getElementById('__thoren_tr'); if (old) old.remove();
  const skip = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'CODE', 'PRE', 'TEXTAREA', 'SVG', 'TEMPLATE', 'IFRAME', 'KBD', 'SAMP']);
  const nodes = [];
  const w = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT, {
    acceptNode(n) {
      const t = n.nodeValue; if (!t || t.trim().length < 2 || !/\p{L}/u.test(t)) return NodeFilter.FILTER_REJECT;
      for (let p = n.parentElement; p; p = p.parentElement) {
        if (skip.has(p.tagName.toUpperCase()) || p.isContentEditable || p.getAttribute('translate') === 'no' || p.classList.contains('notranslate') || p.id === '__thoren_tr') return NodeFilter.FILTER_REJECT;
      }
      const el = n.parentElement; if (!el || !(el.offsetWidth || el.offsetHeight || el.getClientRects().length)) return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  for (let n = w.nextNode(); n; n = w.nextNode()) { const r = n.parentElement.getBoundingClientRect(); nodes.push({ n, y: r.top + scrollY, was: n.nodeValue }); }
  // What is on screen goes first, then what is below it.
  const at = scrollY;
  nodes.sort((a, b) => { const da = a.y < at ? (at - a.y) * 4 + 1e6 : a.y - at, db = b.y < at ? (at - b.y) * 4 + 1e6 : b.y - at; return da - db; });
  const pill = document.createElement('div');
  pill.id = '__thoren_tr';
  pill.style.cssText = 'position:fixed;z-index:2147483647;right:16px;bottom:16px;display:flex;gap:10px;align-items:center;padding:9px 14px;border-radius:20px;background:#151a2c;color:#fff;font:600 13px Segoe UI,sans-serif;box-shadow:0 6px 24px #0008';
  const say = (t, button) => { pill.textContent = t + ' '; if (button) { const b = document.createElement('button'); b.textContent = button; b.style.cssText = 'all:unset;cursor:pointer;color:#22c5eb;font:600 13px Segoe UI,sans-serif'; b.onclick = () => { for (const x of nodes) if (x.n.isConnected) x.n.nodeValue = x.was; pill.remove(); window.__thorenTr = null; }; pill.appendChild(b); } };
  say('Translating to __NAME__…');
  document.documentElement.appendChild(pill);
  document.documentElement.lang = '__TO__';
  const items = nodes.map((x) => x.was.trim());
  window.__thorenTr = {
    busy: true,
    put(list) { for (const [i, t] of list) { const x = nodes[i]; if (x && x.n.isConnected) x.n.nodeValue = x.was.replace(x.was.trim(), t); } },
    end(msg) { this.busy = false; say(msg, 'Show original'); },
  };
  const from = (document.documentElement.getAttribute('data-thoren-lang') || '').toLowerCase();
  window.chrome.webview.postMessage(JSON.stringify({ cmd: 'tr-go', texts: items, to: '__TO__' }));
})();
"#;

/// What the page is told when it is done.
fn finish_js(message: &str) -> String {
    format!("window.__thorenTr && __thorenTr.end({})", Value::String(message.to_string()))
}

/// One piece of text through MyMemory. `from` is "Autodetect" when not known.
pub fn translate_one(agent: &ureq::Agent, text: &str, from: &str, to: &str) -> Result<String, String> {
    let url = format!(
        "https://api.mymemory.translated.net/get?q={}&langpair={}|{}",
        url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>(),
        from,
        to
    );
    let body = agent.get(&url).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    parse_reply(&body)
}

/// The answer of the service: the translated text, or why there is none.
pub fn parse_reply(body: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let status = v.get("responseStatus").and_then(|s| s.as_i64().or_else(|| s.as_str().and_then(|t| t.parse().ok()))).unwrap_or(200);
    let text = v.pointer("/responseData/translatedText").and_then(Value::as_str).unwrap_or("");
    if status == 429 || v.get("quotaFinished").and_then(Value::as_bool).unwrap_or(false) || text.contains("MYMEMORY WARNING") {
        return Err("limit".into());
    }
    if status != 200 || text.is_empty() {
        return Err(format!("service answered {status}"));
    }
    Ok(text.to_string())
}

/// The language code MyMemory wants.
pub fn service_code(code: &str) -> &str {
    match code {
        "zh" => "zh-CN",
        "tl" => "fil",
        other => other,
    }
}

/// Cuts a long piece at a space so each request stays small.
pub fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while rest.chars().count() > PIECE {
        let cut: usize = rest.char_indices().nth(PIECE).map_or(rest.len(), |(i, _)| i);
        let at = rest[..cut].rfind([' ', '.', ',']).filter(|i| *i > cut / 2).unwrap_or(cut);
        let (a, b) = rest.split_at(at.max(1));
        out.push(a.trim().to_string());
        rest = b.trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

impl App {
    /// The page is turned into the chosen language, in place.
    pub(crate) fn translate_here(&mut self, tab: u32, to: &str) {
        // The text would go to a translation service from this PC, outside Tor.
        if crate::tor::is_window() || !self.settings.ai_may("translate") {
            return;
        }
        let name = pagemenu::language_name_of(to).unwrap_or("English");
        let js = PAGE_JS.replace("__TO__", to).replace("__NAME__", name);
        self.tab_script(tab, &js);
    }

    /// The page sent its words (`tr-go`). Worked on away from the window.
    pub(crate) fn translate_words(&mut self, tab: u32, v: &Value) {
        if !self.settings.ai_may("translate") {
            return;
        }
        let to = v.get("to").and_then(Value::as_str).unwrap_or("en").to_string();
        let Some(list) = v.get("texts").and_then(Value::as_array) else { return };
        let mut texts: Vec<(usize, String)> = Vec::new();
        let mut used = 0usize;
        for (i, t) in list.iter().enumerate() {
            let Some(t) = t.as_str() else { continue };
            let n = t.chars().count();
            if used + n > BUDGET {
                continue;
            }
            used += n;
            texts.push((i, t.to_string()));
        }
        if cfg!(debug_assertions) {
            eprintln!("translate: {} pieces of text, {used} letters", texts.len());
        }
        let (proxy, from) = (self.proxy.clone(), self.translate_from.clone());
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent("ThorenBrowser").build();
            let (from, to) = (if from.is_empty() { "Autodetect".to_string() } else { service_code(&from).to_string() }, service_code(&to).to_string());
            let queue = std::sync::Arc::new(std::sync::Mutex::new(texts.into_iter().collect::<std::collections::VecDeque<_>>()));
            let limit = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let failed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let done = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let mut workers = Vec::new();
            for _ in 0..4 {
                let (queue, limit, failed, done, agent, proxy) = (queue.clone(), limit.clone(), failed.clone(), done.clone(), agent.clone(), proxy.clone());
                let (from, to) = (from.clone(), to.clone());
                workers.push(std::thread::spawn(move || {
                    loop {
                        if limit.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        let Some((i, text)) = queue.lock().unwrap().pop_front() else { return };
                        let mut put = Vec::new();
                        let mut pieces_out = Vec::new();
                        let mut bad = false;
                        for p in pieces(&text) {
                            match translate_one(&agent, &p, &from, &to) {
                                Ok(t) => pieces_out.push(t),
                                Err(e) if e == "limit" => {
                                    limit.store(true, std::sync::atomic::Ordering::Relaxed);
                                    bad = true;
                                    break;
                                }
                                Err(e) => {
                                    if cfg!(debug_assertions) {
                                        eprintln!("translate failed: {e}");
                                    }
                                    bad = true;
                                    break;
                                }
                            }
                        }
                        if bad {
                            failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            continue;
                        }
                        put.push(json!([i, pieces_out.join(" ")]));
                        done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let _ = proxy.send_event(Ev::Script(tab, format!("window.__thorenTr && __thorenTr.put({})", Value::Array(put))));
                    }
                }));
            }
            for w in workers {
                let _ = w.join();
            }
            let n = done.load(std::sync::atomic::Ordering::Relaxed);
            let msg = if limit.load(std::sync::atomic::Ordering::Relaxed) {
                if n == 0 { "The free translation limit is used up for today.".to_string() } else { "Translated. The free limit for today is used up, so the rest stays as it was.".to_string() }
            } else if n == 0 {
                "Could not translate this page.".to_string()
            } else {
                "Translated.".to_string()
            };
            let _ = proxy.send_event(Ev::Script(tab, finish_js(&msg)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_service_answer() {
        assert_eq!(parse_reply(r#"{"responseData":{"translatedText":"Hola"},"responseStatus":200}"#).as_deref(), Ok("Hola"));
        assert_eq!(parse_reply(r#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS FOR TODAY"},"responseStatus":200}"#), Err("limit".into()));
        assert_eq!(parse_reply(r#"{"responseData":{"translatedText":""},"responseStatus":"429","quotaFinished":true}"#), Err("limit".into()));
        assert!(parse_reply("not json").is_err());
    }

    #[test]
    fn long_text_is_cut_in_small_pieces() {
        let long = "word ".repeat(400);
        let p = pieces(&long);
        assert!(p.len() >= 4 && p.iter().all(|x| x.chars().count() <= PIECE));
        assert_eq!(pieces("short"), vec!["short".to_string()]);
        assert_eq!(service_code("zh"), "zh-CN");
    }
}