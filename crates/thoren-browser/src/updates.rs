//! New versions. The browser asks GitHub for the latest release: nothing about you is sent.
//!
//! With "Update automatically" on (it starts off), or when you press "Update now", it fetches the
//! installer and runs it, but only if the maker signed exactly that file as that version. A release
//! put up without the signing key, an altered file or an older one offered as new is refused.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use crate::Proxy;
use thoren_core::{fileio, log, updater};

use crate::{multiwindow::Request, store, App, Ev, Mode};

/// This browser's version, as on the Releases page. Raise it with every release.
pub const VERSION: &str = "3.0.0.7";

const LATEST: &str = "https://api.github.com/repos/Kurt2345rt/Thoren-Secured-Browser/releases/latest";
pub const PAGE: &str = "https://github.com/Kurt2345rt/Thoren-Secured-Browser/releases/latest";
/// Release files are only ever taken from here.
const DOWNLOADS: &str = "https://github.com/Kurt2345rt/Thoren-Secured-Browser/releases/download/";
/// The newest release's files, whatever its tag. GitHub does not limit these.
const NEWEST: &str = "https://github.com/Kurt2345rt/Thoren-Secured-Browser/releases/latest/download/";
/// The public half of the maker's release key (`FeedTool keygen`). While it is empty, nothing
/// installs itself and the Update button opens the Releases page.
const KEY: &str = include_str!("../update_key.xml");
const INSTALLER: &str = crate::identity::INSTALLER;
/// The signed description of that installer. Each edition has its own, so it only ever updates to
/// itself: the standalone one keeps the names Thoren has always used.
const MANIFEST: &str = if cfg!(feature = "edge") { "update-edge.txt" } else { "update.txt" };
const SIGNATURE: &str = if cfg!(feature = "edge") { "update-edge.txt.sig" } else { "update.txt.sig" };
/// The setup program carries the whole browser, Chromium included.
const BIGGEST: u64 = 400 * 1024 * 1024;
/// Where the browser's own setup records its folder.
const SETUP_KEY: &str = crate::identity::SETUP_KEY;

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// The installer, its signed description and the signature. None if the release lacks one.
    files: Option<[String; 3]>,
}

/// A downloaded and checked installer.
#[derive(Debug)]
pub struct Fetched {
    installer: PathBuf,
    manifest: Vec<u8>,
    signature: Vec<u8>,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Downloading,
    Ready(Fetched),
    Failed(String),
}

#[derive(Default)]
pub struct Update {
    release: Option<Release>,
    stage: Stage,
    /// "Update now" was pressed: install as soon as it has arrived.
    now: bool,
    /// Install as the browser closes, and open it again.
    restart: bool,
}

/// The three (or four, for a patch such as 1.9.3.1) numbers at the end of a release tag such as "Security-Browser-(1.8.0)".
fn numbers(tag: &str) -> Option<Vec<u32>> {
    let trimmed = tag.trim_end_matches(|c: char| !c.is_ascii_digit());
    let last = trimmed.rsplit(|c: char| !(c.is_ascii_digit() || c == '.')).next()?;
    let mut parts = last.trim_start_matches('.').split('.').map(|p| p.parse::<u32>().ok());
    let mut found = vec![parts.next()??, parts.next()??, parts.next()??];
    if let Some(patch) = parts.next() {
        found.push(patch?);
    }
    parts.next().is_none().then_some(found)
}

/// The release in GitHub's answer, when it is newer than `current`.
pub(crate) fn newer(answer: &[u8], current: &str) -> Option<Release> {
    let release: Value = serde_json::from_slice(answer).ok()?;
    let latest = numbers(release.get("tag_name")?.as_str()?)?;
    if latest <= numbers(current)? {
        return None;
    }
    let file = |name: &str| {
        release.get("assets")?.as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"].as_str().filter(|u| u.starts_with(DOWNLOADS)).map(str::to_string)
    };
    let files = || Some([file(INSTALLER)?, file(MANIFEST)?, file(SIGNATURE)?]);
    Some(Release { version: latest.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."), files: files() })
}

/// Once a release key is built in, only a release that key signed is announced: someone else who
/// gets into the GitHub account cannot even make the Update button appear.
fn trusted(release: &Release, key: &str, fetch: impl Fn(&str) -> Result<Vec<u8>, String>) -> bool {
    if key.trim().is_empty() {
        return true;
    }
    let Some([_, manifest, signature]) = &release.files else { return false };
    let (Ok(manifest), Ok(signature)) = (fetch(manifest), fetch(signature)) else { return false };
    updater::signed(&manifest, &signature, key) && names_version(&manifest, &release.version)
}

/// Is this the description of that version, and not of an older one put up again?
fn names_version(manifest: &[u8], version: &str) -> bool {
    manifest.starts_with(format!("thoren-browser-update\nversion {version}\n").as_bytes())
}

/// The version a signed description names, and nothing else about it.
fn version_in(manifest: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(manifest).ok()?;
    let mut lines = text.lines();
    (lines.next()? == "thoren-browser-update").then_some(())?;
    let version = lines.next()?.strip_prefix("version ")?;
    numbers(version).map(|n| n.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."))
}

/// GitHub allows its lookup only 60 times an hour from one internet address, which everyone on a
/// school or office network shares, and then says no. The newest release's own files have no such
/// limit, and the signed description names the version, so they are read instead.
fn latest_from_files(current: &str, fetch: impl Fn(&str) -> Result<Vec<u8>, String>, key: &str) -> Result<Option<Release>, String> {
    let manifest = fetch(&format!("{NEWEST}{MANIFEST}"))?;
    let version = version_in(&manifest).ok_or("The newest release has no update description.")?;
    if numbers(&version) <= numbers(current) {
        return Ok(None);
    }
    let files = [INSTALLER, MANIFEST, SIGNATURE].map(|name| format!("{NEWEST}{name}"));
    let release = Release { version, files: Some(files) };
    Ok(Some(release).filter(|r| trusted(r, key, &fetch)))
}

fn latest() -> Result<Option<Release>, String> {
    match updater::download(LATEST) {
        Ok(answer) => Ok(newer(&answer, VERSION).filter(|release| trusted(release, KEY, updater::download))),
        // Most often the limit above.
        Err(_) => latest_from_files(VERSION, updater::download, KEY),
    }
}

/// A copy from the Microsoft Store: the Store updates it, so Thoren must not update itself.
pub fn from_store() -> bool {
    std::env::current_exe().is_ok_and(|exe| in_store_folder(&exe))
}

fn in_store_folder(exe: &Path) -> bool {
    exe.components().any(|part| part.as_os_str().eq_ignore_ascii_case("WindowsApps"))
}

/// Only the official build updates itself: a development build must not install the releases over
/// itself. Each release holds ThorenBrowserSetup.exe (small: it downloads the browser), the browser
/// as one file, and update.txt with update.txt.sig (FeedTool). See package.ps1 -Official -Setup.
const OWN_RELEASES: bool = crate::identity::OFFICIAL;
const NOT_YET: &str = "This development build does not update itself.";

/// Looks at the start, then a few times a day until there is news.
pub fn check(proxy: Proxy) {
    if !OWN_RELEASES || from_store() {
        return;
    }
    std::thread::spawn(move || loop {
        if let Ok(Some(release)) = latest() {
            let _ = proxy.send_event(Ev::NewVersion(release));
            break;
        }
        std::thread::sleep(Duration::from_secs(6 * 3600));
    });
}

pub fn check_now(proxy: Proxy) {
    std::thread::spawn(move || {
        let answer = if OWN_RELEASES { latest() } else { Err(NOT_YET.to_string()) };
        let _ = proxy.send_event(Ev::UpdateAnswer(answer));
    });
}

/// Downloads a release's installer into `folder`, refusing anything the maker did not sign.
fn fetch(release: &Release, folder: &Path) -> Result<Fetched, String> {
    const REFUSED: &str = "This update is not signed by Thoren's maker, so it was not installed.";
    let [installer, manifest, signature] = release.files.as_ref().ok_or("This release cannot be installed by itself.")?;
    let (manifest, signature) = (updater::download(manifest)?, updater::download(signature)?);
    // Checked before the big download, and again with it.
    if !updater::signed(&manifest, &signature, KEY) {
        return Err(REFUSED.into());
    }
    let bytes = updater::download_up_to(installer, BIGGEST, Duration::from_secs(900))?;
    if !updater::genuine_release(&manifest, &signature, KEY, &release.version, &bytes) {
        return Err(REFUSED.into());
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let installer = folder.join(INSTALLER);
    fileio::write_atomic(&installer, &bytes).map_err(|e| e.to_string())?;
    Ok(Fetched { installer, manifest, signature })
}

/// The folder of a stand-alone install this copy runs from. A copy that came with Thoren Antivirus,
/// or one run from somewhere else, is updated by its own setup instead.
pub(crate) fn own_install() -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(SETUP_KEY).ok()?;
    let folder = PathBuf::from(key.get_value::<String, _>("InstallLocation").ok()?);
    let running = std::env::current_exe().ok()?.parent()?.canonicalize().ok()?;
    (folder.canonicalize().ok()? == running).then_some(folder)
}

impl App {
    fn can_install(&self) -> bool {
        !KEY.trim().is_empty() && self.update.release.as_ref().is_some_and(|r| r.files.is_some()) && own_install().is_some()
    }

    pub(crate) fn found_update(&mut self, release: Release) {
        let news = self.update.release.as_ref().is_none_or(|r| r.version != release.version);
        if !news {
            return;
        }
        self.new_version = release.version.clone();
        self.update.release = Some(release);
        self.update.stage = Stage::Idle;
        self.push_state();
        if self.settings.b("auto_update") && self.can_install() {
            self.fetch_update();
        } else if self.mode == Mode::None {
            // Said once, and never over something else that is open. The button stays.
            self.show_update();
        }
    }

    pub(crate) fn update_answer(&mut self, answer: Result<Option<Release>, String>) {
        match answer {
            Ok(Some(release)) => {
                self.found_update(release);
                self.show_update();
            }
            Ok(None) => self.ask_bar("Thoren is up to date", &format!("Version {VERSION} is the newest."), &[("close", "OK")]),
            Err(e) => {
                log::write(format!("Thoren Browser: could not check for updates: {e}"));
                self.ask_bar("Could not check for updates", "GitHub could not be reached. Try again later.", &[("close", "OK")]);
            }
        }
    }

    /// The card behind the Update button.
    pub(crate) fn show_update(&mut self) {
        let Some(release) = &self.update.release else {
            self.open_tab(PAGE, false);
            return;
        };
        let (stage, why) = match &self.update.stage {
            Stage::Idle => ("idle", ""),
            Stage::Downloading => ("downloading", ""),
            Stage::Ready(_) => ("ready", ""),
            Stage::Failed(why) => ("failed", why.as_str()),
        };
        let card = json!({"version": release.version, "stage": stage, "why": why, "can": self.can_install(), "auto": self.settings.b("auto_update")});
        let (w, _) = self.size();
        let (x, y) = (w - self.edge() - 376.0, self.edge() + self.top_h() + 8.0);
        self.show_overlay(Mode::Notice, x, y, 360.0, 230.0, format!("showUpdate({card})"));
        self.popup = "update";
    }

    fn fetch_update(&mut self) {
        if matches!(self.update.stage, Stage::Downloading | Stage::Ready(_)) || !self.can_install() {
            return;
        }
        let Some(release) = self.update.release.clone() else { return };
        self.update.stage = Stage::Downloading;
        let (folder, proxy) = (store::browser_dir().join("update"), self.proxy.clone());
        std::thread::spawn(move || {
            let _ = proxy.send_event(Ev::UpdateFetched(fetch(&release, &folder)));
        });
    }

    pub(crate) fn update_fetched(&mut self, result: Result<Fetched, String>) {
        let ready = result.is_ok();
        self.update.stage = match result {
            Ok(fetched) => Stage::Ready(fetched),
            Err(why) => {
                log::write(format!("Thoren Browser: the update was not installed: {why}"));
                Stage::Failed(why)
            }
        };
        if std::mem::take(&mut self.update.now) && ready {
            self.update.restart = true;
            self.requests.push(Request::Quit);
        } else if self.popup == "update" || (ready && self.mode == Mode::None) {
            self.show_update();
        }
    }

    /// A button or the tick box on the update card.
    pub(crate) fn update_command(&mut self, command: &str, ticked: bool) {
        match command {
            "update-now" if matches!(self.update.stage, Stage::Ready(_)) => {
                self.update.restart = true;
                self.requests.push(Request::Quit);
            }
            "update-now" if self.can_install() => {
                self.update.now = true;
                if matches!(self.update.stage, Stage::Failed(_)) {
                    self.update.stage = Stage::Idle;
                }
                self.fetch_update();
                self.show_update();
            }
            "update-now" | "update-notes" => {
                self.hide_overlay(false);
                self.open_tab(PAGE, false);
            }
            "update-auto" => {
                self.change_setting("auto_update", &json!(ticked));
                if ticked {
                    self.fetch_update();
                }
                self.show_update();
            }
            _ => {}
        }
    }

    /// As the browser closes: runs the installer if you asked for it now, or if updates are
    /// automatic and this is the last window.
    pub(crate) fn install_on_exit(&mut self, other_windows: bool) {
        if !(self.update.restart || (self.settings.b("auto_update") && !other_windows)) {
            return;
        }
        let (Stage::Ready(fetched), Some(release), Some(folder)) = (&self.update.stage, &self.update.release, own_install()) else { return };
        // Looked at once more, in case the file changed since it was downloaded.
        let Ok(bytes) = std::fs::read(&fetched.installer) else { return };
        if !updater::genuine_release(&fetched.manifest, &fetched.signature, KEY, &release.version, &bytes) {
            return;
        }
        let mut setup = std::process::Command::new(&fetched.installer);
        setup.arg("--quiet").arg(format!("--dir={}", folder.display()));
        if self.update.restart {
            setup.arg("--launch");
        }
        if let Err(e) = setup.spawn() {
            log::write(format!("Thoren Browser: the update could not be started: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, assets: &[(&str, &str)]) -> Vec<u8> {
        let assets: Vec<Value> = assets.iter().map(|(name, url)| json!({"name": name, "browser_download_url": url})).collect();
        json!({"tag_name": tag, "assets": assets}).to_string().into_bytes()
    }

    #[test]
    fn a_store_copy_is_known_by_its_folder() {
        assert!(super::in_store_folder(std::path::Path::new(r"C:\Program Files\WindowsApps\Thoren_2.0.5.0_x64__abc\ThorenBrowser.exe")));
        assert!(!super::in_store_folder(std::path::Path::new(r"C:\Users\a\AppData\Local\Programs\ThorenBrowser\ThorenBrowser.exe")));
    }

    #[test]
    fn only_a_higher_version_is_news() {
        let version = |tag: &str, current: &str| newer(&release(tag, &[]), current).map(|r| r.version);
        assert_eq!(version("Security-Browser-(1.9.0)", "1.8.0").as_deref(), Some("1.9.0"));
        assert_eq!(version("Security-Browser-(1.10.0)", "1.9.5").as_deref(), Some("1.10.0"));
        assert_eq!(version("v2.0.0", "1.8.0").as_deref(), Some("2.0.0"));
        for same_or_older in ["Security-Browser-(1.8.0)", "Security-Browser-(1.7.0)", "linux-v0.5.0"] {
            assert_eq!(version(same_or_older, "1.8.0"), None, "{same_or_older}");
        }
        assert_eq!(version("Thoren-Browser-(1.9.3.1)", "1.9.3").as_deref(), Some("1.9.3.1"));
        assert_eq!(version("Thoren-Browser-(1.9.3.1)", "1.9.3.1"), None);
        assert_eq!(version("Thoren-Browser-(1.9.4)", "1.9.3.1").as_deref(), Some("1.9.4"));
        for nonsense in ["Security-Browser", "1.8", "1.8.0.1.2", ""] {
            assert_eq!(version(nonsense, "1.0.0"), None, "{nonsense}");
        }
        assert!(newer(b"<html>rate limited</html>", "1.0.0").is_none());
    }

    #[test]
    fn a_release_the_maker_did_not_sign_is_not_even_announced() {
        let unsigned = Release { version: "1.9.0".into(), files: None };
        let faked = Release { version: "1.9.0".into(), files: Some(["a".into(), "b".into(), "c".into()]) };
        let junk = |_: &str| Ok(b"junk".to_vec());
        let key = "<RSAKeyValue><Modulus>sw==</Modulus><Exponent>AQAB</Exponent></RSAKeyValue>";
        assert!(!trusted(&unsigned, key, junk));
        assert!(!trusted(&faked, key, junk));
        // Without a key nothing can be checked, and nothing installs itself either.
        assert!(trusted(&unsigned, "", junk));
        let manifest = updater::release_manifest("1.9.0", b"x");
        assert!(names_version(manifest.as_bytes(), "1.9.0"));
        assert!(!names_version(manifest.as_bytes(), "2.0.0"));
    }

    #[test]
    fn the_built_in_key_can_be_read() {
        // A damaged key would silently turn every update away.
        assert!(KEY.trim().is_empty() || updater::parse_public_key(KEY).is_some());
    }

    #[test]
    fn installer_files_come_only_from_our_own_releases() {
        let ours = |name: &str| format!("{DOWNLOADS}Security-Browser-(1.9.0)/{name}");
        let (a, b, c) = (ours(INSTALLER), ours(MANIFEST), ours(SIGNATURE));
        let all = [(INSTALLER, a.as_str()), (MANIFEST, b.as_str()), (SIGNATURE, c.as_str())];
        let files = |assets: &[(&str, &str)]| newer(&release("v1.9.0", assets), "1.8.0").and_then(|r| r.files);
        assert!(files(&all).is_some());
        // Unsigned releases and files from elsewhere are only linked to, never installed.
        assert!(files(&all[..2]).is_none());
        let mut elsewhere = all;
        elsewhere[0].1 = "https://evil.example/ThorenBrowserSetup.exe";
        assert!(files(&elsewhere).is_none());
    }

    #[test]
    fn the_newest_files_are_read_when_github_will_not_answer() {
        let maker = updater::release_manifest("1.9.2", b"installer");
        let manifest = maker.as_bytes();
        assert_eq!(version_in(manifest).as_deref(), Some("1.9.2"));
        assert_eq!(version_in(b"something else\nversion 1.9.2\n"), None);
        assert_eq!(version_in(b"thoren-browser-update\nversion nonsense\n"), None);
        // No key built in: the description alone decides, and only a newer one is offered.
        let serve = |url: &str| if url.ends_with(MANIFEST) { Ok(manifest.to_vec()) } else { Err("not here".to_string()) };
        let found = latest_from_files("1.9.1", serve, "").unwrap().unwrap();
        assert_eq!(found.version, "1.9.2");
        assert!(found.files.unwrap()[0].starts_with(NEWEST));
        assert!(latest_from_files("1.9.2", serve, "").unwrap().is_none(), "the same version is not news");
        assert!(latest_from_files("1.10.0", serve, "").unwrap().is_none(), "an older release is not news");
        assert!(latest_from_files("1.9.1", |_: &str| Err("offline".to_string()), "").is_err());
        // With a key built in, a description nobody signed is refused.
        let unsigned = |url: &str| if url.ends_with(MANIFEST) { Ok(manifest.to_vec()) } else { Ok(b"not a signature".to_vec()) };
        assert!(latest_from_files("1.9.1", unsigned, include_str!("../update_key.xml")).unwrap().is_none());
    }}
