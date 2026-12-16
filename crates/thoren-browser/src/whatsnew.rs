//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Privacy and security is one page with tabs and three protection levels: Less secured, Default and Highly secured. Fake virus pages are blocked, downloads get a Microsoft Defender check, and you can view a site's certificate.",
    "AI Controls: one switch blocks every AI feature, or allow them one by one.",
    "Personalization Studio: your own colours, Compact or Spacious, fonts, saved looks, and a toolbar you arrange by dragging. RGB lights can be switched off.",
    "A softer light theme, and new living wallpapers: Live sky (follows your clock), Golden sunset, Sunny clouds and Balloons.",
    "Search in Settings jumps to the setting. Closing your last tab offers a new one, and Thoren can ask to be your main browser.",
    "Fixes: toolbar clipping, the close button with side tabs, a tighter toolbar, flicker, feeding a napping companion, and more.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.6";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
