//! Checks every finished download with the Thoren engine.

use std::path::{Path, PathBuf};
use std::sync::Once;

use thoren_core::scanner::{self, Verdict};
use tao::event_loop::EventLoopProxy;

use crate::Ev;

/// Takes the file out of use: "setup.exe" becomes "setup.exe.dangerous", which Windows will not run.
fn defang(path: &Path) -> std::io::Result<PathBuf> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut target = path.with_file_name(format!("{name}.dangerous"));
    let mut n = 1;
    while target.exists() && n < 100 {
        target = path.with_file_name(format!("{name} ({n}).dangerous"));
        n += 1;
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

/// The harmless test file every antivirus is checked with, in two halves so that no file of ours
/// reads as it.
const EICAR_A: &[u8] = b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$";
const EICAR_B: &[u8] = b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";

/// The test file as its makers define it: those 68 bytes first, then at most some blank space.
fn is_test_virus(data: &[u8]) -> bool {
    data.len() <= 128
        && data.strip_prefix(EICAR_A).and_then(|r| r.strip_prefix(EICAR_B)).is_some_and(|r| r.iter().all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x1a)))
}

/// Why these bytes must not be kept, looking inside zips (and zips inside them) too.
fn harmful(data: &[u8], depth: u8) -> Option<String> {
    if is_test_virus(data) {
        return Some("EICAR antivirus test file".into());
    }
    if depth > 0 && thoren_core::signatures::contains(&thoren_core::signatures::Key128::from_bytes(&scanner::hash_bytes(data))) {
        return Some("Known malware (SHA-256 match)".into());
    }
    if depth < 3 && data.starts_with(b"PK\x03\x04") {
        return crate::unzip::contents(data).iter().find_map(|inner| harmful(inner, depth + 1)).map(|why| if depth == 0 { format!("{why}, inside the zip") } else { why });
    }
    None
}

/// The largest download read whole to be looked into.
const LOOK_INTO: u64 = 64 * 1024 * 1024;

fn inside(path: &Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > LOOK_INTO {
        return None;
    }
    harmful(&std::fs::read(path).ok()?, 0)
}

/// Windows answers these when the antivirus holds a file back or has taken it away.
fn virus_error(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(225 | 226))
}

/// True when a file that has just arrived is already gone, or the antivirus will not let it be read.
pub fn taken_by_antivirus(path: &Path) -> bool {
    std::fs::File::open(path).err().is_some_and(|e| virus_error(&e) || e.kind() == std::io::ErrorKind::NotFound)
}

pub const TAKEN: &str = "Your antivirus stopped this file.";

/// The first layer: what can be refused the moment a download starts, before a byte is saved.
pub fn refused_at_start(name: &Path, dangerous_site: bool) -> Option<&'static str> {
    if dangerous_site {
        return Some("It comes from a site known to be dangerous.");
    }
    let name = name.file_name()?.to_string_lossy().to_lowercase();
    if name.contains('\u{202E}') {
        return Some("Its name uses a hidden trick to disguise what it is.");
    }
    // "invoice.pdf.exe": made to look like a document and be a program.
    let mut parts = name.rsplit('.').map(str::trim);
    let (last, before) = (parts.next()?, parts.next()?);
    let program = ["exe", "scr", "com", "pif", "bat", "cmd", "vbs", "vbe", "js", "jse", "wsf", "hta", "ps1", "msi", "cpl", "lnk"].contains(&last);
    let paper = ["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "jpg", "jpeg", "png", "gif", "mp3", "mp4", "txt", "zip"].contains(&before);
    (program && paper && parts.next().is_some()).then_some("Its name pretends to be a document, but it is a program.")
}

/// Harmful for certain: it is deleted, and only renamed out of use if Windows will not delete it.
fn stop(path: &Path, why: &str) -> (PathBuf, &'static str, String) {
    if std::fs::remove_file(path).is_ok() || !path.exists() {
        return (path.to_path_buf(), "blocked", format!("{why}. Thoren deleted it."));
    }
    match defang(path) {
        Ok(moved) => (moved, "blocked", why.to_string()),
        Err(_) => (path.to_path_buf(), "warning", format!("{why}. It could not be removed: delete it and do not open it.")),
    }
}

/// What to do with a file: its new place, the state for the downloads panel and the reason.
fn judge(path: &Path) -> (PathBuf, &'static str, String) {
    if let Some(why) = inside(path) {
        return stop(path, &why);
    }
    let found = scanner::inspect(path);
    match found.verdict {
        Verdict::Clean => (path.to_path_buf(), "done", String::new()),
        Verdict::Suspicious => (path.to_path_buf(), "warning", found.reason),
        Verdict::Malware => stop(path, &found.reason),
    }
}

/// Every download gets a second opinion from the Defender engine already on the PC. It only reports
/// here; a file it names is deleted the same way as one Thoren names.
fn second_look(found: (PathBuf, &'static str, String)) -> (PathBuf, &'static str, String) {
    let (path, state, why) = found;
    if state == "blocked" || !thoren_core::defender::available() {
        return (path, state, why);
    }
    if !thoren_core::defender::scan_file(&path).0 {
        return (path, state, why);
    }
    stop(&path, "Microsoft Defender says this file is a threat")
}

/// Files that can run or change things when opened.
const PROGRAMS: &[&str] = &["exe", "msi", "msix", "appx", "bat", "cmd", "ps1", "vbs", "js", "jar", "scr", "com", "lnk", "reg", "hta", "iso", "img"];

/// A program sent over plain http could have been swapped on the way, even by a clean scan's reckoning.
fn unencrypted_program(url: &str, path: &Path) -> bool {
    url.len() > 7 && url.as_bytes()[..7].eq_ignore_ascii_case(b"http://")
        && path.extension().is_some_and(|e| PROGRAMS.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

const SENT_IN_THE_OPEN: &str = "This program came over an unencrypted connection, so it could have been changed on the way. Open it only if you trust where it came from.";

/// Waits briefly for WebView2's final rename and Windows Defender's initial lock on large EXEs to clear.
fn wait_until_readable(path: &Path) -> bool {
    for _ in 0..50 {
        if std::fs::File::open(path).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::fs::File::open(path).is_ok()
}

/// Runs in the background; the result arrives as `Ev::Scanned`.
pub fn check(path: PathBuf, url: String, defender: bool, proxy: EventLoopProxy<Ev>) {
    static SIGNATURES: Once = Once::new();
    std::thread::spawn(move || {
        let scan_path = path.clone();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            SIGNATURES.call_once(thoren_core::signatures::load);
            if !wait_until_readable(&scan_path) {
                if taken_by_antivirus(&scan_path) {
                    return (scan_path, "blocked", TAKEN.to_string());
                }
                return (
                    scan_path,
                    "warning",
                    "Download finished, but the file was still busy during scanning. Verify it before opening.".to_string(),
                );
            }
            let found = judge(&scan_path);
            if defender { second_look(found) } else { found }
        }));

        let (now, mut state, mut why) = match outcome {
            Ok(res) => res,
            Err(_) => (
                path.clone(),
                "warning",
                "Scanner could not inspect this large file completely. Open only if you trust the source.".to_string(),
            ),
        };

        // The antivirus can act while the file is being looked at.
        if state == "done" && taken_by_antivirus(&now) {
            (state, why) = ("blocked", TAKEN.to_string());
        }
        if state == "done" && unencrypted_program(&url, &now) {
            (state, why) = ("warning", SENT_IN_THE_OPEN.to_string());
        }
        if state != "done" {
            thoren_core::log::write(format!("Thoren Browser: download {state}: {why}"));
        }
        let _ = proxy.send_event(Ev::Scanned(path, now, state, why));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_over_plain_http_are_pointed_out() {
        assert!(unencrypted_program("http://a.test/setup.exe", Path::new("setup.EXE")));
        assert!(!unencrypted_program("https://a.test/setup.exe", Path::new("setup.exe")));
        assert!(!unencrypted_program("http://a.test/photo.jpg", Path::new("photo.jpg")));
        assert!(!unencrypted_program("blob:x", Path::new("setup.exe")));
    }

    #[test]
    fn some_downloads_are_refused_before_they_start() {
        for bad in ["invoice.pdf.exe", "photo.JPG.scr", "song.mp3 .bat", "a\u{202E}fdp.exe"] {
            assert!(refused_at_start(Path::new(bad), false).is_some(), "{bad}");
        }
        for good in ["setup.exe", "report.pdf", "jquery.min.js", "node-v24.1.0.msi", "photos.zip", "backup.tar.gz"] {
            assert_eq!(refused_at_start(Path::new(good), false), None, "{good}");
        }
        assert!(refused_at_start(Path::new("setup.exe"), true).is_some());
    }

    #[test]
    fn the_test_virus_is_known_plain_or_zipped() {
        // Only ever in memory: written to disk it would set off the antivirus of whoever builds.
        let virus = [EICAR_A, EICAR_B].concat();
        assert!(is_test_virus(&virus));
        assert!(is_test_virus(&[&virus[..], b"\r\n"].concat()));
        assert!(!is_test_virus(&[b"about: ", &virus[..]].concat()));
        assert!(!is_test_virus(&[&virus[..], b" and more"].concat()));
        let zip = crate::unzip::stored("eicar.com", &virus);
        assert_eq!(harmful(&zip, 0).as_deref(), Some("EICAR antivirus test file, inside the zip"));
        assert!(harmful(&crate::unzip::stored("a.zip", &zip), 0).is_some());
        assert_eq!(harmful(&crate::unzip::stored("notes.txt", b"hello"), 0), None);
        assert_eq!(harmful(b"hello", 0), None);
    }

    #[test]
    fn known_malware_is_deleted_and_clean_files_are_left_alone() {
        let dir = std::env::temp_dir().join(format!("thoren-download-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Keeps the made-up signature below out of the real list.
        thoren_core::paths::set_data_dir_override(Some(dir.join("data")));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let clean = dir.join("notes.txt");
        std::fs::write(&clean, b"hello").unwrap();
        assert_eq!(judge(&clean), (clean.clone(), "done", String::new()));

        let disguised = dir.join("invoice.pdf.cmd");
        std::fs::write(&disguised, b"@echo off\r\n").unwrap();
        assert_eq!(judge(&disguised).1, "warning");

        // Plain text that only this test calls malware. A real test virus such as EICAR would make
        // Windows Defender raise an alert on every build.
        let bad = dir.join("sample.com");
        std::fs::write(&bad, b"harmless sample for the Thoren download test").unwrap();
        let hash = scanner::sha256(&bad).unwrap();
        thoren_core::signatures::import([hash.as_str()]);
        let (now, state, _) = judge(&bad);
        assert_eq!(state, "blocked");
        assert_eq!(now, bad);
        assert!(!bad.exists(), "harmful files are deleted");
        assert!(taken_by_antivirus(&bad));
        assert!(!taken_by_antivirus(&clean));

        thoren_core::paths::set_data_dir_override(None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
