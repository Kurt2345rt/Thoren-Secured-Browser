//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Profiles: each person gets their own history, bookmarks, passwords and settings, with a name and a picture.",
    "A new welcome, with a choice of Simple or Gaming mode.",
    "Thoren AI in the side panel, off until you turn it on. Free models run on your own PC.",
    "A check that tells you whether your PC can run the AI, and a way to remove it again.",
    "Safety: password leak check and health, a stop for sign-ins on the wrong site, new website warning and secure DNS.",
    "Reader view and read aloud (F9).",
    "Real site logos on the new tab page, and a clearer page when a site cannot be reached.",
    "The menu now stays with its button when the window changes size.",
    "New: a Privacy Policy and Terms of use.",
    "Kids profiles: a family password, safe websites with their real logos, screen time that a parent can add to or stop for the day, and a readable list of what they visited.",
    "Choosing a profile from the Profiles tab opens it at once, and says so if it cannot.",
    "The browser looks right at small window sizes.",
    "Gaming mode: the Thoren wolf blinks with RGB eyes on the home page and in the switch animation.",
    "A cleaner home page: weather, calendar and news wait behind Show widgets.",
    "Logos that are all white now show on a dark square, and tabs no longer look asleep.",
    "Fixed: password boxes on the Profiles tab could not be typed in.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.2";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
