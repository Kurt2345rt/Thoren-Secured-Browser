//! Protection levels: one press sets the protection switches together. They are the same switches
//! as on their own pages, so any of them can still be changed afterwards; the level then reads as
//! your own. Blocking known harmful sites and checking downloads stay on in every level.

use serde_json::{json, Value};

use crate::store::Settings;

/// Each switch with what "less" and "high" make of it. "default" is what Thoren comes with.
const SWITCHES: &[(&str, bool, bool)] = &[
    ("site_watch", true, true),
    ("scare_guard", true, true),
    ("defender_downloads", true, true),
    ("block_ads", true, true),
    ("popup_guard", true, true),
    ("download_ask", true, true),
    ("wrong_site_stop", true, true),
    ("https_only", false, true),
    ("redirect_guard", false, true),
    ("overlay_guard", false, true),
    ("block_3p_cookies", false, true),
    ("fingerprint", false, true),
    ("webrtc_protect", false, true),
    ("clean_links", false, true),
    ("skip_redirects", false, true),
    ("send_gpc", false, true),
    ("lan_guard", false, true),
    ("tunnel_warn", false, true),
    ("link_check", false, true),
    ("devtools_warning", false, true),
    ("block_clipboard", false, true),
    ("notify_guard", false, true),
    ("safety_score", true, true),
    ("new_site_warn", false, true),
    ("block_camera", false, true),
    ("block_location", false, true),
    ("block_notifications", false, true),
    ("autoplay_block", false, true),
];

/// What a level sets every switch to. None for a name that is not a level.
pub fn values(level: &str) -> Option<Vec<(&'static str, Value)>> {
    let fresh = Settings::default().to_json();
    let mut all: Vec<(&'static str, Value)> = SWITCHES
        .iter()
        .map(|&(key, less, high)| {
            let value = match level {
                "less" => json!(less),
                "high" => json!(high),
                _ => fresh[key].clone(),
            };
            (key, value)
        })
        .collect();
    all.push(("secure_dns", json!(if level == "high" { "quad9" } else { "off" })));
    matches!(level, "less" | "default" | "high").then_some(all)
}

/// The level the switches are at now, or "custom".
pub fn current(s: &Settings) -> &'static str {
    let now = s.to_json();
    ["default", "less", "high"]
        .into_iter()
        .find(|level| {
            values(level).is_some_and(|all| {
                // Any secure DNS provider counts as high.
                all.iter().all(|(key, want)| if *key == "secure_dns" { (now[*key] != json!("off")) == (*want != json!("off")) } else { now[*key] == *want })
            })
        })
        .unwrap_or("custom")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_applied_and_recognised() {
        let mut s = Settings::default();
        assert_eq!(current(&s), "default");
        for level in ["less", "high", "default"] {
            for (key, value) in values(level).unwrap() {
                assert!(s.set_any(key, &value), "{key}");
            }
            assert_eq!(current(&s), level);
        }
        s.set_any("block_ads", &json!(false));
        assert_eq!(current(&s), "custom");
        assert!(values("nonsense").is_none());
    }

    #[test]
    fn harmful_sites_stay_blocked_in_every_level() {
        for level in ["less", "default", "high"] {
            let all = values(level).unwrap();
            for key in ["site_watch", "scare_guard", "defender_downloads"] {
                assert!(all.iter().any(|(k, v)| *k == key && *v == json!(true)), "{level} {key}");
            }
        }
    }
}
