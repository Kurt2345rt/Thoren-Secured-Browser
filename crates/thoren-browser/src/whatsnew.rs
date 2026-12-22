//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Stormfang: design your own layout. Move the tabs, address bar, bookmarks, sidebar, side panel and toolbar buttons, resize them and save it, in Settings under Appearance.",
    "Hold or right-click Back or Forward to see where a tab has been, and jump straight there.",
    "New add-on themes, see-through windows with sliders, more home page layouts and sidebar styles, and a new Customize panel.",
    "The screen reader can translate what it reads, search a picture with Thoren Lens, and say what a QR code would really do.",
    "Thoren AI keeps more of the chat in mind, and you can teach it your own answers.",
    "Thoren shows its own notices instead of Windows boxes, and dragging a tab out to a new window is faster.",
    "Fingerprint protection gives each site slightly different answers about your PC, new every time Thoren starts.",
    "Copied passwords are kept out of the clipboard history and cleared after a minute.",
    "Security fix: a tab dragged out of a Tor window can no longer open outside Tor.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.1.0.0";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
