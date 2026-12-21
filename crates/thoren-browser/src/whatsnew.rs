//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Adding an extension is asked in a card inside the browser, always in front, instead of a Windows box. Removing one too.",
    "Only one copy of an extension is kept: adding one you have says so, and copies you already have are removed.",
    "At most 5 extensions can be pinned, and a narrow window shows fewer, so the toolbar stays tidy.",
    "The Extensions panel, an extension window and the Cast window open at the same distance under the toolbar, and only one is open at a time.",
    "The Thoren Pearl and Thoren Tint themes of 2.0.0.16 are taken out again."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.17";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
