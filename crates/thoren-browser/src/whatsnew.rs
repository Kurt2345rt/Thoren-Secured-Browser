//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Drop a file on Thoren to see it: pictures, videos, music, text, code and PDF.",
    "A better video player: full screen, skip 10 seconds and speed control.",
    "Other files show their name and size, with buttons to open them or find them.",
    "Fixed: YouTube full screen could be cut off at the bottom.",
    "Focus mode: the toolbar and side tabs slide in and move the page, so nothing is covered.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.10";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
