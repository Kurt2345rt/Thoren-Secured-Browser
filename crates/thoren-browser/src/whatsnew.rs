//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Fixed: a site showing Google's sign-in box no longer closes the browser.",
    "Fixed: after a see-through theme, the space around pages stays solid.",
    "Thoren now draws pages with its own copy of Chromium instead of Microsoft's WebView2. Your bookmarks, passwords, history and settings came along.",
    "Harder to attack: other programs can no longer start Thoren with hidden switches, and Google's ad features are off.",
    "Camera, microphone and location questions have an Only this time answer.",
    "Secure DNS with Quad9 is on for new setups, and Google Safe Browsing works with your own key.",
    "Cleaner glass themes, gentle new animations, and pages that start faster.",
    "Preload pages works now. Downloading several files asks first instead of saving only one.",
    "For gamers: games opened from a link are left alone, and Thoren never asks to read another program's memory.",
    "A new setup and uninstall program.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "3.0.0.1";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
