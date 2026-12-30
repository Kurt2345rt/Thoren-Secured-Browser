//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "New: an Edge edition. The same Thoren on the Edge engine that comes with Windows, much smaller, with its own installer on the Releases page.",
    "On Netflix, the standalone edition offers to open the page in Microsoft Edge, which can play it.",
    "Open files with Thoren: drag them onto it, or pick Thoren under Open with. The new video player has speed, picture, subtitle, repeat and playlist controls, and volume up to 200%.",
    "Right-click Thoren on the taskbar for New window, private and Tor windows, and your recent pages and files.",
    "Small tabs show playing, muted and camera badges. The toolbar and sidebar no longer zoom with the page.",
    "Smoother switches, choices and sliders, and a cleaner look for cards and buttons.",
    "Fixed: with High contrast on, the open tab's edge was cut off and search bars drew a square box.",
    "Fixed: the tab underline after changing fonts, the frame rate slider and the sidebar switches.",
    "Fixed: the Link Check card showed a scroll bar although there was room for all of it.",
    "Fixed: clicking Thoren could show nothing for several seconds, often after an update. Its window now comes up right away while it loads.",
    "Fixed: with a see-through theme, the sidebar could start as a plain strip without its apps.",
    "Thoren Shields uses Brave's and uBlock Origin's block lists: fewer ads and trackers, and a warning before malware sites.",
    "YouTube without ads now starts much sooner.",
    "Stricter pop-up blocking: a new window needs a link you clicked, or a sign-in, payment or share page.",
    "Pressing X closes at once, switching tabs no longer flashes, and Alt+Tab shows the Thoren logo.",
    "Hold Back or Forward, slide onto a page and let go to open it.",
    "Fixed: a site showing Google's sign-in box no longer closes the browser.",
    "Fixed: after a see-through theme, the space around pages stays solid.",
    "Thoren now draws pages with its own copy of Chromium instead of Microsoft's WebView2. Your bookmarks, passwords, history and settings came along.",
    "Harder to attack: other programs can no longer start Thoren with hidden switches, and Google's ad features are off.",
    "Camera, microphone and location questions have an Only this time answer.",
    "Secure DNS with Quad9 is on for new setups, and Google Safe Browsing works with your own key.",
    "Cleaner glass themes, gentle new animations, and pages that start faster.",
    "Preload pages works now. Downloading several files asks first instead of saving only one.",
    "For gamers: games opened from a link are left alone, and Thoren never asks to read another program's memory.",
    "A new setup and uninstall program.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "3.0.0.7";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
