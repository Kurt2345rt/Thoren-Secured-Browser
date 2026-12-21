//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Pressing Add on a Chrome Web Store or Edge Add-ons page now installs the extension through Thoren: it gets the extension, checks it is its publisher's own file, shows what it can do and asks. It no longer ends as a failed file in Downloads.",
    "Settings, Extensions has a box to add an extension from a store link.",
    "A blocked pop-up shows a card: Allow once, Always trust or Keep blocking. The address is checked before it opens.",
    "Pop-ups opened by a click you just made work again, such as on Gmail, and signing in with Google, Microsoft or Apple returns you to the site.",
    "The link check no longer takes the keyboard from the page, so highlighted text stays blue and can be copied.",
    "Cast and Extensions buttons stay in the toolbar and can be moved in Settings. A new Cast delay setting, and the picture is sent as soon as the screen makes it.",
    "If the page engine stops, Thoren restarts by itself with your tabs back.",
    "Passwords: no second pop-up from the engine, and a new switch signs you in right after filling.",
    "The gaming sidebar can be hidden, quick access rows sit closer, and the companion can be turned off from its corner.",
    "Video chunks from YouTube and other video sites skip the request filter, which cuts stalls."
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.15";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
