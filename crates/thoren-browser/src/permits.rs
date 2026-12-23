//! What each site may use (camera, microphone, location and the like). The engine has no question of
//! its own, so Thoren asks, remembers the answer per site and lists it in Settings.

use std::path::PathBuf;

use serde_json::{json, Map, Value};
use thoren_engine::PermissionKind;

use crate::{shields, store, App, Mode};

/// What can be granted: its number in the list, its name, and how the question puts it.
const KINDS: [(PermissionKind, u32, &str, &str); 7] = [
    (PermissionKind::Microphone, 1, "Microphone", "use your microphone"),
    (PermissionKind::Camera, 2, "Camera", "use your camera"),
    (PermissionKind::Geolocation, 3, "Location", "know where you are"),
    (PermissionKind::Notifications, 4, "Notifications", "send you notifications"),
    (PermissionKind::ClipboardRead, 5, "Read what you copied", "read what you copied"),
    (PermissionKind::Midi, 6, "MIDI devices", "use your MIDI devices"),
    // A second download from a page asks first; without this it was refused without a word.
    (PermissionKind::AutomaticDownloads, 7, "Several downloads", "download several files"),
];

fn known(kind: PermissionKind) -> Option<&'static (PermissionKind, u32, &'static str, &'static str)> {
    KINDS.iter().find(|k| k.0 == kind)
}

/// Screen sharing: asked for every time, never remembered.
fn screen(kinds: &[PermissionKind]) -> bool {
    !kinds.is_empty() && kinds.iter().all(|k| *k == PermissionKind::DisplayCapture)
}

/// "use your camera and use your microphone", or None when one of them is never granted.
fn wants(kinds: &[PermissionKind]) -> Option<String> {
    if screen(kinds) {
        return Some("see your whole screen".into());
    }
    let phrases: Option<Vec<&str>> = kinds.iter().map(|k| known(*k).map(|k| k.3)).collect();
    phrases.filter(|p| !p.is_empty()).map(|p| p.join(" and "))
}

/// The engine's own name for what it remembers about one kind.
fn engine_name(kind: PermissionKind) -> &'static str {
    match kind {
        PermissionKind::Camera => "media_stream_camera",
        PermissionKind::Microphone => "media_stream_mic",
        PermissionKind::Geolocation => "geolocation",
        PermissionKind::Notifications => "notifications",
        PermissionKind::ClipboardRead => "clipboard",
        PermissionKind::Midi => "midi_sysex",
        PermissionKind::AutomaticDownloads => "automatic_downloads",
        _ => "",
    }
}

/// What the engine still remembers from last time that Thoren does not: it keeps every answer for
/// good, "Only this time" included. Read from the profile's settings file.
pub fn engine_leftovers(profile: &std::path::Path) -> Vec<(String, PermissionKind)> {
    let theirs: Value = std::fs::read(profile.join("Preferences")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    leftovers(&theirs, &read())
}

fn leftovers(theirs: &Value, ours: &Map<String, Value>) -> Vec<(String, PermissionKind)> {
    let kept = &theirs["profile"]["content_settings"]["exceptions"];
    let mut out = Vec::new();
    for (kind, ..) in KINDS {
        for (pattern, rule) in kept[engine_name(kind)].as_object().into_iter().flatten() {
            let allowed = match rule["setting"].as_i64() {
                Some(1) => true,
                Some(2) => false,
                _ => continue,
            };
            let Ok(url) = url::Url::parse(pattern.split(',').next().unwrap_or_default()) else { continue };
            let origin = url.origin().ascii_serialization();
            if stored(ours, &origin, kind) != Some(allowed) {
                out.push((origin, kind));
            }
        }
    }
    out
}

fn file() -> PathBuf {
    store::browser_dir().join("permissions.json")
}

/// {site: {number: allowed}}
fn read() -> Map<String, Value> {
    std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write(all: Map<String, Value>) {
    let _ = std::fs::write(file(), Value::Object(all).to_string());
}

fn site_of(origin: &str) -> String {
    origin.trim_end_matches('/').to_ascii_lowercase()
}

fn stored(all: &Map<String, Value>, origin: &str, kind: PermissionKind) -> Option<bool> {
    all.get(&site_of(origin))?.get(known(kind)?.1.to_string())?.as_bool()
}

fn remember(origin: &str, kinds: &[PermissionKind], allowed: bool) {
    let mut all = read();
    let site = all.entry(site_of(origin)).or_insert_with(|| json!({}));
    for kind in kinds.iter().filter_map(|k| known(*k)) {
        site[kind.1.to_string()] = allowed.into();
    }
    write(all);
}

/// Takes one answer back: the site asks again next time.
pub fn forget(origin: &str, number: u32) {
    let mut all = read();
    let site = site_of(origin);
    if let Some(answers) = all.get_mut(&site).and_then(Value::as_object_mut) {
        answers.remove(&number.to_string());
        if answers.is_empty() {
            all.remove(&site);
        }
        write(all);
    }
}

/// For the settings page.
pub fn list() -> Vec<Value> {
    let mut out = Vec::new();
    for (origin, answers) in read() {
        for (number, allowed) in answers.as_object().into_iter().flatten() {
            let Some(kind) = KINDS.iter().find(|k| k.1.to_string() == *number) else { continue };
            out.push(json!({"origin": origin, "kind": kind.1, "name": kind.2, "allowed": allowed.as_bool().unwrap_or(false)}));
        }
    }
    out
}

/// A question waiting for your answer.
pub(crate) struct Question {
    tab: u32,
    ask: u64,
    origin: String,
    kinds: Vec<PermissionKind>,
}

impl App {
    pub(crate) fn permission_asked(&mut self, tab: u32, ask: u64, origin: String, kinds: Vec<PermissionKind>) {
        let Some(private) = self.tab_private(tab) else { return };
        // Private tabs neither use nor add remembered answers.
        let all = if private { Map::new() } else { read() };
        let once = |k: &PermissionKind| known(*k).is_some_and(|k| self.once_allowed.contains(&(tab, site_of(&origin), k.1))).then_some(true);
        let answers: Vec<Option<bool>> = kinds.iter().map(|k| stored(&all, &origin, *k).or_else(|| once(k))).collect();
        if wants(&kinds).is_none() || answers.contains(&Some(false)) {
            return self.answer_permission(tab, ask, false);
        }
        if answers.iter().all(|a| *a == Some(true)) {
            return self.answer_permission(tab, ask, true);
        }
        self.permission_queue.push_back(Question { tab, ask, origin, kinds });
        self.next_permission_question();
    }

    /// The questions of a tab that is moving to another window, the one on screen included.
    pub(crate) fn take_questions(&mut self, tab: u32) -> Vec<Question> {
        let mut theirs = Vec::new();
        if self.permission_asking.as_ref().is_some_and(|q| q.tab == tab) {
            theirs.extend(self.permission_asking.take());
            if self.mode == Mode::Notice {
                self.hide_overlay(false);
            }
        }
        let (moving, staying): (Vec<_>, Vec<_>) = std::mem::take(&mut self.permission_queue).into_iter().partition(|q| q.tab == tab);
        theirs.extend(moving);
        self.permission_queue = staying.into();
        theirs
    }

    /// Questions that came with a tab from another window.
    pub(crate) fn add_questions(&mut self, questions: Vec<Question>) {
        if !questions.is_empty() {
            self.permission_queue.extend(questions);
        }
        self.next_permission_question();
    }

    fn next_permission_question(&mut self) {
        if self.permission_asking.is_some() && self.mode == Mode::Notice {
            return;
        }
        // Another card took the question's place: that is a no, for this time.
        if let Some(old) = self.permission_asking.take() {
            self.answer_permission(old.tab, old.ask, false);
        }
        let Some(question) = self.permission_queue.pop_front() else { return };
        let host = shields::host_of(&question.origin);
        let (title, text, buttons): (String, String, &[(&str, &str)]) = if screen(&question.kinds) {
            (
                format!("Share your screen with {host}?"),
                "It will see everything on all your screens, not only this page, and may hear your PC's sound, until you stop it there or close the tab.".to_string(),
                &[("perm-yes", "Share screen"), ("perm-no", "Cancel")],
            )
        } else {
            (
                format!("Allow {host}?"),
                format!("It wants to {}. You can change this later in Settings, Site permissions.", wants(&question.kinds).unwrap_or_default()),
                &[("perm-yes", "Allow"), ("perm-once", "Only this time"), ("perm-no", "Block")],
            )
        };
        self.permission_asking = Some(question);
        self.ask_bar(&title, &text, buttons);
    }

    pub(crate) fn permission_answer(&mut self, answer: &str) {
        let question = self.permission_asking.take();
        self.hide_overlay(true);
        if let Some(q) = question {
            let once = answer == "perm-once";
            let allowed = once || answer == "perm-yes";
            if once {
                // Kept only while this tab stays on this site (forget_once).
                self.once_allowed.extend(q.kinds.iter().filter_map(|k| known(*k)).map(|k| (q.tab, site_of(&q.origin), k.1)));
            } else if self.tab_private(q.tab) == Some(false) {
                remember(&q.origin, &q.kinds, allowed);
            }
            if allowed && screen(&q.kinds) {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == q.tab) {
                    t.screen_allowed = true;
                }
            }
            self.answer_permission(q.tab, q.ask, allowed);
        }
        self.next_permission_question();
    }

    /// Drops a tab's "Only this time" answers once it has moved to another site.
    pub(crate) fn forget_once(&mut self, tab: u32, now: &str) {
        let here = url::Url::parse(now).map(|u| site_of(&u.origin().ascii_serialization())).unwrap_or_default();
        let gone: Vec<(String, u32)> = self.once_allowed.iter().filter(|(t, site, _)| *t == tab && *site != here).map(|(_, site, n)| (site.clone(), *n)).collect();
        self.once_allowed.retain(|(t, site, _)| *t != tab || *site == here);
        if gone.is_empty() {
            return;
        }
        // The engine kept these too: it asks again, unless another tab has them or they are remembered.
        let all = read();
        let again: Vec<(String, PermissionKind)> = gone
            .into_iter()
            .filter(|(site, n)| !self.once_allowed.iter().any(|(_, s, m)| s == site && m == n))
            .filter_map(|(site, n)| KINDS.iter().find(|k| k.1 == n).map(|k| (site, k.0)))
            .filter(|(site, kind)| stored(&all, site, *kind) != Some(true))
            .collect();
        thoren_engine::reset_permissions(&again);
    }

    /// Settings, Site permissions, Remove: the site asks again.
    pub(crate) fn revoke(&mut self, origin: &str, number: u32) {
        forget(origin, number);
        let site = site_of(origin);
        self.once_allowed.retain(|(_, s, n)| *s != site || *n != number);
        if let Some(k) = KINDS.iter().find(|k| k.1 == number) {
            thoren_engine::reset_permissions(&[(site, k.0)]);
        }
    }

    fn tab_private(&self, tab: u32) -> Option<bool> {
        self.tabs.iter().chain(self.side_apps()).find(|t| t.id == tab).map(|t| t.private)
    }

    fn answer_permission(&self, tab: u32, ask: u64, allowed: bool) {
        if let Some(view) = self.tabs.iter().chain(self.side_apps()).find(|t| t.id == tab).and_then(|t| t.view.get()) {
            view.answer_permission(ask, allowed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_name_what_is_asked() {
        assert_eq!(wants(&[PermissionKind::Camera, PermissionKind::Microphone]).as_deref(), Some("use your camera and use your microphone"));
        assert_eq!(wants(&[PermissionKind::DisplayCapture, PermissionKind::DisplayCapture]).as_deref(), Some("see your whole screen"));
        assert_eq!(wants(&[PermissionKind::DisplayCapture, PermissionKind::Camera]), None);
        assert_eq!(wants(&[]), None);
    }

    #[test]
    fn what_only_the_engine_remembers_is_undone() {
        // "Only this time" leaves an allow in the engine; a remembered block is the same in both.
        let engine = json!({"profile": {"content_settings": {"exceptions": {
            "geolocation": {"https://once.example:443,*": {"setting": 1}, "https://kept.example:443,*": {"setting": 1}},
            "notifications": {"https://kept.example:443,*": {"setting": 2}},
            "automatic_downloads": {"http://127.0.0.1:8766,*": {"setting": 2}},
            "site_engagement": {"https://once.example:443,*": {"setting": {}}},
        }}}});
        let ours = json!({"https://kept.example": {"3": true, "4": false}});
        let mut again = leftovers(&engine, ours.as_object().unwrap());
        again.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(again, [("http://127.0.0.1:8766".to_string(), PermissionKind::AutomaticDownloads), ("https://once.example".to_string(), PermissionKind::Geolocation)]);
    }
}
