//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "A new Extensions panel, like Chrome and Brave: your extensions in a list, a pin button for each, and a three dots menu with Options, Turn off, Manage and Remove.",
    "Pinned extensions sit in the toolbar and open their small window under the button, so an ad blocker such as Adwipe works the way it does in other browsers.",
    "An extension that asks for the active tab now hears about the page you are on.",
    "Two new themes: Thoren Pearl (light) and Thoren Tint (dark, coloured by your accent). The tab strip and toolbar show the window glass on Windows 11, and are solid on Windows 10.",
    "Switching the companion off now also closes its page view, so it uses no memory."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.16";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
