//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Glance: Alt+click a link to preview it on top of the page. Close it, or keep it as a tab.",
    "Ctrl+Shift+U copies the address of the page, without tracking tags.",
    "Neater buttons and file icons, a cleaner History page, the wolf on Thoren AI and Shields, and every shortcut listed in Settings.",
    "Fixed: the main browser button opened File Explorer instead of Windows Settings.",
    "The Search button on the new tab page is round again.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.8";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
