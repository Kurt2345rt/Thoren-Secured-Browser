//! Browser extensions, using the engine's own support. Off until you turn it on. An extension is
//! added from an unpacked folder (one with a manifest.json), copied into the browser's own folder
//! so a later change to the original cannot slip in unnoticed.
//!
//! An extension can read and change the pages you visit, so adding one always asks first, and the
//! question is a Windows box that no page can click.

use std::io::Read;
use std::path::{Path, PathBuf};

use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Sign, RsaPublicKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler, ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use wry::WebViewExtWindows;

use crate::{store, App, Ev};

/// What a folder says about itself.
#[derive(Debug, PartialEq)]
struct Manifest {
    name: String,
    /// The page its button or its settings would open.
    page: String,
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
    let name = v.get("name")?.as_str()?.to_string();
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
    Some(Manifest { name, page, everywhere, powers })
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
        if id_of_key(key) != id {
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
            return Ok(());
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

fn profile(core: &ICoreWebView2) -> Option<ICoreWebView2Profile7> {
    unsafe { core.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast().ok() }
}

/// Extension ids and the page each one opens, remembered when it was added.
fn pages_file() -> PathBuf {
    home().join("pages.json")
}

fn pages() -> serde_json::Map<String, Value> {
    std::fs::read(pages_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

unsafe fn id_of(e: &ICoreWebView2BrowserExtension) -> String {
    let mut p = PWSTR::null();
    if e.Id(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

/// Reads the installed extensions and hands the list to the settings tab. `then` may first act on
/// the one with the given id.
fn list(core: &ICoreWebView2, tab: u32, proxy: EventLoopProxy<Ev>, then: Option<(String, &'static str)>) {
    let Some(profile) = profile(core) else {
        let _ = proxy.send_event(Ev::Extensions(tab, json!({"error": "This PC's web engine is too old for extensions."})));
        return;
    };
    let again = core.clone();
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, found| {
        result?;
        let Some(found) = found else { return Ok(()) };
        let known = pages();
        let mut out = Vec::new();
        unsafe {
            let mut count = 0u32;
            found.Count(&mut count)?;
            for i in 0..count {
                let e = found.GetValueAtIndex(i)?;
                let id = id_of(&e);
                let mut name = PWSTR::null();
                let mut on = BOOL::default();
                e.Name(&mut name)?;
                e.IsEnabled(&mut on)?;
                let name = take_pwstr(name);
                if let Some((_, what)) = then.as_ref().filter(|(wanted, _)| *wanted == id) {
                    let (core, proxy) = (again.clone(), proxy.clone());
                    if *what == "remove" {
                        let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                            list(&core, tab, proxy.clone(), None);
                            Ok(())
                        }));
                        e.Remove(&done)?;
                    } else {
                        let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                            list(&core, tab, proxy.clone(), None);
                            Ok(())
                        }));
                        e.Enable(!on.as_bool(), &done)?;
                    }
                    return Ok(());
                }
                // The engine's own built-in ones are not yours to manage.
                if known.contains_key(&id) {
                    out.push(json!({"id": id, "name": name, "on": on.as_bool(), "page": known.get(&id).and_then(Value::as_str).unwrap_or("")}));
                }
            }
        }
        let _ = proxy.send_event(Ev::Extensions(tab, json!({"list": out})));
        Ok(())
    }));
    unsafe {
        let _ = profile.GetBrowserExtensions(&handler);
    }
}

impl App {
    /// Commands from the settings page.
    pub(crate) fn extension_command(&mut self, tab: u32, cmd: &str, v: &Value) {
        if !self.extensions_on {
            self.tab_script(tab, "window.extList && extList({off: true})");
            return;
        }
        let core = self.chrome.webview();
        let id = v.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        match cmd {
            "ext-list" => list(&core, tab, self.proxy.clone(), None),
            "ext-toggle" => list(&core, tab, self.proxy.clone(), Some((id, "toggle"))),
            "ext-remove" => {
                if crate::ask("Remove this extension?") {
                    list(&core, tab, self.proxy.clone(), Some((id, "remove")));
                }
            }
            "ext-open" => {
                if let Some(page) = pages().get(&id).and_then(Value::as_str).filter(|p| !p.is_empty()) {
                    if id.chars().all(|c| c.is_ascii_lowercase()) {
                        let url = format!("chrome-extension://{id}/{page}");
                        self.open_tab(&url, false);
                    }
                }
            }
            "ext-add" => self.add_extension(tab),
            "ext-add-file" => self.add_extension_file(tab),
            "ext-store" => match store_link(v.get("link").and_then(Value::as_str).unwrap_or("")) {
                Some((store, id)) => self.extension_from_store(tab, store, id),
                None => crate::message_box("That is not a link to an extension on the Chrome Web Store or Edge Add-ons."),
            },
            _ => {}
        }
    }

    fn add_extension(&mut self, tab: u32) {
        let Some(folder) = rfd::FileDialog::new().set_title("Choose the extension's folder (it has manifest.json in it)").pick_folder() else { return };
        let Some(m) = manifest(&folder) else {
            crate::message_box("That folder is not an extension: it has no usable manifest.json.\n\nIf you downloaded a .zip, unzip it first.");
            return;
        };
        if !crate::ask(&format!("Add \"{}\"?\n\n{}\n\nOnly add extensions you got from someone you trust.", m.name, reach_words(&m))) {
            return;
        }
        self.install_extension(tab, &folder, m.page);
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
            Err(why) => crate::message_box(&why),
        }
    }

    /// Unpacks a .zip or .crx, asks what it can do, and adds it.
    fn open_extension_file(&mut self, tab: u32, file: &Path) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let temp = home().join(format!("opening-{stamp}"));
        let mut left = 200 * 1024 * 1024;
        let unpacked = crate::unzip::unpack(file, &temp, &mut left);
        // Some zips hold everything in one folder.
        let folder = std::fs::read_dir(&temp).ok().and_then(|mut d| {
            let first = d.next()?.ok()?;
            (d.next().is_none() && first.path().is_dir()).then(|| first.path())
        });
        let folder = [Some(temp.clone()), folder].into_iter().flatten().find(|f| manifest(f).is_some());
        match (unpacked, folder.as_deref().and_then(manifest)) {
            (Err(why), _) => crate::message_box(&why),
            (Ok(()), Some(m)) => {
                if crate::ask(&format!("Add \"{}\"?\n\n{}\n\nOnly add extensions you got from someone you trust.", m.name, reach_words(&m))) {
                    self.install_extension(tab, folder.as_deref().unwrap_or(&temp), m.page);
                }
            }
            (Ok(()), None) => crate::message_box("That file is not an extension: it has no usable manifest.json."),
        }
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// The part after you said yes.
    pub(crate) fn install_extension(&mut self, tab: u32, folder: &Path, page: String) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let copy = home().join(stamp.to_string());
        let mut left = 200 * 1024 * 1024;
        if copy_tree(folder, &copy, &mut left).is_err() {
            let _ = std::fs::remove_dir_all(&copy);
            crate::message_box("The extension could not be copied. Is the folder very big?");
            return;
        }
        let core = self.chrome.webview();
        let Some(profile) = profile(&core) else { return };
        let (again, proxy) = (core.clone(), self.proxy.clone());
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, added| {
            match (result, added) {
                (Ok(()), Some(e)) => {
                    let mut known = pages();
                    known.insert(unsafe { id_of(&e) }, json!(page));
                    let _ = std::fs::write(pages_file(), Value::Object(known).to_string());
                    list(&again, tab, proxy.clone(), None);
                }
                _ => {
                    let _ = proxy.send_event(Ev::Extensions(tab, json!({"error": "The engine could not load that extension."})));
                }
            }
            Ok(())
        }));
        unsafe {
            if profile.AddBrowserExtension(&HSTRING::from(copy.as_os_str()), &handler).is_err() {
                crate::message_box("The extension could not be loaded.");
            }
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
        assert_eq!(manifest(&dir), Some(Manifest { name: "Test".into(), page: "p.html".into(), everywhere: true, powers: Vec::new() }));
        std::fs::write(dir.join("manifest.json"), r#"{"manifest_version":3,"name":"Small","host_permissions":["https://a.test/*"],"permissions":["storage","cookies","webRequest","webRequestBlocking"]}"#).unwrap();
        let small = manifest(&dir).unwrap();
        assert!(!small.everywhere);
        assert_eq!(small.powers, ["your cookies", "your web traffic"], "plain words, and none twice");
        assert!(reach_words(&small).contains("It can also use your cookies, your web traffic."));
        let _ = std::fs::remove_dir_all(&dir);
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
