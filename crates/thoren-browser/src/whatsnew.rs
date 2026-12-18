//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "The new tab page remembers which page of sites you were on.",
    "Selecting text no longer opens the link safety card. Only real addresses are checked, and Thoren speaks up only if one is dangerous.",
    "The new tab page keeps your sites to three rows and adds pages when they fill up, with a sliding animation.",
    "A new installer and uninstaller, where you choose the folder."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.14";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
