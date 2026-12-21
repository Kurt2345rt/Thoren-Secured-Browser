//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Tor rework: a new animated Thoren x Tor logo with the official Tor onion. The two logos glide together and merge with a soft pulse. The wolf tears up as the onion comes close, and its eyes heat up when they merge. Hover over the logo to see it again.",
    "The Tor page has a new background: a quiet network of relays, with a line that crosses it now and then. The text stays easy to read.",
    "The Tor button and menu entry now use the real Tor onion."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.1.21";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
