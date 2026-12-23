//! Browser extensions, using the engine's own support. Off until you turn it on. An extension is
//! added from an unpacked folder (one with a manifest.json), copied into the browser's own folder
//! so a later change to the original cannot slip in unnoticed.
//!
//! An extension can read and change the pages you visit, so adding one always asks first, and the
//! question is a Windows box that no page can click.

use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use base64::Engine as _;
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Sign, RsaPublicKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use thoren_engine::{WebView, WebViewBuilder};

use crate::{bring_to_front, rect, round_corners, store, App, Ev, Mode, CORNER};
use std::time::Instant;

/// What a folder says about itself.
#[derive(Debug, PartialEq)]
struct Manifest {
    name: String,
    /// The page its button or its settings would open.
    page: String,
    /// The small window its toolbar button opens, and its settings page.
    popup: String,
    options: String,
    /// A picture file inside the folder, for the toolbar and the list.
    icon: String,
    everywhere: bool,
    /// Other things it may use that deserve a word, such as your cookies or history.
    powers: Vec<&'static str>,
}

/// Permissions worth telling the user about, in plain words.
const POWERS: &[(&str, &str)] = &[
    ("cookies", "your cookies"),
    ("history", "your browsing history"),
    ("nativeMessaging", "programs on this PC"),
    ("debugger", "other pages' code"),
    ("proxy", "your network settings"),
    ("webRequestBlocking", "your web traffic"),
    ("webRequest", "your web traffic"),
    ("clipboardRead", "what you copied"),
    ("downloads", "your downloads"),
    ("management", "your other extensions"),
    ("browsingData", "clearing your browsing data"),
    ("desktopCapture", "recording your screen"),
    ("tabCapture", "recording your tabs"),
];

fn manifest(folder: &Path) -> Option<Manifest> {
    let text = std::fs::read_to_string(folder.join("manifest.json")).ok()?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let name = words(folder, &v, v.get("name")?.as_str()?);
    v.get("manifest_version")?.as_u64()?;
    let page = ["/action/default_popup", "/browser_action/default_popup", "/options_ui/page", "/options_page"]
        .iter()
        .find_map(|p| v.pointer(p).and_then(Value::as_str))
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string();
    let wide = |list: Option<&Value>| list.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).any(|p| p == "<all_urls>" || p.contains("*://*/"));
    let everywhere = wide(v.get("host_permissions")) || wide(v.get("permissions"))
        || v.get("content_scripts").and_then(Value::as_array).into_iter().flatten().any(|s| wide(s.get("matches")));
    let asked: Vec<&str> = v.get("permissions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let mut powers: Vec<&'static str> = Vec::new();
    for (key, words) in POWERS {
        if asked.contains(key) && !powers.contains(words) {
            powers.push(words);
        }
    }
    let first = |paths: &[&str]| paths.iter().find_map(|p| v.pointer(p).and_then(Value::as_str)).unwrap_or("").trim_start_matches('/').to_string();
    let popup = first(&["/action/default_popup", "/browser_action/default_popup"]);
    let options = first(&["/options_ui/page", "/options_page"]);
    let icon = ["/action/default_icon", "/browser_action/default_icon", "/icons"].iter().find_map(|p| biggest_icon(v.pointer(p)?)).unwrap_or_default();
    Some(Manifest { name, page, popup, options, icon, everywhere, powers })
}

/// A manifest's "__MSG_key__" looked up in the extension's own default language.
fn words(folder: &Path, manifest: &Value, text: &str) -> String {
    let found = || {
        let key = text.strip_prefix("__MSG_")?.strip_suffix("__")?;
        let locale = manifest.get("default_locale")?.as_str().filter(|l| l.len() <= 12 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))?;
        let file = std::fs::read_to_string(folder.join("_locales").join(locale).join("messages.json")).ok()?;
        let all: Value = serde_json::from_str(file.trim_start_matches('\u{feff}')).ok()?;
        all.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1.get("message")?.as_str().map(str::to_string)
    };
    found().unwrap_or_else(|| text.to_string())
}

/// The largest picture a manifest lists, up to 128 pixels. An icon can be one path or a list by size.
fn biggest_icon(v: &Value) -> Option<String> {
    let path = match v {
        Value::String(s) => s.clone(),
        Value::Object(sizes) => sizes.iter().filter_map(|(k, p)| Some((k.parse::<u32>().ok()?, p.as_str()?))).filter(|(k, _)| *k <= 128).max_by_key(|(k, _)| *k)?.1.to_string(),
        _ => return None,
    };
    Some(path.trim_start_matches('/').to_string())
}

/// What is remembered about one added extension (in `pages.json`).
#[derive(Default, Clone)]
struct Entry {
    popup: String,
    options: String,
    icon: String,
    pinned: bool,
    name: String,
    /// Thoren's own copy of it.
    folder: String,
    on: bool,
}

fn entry(v: &Value) -> Entry {
    match v {
        // Added before more was remembered: the one page it had.
        Value::String(page) => Entry { popup: page.clone(), ..Entry::default() },
        Value::Object(o) => {
            let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
            Entry { popup: text("popup"), options: text("options"), icon: text("icon"), pinned: flag("pinned"), name: text("name"), folder: text("folder"), on: flag("on") }
        }
        _ => Entry::default(),
    }
}

fn entry_json(e: &Entry) -> Value {
    json!({"popup": e.popup, "options": e.options, "icon": e.icon, "pinned": e.pinned, "name": e.name, "folder": e.folder, "on": e.on})
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The extension's picture as a web address the toolbar can show. Small ones only.
fn icon_data(folder: &Path, icon: &str) -> String {
    if icon.is_empty() || icon.contains("..") {
        return String::new();
    }
    let kind = match icon.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        _ => return String::new(),
    };
    match std::fs::read(folder.join(icon)) {
        Ok(bytes) if bytes.len() <= 64 * 1024 => format!("data:{kind};base64,{}", base64(&bytes)),
        _ => String::new(),
    }
}

/// "It can read and change ..." for the question before an extension is added.
fn reach_words(m: &Manifest) -> String {
    let mut text = if m.everywhere { "It can read and change EVERY website you visit, including what you type there.".to_string() } else { "It can read and change the websites it asks for.".to_string() };
    if !m.powers.is_empty() {
        text.push_str(&format!(" It can also use {}.", m.powers.join(", ")));
    }
    text
}

// ---------------------------------------------------------------- from the web stores

/// An extension's id: 32 letters from a to p.
fn valid_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Which store a page belongs to ("chrome" or "edge") and the extension it shows.
pub(crate) fn store_page(address: &str) -> Option<(&'static str, String)> {
    let u = url::Url::parse(address).ok()?;
    if u.scheme() != "https" || u.port().is_some() {
        return None;
    }
    let (store, prefix) = match u.host_str()? {
        "chromewebstore.google.com" => ("chrome", "/detail/"),
        "chrome.google.com" => ("chrome", "/webstore/detail/"),
        "microsoftedge.microsoft.com" => ("edge", "/addons/detail/"),
        _ => return None,
    };
    if !u.path().starts_with(prefix) {
        return None;
    }
    let id = u.path_segments()?.find(|s| valid_id(s))?;
    Some((store, id.to_string()))
}

/// The address the engine itself downloads from when "Add to Chrome" or "Add to Edge" is pressed
/// on a store page: a request to the store's update service, with the extension's id in `x=id%3D...`.
/// The engine cannot finish that install here, so Thoren takes it over (see `extension_from_store`).
pub(crate) fn store_install_link(address: &str) -> Option<(&'static str, String)> {
    if !address.contains("response=redirect") && !address.contains("acceptformat=crx") {
        return None;
    }
    let lower = address.to_ascii_lowercase();
    let at = lower.find("x=id%3d").map(|i| i + 7).or_else(|| lower.find("x=id=").map(|i| i + 5))?;
    let id = lower.get(at..at + 32)?;
    if !valid_id(id) {
        return None;
    }
    let edge = lower.contains("edge.microsoft.com") || lower.contains("prod=edgecrx");
    Some((if edge { "edge" } else { "chrome" }, id.to_string()))
}

/// What can be typed into Settings: a store link, or only the id.
pub(crate) fn store_link(text: &str) -> Option<(&'static str, String)> {
    let t = text.trim();
    if valid_id(t) { Some(("chrome", t.to_string())) } else { store_page(t) }
}

fn crx_address(store: &str, id: &str) -> String {
    if store == "edge" {
        format!("https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=redirect&x=id%3D{id}%26installsource%3Dondemand%26uc")
    } else {
        format!("https://clients2.google.com/service/update2/crx?response=redirect&os=win&arch=x64&prod=chromecrx&prodversion=140.0.0.0&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc")
    }
}

fn varint(b: &[u8]) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for (i, byte) in b.iter().take(10).enumerate() {
        v |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

/// The length-delimited fields of a protobuf message: (field number, bytes).
fn pieces(mut b: &[u8]) -> Vec<(u64, &[u8])> {
    let mut out = Vec::new();
    while let Some((tag, n)) = varint(b) {
        b = &b[n..];
        match tag & 7 {
            0 => match varint(b) {
                Some((_, n)) => b = &b[n..],
                None => break,
            },
            1 => b = b.get(8..).unwrap_or_default(),
            5 => b = b.get(4..).unwrap_or_default(),
            2 => {
                let Some((len, n)) = varint(b) else { break };
                let Some(body) = usize::try_from(len).ok().and_then(|len| b.get(n..n.checked_add(len)?)) else { break };
                out.push((tag >> 3, body));
                b = &b[n + body.len()..];
            }
            _ => break,
        }
    }
    out
}

/// An id is the first half of the hash of the publisher's key, written with the letters a to p.
fn id_of_key(key: &[u8]) -> String {
    Sha256::digest(key)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| char::from(b'a' + n)).collect()
}

/// Checks that a downloaded .crx is the extension that was asked for, unchanged: its publisher's
/// key makes that id, and the publisher signed exactly this file.
pub(crate) fn check_crx(data: &[u8], id: &str) -> Result<(), String> {
    crx_key(data, Some(id)).map(|_| ())
}

/// The publisher's key of a .crx whose signature holds (for the id asked, when one is given).
fn crx_key(data: &[u8], id: Option<&str>) -> Result<Vec<u8>, String> {
    let bad = || "The download is not a genuine extension file, so it was not added.".to_string();
    if data.get(..4) != Some(b"Cr24") || data.get(4..8) != Some(&3u32.to_le_bytes()[..]) {
        return Err(bad());
    }
    let length = u32::from_le_bytes(data.get(8..12).ok_or_else(bad)?.try_into().map_err(|_| bad())?) as usize;
    let end = 12usize.checked_add(length).ok_or_else(bad)?;
    let (header, archive) = (data.get(12..end).ok_or_else(bad)?, &data[end..]);
    let top = pieces(header);
    let signed = top.iter().find(|(f, _)| *f == 10000).map(|(_, b)| *b).ok_or_else(bad)?;
    for (_, proof) in top.iter().filter(|(f, _)| *f == 2) {
        let inner = pieces(proof);
        let (Some((_, key)), Some((_, signature))) = (inner.iter().find(|(f, _)| *f == 1), inner.iter().find(|(f, _)| *f == 2)) else { continue };
        if id.is_some_and(|id| id_of_key(key) != id) {
            continue;
        }
        // The signed part names the same publisher.
        if !pieces(signed).iter().any(|(f, b)| *f == 1 && *b == &Sha256::digest(key)[..16]) {
            continue;
        }
        let Ok(public) = RsaPublicKey::from_public_key_der(key) else { continue };
        let mut hash = Sha256::new();
        hash.update(b"CRX3 SignedData\0");
        hash.update((signed.len() as u32).to_le_bytes());
        hash.update(signed);
        hash.update(archive);
        if public.verify(Pkcs1v15Sign::new::<Sha256>(), &hash.finalize(), signature).is_ok() {
            return Ok(key.to_vec());
        }
    }
    Err("The download is not signed by the extension's publisher, so it was not added.".into())
}

/// Downloads the extension from its store and checks it. The file waits in the extensions folder.
fn fetch_crx(store: &str, id: &str) -> Result<PathBuf, String> {
    const MOST: u64 = 100 * 1024 * 1024;
    let agent = ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout_read(std::time::Duration::from_secs(60)).https_only(true).user_agent("ThorenBrowser").build();
    let reply = agent.get(&crx_address(store, id)).call().map_err(|_| "The store could not be reached, or it has no download for this extension.".to_string())?;
    if reply.status() != 200 {
        return Err("The store has no download for this extension.".into());
    }
    let mut data = Vec::new();
    reply.into_reader().take(MOST + 1).read_to_end(&mut data).map_err(|_| "The download was cut short.".to_string())?;
    if data.len() as u64 > MOST {
        return Err("That extension is too big to be added.".into());
    }
    check_crx(&data, id)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let file = home().join(format!("store-{stamp}.crx"));
    std::fs::create_dir_all(home()).and_then(|()| std::fs::write(&file, &data)).map_err(|_| "The download could not be saved.".to_string())?;
    Ok(file)
}

/// Our copies, one folder each.
fn home() -> PathBuf {
    store::browser_dir().join("extensions")
}

fn copy_tree(from: &Path, to: &Path, left: &mut u64) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, left)?;
        } else if kind.is_file() {
            // Extensions are small; this stops a wrong folder (such as Downloads) early.
            *left = left.checked_sub(entry.metadata()?.len()).ok_or_else(|| std::io::Error::other("too big"))?;
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The id Chromium gives an unpacked extension: from the key in its manifest, or from its folder.
fn id_for(folder: &Path) -> String {
    let key = std::fs::read_to_string(folder.join("manifest.json")).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()).and_then(|v| base64::engine::general_purpose::STANDARD.decode(v.get("key")?.as_str()?.trim()).ok());
    match key {
        Some(key) => id_of_key(&key),
        None => {
            let mut path: Vec<u16> = folder.as_os_str().encode_wide().collect();
            // The drive letter counts as a capital.
            if path.get(1) == Some(&u16::from(b':')) {
                path[0] = path[0].to_le_bytes()[0].to_ascii_uppercase().into();
            }
            id_of_key(&path.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
        }
    }
}

/// The extensions the engine was started with. One added since starts after a restart.
static LOADED: OnceLock<Vec<String>> = OnceLock::new();

fn loaded(id: &str) -> bool {
    LOADED.get().is_some_and(|l| l.iter().any(|x| x == id))
}

/// The engine's switches for the extensions you turned on, read once as Thoren starts.
pub(crate) fn switches(settings: &store::Settings) -> Vec<String> {
    if !settings.b("extensions_on") || crate::tor::is_window() || crate::family::window_is_kid() {
        return Vec::new();
    }
    let on: Vec<(String, Entry)> = pages().iter().map(|(id, v)| (id.clone(), entry(v))).filter(|(_, k)| k.on && !k.folder.contains(',') && Path::new(&k.folder).join("manifest.json").is_file()).collect();
    let _ = LOADED.set(on.iter().map(|(id, _)| id.clone()).collect());
    if on.is_empty() {
        return Vec::new();
    }
    let folders = on.iter().map(|(_, k)| k.folder.as_str()).collect::<Vec<_>>().join(",");
    vec![format!("--load-extension={folders}"), format!("--disable-extensions-except={folders}")]
}

/// Deletes copies no record names any more (removed while the engine still had them open).
/// Only the first copy of the program may do this, before its engine starts.
pub(crate) fn tidy() {
    let kept: Vec<PathBuf> = pages().values().map(|v| PathBuf::from(entry(v).folder)).collect();
    for found in std::fs::read_dir(home()).into_iter().flatten().flatten() {
        let name = found.file_name().to_string_lossy().to_string();
        let ours = name.starts_with("opening-") || name.chars().all(|c| c.is_ascii_digit());
        if ours && found.path().is_dir() && !kept.contains(&found.path()) {
            let _ = std::fs::remove_dir_all(found.path());
        }
    }
}

fn pages_file() -> PathBuf {
    home().join("pages.json")
}

fn pages() -> serde_json::Map<String, Value> {
    std::fs::read(pages_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// What is added, as the settings page and the panel show it.
fn listing() -> Vec<Value> {
    pages()
        .iter()
        .map(|(id, v)| (id, entry(v)))
        .filter(|(_, k)| !k.folder.is_empty() && Path::new(&k.folder).join("manifest.json").is_file())
        .map(|(id, k)| {
            let ready = loaded(id);
            let page = if !ready { "" } else if k.popup.is_empty() { k.options.as_str() } else { k.popup.as_str() };
            json!({"id": id, "name": k.name, "on": k.on, "page": page, "popup": k.popup, "options": k.options, "icon": k.icon, "pinned": k.pinned, "ready": ready})
        })
        .collect()
}

/// Turns one on or off, or removes it. The engine takes it up when Thoren starts again.
fn change(id: &str, what: &str) -> bool {
    let mut known = pages();
    let Some(mut k) = known.get(id).map(entry) else { return false };
    if what == "remove" {
        known.remove(id);
        let _ = std::fs::remove_dir_all(&k.folder);
    } else {
        k.on = !k.on;
        known.insert(id.to_string(), entry_json(&k));
    }
    std::fs::write(pages_file(), Value::Object(known).to_string()).is_ok()
}

impl App {
    /// Commands from the settings page.
    pub(crate) fn extension_command(&mut self, tab: u32, cmd: &str, v: &Value) {
        if !self.extensions_on {
            self.tab_script(tab, "window.extList && extList({off: true})");
            return;
        }
        let id = v.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        match cmd {
            "ext-list" => self.list_extensions(tab, None),
            "ext-toggle" => self.list_extensions(tab, Some((id, "toggle"))),
            "ext-remove" => self.ask_remove(tab, &id),
            "ext-open" => {
                let k = pages().get(&id).map(entry).unwrap_or_default();
                let page = if k.popup.is_empty() { k.options } else { k.popup };
                if !page.is_empty() && valid_id(&id) && loaded(&id) {
                    let url = format!("chrome-extension://{id}/{page}");
                    self.open_tab(&url, false);
                }
            }
            "ext-add" => self.add_extension(tab),
            "ext-add-file" => self.add_extension_file(tab),
            "ext-store" => match store_link(v.get("link").and_then(Value::as_str).unwrap_or("")) {
                Some((store, id)) => self.extension_from_store(tab, store, id),
                None => self.note("Not a store link", "That is not a link to an extension on the Chrome Web Store or Edge Add-ons."),
            },
            _ => {}
        }
    }

    /// Sends the list to the settings tab `tab` (0: the panel and toolbar), first turning one on or
    /// off, or removing it, when asked.
    fn list_extensions(&mut self, tab: u32, then: Option<(String, &'static str)>) {
        if then.is_some_and(|(id, what)| change(&id, what)) {
            self.restart_needed = true;
            self.last_state.clear();
            self.push_state();
        }
        let _ = self.proxy.send_event(Ev::Extensions(tab, json!({"list": listing()})));
    }

    /// A message with one button, as a card in the browser's own window (always in front).
    pub(crate) fn note(&mut self, title: &str, text: &str) {
        self.ask_bar(title, text, &[("close", "OK")]);
    }

    fn add_extension(&mut self, tab: u32) {
        let Some(folder) = rfd::FileDialog::new().set_title("Choose the extension's folder (it has manifest.json in it)").pick_folder() else { return };
        let Some(m) = manifest(&folder) else {
            self.note("Not an extension", "That folder has no usable manifest.json. If you downloaded a .zip, unzip it first.");
            return;
        };
        self.ask_add(tab, folder, m, None);
    }

    /// The question before an extension is added, as a card. Only one copy of an extension is kept:
    /// if it is here already, the card says so and nothing is added. `temp` is a folder to delete
    /// when the question is over.
    fn ask_add(&mut self, tab: u32, folder: PathBuf, m: Manifest, temp: Option<PathBuf>) {
        if let Some(old) = self.ext_ask.take() {
            old.clean();
        }
        let clean = |t: &Option<PathBuf>| {
            if let Some(t) = t {
                let _ = std::fs::remove_dir_all(t);
            }
        };
        if self.ext_cache.iter().any(|e| same_extension(e, &m.name, &m.popup, &m.options)) {
            clean(&temp);
            self.note(&format!("{} is already added", m.name), "Thoren keeps one copy of each extension. Remove the old one first if you want to add it again.");
            return;
        }
        if cfg!(debug_assertions) && std::env::var_os("THOREN_ASSUME_YES").is_some() {
            self.install_extension(tab, &folder, m.page);
            clean(&temp);
            return;
        }
        let text = format!("{} Only add extensions you got from someone you trust.", reach_words(&m));
        self.ask_bar(&format!("Add \"{}\"?", m.name), &text, &[("ext-add-yes", "Add"), ("ext-add-no", "No")]);
        self.ext_ask = Some(ExtAsk::Add { tab, folder, page: m.page, temp });
    }

    /// The question before an extension is removed.
    pub(crate) fn ask_remove(&mut self, tab: u32, id: &str) {
        if cfg!(debug_assertions) && std::env::var_os("THOREN_ASSUME_YES").is_some() {
            self.list_extensions(tab, Some((id.to_string(), "remove")));
            return;
        }
        if let Some(old) = self.ext_ask.take() {
            old.clean();
        }
        let name = self.ext_named(id).and_then(|e| e["name"].as_str()).unwrap_or("this extension").to_string();
        self.ask_bar(&format!("Remove \"{name}\"?"), "It stops working, and what it saved in Thoren is deleted.", &[("ext-rm-yes", "Remove"), ("ext-rm-no", "No")]);
        self.ext_ask = Some(ExtAsk::Remove { tab, id: id.to_string() });
    }

    /// The buttons of those two questions.
    pub(crate) fn ext_answer(&mut self, cmd: &str) {
        let ask = self.ext_ask.take();
        self.hide_overlay(true);
        match (cmd, ask) {
            ("ext-add-yes", Some(ExtAsk::Add { tab, folder, page, temp })) => {
                self.install_extension(tab, &folder, page);
                if let Some(t) = temp {
                    let _ = std::fs::remove_dir_all(t);
                }
            }
            ("ext-rm-yes", Some(ExtAsk::Remove { tab, id })) => self.list_extensions(tab, Some((id, "remove"))),
            (_, Some(other)) => other.clean(),
            _ => {}
        }
    }

    /// A .zip or .crx file, as the web stores hand them out.
    fn add_extension_file(&mut self, tab: u32) {
        let Some(file) = rfd::FileDialog::new().set_title("Choose the extension's .zip or .crx file").add_filter("Extension files", &["zip", "crx"]).pick_file() else { return };
        self.open_extension_file(tab, &file);
    }

    /// The question on a store page: add this extension? (see `offer_store_extension`)
    pub(crate) fn offer_store_extension(&mut self, tab: u32, address: &str) {
        let Some((store, id)) = store_page(address) else {
            self.ext_seen.clear();
            return;
        };
        if tab != self.active || self.ext_seen == id || crate::family::window_is_kid() || !matches!(self.mode, crate::Mode::None | crate::Mode::LinkTip) {
            return;
        }
        self.ext_seen = id.clone();
        if !self.extensions_on {
            self.ask_bar("Add extensions to Thoren?", "Extensions are off. Turn them on in Settings and restart Thoren, then you can add this one from its store page.", &[("ext-store-settings", "Open settings"), ("close", "Not now")]);
            return;
        }
        let name = if store == "edge" { "Edge Add-ons" } else { "the Chrome Web Store" };
        self.ext_offer = Some((store, id));
        self.ask_bar("Add this extension to Thoren?", &format!("Thoren gets it from {name}, checks that it is the genuine, unchanged file from its publisher, and shows what it can do before anything is added."), &[("ext-store-add", "Check and add"), ("close", "No")]);
    }

    /// The buttons of that question.
    pub(crate) fn store_answer(&mut self, answer: &str) {
        let offer = self.ext_offer.take();
        self.hide_overlay(true);
        match (answer, offer) {
            ("ext-store-add", Some((store, id))) => {
                let tab = self.active;
                self.extension_from_store(tab, store, id);
            }
            ("ext-store-settings", _) => self.open_settings("extensions"),
            _ => {}
        }
    }

    /// Downloads an extension from its store and checks it, off the main thread. When the file is
    /// ready (`Ev::ExtensionFile`) the usual question about what it can do follows.
    pub(crate) fn extension_from_store(&mut self, tab: u32, store: &'static str, id: String) {
        if !self.extensions_on {
            self.ask_bar("Extensions are off", "Turn on \"Allow extensions\" in Settings and restart Thoren, then add this extension again.", &[("ext-store-settings", "Open settings"), ("close", "Not now")]);
            return;
        }
        self.ask_bar("Adding the extension", "Downloading it and checking it. A question follows before anything is added.", &[("close", "OK")]);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(Ev::ExtensionFile(tab, fetch_crx(store, &id)));
        });
    }

    /// The downloaded file is here, or it could not be had.
    pub(crate) fn extension_file_ready(&mut self, tab: u32, file: Result<PathBuf, String>) {
        if self.mode == crate::Mode::Notice {
            self.hide_overlay(true);
        }
        match file {
            Ok(file) => {
                self.open_extension_file(tab, &file);
                let _ = std::fs::remove_file(&file);
            }
            Err(why) => self.note("The extension could not be added", &why),
        }
    }

    /// A .crx you downloaded: checked like any download, then offered as an extension at once,
    /// instead of sitting in the Downloads folder. The file stays where you saved it.
    pub(crate) fn downloaded_extension(&mut self, file: &Path) {
        if !self.extensions_on {
            self.ask_bar("Extensions are off", "Turn on \"Allow extensions\" in Settings and restart Thoren, then add this file from Settings, Extensions.", &[("ext-store-settings", "Open settings"), ("close", "Not now")]);
            return;
        }
        let tab = self.active;
        self.open_extension_file(tab, file);
    }

    /// Unpacks a .zip or .crx, asks what it can do, and adds it.
    fn open_extension_file(&mut self, tab: u32, file: &Path) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let temp = home().join(format!("opening-{stamp}"));
        let mut left = 200 * 1024 * 1024;
        let unpacked = crate::unzip::unpack(file, &temp, &mut left);
        // A .crx names its publisher: keeping that key gives the extension its store id.
        let key = std::fs::read(file).ok().filter(|d| d.starts_with(b"Cr24")).and_then(|d| crx_key(&d, None).ok());
        // Some zips hold everything in one folder.
        let folder = std::fs::read_dir(&temp).ok().and_then(|mut d| {
            let first = d.next()?.ok()?;
            (d.next().is_none() && first.path().is_dir()).then(|| first.path())
        });
        let folder = [Some(temp.clone()), folder].into_iter().flatten().find(|f| manifest(f).is_some());
        match (unpacked, folder.as_deref().and_then(manifest)) {
            (Err(why), _) => {
                let _ = std::fs::remove_dir_all(&temp);
                self.note("The file could not be opened", &why);
            }
            // The unpacked folder stays until the question is answered.
            (Ok(()), Some(m)) => {
                let at = folder.clone().unwrap_or_else(|| temp.clone());
                if let Some(key) = &key {
                    keep_key(&at, key);
                }
                self.ask_add(tab, at, m, Some(temp));
            }
            (Ok(()), None) => {
                let _ = std::fs::remove_dir_all(&temp);
                self.note("Not an extension", "That file has no usable manifest.json.");
            }
        }
    }

    pub(crate) fn install_extension(&mut self, tab: u32, folder: &Path, page: String) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let copy = home().join(stamp.to_string());
        let mut left = 200 * 1024 * 1024;
        if copy_tree(folder, &copy, &mut left).is_err() {
            let _ = std::fs::remove_dir_all(&copy);
            self.note("The extension could not be copied", "Is the folder very big?");
            return;
        }
        // What its button, its settings and its list entry need, read from the copy. It is pinned
        // to the toolbar while there is room (see MAX_PINS).
        let Some(m) = manifest(&copy) else {
            let _ = std::fs::remove_dir_all(&copy);
            self.note("The extension could not be added", "Its manifest could not be read.");
            return;
        };
        let room = self.ext_cache.iter().filter(|e| e["pinned"] == true).count() < MAX_PINS;
        let popup = if m.popup.is_empty() && m.options.is_empty() { page } else { m.popup };
        let kept = Entry { popup, options: m.options, icon: icon_data(&copy, &m.icon), pinned: room, name: m.name.clone(), folder: copy.display().to_string(), on: true };
        let mut known = pages();
        known.insert(id_for(&copy), entry_json(&kept));
        if std::fs::write(pages_file(), Value::Object(known).to_string()).is_err() {
            self.note("The extension could not be added", "Thoren could not save it.");
            return;
        }
        self.restart_needed = true;
        self.list_extensions(tab, None);
        self.ask_bar(&format!("\"{}\" is added", m.name), "It starts working when Thoren restarts. Your tabs come back.", &[("ext-restart", "Restart now"), ("close", "Later")]);
    }
}

/// Writes the publisher's key into a manifest, as the store's own installs do.
fn keep_key(folder: &Path, key: &[u8]) {
    let file = folder.join("manifest.json");
    let Some(mut v) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()) else { return };
    if let Some(manifest) = v.as_object_mut() {
        manifest.insert("key".into(), base64::engine::general_purpose::STANDARD.encode(key).into());
        let _ = std::fs::write(file, v.to_string());
    }
}

// ---------------------------------------------------------------- the panel and the pop-up

/// How wide the Extensions panel is.
pub(crate) const PANEL_W: f64 = 304.0;
/// How many extensions can sit in the toolbar. The toolbar shows fewer in a narrow window.
pub(crate) const MAX_PINS: usize = 5;

/// The same extension: its name (any capitals) and its pages are the same.
fn same_extension(e: &Value, name: &str, popup: &str, options: &str) -> bool {
    e["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)) && e["popup"].as_str().unwrap_or("") == popup && e["options"].as_str().unwrap_or("") == options
}

/// A question waiting for its button (see `ask_add` and `ask_remove`).
pub(crate) enum ExtAsk {
    Add { tab: u32, folder: PathBuf, page: String, temp: Option<PathBuf> },
    Remove { tab: u32, id: String },
}

impl ExtAsk {
    /// Throws away what the question was keeping.
    fn clean(self) {
        if let ExtAsk::Add { temp: Some(t), .. } = self {
            let _ = std::fs::remove_dir_all(t);
        }
    }
}
const POP_MAX: (f64, f64) = (800.0, 600.0);

/// An extension's small window, open under its button. Closed (and the view dropped) when you
/// click anywhere else.
pub(crate) struct ExtPop {
    view: WebView,
    id: String,
    /// Where its right edge goes.
    right: f64,
    size: (f64, f64),
    shown: bool,
    opened: Instant,
}

/// Runs inside the extension's page: tells us how big the page wants to be, and closes on Escape.
const POP_SCRIPT: &str = r#"(() => {
  const tell = (m) => { try { window.ipc.postMessage(JSON.stringify(m)); } catch (e) {} };
  /* The engine counts every view of this window as a tab, ours included. An extension asking for
     "the active tab" gets the page you are really looking at, and never sees Thoren's own views. */
  const ours = (u) => /^https:\/\/thoren\./.test(u || '');
  const plain = (u) => String(u || '').split('#')[0];
  const patch = () => {
    const t = window.chrome && chrome.tabs;
    if (!t || !t.query) return false;
    if (t.query.__thoren) return true;
    const real = t.query.bind(t);
    const query = function (info, cb) {
      const run = (done) => real({}, (all) => {
        let list = (all || []).filter((x) => !ours(x.url));
        const want = info || {};
        if (want.active || want.currentWindow || want.lastFocusedWindow) {
          const here = plain(window.__thorenActive);
          list = list.filter((x) => plain(x.url) === here).map((x) => Object.assign({}, x, { active: true }));
        }
        done(list);
      });
      if (typeof cb === 'function') { run(cb); return undefined; }
      return new Promise(run);
    };
    query.__thoren = true;
    t.query = query;
    return true;
  };
  window.__thorenActive = __ACTIVE__;
  if (!patch()) addEventListener('DOMContentLoaded', patch);
  let last = '';
  const size = () => {
    const d = document.documentElement, b = document.body;
    const w = Math.ceil(Math.max(d.scrollWidth, b ? b.scrollWidth : 0, d.offsetWidth));
    const h = Math.ceil(Math.max(d.scrollHeight, b ? b.scrollHeight : 0, d.offsetHeight));
    const key = w + 'x' + h;
    if (key !== last) { last = key; tell({ cmd: 'ext-pop-size', w, h }); }
  };
  addEventListener('DOMContentLoaded', () => { size(); new ResizeObserver(size).observe(document.documentElement); setInterval(size, 400); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') tell({ cmd: 'ext-pop-close' }); });
  window.close = () => tell({ cmd: 'ext-pop-close' });
})();"#;

impl App {
    /// Asks the engine for the list again, for the panel and the pinned buttons.
    pub(crate) fn refresh_extensions(&mut self) {
        if !self.extensions_on {
            return;
        }
        self.list_extensions(0, None);
    }

    /// A list arrived from the engine: remember it for the panel and the toolbar.
    pub(crate) fn extensions_arrived(&mut self, tab: u32, v: &Value) {
        if let Some(found) = v.get("list").and_then(Value::as_array) {
            self.ext_cache = found.clone();
            self.drop_duplicates();
            if self.ext_pop.as_ref().is_some_and(|p| !found.iter().any(|e| e["id"] == p.id.as_str())) {
                self.hide_ext_pop();
            }
            self.last_state.clear();
            self.push_state();
        }
        if tab == 0 && std::mem::take(&mut self.ext_want) {
            self.show_ext_panel();
        }
    }

    /// What the toolbar needs: the pinned extensions that are on.
    pub(crate) fn pinned_extensions(&self) -> Vec<Value> {
        self.ext_cache.iter().filter(|e| e["pinned"] == true && e["on"] == true && e["ready"] == true && e["popup"].as_str().is_some_and(|p| !p.is_empty())).take(MAX_PINS).map(|e| json!({"id": e["id"], "name": e["name"], "icon": e["icon"]})).collect()
    }

    /// Two copies of one extension (the same name and the same pages) are one too many. The extra
    /// one is removed, a step at a time, and keeps the toolbar spot of the one removed.
    fn drop_duplicates(&mut self) {
        if self.ext_dedupe_tries >= 12 || !self.extensions_on {
            return;
        }
        let found = self.ext_cache.clone();
        for (i, later) in found.iter().enumerate() {
            let Some(earlier) = found[..i].iter().find(|o| same_extension(o, later["name"].as_str().unwrap_or(""), later["popup"].as_str().unwrap_or(""), later["options"].as_str().unwrap_or(""))) else { continue };
            // Keep the one that is on.
            let (keep, gone) = if earlier["on"] != true && later["on"] == true { (later, earlier) } else { (earlier, later) };
            let (keep_id, gone_id) = (keep["id"].as_str().unwrap_or("").to_string(), gone["id"].as_str().unwrap_or("").to_string());
            if gone["pinned"] == true && keep["pinned"] != true {
                let mut known = pages();
                if let Some(k) = known.get(&keep_id).map(entry) {
                    known.insert(keep_id, entry_json(&Entry { pinned: true, ..k }));
                    let _ = std::fs::write(pages_file(), Value::Object(known).to_string());
                }
            }
            self.ext_dedupe_tries += 1;
            self.list_extensions(0, Some((gone_id, "remove")));
            return;
        }
    }

    /// The toolbar's puzzle button; `right` is where its right edge is.
    pub(crate) fn ext_button(&mut self, right: f64) {
        if self.mode == Mode::Menu && self.popup == "extensions" {
            self.hide_overlay(true);
            return;
        }
        if !self.button_opens("extensions") {
            return;
        }
        if !self.extensions_on {
            self.open_settings("extensions");
            return;
        }
        self.hide_ext_pop();
        self.hide_cast();
        self.ext_panel_right = right;
        self.ext_want = true;
        // Show what we know at once; the fresh list replaces it a moment later.
        self.refresh_extensions();
    }

    fn show_ext_panel(&mut self) {
        let mut items = vec![json!({"exthead": "Extensions"})];
        if self.ext_cache.is_empty() {
            items.push(json!({"note": "No extensions yet. Open an extension on the Chrome Web Store and Thoren offers to add it."}));
        }
        for e in &self.ext_cache {
            let popup = e["popup"].as_str().is_some_and(|p| !p.is_empty());
            items.push(json!({"ext": {"id": e["id"], "name": e["name"], "on": e["on"], "pinned": e["pinned"], "icon": e["icon"], "popup": popup}}));
        }
        items.push(json!({"sep": true}));
        items.push(json!({"label": "Manage extensions", "act": "ext-manage", "icon": "gear"}));
        items.push(json!({"label": "Chrome Web Store", "act": "ext-webstore", "icon": "share"}));
        // Placed now, not when the button was pressed: the list takes a moment to arrive.
        let x = self.hang_x(self.ext_panel_right, PANEL_W);
        let y = self.hang();
        self.show_menu_as(Mode::Menu, items, x, y);
        self.opened("extensions");
    }

    fn ext_named(&self, id: &str) -> Option<&Value> {
        self.ext_cache.iter().find(|e| e["id"] == id)
    }

    /// Buttons of the panel and of an extension's own menu.
    pub(crate) fn ext_menu_action(&mut self, act: &str, arg: &str) {
        match act {
            "ext-manage" => self.open_settings("extensions"),
            "ext-webstore" => self.open_tab("https://chromewebstore.google.com/", false),
            "ext-pop" => self.show_ext_pop(arg, self.ext_panel_right),
            "ext-pin" => {
                self.set_pinned(arg);
                self.show_ext_panel();
            }
            "ext-more" => {
                let Some(e) = self.ext_named(arg).cloned() else { return };
                let has_options = e["options"].as_str().is_some_and(|p| !p.is_empty());
                let mut items = Vec::new();
                if has_options {
                    items.push(json!({"label": "Options", "act": "ext-options", "arg": arg}));
                }
                items.push(json!({"label": if e["pinned"] == true { "Unpin from toolbar" } else { "Pin to toolbar" }, "act": "ext-pin", "arg": arg}));
                items.push(json!({"label": if e["on"] == true { "Turn off" } else { "Turn on" }, "act": "ext-toggle", "arg": arg}));
                items.push(json!({"label": "Manage extension", "act": "ext-manage"}));
                items.push(json!({"sep": true}));
                items.push(json!({"label": "Remove from Thoren", "act": "ext-remove", "arg": arg, "danger": true}));
                // Over the panel it came from, below the panel's heading where there is room for that.
                let x = self.hang_x(self.ext_panel_right, crate::popups::MENU_WIDTH);
                let mut y = self.hang();
                if !self.hang_up {
                    y += 44.0;
                    self.hung = self.hung.map(|room| room - 44.0);
                }
                self.show_menu_as(Mode::Menu, items, x, y);
                self.opened("extensions");
            }
            "ext-options" => {
                let k = pages().get(arg).map(entry).unwrap_or_default();
                if !k.options.is_empty() && valid_id(arg) && loaded(arg) {
                    self.open_tab(&format!("chrome-extension://{arg}/{}", k.options), false);
                }
            }
            "ext-toggle" => self.list_extensions(0, Some((arg.to_string(), "toggle"))),
            "ext-remove" => self.ask_remove(0, arg),
            _ => {}
        }
    }

    /// Pins an extension's button to the toolbar, or takes it off again.
    fn set_pinned(&mut self, id: &str) {
        let mut known = pages();
        let Some(k) = known.get(id).map(entry) else { return };
        if !k.pinned && self.ext_cache.iter().filter(|e| e["pinned"] == true).count() >= MAX_PINS {
            self.note("The toolbar is full", &format!("Up to {MAX_PINS} extensions can be pinned. Unpin one first. All of them stay in the Extensions panel."));
            return;
        }
        known.insert(id.to_string(), entry_json(&Entry { pinned: !k.pinned, ..k }));
        let _ = std::fs::write(pages_file(), Value::Object(known).to_string());
        for e in &mut self.ext_cache {
            if e["id"] == id {
                e["pinned"] = json!(e["pinned"] != true);
            }
        }
        self.last_state.clear();
        self.push_state();
    }

    /// Opens an extension's small window, its top right corner at `right`, `y`.
    pub(crate) fn show_ext_pop(&mut self, id: &str, right: f64) {
        if self.ext_pop.as_ref().is_some_and(|p| p.id == id) {
            self.hide_ext_pop();
            return;
        }
        self.hide_ext_pop();
        self.hide_cast();
        let k = pages().get(id).map(entry).unwrap_or_default();
        if !valid_id(id) {
            return;
        }
        if !loaded(id) {
            self.note("Not started yet", "This extension starts working when Thoren restarts.");
            return;
        }
        if k.popup.is_empty() {
            // No small window: its settings page, if it has one, opens as a tab.
            if !k.options.is_empty() {
                self.open_tab(&format!("chrome-extension://{id}/{}", k.options), false);
            }
            return;
        }
        // The engine takes the view that last had the keyboard for "the active tab". Give it back
        // to the page you are on, so an extension asking about it hears about that page.
        self.focus_content();
        let (w, h) = self.size();
        let (stay, bg) = (format!("chrome-extension://{id}/"), self.bg());
        let (p1, p2) = (self.proxy.clone(), self.proxy.clone());
        let here = self.active_tab().map(|t| t.url.clone()).unwrap_or_default();
        let script = POP_SCRIPT.replace("__ACTIVE__", &json!(here).to_string());
        let built = WebViewBuilder::new_with_web_context(&mut self.ctx)
            .with_url(format!("chrome-extension://{id}/{}", k.popup))
            .with_bounds(rect(w, h, 320.0, 120.0))
            .with_ipc_handler(move |req: thoren_engine::http::Request<String>| {
                let _ = p1.send_event(Ev::ExtPop(req.into_body()));
            })
            .with_initialization_script(script)
            .with_navigation_handler(move |u| u.starts_with(&stay))
            .with_new_window_req_handler(move |u, _| {
                let _ = p2.send_event(Ev::ExtPop(json!({"cmd": "ext-pop-open", "url": u}).to_string()));
                thoren_engine::NewWindowResponse::Deny
            })
            .with_background_color((bg.0, bg.1, bg.2, 255))
            .with_additional_browser_args(self.args.clone())
            .with_browser_extensions_enabled(self.extensions_on)
            .with_browser_accelerator_keys(false)
            .with_hotkeys_zoom(false)
            .with_devtools(cfg!(debug_assertions))
            .with_focused(false)
            .build_as_child(&self.window);
        let Ok(view) = built else { return };
        let _ = view.set_visible(false);
        self.ext_pop = Some(ExtPop { view, id: id.to_string(), right, size: (320.0, 120.0), shown: false, opened: Instant::now() });
    }

    pub(crate) fn hide_ext_pop(&mut self) {
        self.ext_pop = None;
    }

    /// A click somewhere else closes it.
    pub(crate) fn dismiss_ext_pop(&mut self) {
        if self.ext_pop.as_ref().is_some_and(|p| p.opened.elapsed() > std::time::Duration::from_millis(600)) {
            self.hide_ext_pop();
        }
    }

    /// Words from inside an extension's small window.
    pub(crate) fn on_ext_pop(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
        let Some(id) = self.ext_pop.as_ref().map(|p| p.id.clone()) else { return };
        match v.get("cmd").and_then(Value::as_str) {
            Some("ext-pop-size") => {
                let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                let mut appearing = false;
                if let Some(p) = &mut self.ext_pop {
                    p.size = (n("w").clamp(120.0, POP_MAX.0), n("h").clamp(60.0, POP_MAX.1));
                    appearing = !std::mem::replace(&mut p.shown, true);
                }
                self.layout_ext_pop();
                // It slides into place as it first shows.
                if let Some(p) = self.ext_pop.as_ref().filter(|_| appearing && self.settings.b("animations")) {
                    let _ = p.view.evaluate_script("document.body && document.body.animate([{opacity:0,transform:'translateY(-10px)'},{opacity:1,transform:'none'}],{duration:220,easing:'cubic-bezier(.2,.9,.25,1)'})");
                }
            }
            Some("ext-pop-close") => self.hide_ext_pop(),
            Some("ext-pop-open") => {
                let url = v.get("url").and_then(Value::as_str).unwrap_or("");
                if url.starts_with(&format!("chrome-extension://{id}/")) || store::is_web_url(url) {
                    self.hide_ext_pop();
                    self.open_tab(url, false);
                }
            }
            _ => {}
        }
    }

    /// Hangs from the address bar row, its right edge on its button's.
    pub(crate) fn layout_ext_pop(&self) {
        let Some(p) = &self.ext_pop else { return };
        let (w, h) = (p.size.0.min(self.size().0 - 2.0 * crate::popups::GAP), p.size.1.min(self.hang_room()).max(60.0));
        let (line, up) = self.hang_line();
        let (x, y) = (self.hang_x(p.right, w), if up { line - h } else { line });
        let shown = p.shown && !self.fullscreen;
        let _ = p.view.set_visible(shown);
        if shown {
            let _ = p.view.set_bounds(rect(x, y, w, h));
            round_corners(&p.view, w, h, CORNER, self.window.scale_factor());
            bring_to_front(&p.view);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_is_read_and_its_reach_noticed() {
        let dir = std::env::temp_dir().join(format!("thoren-ext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(manifest(&dir), None);
        std::fs::write(dir.join("manifest.json"), r#"{"manifest_version":3,"name":"Test","action":{"default_popup":"/p.html"},"content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#).unwrap();
        assert_eq!(manifest(&dir), Some(Manifest { name: "Test".into(), page: "p.html".into(), popup: "p.html".into(), options: String::new(), icon: String::new(), everywhere: true, powers: Vec::new() }));
        std::fs::write(dir.join("manifest.json"), r#"{"manifest_version":3,"name":"Small","host_permissions":["https://a.test/*"],"permissions":["storage","cookies","webRequest","webRequestBlocking"]}"#).unwrap();
        let small = manifest(&dir).unwrap();
        assert!(!small.everywhere);
        assert_eq!(small.powers, ["your cookies", "your web traffic"], "plain words, and none twice");
        assert!(reach_words(&small).contains("It can also use your cookies, your web traffic."));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn popup_options_and_icon_are_read_from_a_manifest() {
        let dir = std::env::temp_dir().join(format!("thoren-ext-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), r#"{"manifest_version":3,"name":"Wipe","action":{"default_popup":"popup/popup.html","default_icon":{"16":"i16.png","48":"i48.png","512":"huge.png"}},"options_ui":{"page":"options/options.html"},"icons":{"128":"i128.png"}}"#).unwrap();
        let m = manifest(&dir).unwrap();
        assert_eq!((m.popup.as_str(), m.options.as_str(), m.icon.as_str()), ("popup/popup.html", "options/options.html", "i48.png"), "the biggest picture up to 128 pixels");
        std::fs::write(dir.join("manifest.json"), r#"{"manifest_version":2,"name":"Old","browser_action":{"default_icon":"/icon.png"},"options_page":"o.html"}"#).unwrap();
        let m = manifest(&dir).unwrap();
        assert_eq!((m.popup.as_str(), m.options.as_str(), m.icon.as_str()), ("", "o.html", "icon.png"));
        std::fs::write(dir.join("icon.png"), [137u8, 80, 78]).unwrap();
        assert_eq!(icon_data(&dir, "icon.png"), "data:image/png;base64,iVBO");
        assert_eq!(icon_data(&dir, "../icon.png"), "", "never outside the extension's own folder");
        assert_eq!(icon_data(&dir, "icon.exe"), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_copy_of_an_extension_is_enough() {
        let have = json!({"name": "Adwipe", "popup": "popup/popup.html", "options": "options/options.html"});
        assert!(same_extension(&have, "adwipe", "popup/popup.html", "options/options.html"), "capitals do not matter");
        assert!(!same_extension(&have, "Adwipe", "other.html", "options/options.html"), "another extension with the same name is not a copy");
        assert!(!same_extension(&have, "Other", "popup/popup.html", "options/options.html"));
        assert_eq!(MAX_PINS, 5);
    }

    #[test]
    fn base64_matches_the_usual_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn what_is_remembered_about_an_extension_reads_both_ways() {
        assert_eq!(entry(&json!("p.html")).popup, "p.html", "the old form was one page");
        let k = entry(&entry_json(&Entry { popup: "a".into(), options: "b".into(), icon: "c".into(), pinned: true, name: "d".into(), folder: "e".into(), on: true }));
        assert_eq!((k.popup.as_str(), k.options.as_str(), k.icon.as_str(), k.pinned), ("a", "b", "c", true));
        assert_eq!((k.name.as_str(), k.folder.as_str(), k.on), ("d", "e", true));
    }

    #[test]
    fn store_pages_and_links_are_understood() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(store_page(&format!("https://chromewebstore.google.com/detail/dark-reader/{id}")), Some(("chrome", id.to_string())));
        assert_eq!(store_page(&format!("https://chromewebstore.google.com/detail/dark-reader/{id}?hl=en")), Some(("chrome", id.to_string())));
        assert_eq!(store_page(&format!("https://chrome.google.com/webstore/detail/{id}")), Some(("chrome", id.to_string())));
        assert_eq!(store_page(&format!("https://microsoftedge.microsoft.com/addons/detail/dark-reader/{id}")), Some(("edge", id.to_string())));
        assert_eq!(store_link(id), Some(("chrome", id.to_string())));
        for no in [
            format!("http://chromewebstore.google.com/detail/x/{id}"),
            format!("https://chromewebstore.google.com.evil.test/detail/x/{id}"),
            format!("https://evil.test/https://chromewebstore.google.com/detail/x/{id}"),
            "https://chromewebstore.google.com/category/extensions".to_string(),
            "https://chromewebstore.google.com/detail/x/tooshort".to_string(),
        ] {
            assert_eq!(store_page(&no), None, "{no}");
        }
        assert_eq!(store_link("not a link"), None);
    }

    #[test]
    fn the_engines_own_store_install_is_recognised() {
        // As the engine wrote it into the downloads list when "Add to Chrome" was pressed.
        let seen = "https://permanently-removed.invalid/?response=redirect&os=win&arch=x64&prod=chromiumcrx&prodchannel=&prodversion=159.0.4402.72&lang=en-US&acceptformat=crx3,puff&x=id%3Dknbdijoidekekidjjmfiacjpiphdicpj%26installsource%3Dondemand%26uc&authuser=0";
        assert_eq!(store_install_link(seen), Some(("chrome", "knbdijoidekekidjjmfiacjpiphdicpj".to_string())));
        let edge = "https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=redirect&x=id%3Dknbdijoidekekidjjmfiacjpiphdicpj%26installsource%3Dondemand%26uc";
        assert_eq!(store_install_link(edge).map(|e| e.0), Some("edge"));
        for no in ["https://example.com/file.crx", "https://example.com/?x=id%3Dtooshort&response=redirect", "https://example.com/?response=redirect&x=id%3DKNBDIJOIDEKEKIDJJMFIACJPIPHDICPZ"] {
            assert_eq!(store_install_link(no), None, "{no}");
        }
    }

    /// A .crx made the way the stores make them, so the check can be tried without the internet.
    fn made_crx(key: &rsa::RsaPrivateKey, archive: &[u8]) -> (Vec<u8>, String) {
        use rsa::pkcs8::EncodePublicKey;
        let public = key.to_public_key().to_public_key_der().unwrap().as_bytes().to_vec();
        let crx_id = Sha256::digest(&public)[..16].to_vec();
        let field = |number: u8, body: &[u8]| {
            let mut out = vec![number << 3 | 2];
            let mut len = body.len();
            while len >= 0x80 {
                out.push((len & 0x7f) as u8 | 0x80);
                len >>= 7;
            }
            out.push(len as u8);
            out.extend_from_slice(body);
            out
        };
        let signed = field(1, &crx_id);
        let mut hash = Sha256::new();
        hash.update(b"CRX3 SignedData\0");
        hash.update((signed.len() as u32).to_le_bytes());
        hash.update(&signed);
        hash.update(archive);
        let signature = key.sign(Pkcs1v15Sign::new::<Sha256>(), &hash.finalize()).unwrap();
        let proof = [field(1, &public), field(2, &signature)].concat();
        let mut header = field(2, &proof);
        // Field 10000 is written as a two-byte tag.
        header.extend_from_slice(&[0x82, 0xf1, 0x04]);
        let mut len = signed.len();
        while len >= 0x80 {
            header.push((len & 0x7f) as u8 | 0x80);
            len >>= 7;
        }
        header.push(len as u8);
        header.extend_from_slice(&signed);
        let mut file = b"Cr24".to_vec();
        file.extend_from_slice(&3u32.to_le_bytes());
        file.extend_from_slice(&(header.len() as u32).to_le_bytes());
        file.extend_from_slice(&header);
        file.extend_from_slice(archive);
        (file, id_of_key(&public))
    }

    #[test]
    fn a_store_file_is_checked_against_the_id_and_its_signature() {
        let mut rng = rand::thread_rng();
        let key = rsa::RsaPrivateKey::new(&mut rng, 1024).unwrap();
        let (file, id) = made_crx(&key, b"PK-archive-bytes");
        assert!(valid_id(&id));
        assert_eq!(check_crx(&file, &id), Ok(()));
        // Not the extension that was asked for.
        assert!(check_crx(&file, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
        // The contents changed after the publisher signed them.
        let mut changed = file.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert!(check_crx(&changed, &id).is_err());
        // Signed by somebody else's key, claiming the same id.
        let other = rsa::RsaPrivateKey::new(&mut rng, 1024).unwrap();
        let (forged, _) = made_crx(&other, b"PK-archive-bytes");
        assert!(check_crx(&forged, &id).is_err());
        // Not an extension file at all, or an old format.
        assert!(check_crx(b"PK\x03\x04zip", &id).is_err());
        let mut old = file;
        old[4] = 2;
        assert!(check_crx(&old, &id).is_err());
    }
}
