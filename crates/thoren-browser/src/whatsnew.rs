//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "The basic AI is much better: it follows on from what you just said (\"are you sure?\", \"why?\", \"turn it off\"), understands misspelling, plays games, writes little stories and knows more without going online. Still a small helper, not a big AI.",
    "It can also set timers and keep notes, be taught your own answers, and remember past chats if you turn that on.",
    "Stronger pop-up blocking, risky app links are blocked, and ad hiding no longer slows a page while it loads.",
    "More on the right-click menu: define a word, read aloud, Google Lens for pictures, copy a clean address, save as PDF, night mode and more.",
    "Your companion on websites: drag it to any corner, look after it right in its card, and hear it talk (you can mute it). Shake it if you dare.",
    "Also: clearer forms for each animal, a nap gives 50 energy, energy drinks, its age, and the Cast button now stays on its video.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.5";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
