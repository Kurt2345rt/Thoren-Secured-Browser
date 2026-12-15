//! What each version changed, shown once after an update. A test makes sure the running version
//! has its notes, so a release cannot go out without them.

pub const NOTES: &[&str] = &[
    "Companions, much bigger: adopt up to five (wolf, fox, panda, rabbit, dragon; the first is free). Each grows slowly through 32 forms over about a year, with a bar for the next form.",
    "Your companion can now come along on websites, standing in a corner of the page. It says hi and gives tips. Right-click it to hide it on a site, for an hour or on full-screen videos. Off until you turn it on.",
    "Real food traits, a Kitchen with 176 recipes, care (bath, brush, play ball, walks, naps) with bars that show when you can do it again, games, tricks and daily quests.",
    "Illness and a Pharmacy: too much sugar for 10 days gives diabetes, and there are 15 medicines. Nothing is ever fatal.",
    "Buying asks first and lets you choose how many, never more than you can afford. A daily gift and Feed all hungry make five companions easy to look after.",
    "Everything is drawn: no emoji. A crate of food is found every 100 blocked ads and trackers. All of it is kept on this PC only.",
];

/// The version these notes are for.
#[cfg(test)]
pub const FOR: &str = "2.0.0.4";

#[cfg(test)]
mod tests {
    #[test]
    fn this_version_has_its_notes() {
        assert_eq!(super::FOR, crate::updates::VERSION, "write the notes for this version");
    }
}
