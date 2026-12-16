//! Past chats with Thoren AI, so you can go back to them. Off unless you turn on "Remember chats";
//! then they stay in one file of your profile, on this PC, until you delete them. A chat used while
//! a private tab was in front is not saved.

use std::path::PathBuf;

use serde_json::{json, Value};

const MOST_CHATS: usize = 50;
const MOST_MESSAGES: usize = 100;
const MOST_BYTES: usize = 1_500_000;

fn file() -> PathBuf {
    crate::store::browser_dir().join("chats.json")
}

/// The saved chats, the latest first.
pub fn load() -> Vec<Value> {
    std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(all: &[Value]) {
    if all.is_empty() {
        let _ = std::fs::remove_file(file());
        return;
    }
    let _ = std::fs::create_dir_all(crate::store::browser_dir());
    let _ = thoren_core::fileio::write_atomic(&file(), json!(all).to_string().as_bytes());
}

fn text_of(message: &Value) -> &str {
    message.get("text").and_then(Value::as_str).unwrap_or("")
}

fn mine(message: &Value) -> bool {
    message.get("me").and_then(Value::as_bool).unwrap_or(false)
}

/// Puts a chat in front, replacing its earlier copy. The oldest go when there is too much.
pub fn keep(all: &mut Vec<Value>, id: &str, messages: &[Value], now: i64) {
    if id.is_empty() || id.len() > 32 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return;
    }
    let kept: Vec<Value> = messages
        .iter()
        .filter(|m| !text_of(m).trim().is_empty())
        .map(|m| json!({"me": mine(m), "text": text_of(m).chars().take(20_000).collect::<String>()}))
        .collect();
    let Some(first) = kept.iter().find(|m| mine(m)) else { return };
    let title: String = text_of(first).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let from = kept.len().saturating_sub(MOST_MESSAGES);
    all.retain(|c| c["id"] != id);
    all.insert(0, json!({"id": id, "at": now, "title": title, "messages": kept[from..]}));
    all.truncate(MOST_CHATS);
    while all.len() > 1 && json!(all).to_string().len() > MOST_BYTES {
        all.pop();
    }
}

/// What the panel lists: no message texts, only what names each chat.
pub fn listed(all: &[Value]) -> Value {
    all.iter().map(|c| json!({"id": c["id"], "title": c["title"], "at": c["at"], "count": c["messages"].as_array().map_or(0, Vec::len)})).collect()
}

/// "what did we talk about", "do you remember what i said about the trip": the thing asked about,
/// empty for all of it. None when it is not such a question.
pub fn asked_about(typed: &str) -> Option<String> {
    let text = typed.trim().to_lowercase();
    let text = text.trim_end_matches(['?', '.', '!']).trim();
    let all = ["what did we talk about", "what did we talk about last time", "what were we talking about", "what did i ask you", "what did i ask you last time", "what did i say last time", "do you remember our conversation", "do you remember our chat", "do you remember what we talked about", "do you remember what i said", "what was our last chat", "go back to our last chat"];
    if all.contains(&text) {
        return Some(String::new());
    }
    ["what did we say about ", "what did we talk about regarding ", "do you remember what i said about ", "do you remember what we said about ", "did we talk about ", "have we talked about ", "what did i ask about "]
        .iter()
        .find_map(|lead| text.strip_prefix(lead))
        .map(|about| about.trim().trim_start_matches("the ").trim_start_matches("my ").to_string())
        .filter(|about| !about.is_empty())
}

/// An answer from what was said before: in this chat (`now`) and in the saved ones.
pub fn recall(now: &[Value], all: &[Value], id: &str, about: &str) -> Option<String> {
    let older = all.iter().filter(|c| c["id"] != id).filter_map(|c| c["messages"].as_array());
    let everything: Vec<&[Value]> = std::iter::once(now).chain(older.map(Vec::as_slice)).collect();
    let short = |text: &str| {
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.chars().count() > 140 { format!("{}\u{2026}", t.chars().take(140).collect::<String>()) } else { t }
    };
    if about.is_empty() {
        let asked: Vec<String> = everything.iter().flat_map(|chat| chat.iter().rev().filter(|m| mine(m) && asked_about(text_of(m)).is_none())).take(6).map(|m| format!("\u{2022} {}", short(text_of(m)))).collect();
        return (!asked.is_empty()).then(|| format!("The latest things you asked me:\n{}", asked.join("\n")));
    }
    let wanted: Vec<String> = about.split_whitespace().map(str::to_lowercase).collect();
    let mut found = Vec::new();
    for chat in everything {
        for (i, m) in chat.iter().enumerate().rev() {
            let lower = text_of(m).to_lowercase();
            if !wanted.iter().all(|w| lower.contains(w.as_str())) || asked_about(text_of(m)).is_some() {
                continue;
            }
            if mine(m) {
                let reply = chat.get(i + 1).filter(|r| !mine(r)).map(|r| format!("\n  I answered: {}", short(text_of(r)))).unwrap_or_default();
                found.push(format!("\u{2022} You said: {}{reply}", short(text_of(m))));
            } else {
                found.push(format!("\u{2022} I said: {}", short(text_of(m))));
            }
            if found.len() == 3 {
                return Some(found.join("\n"));
            }
        }
    }
    (!found.is_empty()).then(|| found.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(me: bool, text: &str) -> Value {
        json!({"me": me, "text": text})
    }

    #[test]
    fn chats_are_kept_latest_first_and_bounded() {
        let mut all = Vec::new();
        keep(&mut all, "a1", &[said(true, "hello  there"), said(false, "hi")], 1);
        keep(&mut all, "b2", &[said(true, "my trip to Cebu"), said(false, "Nice!")], 2);
        keep(&mut all, "a1", &[said(true, "hello there"), said(false, "hi"), said(true, "again")], 3);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0]["id"].as_str(), all[0]["title"].as_str()), (Some("a1"), Some("hello there")));
        assert_eq!(listed(&all)[0]["count"], 3);
        // Nothing of yours, or an odd name: not kept.
        keep(&mut all, "c3", &[said(false, "hi")], 4);
        keep(&mut all, "../x", &[said(true, "hi")], 4);
        assert_eq!(all.len(), 2);
        for i in 0..80 {
            keep(&mut all, &format!("n{i}"), &[said(true, "x")], 5);
        }
        assert_eq!(all.len(), MOST_CHATS);
    }

    #[test]
    fn earlier_talk_is_found_again() {
        let mut all = Vec::new();
        keep(&mut all, "old", &[said(true, "I am planning a trip to Cebu"), said(false, "Sounds fun. Bring sunscreen.")], 1);
        assert_eq!(asked_about("What did we talk about?"), Some(String::new()));
        assert_eq!(asked_about("do you remember what I said about the trip"), Some("trip".into()));
        assert_eq!(asked_about("open youtube"), None);
        let now = [said(true, "do you remember what i said about the trip")];
        let answer = recall(&now, &all, "new", "trip").unwrap();
        assert!(answer.contains("You said: I am planning a trip to Cebu") && answer.contains("I answered: Sounds fun"), "{answer}");
        assert!(recall(&[], &all, "new", "").unwrap().contains("Cebu"));
        assert_eq!(recall(&[], &all, "new", "mars"), None);
    }
}
