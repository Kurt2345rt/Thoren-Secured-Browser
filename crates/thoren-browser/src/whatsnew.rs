//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Safer downloads: harmful files are blocked and deleted, also inside zips.",
    "Files that pretend to be documents, or come from dangerous sites, are refused at once.",
    "Focus mode: the toolbar and side tabs slide in and move the page, so nothing is covered.",
    "Drop a file on Thoren to see it: pictures, videos, music, text, code and PDF.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.11";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
