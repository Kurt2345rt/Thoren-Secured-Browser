//! Moving from the WebView2 Thoren. It kept what websites save (sign-ins and site storage) in
//! `Profile\EBWebView`; this engine keeps it in `Engine`. It is copied once, the first time this
//! engine runs for a profile. Thoren's own things (bookmarks, history, passwords, settings) are
//! already where this build reads them, and the old folder is left as it was.

use std::io;
use std::path::Path;

use serde_json::{json, Value};

/// The stores sites use. Nothing else of Edge's settings is taken.
const STORES: [&str; 4] = ["Network/Cookies", "Network/Cookies-journal", "Local Storage", "IndexedDB"];
/// Written once the move is done: clearing data later must not bring the old sign-ins back.
const DONE: &str = "moved-from-webview2";

/// Run before the engine starts for the profile in `profile_folder`.
pub fn move_sites_data(profile_folder: &Path) {
    let old = profile_folder.join("Profile").join("EBWebView");
    let new = profile_folder.join("Engine");
    if new.exists() || profile_folder.join(DONE).exists() || !old.join("Default").is_dir() {
        return;
    }
    // Put together beside it and renamed into place, so a copy cut short is tried again.
    let staging = profile_folder.join("Engine.moving");
    // The old engine's helpers can hold its files for a few seconds after the old browser closed,
    // and there is one chance: once this engine has a folder of its own, nothing is copied over it.
    let mut tries = 0;
    let moved = loop {
        let _ = std::fs::remove_dir_all(&staging);
        match copy_over(&old, &staging).and_then(|()| std::fs::rename(&staging, &new)) {
            Err(_) if tries < 30 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            result => break result,
        }
    };
    match moved {
        Ok(()) => {
            let _ = std::fs::write(profile_folder.join(DONE), "");
            thoren_core::log::write("Thoren Browser: sign-ins and site data moved from the old engine");
        }
        Err(e) => {
            thoren_core::log::write(format!("Thoren Browser: could not move site data from the old engine: {e}"));
            let _ = std::fs::remove_dir_all(&staging);
        }
    }
}

/// Deletes the old engine's copy, when the person clears their data: it holds sign-ins too.
pub fn forget_old(profile_folder: &Path) {
    let old = profile_folder.join("Profile");
    if old.join("EBWebView").is_dir() && !thoren_core::paths::is_reparse_point(&old) {
        let _ = std::fs::remove_dir_all(old);
    }
}

fn copy_over(old: &Path, new: &Path) -> io::Result<()> {
    std::fs::create_dir_all(new.join("Default"))?;
    // The key cookies are locked with (which Windows locks to this account).
    let state: Value = serde_json::from_slice(&std::fs::read(old.join("Local State"))?)?;
    if let Some(crypt) = state.get("os_crypt") {
        std::fs::write(new.join("Local State"), json!({ "os_crypt": crypt }).to_string())?;
    }
    for store in STORES {
        copy(&old.join("Default").join(store), &new.join("Default").join(store))?;
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            // Lock files belong to whoever has the store open; the engine makes its own.
            if entry.file_name() != "LOCK" {
                copy(&entry.path(), &to.join(entry.file_name()))?;
            }
        }
    } else if from.is_file() {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from, to)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_ins_move_once_and_only_the_key_of_edges_settings() {
        let dir = std::env::temp_dir().join(format!("thoren-move-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = dir.join("Profile").join("EBWebView");
        std::fs::create_dir_all(old.join("Default").join("Network")).unwrap();
        std::fs::create_dir_all(old.join("Default").join("Local Storage").join("leveldb")).unwrap();
        std::fs::write(old.join("Local State"), r#"{"os_crypt":{"encrypted_key":"abc"},"other":1}"#).unwrap();
        std::fs::write(old.join("Default").join("Network").join("Cookies"), "cookies").unwrap();
        std::fs::write(old.join("Default").join("Local Storage").join("leveldb").join("000003.log"), "site").unwrap();
        std::fs::write(old.join("Default").join("Local Storage").join("leveldb").join("LOCK"), "").unwrap();

        move_sites_data(&dir);

        let new = dir.join("Engine");
        assert_eq!(std::fs::read_to_string(new.join("Local State")).unwrap(), r#"{"os_crypt":{"encrypted_key":"abc"}}"#);
        assert_eq!(std::fs::read_to_string(new.join("Default").join("Network").join("Cookies")).unwrap(), "cookies");
        assert!(new.join("Default").join("Local Storage").join("leveldb").join("000003.log").is_file());
        assert!(!new.join("Default").join("Local Storage").join("leveldb").join("LOCK").exists());
        assert!(!dir.join("Engine.moving").exists() && old.join("Default").is_dir());
        // A second start leaves the new engine's data alone.
        std::fs::write(new.join("Default").join("Network").join("Cookies"), "newer").unwrap();
        move_sites_data(&dir);
        assert_eq!(std::fs::read_to_string(new.join("Default").join("Network").join("Cookies")).unwrap(), "newer");
        // Data cleared later: the old sign-ins do not come back.
        std::fs::remove_dir_all(&new).unwrap();
        move_sites_data(&dir);
        assert!(!new.exists());
        forget_old(&dir);
        assert!(!dir.join("Profile").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn files_the_old_engine_still_holds_are_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("thoren-move-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = dir.join("Profile").join("EBWebView");
        std::fs::create_dir_all(old.join("Default").join("Network")).unwrap();
        std::fs::write(old.join("Local State"), "{}").unwrap();
        let cookies = old.join("Default").join("Network").join("Cookies");
        std::fs::write(&cookies, "cookies").unwrap();
        // Opened so that nothing else may read it, as the engine does with its cookies.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&cookies).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            drop(held);
        });
        move_sites_data(&dir);
        release.join().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("Engine").join("Default").join("Network").join("Cookies")).unwrap(), "cookies");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
