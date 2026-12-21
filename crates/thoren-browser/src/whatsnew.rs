//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "New Tor window, Thoren x Tor: every page goes through the Tor network, nothing is kept, and it is found in the main menu. Tor is fetched in the background and kept up to date, and it only runs while a Tor window is open.",
    "Discord presence has switches for what friends see, with a preview of exactly what is sent. A Tor window shows only that you are using Thoren with Tor.",
    "Your screen's real refresh rate is read from Windows, so 180 Hz screens are listed correctly.",
    "Calm sounds and music are smoother (no more crackle), and the Sound panel is cleaner. Two new keyboard sounds, Kalimba and Bamboo, make an even grid.",
    "The profile menu and the Update, mic and star buttons in the address bar are lined up."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.1.19";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
