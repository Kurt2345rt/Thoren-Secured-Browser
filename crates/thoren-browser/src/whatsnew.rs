//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "The new tab page keeps your sites to three rows and adds pages when they fill up, with a sliding animation.",
    "A new installer and uninstaller, where you choose the folder.",
    "The Privacy Policy and Terms of Use changed on 17 December 2026: downloads, opened files and installing.",
    "Safer downloads: harmful files are blocked and deleted, also inside zips.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.13";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
