//! What the right-click menu on a page adds to the engine's own (back, reload, save, print,
//! copy, paste, spelling, inspect), and the features behind those rows: translating, QR codes,
//! casting, blocking an element and pasting where a site forbids it.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{json, Value};
use crate::Proxy;
use thoren_engine::{Edit, MenuMedia, MenuTarget, View};
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

use crate::{pages, shields, store, tabtools, App, Ev, Mode};

/// Added to the top frame of every page: tells the browser the page is there and what language
/// it says it is in.
pub const SCRIPT: &str = r#"
(() => {
  if (window !== window.top) return;
  addEventListener('contextmenu', (e) => { window.__thorenCtx = e.composedPath()[0]; }, true);
  // Alt+click on a link: a glance at it, instead of the engine's download.
  addEventListener('click', (e) => {
    if (!e.isTrusted || !e.altKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
    const a = e.composedPath().find((n) => n.tagName === 'A' && typeof n.href === 'string' && /^https?:/.test(n.href));
    if (!a) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    try { window.ipc.postMessage(JSON.stringify({ cmd: 'glance', url: a.href })); } catch (error) {}
  }, true);
  // The companion on websites closes its card when you click the page.
  addEventListener('pointerdown', (e) => { if (e.isTrusted) try { window.ipc.postMessage('{"cmd":"page-press"}'); } catch (error) {} }, { capture: true, passive: true });
  // A Cast button on videos: in YouTube's own control bar, and floating over other players.
  const castIcon = (size) => {
    const ns = 'http://www.w3.org/2000/svg', svg = document.createElementNS(ns, 'svg');
    for (const [k, v] of [['viewBox', '0 0 24 24'], ['width', size], ['height', size], ['fill', 'none'], ['stroke', '#fff'], ['stroke-width', '2'], ['stroke-linecap', 'round'], ['stroke-linejoin', 'round']]) svg.setAttribute(k, v);
    const path = document.createElementNS(ns, 'path');
    path.setAttribute('d', 'M2 8V6a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-6M2 12a8 8 0 0 1 8 8M2 16a4 4 0 0 1 4 4M2 20h.01');
    svg.appendChild(path);
    return svg;
  };
  const castButton = (size) => {
    const b = document.createElement('button');
    b.type = 'button'; b.title = 'Cast to TV'; b.setAttribute('aria-label', 'Cast to TV'); b.dataset.thorenCastButton = '1';
    b.appendChild(castIcon(size));
    b.addEventListener('click', (e) => { e.preventDefault(); e.stopPropagation(); if (e.isTrusted) try { window.ipc.postMessage(JSON.stringify({ cmd: 'cast-video' })); } catch (error) {} }, true);
    return b;
  };
  const youtube = /(^|\.)youtube\.com$/.test(location.hostname);
  // In full screen YouTube takes its top bar away. When it does not, the video starts below the bar
  // and its controls fall off the bottom of the screen, so the bar and its space are taken away here.
  if (youtube) try {
    const whole = new CSSStyleSheet();
    whole.replaceSync('html:fullscreen #masthead-container{display:none!important}html:fullscreen #page-manager{margin-top:0!important}');
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, whole];
  } catch (e) {}
  if (youtube) setInterval(() => {
    const bar = document.querySelector('.ytp-right-controls');
    if (!bar || bar.querySelector('[data-thoren-cast-button]')) return;
    const b = castButton('24');
    b.className = 'ytp-button';
    b.style.cssText = 'display:inline-flex;align-items:center;justify-content:center;vertical-align:top;';
    bar.prepend(b);
  }, 1000);
  else {
    let floating = null, hideTimer = 0, moved = 0, over = null;
    const videos = document.getElementsByTagName('video');
    // Keeps the button on its video's corner, also while the page or a list on it scrolls.
    const place = () => {
      if (!over || !floating || floating.style.display === 'none') return;
      const r = over.getBoundingClientRect(), top = Math.max(8, r.top + 10);
      // Gone when its video has scrolled out of sight.
      if (!over.isConnected || r.bottom < top + 44 || r.top > innerHeight - 46) { floating.style.display = 'none'; return; }
      floating.style.left = Math.max(8, Math.min(r.right - 46, innerWidth - 44)) + 'px';
      floating.style.top = top + 'px';
    };
    addEventListener('scroll', place, { capture: true, passive: true });
    addEventListener('resize', place, { passive: true });
    addEventListener('mousemove', (e) => {
      if (!videos.length || e.timeStamp - moved < 150) return;
      moved = e.timeStamp;
      const v = [...videos].find((v) => { const r = v.getBoundingClientRect(); return r.width >= 320 && r.height >= 180 && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom; });
      if (!v) return;
      if (!floating) {
        floating = castButton('20');
        floating.style.cssText = 'all:initial;position:fixed;z-index:2147483647;box-sizing:border-box;width:36px;height:36px;border:1px solid rgba(255,255,255,.22);border-radius:10px;background:rgba(24,26,32,.82);-webkit-backdrop-filter:blur(8px);backdrop-filter:blur(8px);display:flex;align-items:center;justify-content:center;cursor:pointer;padding:0;opacity:.92;box-shadow:0 2px 8px rgba(0,0,0,.35);outline:none;';
      }
      const home = document.fullscreenElement && document.fullscreenElement.tagName !== 'VIDEO' ? document.fullscreenElement : document.documentElement;
      if (floating.parentNode !== home) home.appendChild(floating);
      over = v;
      floating.style.display = 'flex';
      place();
      clearTimeout(hideTimer);
      hideTimer = setTimeout(() => { floating.style.display = 'none'; }, 2500);
    }, true);
  }
  const tell = () => {
    const m = document.querySelector('meta[http-equiv="content-language" i]');
    const lang = (document.documentElement && document.documentElement.lang) || (m && m.content) || '';
    try { window.ipc.postMessage(JSON.stringify({ cmd: 'page-ready', lang: String(lang).slice(0, 20) })); } catch (error) {}
  };
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', tell, { once: true });
  else tell();
})();
"#;

/// Languages that can be translated from and into.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"), ("tl", "Filipino"), ("es", "Spanish"), ("fr", "French"), ("de", "German"), ("it", "Italian"), ("pt", "Portuguese"),
    ("nl", "Dutch"), ("ru", "Russian"), ("pl", "Polish"), ("tr", "Turkish"), ("ar", "Arabic"), ("hi", "Hindi"), ("id", "Indonesian"),
    ("vi", "Vietnamese"), ("th", "Thai"), ("ja", "Japanese"), ("ko", "Korean"), ("zh", "Chinese"),
];

pub const LANGUAGE_CODES: &[&str] = &["en", "tl", "es", "fr", "de", "it", "pt", "nl", "ru", "pl", "tr", "ar", "hi", "id", "vi", "th", "ja", "ko", "zh"];

fn language_name(code: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, n)| *n)
}

/// "fr-CA" and "FR" are French; "fil" is Filipino.
fn primary(lang: &str) -> String {
    let p = lang.split(['-', '_', ',']).next().unwrap_or("").trim().to_lowercase();
    if p == "fil" { "tl".into() } else { p }
}

fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

pub fn language_name_of(code: &str) -> Option<&'static str> {
    language_name(code)
}

/// Selected text goes to Bing Translator (Microsoft). A whole page is translated in place by
/// translate.rs.
pub fn translate_text_url(text: &str, to: &str) -> String {
    let to = match to {
        "zh" => "zh-Hans",
        "tl" => "fil",
        other => other,
    };
    let text: String = text.chars().take(1000).collect();
    format!("https://www.bing.com/translator?from=auto&to={}&text={}", to, encoded(&text))
}

/// Whether highlighted text is a web address worth a "Go to" row.
fn as_address(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.len() > 2000 || t.contains(char::is_whitespace) {
        return None;
    }
    if store::is_web_url(t) {
        return Some(t.to_string());
    }
    let host = t.split(['/', '?', '#']).next()?;
    let (name, end) = host.rsplit_once('.')?;
    // "mmsys.cpl" or "setup.exe" on their own are files on a PC, not websites.
    const FILES: &[&str] = &["cpl", "msc", "exe", "dll", "msi", "ini", "sys", "bat", "cmd", "reg", "lnk", "txt", "log", "png", "jpg", "jpeg", "gif", "pdf", "doc", "docx", "xls", "xlsx", "json", "xml", "dat", "tmp", "scr", "vbs"];
    if host.len() == t.len() && FILES.iter().any(|f| end.eq_ignore_ascii_case(f)) {
        return None;
    }
    (!name.is_empty() && !name.contains('@') && end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic())).then(|| format!("https://{t}"))
}

fn short(text: &str, max: usize) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max { format!("{}\u{2026}", t.chars().take(max).collect::<String>()) } else { t }
}

/// Adds our rows just above "Inspect".
/// Which rows that AI Controls can block are shown. The menu is built where the settings are not.
static PICTURE_SEARCH: AtomicBool = AtomicBool::new(true);
static TRANSLATE: AtomicBool = AtomicBool::new(true);

pub fn ai_rows(settings: &store::Settings) {
    PICTURE_SEARCH.store(settings.ai_may("picture_search"), Ordering::Relaxed);
    TRANSLATE.store(settings.ai_may("translate"), Ordering::Relaxed);
}

pub fn watch(view: &View, id: u32, language: String, proxy: Proxy) {
    view.on_context_menu(move |view, target| {
        let rows = menu_rows(view, target, &language);
        let _ = proxy.send_event(Ev::ContextMenu(id, rows, f64::from(target.x), f64::from(target.y)));
        // Thoren draws the menu itself, in its own look.
        Vec::new()
    });
}

/// The menu's rows as (action, argument, label); an empty action is a dividing line.
fn menu_rows(view: &View, target: &MenuTarget, language: &str) -> Vec<(String, String, String)> {
    let web = |u: &str| if store::is_web_url(u) && !pages::is_internal(u) { u.to_string() } else { String::new() };
    let link = web(&target.link);
    let selection = target.selection.clone();
    let editable = target.editable;
    let page = target.page.clone();
    let web_page = store::is_web_url(&page) && !pages::is_internal(&page);
    let on_picture = target.media == MenuMedia::Image;
    let on_video = target.media == MenuMedia::Video;
    let source = target.source.clone();

    let mut rows: Vec<(&'static str, String, String)> = Vec::new();
    let line = |rows: &mut Vec<(&'static str, String, String)>| {
        if rows.last().is_some_and(|r| !r.0.is_empty()) {
            rows.push(("", String::new(), String::new()));
        }
    };
    // Scanning comes first, so it is easy to find: the link under the pointer, or a highlighted address.
    let scan = if !link.is_empty() {
        Some((json!({"url": link, "text": ""}), "Scan link with Thoren"))
    } else {
        as_address(&selection).map(|a| (json!({"url": a}), "Scan this address with Thoren"))
    };
    if let Some((what, label)) = scan {
        rows.push(("check", what.to_string(), label.into()));
        // Beside it, saving the same address.
        let name = short(&selection, 60);
        let keep = json!({"url": what["url"], "title": if as_address(&name).is_some() { String::new() } else { name }});
        rows.push(("mysite", keep.to_string(), "Add to my sites".into()));
        line(&mut rows);
    }
    // Moving about, when nothing in particular was clicked.
    if link.is_empty() && selection.is_empty() && !editable && target.media == MenuMedia::None {
        if view.can_go_back().unwrap_or(false) {
            rows.push(("c-back", String::new(), "Back".into()));
        }
        if view.can_go_forward().unwrap_or(false) {
            rows.push(("c-forward", String::new(), "Forward".into()));
        }
        rows.push(("c-reload", String::new(), "Reload".into()));
        line(&mut rows);
    }
    if !link.is_empty() {
        rows.push(("newtab", link.clone(), "Open link in new tab".into()));
        rows.push(("private", link.clone(), "Open link in private tab".into()));
        rows.push(("c-copy-link", link.clone(), "Copy link address".into()));
        rows.push(("clean", link.clone(), "Copy clean link".into()));
        rows.push(("later", link.clone(), "Save link to reading list".into()));
        line(&mut rows);
    }
    if !source.is_empty() && !pages::is_internal(&source) {
        let what = match target.media {
            MenuMedia::Image => Some("picture"),
            MenuMedia::Video => Some("video"),
            MenuMedia::Audio => Some("sound"),
            _ => None,
        };
        if let Some(what) = what {
            rows.push(("c-save", source.clone(), format!("Save {what} as\u{2026}")));
            rows.push(("c-copy-link", source.clone(), format!("Copy {what} address")));
            line(&mut rows);
        }
    }
    if editable {
        for (action, label) in [("c-undo", "Undo"), ("c-cut", "Cut"), ("c-copy", "Copy"), ("c-paste", "Paste"), ("c-all", "Select all")] {
            rows.push((action, String::new(), label.into()));
        }
        rows.push(("forcepaste", String::new(), "Paste even if the site blocks it".into()));
        line(&mut rows);
    } else if !selection.trim().is_empty() {
        rows.push(("c-copy", String::new(), "Copy".into()));
    }
    if !selection.trim().is_empty() {
        match as_address(&selection) {
            Some(address) => rows.push(("newtab", address.clone(), format!("Go to {}", short(&address, 44)))),
            None => rows.push(("search", selection.chars().take(500).collect(), format!("Search for \u{201c}{}\u{201d}", short(&selection, 28)))),
        }
        rows.push(("translate-text", selection.clone(), format!("Translate selection to {language}")));
        if let Some(answer) = crate::pagetools::worked_out(&selection) {
            rows.push(("copy-text", answer.trim_start_matches("= ").to_string(), format!("{}  (copy)", short(&answer, 40))));
        }
        if crate::pagetools::worth_defining(&selection) {
            rows.push(("define", selection.trim().to_string(), format!("Define \u{201c}{}\u{201d}", short(&selection, 28))));
        }
        rows.push(("say", selection.clone(), "Read selection aloud (again to stop)".into()));
        if web_page {
            rows.push(("copy-text", format!("\u{201c}{}\u{201d}\n{}", selection.trim(), tabtools::clean_link(&page)), "Copy as a quote with its link".into()));
        }
        line(&mut rows);
    }
    if on_video && web_page {
        rows.push(("speed", "1.25".into(), "Play at 1.25x speed".into()));
        rows.push(("speed", "1.5".into(), "Play at 1.5x speed".into()));
        rows.push(("speed", "2".into(), "Play at 2x speed".into()));
        rows.push(("speed", "1".into(), "Play at normal speed".into()));
        line(&mut rows);
    }
    if on_picture && store::is_web_url(&source) && PICTURE_SEARCH.load(Ordering::Relaxed) {
        rows.push(("lens", source.clone(), "Search this picture with Google Lens".into()));
        line(&mut rows);
    }
    if link.is_empty() && selection.is_empty() && !editable && web_page && !on_video {
        rows.push(("deep", String::new(), "Deep scan this page with Thoren".into()));
        if page.starts_with("https://") {
            rows.push(("cert", String::new(), "View this site's certificate".into()));
        }
        line(&mut rows);
        rows.push(("reader", String::new(), "Reader and read aloud".into()));
        if TRANSLATE.load(Ordering::Relaxed) {
            rows.push(("translate", page.clone(), format!("Translate page to {language}")));
        }
        rows.push(("later-page", page.clone(), "Read this page later".into()));
        rows.push(("qr", page.clone(), "Create QR code for this page".into()));
        rows.push(("cast", String::new(), "Cast to a TV or phone\u{2026}".into()));
        line(&mut rows);
        rows.push(("block", String::new(), "Block an element\u{2026}".into()));
        rows.push(("unblock", page.clone(), "Show blocked elements again".into()));
        line(&mut rows);
        rows.push(("copy-text", tabtools::clean_link(&page), "Copy page address without tracking".into()));
        rows.push(("pdf", String::new(), "Save page as PDF".into()));
        rows.push(("c-print", String::new(), "Print\u{2026}".into()));
        rows.push(("night", String::new(), "Night mode on this page (on or off)".into()));
        // A kids window keeps its history.
        if !crate::family::window_is_kid() {
            rows.push(("forget", page.clone(), "Forget this site\u{2026}".into()));
        }
        rows.push(("source", page.clone(), "View page source".into()));
    }
    // Thoren OCR: words in a picture, or words anywhere on the page, copied as text.
    if web_page && !editable {
        line(&mut rows);
        if on_picture {
            rows.push(("ocr-pic", String::new(), "Thoren OCR: select or translate text".into()));
            rows.push(("qr-scan", String::new(), "Scan QR code (safety checked)".into()));
        }
        rows.push(("ocr", String::new(), "Thoren OCR: pick text on the page\u{2026}".into()));
    }
    if !crate::family::window_is_kid() {
        line(&mut rows);
        rows.push(("c-inspect", format!("{},{}", target.x, target.y), "Inspect".into()));
    }
    while rows.last().is_some_and(|r| r.0.is_empty()) {
        rows.pop();
    }
    rows.into_iter().map(|(a, b, c)| (a.to_string(), b, c)).collect()
}

// ---------------------------------------------------------------- the clipboard

const UNICODE_TEXT: u32 = 13;

pub fn clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(UNICODE_TEXT).ok().and_then(|h| {
            let memory = HGLOBAL(h.0);
            let units = GlobalSize(memory) / 2;
            let start = GlobalLock(memory) as *const u16;
            if start.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(start, units.min(200_000));
            let end = all.iter().position(|c| *c == 0).unwrap_or(all.len());
            let text = String::from_utf16_lossy(&all[..end]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

pub fn set_clipboard(text: &str) {
    put_clipboard(text, false);
}

/// The clipboard's counter when a password was last put there; 0 when none is waiting to be cleared.
static SECRET_COPY: AtomicU32 = AtomicU32::new(0);

/// Copies a password: Windows is told to keep it out of clipboard history and cloud sync, and it is
/// cleared after a minute unless something else was copied in the meantime.
pub fn set_secret_clipboard(text: &str) {
    if !put_clipboard(text, true) {
        return;
    }
    let seen = unsafe { GetClipboardSequenceNumber() };
    SECRET_COPY.store(seen, Ordering::Relaxed);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        clear_secret(seen);
    });
}

/// Also when Thoren closes: a copied password does not outlive it.
pub fn forget_secret_clipboard() {
    clear_secret(SECRET_COPY.load(Ordering::Relaxed));
}

fn clear_secret(seen: u32) {
    unsafe {
        if seen != 0 && GetClipboardSequenceNumber() == seen && OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
            SECRET_COPY.store(0, Ordering::Relaxed);
        }
    }
}

fn put_clipboard(text: &str, secret: bool) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else { return false };
        let to = GlobalLock(memory) as *mut u16;
        if to.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), to, units.len());
        let _ = GlobalUnlock(memory);
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let done = SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))).is_ok();
        if secret {
            for name in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] {
                let format = RegisterClipboardFormatW(name);
                let Ok(no) = GlobalAlloc(GMEM_MOVEABLE, 4) else { continue };
                let at = GlobalLock(no) as *mut u32;
                if format != 0 && !at.is_null() {
                    *at = 0;
                    let _ = GlobalUnlock(no);
                    let _ = SetClipboardData(format, Some(HANDLE(no.0)));
                }
            }
        }
        let _ = CloseClipboard();
        done
    }
}

// ---------------------------------------------------------------- blocked elements

fn blocked_file() -> PathBuf {
    store::browser_dir().join("blocked-elements.json")
}

fn blocked() -> HashMap<String, Vec<String>> {
    let Ok(bytes) = std::fs::read(blocked_file()) else { return HashMap::new() };
    let Ok(Value::Object(map)) = serde_json::from_slice(&bytes) else { return HashMap::new() };
    map.into_iter().map(|(host, list)| (host, list.as_array().into_iter().flatten().filter_map(|s| s.as_str().filter(|s| safe_selector(s)).map(str::to_string)).collect())).collect()
}

fn save_blocked(map: &HashMap<String, Vec<String>>) {
    let _ = std::fs::create_dir_all(store::browser_dir());
    let _ = std::fs::write(blocked_file(), json!(map).to_string());
}

/// A selector that stays inside its own style rule.
fn safe_selector(s: &str) -> bool {
    !s.is_empty() && s.len() <= 400 && !s.contains(['{', '}', '<', '@', ';']) && !s.chars().any(char::is_control)
}

/// Hover to see what would go, click to hide it, Esc to stop.
const PICKER: &str = r#"
(() => {
  if (window.__axPicking) return;
  window.__axPicking = true;
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;z-index:2147483647;pointer-events:none;border:2px solid #ff4d6d;background:#ff4d6d33;border-radius:4px;top:0;left:0;width:0;height:0';
  const tip = document.createElement('div');
  tip.style.cssText = 'position:fixed;z-index:2147483647;pointer-events:none;left:50%;bottom:18px;transform:translateX(-50%);background:#151a2c;color:#fff;font:13px Segoe UI,sans-serif;padding:9px 16px;border-radius:20px;white-space:nowrap';
  tip.textContent = 'Click what you want to hide. Esc to cancel.';
  document.documentElement.append(box, tip);
  const selector = (el) => {
    if (el.id) return '#' + CSS.escape(el.id);
    const path = [];
    while (el && el !== document.body && el !== document.documentElement && path.length < 5) {
      let part = el.tagName.toLowerCase() + [...el.classList].slice(0, 2).map((c) => '.' + CSS.escape(c)).join('');
      const parent = el.parentElement;
      if (parent) {
        const same = [...parent.children].filter((c) => c.tagName === el.tagName);
        if (same.length > 1) part += ':nth-of-type(' + (same.indexOf(el) + 1) + ')';
      }
      path.unshift(part);
      if (parent && parent.id) { path.unshift('#' + CSS.escape(parent.id)); break; }
      el = parent;
    }
    return path.join(' > ');
  };
  const done = () => {
    removeEventListener('mousemove', move, true); removeEventListener('click', pick, true); removeEventListener('keydown', key, true);
    box.remove(); tip.remove(); window.__axPicking = false;
  };
  const move = (e) => {
    const r = e.target.getBoundingClientRect();
    Object.assign(box.style, { left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
  };
  const pick = (e) => {
    e.preventDefault(); e.stopImmediatePropagation();
    if (e.isTrusted && e.target !== document.body && e.target !== document.documentElement) {
      const s = selector(e.target);
      e.target.style.setProperty('display', 'none', 'important');
      try { window.ipc.postMessage(JSON.stringify({ cmd: 'block-element', selector: s })); } catch (error) {}
    }
    done();
  };
  const key = (e) => { if (e.key === 'Escape') { e.preventDefault(); done(); } };
  addEventListener('mousemove', move, true); addEventListener('click', pick, true); addEventListener('keydown', key, true);
})();
"#;

fn hide_script(selectors: &[String]) -> String {
    let css: String = selectors.iter().map(|s| format!("{s}{{display:none!important}}\n")).collect();
    format!("(()=>{{let s=document.getElementById('thoren-blocked');if(!s){{s=document.createElement('style');s.id='thoren-blocked';(document.head||document.documentElement).append(s)}}s.textContent={}}})()", json!(css))
}

// ---------------------------------------------------------------- the actions

impl App {
    /// The page's right-click menu, shown in Thoren's own look where the page was clicked.
    pub(crate) fn context_menu(&mut self, tab: u32, rows: Vec<(String, String, String)>, x: f64, y: f64) {
        if !self.page_visible(tab) {
            return;
        }
        let Some(bounds) = self.tab_index(tab).and_then(|i| self.tabs[i].view.bounds()) else { return };
        let at = bounds.position.to_logical::<f64>(self.window.scale_factor());
        let items = rows
            .into_iter()
            .map(|(action, arg, label)| if action.is_empty() { crate::sep() } else { crate::item("page", &json!([tab, action, arg]).to_string(), &label, "") })
            .collect();
        self.show_menu(items, at.x + x, at.y + y);
    }

    /// "Save picture as…" (or video, or sound): Windows' Save As window, starting in your downloads
    /// folder with the file's own name. Cancel, and nothing is downloaded.
    pub(crate) fn save_where(&mut self, ticket: u64, url: String, suggested: PathBuf, private: bool) {
        let mut ask = rfd::FileDialog::new().set_title("Save As").set_parent(&self.window);
        if let Some(folder) = suggested.parent() {
            ask = ask.set_directory(folder);
        }
        if let Some(name) = suggested.file_name() {
            ask = ask.set_file_name(name.to_string_lossy());
        }
        if let Some(kind) = suggested.extension().and_then(|e| e.to_str()) {
            ask = ask.add_filter(format!("{} file", kind.to_uppercase()), &[kind]);
        }
        let chosen = ask.add_filter("All files", &["*"]).save_file();
        if let Some(path) = &chosen {
            self.nav.claimed.lock().unwrap().insert(path.clone());
        }
        thoren_engine::answer_save(ticket, chosen.clone());
        if let Some(path) = chosen {
            self.download_started(url, path, private);
        }
    }

    /// Test builds only: "Save picture as" on the tab in front, as if chosen from its menu.
    #[cfg(debug_assertions)]
    pub(crate) fn save_test(&mut self, url: &str) {
        self.page_action(self.active, "c-save", url);
    }

    /// The everyday rows of the menu: moving about, editing, saving, printing, inspecting.
    fn page_action(&mut self, tab: u32, action: &str, arg: &str) {
        let Some(view) = self.tab_index(tab).and_then(|i| self.tabs[i].view.handle()) else { return };
        let done = match action {
            "c-back" => view.go_back(),
            "c-forward" => view.go_forward(),
            "c-reload" => view.reload(),
            "c-undo" => view.edit(Edit::Undo),
            "c-cut" => view.edit(Edit::Cut),
            "c-copy" => view.edit(Edit::Copy),
            "c-paste" => view.edit(Edit::Paste),
            "c-all" => view.edit(Edit::SelectAll),
            // Saved through the download checks, like any file.
            "c-save" => {
                let (proxy, url) = (self.proxy.clone(), arg.to_string());
                let private = self.tab_index(tab).is_some_and(|i| self.tabs[i].private);
                view.save_as(arg, move |ticket, suggested| {
                    let _ = proxy.send_event(Ev::SaveWhere(ticket, url, suggested, private));
                })
            }
            "c-print" => view.print(),
            "c-inspect" if crate::devwarn::warning_on() => return self.ask_devtools(),
            "c-inspect" => {
                let (x, y) = arg.split_once(',').unwrap_or(("0", "0"));
                view.inspect_at(x.parse().unwrap_or(0), y.parse().unwrap_or(0));
                Ok(())
            }
            _ => Ok(()),
        };
        if done.is_err() {
            self.notice("warn", "That did not work", "Reload the page and try again.");
        }
    }

    pub(crate) fn page_menu(&mut self, tab: u32, action: &str, arg: &str) {
        let Some(private) = self.tab_index(tab).map(|i| self.tabs[i].private) else { return };
        let to = self.settings.s("translate_to").to_string();
        match action {
            "newtab" => self.open_tab_from(arg, private, false, false, Some(tab)),
            "private" => self.open_tab(arg, true),
            "later" => self.read_later(arg, ""),
            "later-page" => {
                let title = self.tab_index(tab).map(|i| self.tabs[i].title.clone()).unwrap_or_default();
                self.read_later(arg, &title);
            }
            "clean" => set_clipboard(&tabtools::clean_link(arg)),
            "c-back" | "c-forward" | "c-reload" | "c-undo" | "c-cut" | "c-copy" | "c-paste" | "c-all" | "c-save" | "c-print" | "c-inspect" => self.page_action(tab, action, arg),
            "c-copy-link" => set_clipboard(arg),
            "devtools" => self.ask_devtools(),
            "mysite" => {
                if let Ok(what) = serde_json::from_str::<Value>(arg) {
                    self.add_my_site(what["url"].as_str().unwrap_or(""), what["title"].as_str().unwrap_or(""));
                }
            }
            "check" => {
                if let Ok(mut what) = serde_json::from_str::<Value>(arg) {
                    what["asked"] = true.into();
                    self.check_link(tab, &what);
                }
            }
            "search" => {
                let url = self.settings.search_url(arg);
                self.open_tab_from(&url, private, false, true, None);
            }
            "translate-text" => self.open_tab_from(&translate_text_url(arg, &to), private, false, true, None),
            "translate" => { self.translate_from.clear(); self.translate_here(tab, &to) }
            "deep" => self.deep_scan_page(tab),
            "cert" => self.show_certificate(tab),
            "reader" => self.reader_view(tab),
            "ocr" => { self.ocr_direct = None; self.start_ocr() }
            "ocr-pic" => {
                self.ocr_as = Some("select");
                self.ocr_picture(tab);
            }
            "qr-scan" => {
                self.ocr_as = Some("qr");
                self.ocr_picture(tab);
            }
            "qr" => self.show_qr(arg),
            "cast" => self.open_cast(),
            "source" => self.open_tab_from(&format!("view-source:{arg}"), private, false, true, None),
            "forcepaste" => {
                if let Some(text) = clipboard_text() {
                    // Typed in by the engine itself, so the page's "no pasting" rule never runs.
                    self.tab_script(tab, &format!("document.execCommand('insertText',false,{})", json!(text)));
                }
            }
            "block" => {
                self.picking = Some(tab);
                self.tab_script(tab, PICKER);
            }
            "unblock" => {
                let mut map = blocked();
                if map.remove(&shields::host_of(arg)).is_some() {
                    save_blocked(&map);
                    if let Some(i) = self.tab_index(tab) {
                        let _ = self.tabs[i].view.reload();
                    }
                }
            }
            other => {
                self.page_tool(tab, other, arg, private);
            }
        }
    }

    /// "Add to my sites" on a link. Asks first when that site is there already.
    pub(crate) fn add_my_site(&mut self, link: &str, title: &str) {
        // A "you are leaving" link is saved as the page it leads to.
        let url = crate::privacy::real(link);
        if !store::is_web_url(&url) || pages::is_internal(&url) {
            return;
        }
        let name = |u: &str| shields::host_of(u).trim_start_matches("www.").to_string();
        let site = name(&url);
        let plain = |u: &str| u.trim_end_matches('/').to_string();
        if self.settings.shortcuts.iter().any(|s| plain(&s.url) == plain(&url)) {
            self.ask_bar("Already saved", &format!("That page of {site} is already in My sites."), &[("site-no", "OK")]);
        } else if self.settings.shortcuts.iter().any(|s| name(&s.url) == site) {
            self.site_offer = Some((url, title.to_string()));
            self.ask_bar(&format!("You already have {site}"), "Save this link as well?", &[("site-yes", "Save it too"), ("site-no", "Do not save")]);
        } else {
            self.save_my_site(&url, title);
        }
    }

    fn save_my_site(&mut self, url: &str, title: &str) {
        if !self.settings.save_shortcut("", title, url) {
            self.ask_bar("Not added", "My sites is full. Remove one on the new tab page first.", &[("site-no", "OK")]);
            return;
        }
        if self.settings.s("newtab_sites") != "shortcuts" {
            self.change_setting("newtab_sites", &json!("shortcuts"));
        }
        self.lists_changed();
        let site = shields::host_of(url);
        self.ask_bar("Added to My sites", &format!("{site} is now on your new tab page."), &[("site-no", "OK")]);
    }

    pub(crate) fn site_answer(&mut self, answer: &str) {
        self.hide_overlay(true);
        if let Some((url, title)) = self.site_offer.take().filter(|_| answer == "site-yes") {
            self.save_my_site(&url, &title);
        }
    }

    /// The picker's answer. Taken only from the tab you started it on.
    pub(crate) fn element_blocked(&mut self, tab: u32, page: &str, v: &Value) {
        if self.picking != Some(tab) {
            return;
        }
        self.picking = None;
        let selector = v.get("selector").and_then(Value::as_str).unwrap_or("");
        let host = shields::host_of(page);
        if host.is_empty() || !safe_selector(selector) {
            return;
        }
        let mut map = blocked();
        let list = map.entry(host).or_default();
        if !list.iter().any(|s| s == selector) && list.len() < 200 {
            list.push(selector.to_string());
            save_blocked(&map);
        }
    }

    /// A page finished building: hide what you blocked on it, and offer to translate it.
    pub(crate) fn page_ready(&mut self, tab: u32, page: &str, v: &Value) {
        let host = shields::host_of(page);
        if let Some(list) = blocked().get(&host).filter(|l| !l.is_empty()) {
            self.tab_script(tab, &hide_script(list));
        }
        let from = primary(v.get("lang").and_then(Value::as_str).unwrap_or(""));
        let to = self.settings.s("translate_to").to_string();
        let Some(name) = language_name(&from) else { return };
        let Some(private) = self.tab_index(tab).map(|i| self.tabs[i].private) else { return };
        if !self.settings.b("translate_offer") || tab != self.active || from == to || !store::is_web_url(page) || pages::is_internal(page)
            || host.ends_with("translate.goog") || host.starts_with("translate.google.") || self.translate_no.contains(&host)
        {
            return;
        }
        // Addresses with a "?" part can carry sign-in codes: those are only sent if you say so.
        if !private && !page.contains('?') && self.settings.s("translate_always").split(',').any(|l| l == from) {
            self.translate_from = from.clone();
            self.translate_here(tab, &to);
            return;
        }
        if !matches!(self.mode, Mode::None | Mode::LinkTip | Mode::Notice) || self.pw_offer.is_some() {
            return;
        }
        self.translate_offer = Some((tab, page.to_string(), from));
        let into = language_name(&to).unwrap_or("English");
        self.ask_bar(
            "Translate this page?",
            &format!("It is in {name}. Translating to {into} sends the page's words, not its address, to a free translation service."),
            &[("tr-yes", "Translate"), ("tr-always", "Always"), ("tr-no", "No")],
        );
    }

    pub(crate) fn translate_answer(&mut self, answer: &str) {
        let Some((tab, page, from)) = self.translate_offer.take() else { return };
        self.hide_overlay(true);
        if answer == "tr-no" {
            self.translate_no.insert(shields::host_of(&page));
            return;
        }
        if answer == "tr-always" {
            let mut list: Vec<&str> = self.settings.s("translate_always").split(',').filter(|l| !l.is_empty() && *l != from).collect();
            list.push(&from);
            let list = list.join(",");
            self.change_setting("translate_always", &json!(list));
        }
        let to = self.settings.s("translate_to").to_string();
        self.translate_from = from;
        self.translate_here(tab, &to);
    }

    pub(crate) fn show_qr(&mut self, page: &str) {
        let Some(picture) = crate::qr::svg(page) else {
            self.notice("warn", "No QR code", "This address is too long for a QR code.");
            return;
        };
        let (w, _) = self.size();
        let (e, top) = (self.edge(), self.top_h());
        let o = json!({"svg": picture, "url": page});
        self.show_overlay(Mode::Prompt, (w / 2.0 - 160.0).max(e), e + top + 12.0, 320.0, 404.0, format!("showQr({o})"));
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translating_quotes_the_address() {
        assert_eq!(translate_text_url("a b", "zh"), "https://www.bing.com/translator?from=auto&to=zh-Hans&text=a+b");
        assert_eq!(primary("fr-CA"), "fr");
        assert_eq!(primary("fil"), "tl");
        assert_eq!(LANGUAGES.len(), LANGUAGE_CODES.len());
        assert!(LANGUAGES.iter().zip(LANGUAGE_CODES).all(|((a, _), b)| a == b));
    }

    #[test]
    fn highlighted_addresses_are_told_apart_from_words() {
        assert_eq!(as_address("example.com/page").as_deref(), Some("https://example.com/page"));
        assert_eq!(as_address(" https://a.test/ ").as_deref(), Some("https://a.test/"));
        for words in ["hello world", "e.g", "me@example.com", "3.14", "mmsys.cpl", "setup.exe", "notes.txt"] {
            assert_eq!(as_address(words), None, "{words}");
        }
    }

    #[test]
    fn selectors_cannot_leave_their_rule() {
        assert!(safe_selector("div.ad > span:nth-of-type(2)"));
        for bad in ["a{}body", "x;@import", ""] {
            assert!(!safe_selector(bad), "{bad}");
        }
    }
}
