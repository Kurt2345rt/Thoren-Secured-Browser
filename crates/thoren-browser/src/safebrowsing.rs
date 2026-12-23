//! Google Safe Browsing, with the person's own Google API key. Chromium does the checking once it
//! has one: it keeps Google's list on this PC, asks Google only about addresses that may be on it,
//! as short fingerprints, and its warnings name Google.
//!
//! The key is sealed by Windows for this account (DPAPI), like the AI key, and is never handed back
//! to a page. It is read only as the engine starts (web_engine.rs), so a change needs a restart.

use std::path::PathBuf;

const PURPOSE: &[u8] = b"thoren-safe-browsing-key";

fn key_file() -> PathBuf {
    crate::store::browser_dir().join("safe-browsing-key.dat")
}

/// A Google API key as it is pasted, or nothing if that is not what it is.
fn clean_key(typed: &str) -> Option<&str> {
    let key = typed.trim();
    let plain = key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (plain && key.starts_with("AIza") && (30..=60).contains(&key.len())).then_some(key)
}

pub fn has_key() -> bool {
    key_file().is_file()
}

pub fn save_key(typed: &str) -> Result<(), &'static str> {
    let key = clean_key(typed).ok_or("That does not look like a Google API key. It starts with AIza.")?;
    let sealed = crate::vault::seal(key.as_bytes(), PURPOSE).ok_or("Windows could not encrypt the key.")?;
    let _ = std::fs::create_dir_all(crate::store::browser_dir());
    std::fs::write(key_file(), sealed).map_err(|_| "The key could not be saved.")
}

pub fn key() -> Option<String> {
    let sealed = std::fs::read(key_file()).ok()?;
    String::from_utf8(crate::vault::open(&sealed, PURPOSE)?).ok()
}

pub fn forget_key() {
    let _ = std::fs::remove_file(key_file());
}

#[cfg(test)]
mod tests {
    use super::clean_key;

    #[test]
    fn only_a_google_api_key_is_taken() {
        let key = format!("AIza{}", "x_-9".repeat(9));
        assert_eq!(clean_key(&format!("  {key} \n")), Some(key.as_str()));
        let spaced = format!("{key} more");
        let accented = format!("{key}\u{e9}");
        for wrong in ["", "AIza", "sk-ant-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", spaced.as_str(), accented.as_str()] {
            assert_eq!(clean_key(wrong), None, "{wrong}");
        }
    }
}
