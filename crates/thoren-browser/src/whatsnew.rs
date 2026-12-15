//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "New: Cub, a wolf cub companion in the corner of the new tab page. Every 25 ads and trackers Thoren blocks, it finds food. Feed it, buy more with bones, and watch it grow through 32 forms.",
    "Cub has about 70 foods and drinks, many reactions and sounds, daily streaks, and remembers its birthday from the day you adopt it. It is kept on this PC only, and you can hide it.",
    "A sidebar for the normal browser, off until you turn it on (Settings or the menu).",
    "Thoren AI can now answer questions from the web, with sources. It stays off until you turn it on.",
    "Closing the last tab asks if you want to leave Thoren.",
    "The wolf blinks on the normal home page, and Show widgets looks and moves better.",
    "Fixed: ticking apps in the sidebar menu no longer flickers.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.3";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
