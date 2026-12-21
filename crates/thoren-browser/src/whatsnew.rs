//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "New Home panel in the sidebar, and a Black hole new tab scene that is drawn again from scratch.",
    "Customize new tab is reorganised into Page and Background, and the frame rate of moving backgrounds is a slider that snaps to your screen's rate, up to Match screen.",
    "Switches can be dragged as well as clicked. Every slider has a reset button, and the ad blocker has an Off, Standard and Strict slider.",
    "Choose the download folder in Windows' own folder window, instead of typing a path.",
    "Rounded page corners, slim scrollbars, vertical tab options with a grow-in animation, and the mouse pointer hides while you type.",
    "Graphite is the first theme and amber is the new default accent. Five new keyboard sounds and six click sounds, shown in an even grid.",
    "Reset settings now needs a 3 second hold, so a slip of the mouse does not undo everything."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.18";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
