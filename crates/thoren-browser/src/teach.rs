//! What you teach Thoren AI: when you say this, it answers that. You teach it by saying so ("when i
//! ask where the keys are, answer in the blue bowl"), by correcting it ("that is wrong", "no, the
//! answer is ..."), or with the Teach button under an answer. A question worded a little differently,
//! or with a typing slip, still finds its answer. Kept in taught.json in your profile, on this PC.

use std::path::Path;

use crate::chat;

/// The most that is kept; the oldest goes first.
pub const MOST: usize = 500;

#[derive(Debug, PartialEq)]
pub enum Teach {
    /// "when i say X say Y"
    Add(String, String),
    /// "no, the answer is Y": the right answer to what was asked last.
    Correct(String),
    /// "that is wrong", without saying what is right.
    Wrong,
    /// "remember that X": a note to answer from later.
    Remember(String),
    /// "forget when i say X"
    Forget(String),
    ForgetAll,
    List,
}

pub fn load(dir: &Path) -> Vec<(String, String)> {
    std::fs::read(dir.join("taught.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(dir: &Path, lessons: &[(String, String)]) {
    let _ = std::fs::create_dir_all(dir);
    let _ = thoren_core::fileio::write_atomic(&dir.join("taught.json"), serde_json::json!(lessons).to_string().as_bytes());
}

/// Puts a lesson in, in place of one for the same words.
pub fn add(lessons: &mut Vec<(String, String)>, heard: &str, answer: &str) -> bool {
    let (heard, answer) = (tidy(heard), tidy(answer));
    if chat::words(&heard).is_empty() || answer.is_empty() || heard.chars().count() > 200 || answer.chars().count() > 1000 {
        return false;
    }
    remove(lessons, &heard);
    if lessons.len() >= MOST {
        lessons.remove(0);
    }
    lessons.push((heard, answer));
    true
}

/// Takes out the lesson for these words. False when there was none.
pub fn remove(lessons: &mut Vec<(String, String)>, heard: &str) -> bool {
    let (before, want) = (lessons.len(), chat::words(heard));
    lessons.retain(|(h, _)| chat::words(h) != want);
    lessons.len() != before
}

fn tidy(text: &str) -> String {
    text.trim().trim_matches(['"', '\u{201c}', '\u{201d}', ',', ':', '=']).trim().to_string()
}

/// Whether a message is teaching, correcting or forgetting.
pub fn parse(typed: &str) -> Option<Teach> {
    let typed = typed.trim();
    // Only the small letters of English change, so places in one are places in the other.
    let lower = typed.to_ascii_lowercase();
    let after = |lead: &str| lower.starts_with(lead).then(|| &typed[lead.len()..]);
    let plain = chat::words(typed).join(" ");
    let is = |list: &[&str]| list.contains(&plain.as_str());

    if is(&["what did i teach you", "show what i taught you", "what have you learned", "what did you learn", "my lessons", "show my lessons"]) {
        return Some(Teach::List);
    }
    if is(&["forget what i taught you", "forget everything i taught you", "forget all lessons", "forget all i taught you"]) {
        return Some(Teach::ForgetAll);
    }
    if is(&["wrong", "that is wrong", "that is not right", "that is not correct", "incorrect", "you are wrong", "wrong answer", "that was wrong", "not correct", "mali", "mali yan", "that is not what i meant", "bad answer"]) {
        return Some(Teach::Wrong);
    }
    if let Some(rest) = ["forget when i say ", "forget when i ask ", "unlearn ", "forget what i taught you about "].iter().find_map(|l| after(l)) {
        return Some(Teach::Forget(tidy(rest)));
    }
    if let Some(rest) = ["remember that ", "remember this: ", "remember this, ", "remember: ", "please remember that ", "tandaan mo na ", "tandaan na "].iter().find_map(|l| after(l)) {
        let rest = tidy(rest);
        return (!rest.is_empty() && !rest.ends_with('?')).then(|| Teach::Remember(rest));
    }
    if let Some(rest) = ["no, the answer is ", "no the answer is ", "wrong, the answer is ", "the correct answer is ", "the right answer is ", "no, say ", "no say ", "wrong, say ", "wrong say ", "you should say ", "you should have said ", "you should answer ", "no, it is ", "no, it's ", "no, its ", "wrong, it is ", "wrong, it's ", "the answer is "]
        .iter()
        .find_map(|l| after(l))
    {
        let rest = tidy(rest);
        return (!rest.is_empty()).then_some(Teach::Correct(rest));
    }
    if let Some(rest) = ["teach: ", "teach ", "learn: "].iter().find_map(|l| after(l)) {
        let (heard, answer) = rest.split_once('=')?;
        let (heard, answer) = (tidy(heard), tidy(answer));
        return (!heard.is_empty() && !answer.is_empty()).then_some(Teach::Add(heard, answer));
    }
    if let Some(rest) = after("the answer to ") {
        let at = rest.to_ascii_lowercase().find(" is ")?;
        return Some(Teach::Add(tidy(&rest[..at]), tidy(&rest[at + 4..])));
    }
    let rest = ["when i say ", "if i say ", "whenever i say ", "when i ask ", "if i ask ", "whenever i ask "].iter().find_map(|l| after(l))?;
    let low = rest.to_ascii_lowercase();
    // With a comma the split is clear; without one, the first of these words.
    let first = |list: &[&str]| list.iter().filter_map(|w| low.find(w).map(|at| (at, w.len()))).min();
    let (at, len) = first(&[", say ", ", reply ", ", answer ", ", you say ", ", you answer ", ", respond ", ", tell me ", ", then say "]).or_else(|| first(&[" say ", " reply ", " answer ", " respond with ", " tell me ", " then say "]))?;
    let (heard, answer) = (tidy(&rest[..at]), tidy(&rest[at + len..]));
    (!heard.is_empty() && !answer.is_empty()).then_some(Teach::Add(heard, answer))
}

/// Words most questions share, so they say little about which question it is.
const COMMON: &[&str] = &["what", "is", "my", "your", "how", "where", "who", "when", "do", "does", "can", "i", "you", "of", "in", "on", "to", "about", "it", "that", "this", "was", "were", "be"];

/// Words that do not change what is meant.
const FILLER: &[&str] = &["please", "thoren", "ai", "hey", "ok", "okay", "the", "a", "an", "so", "um", "uh", "well", "then", "now", "just", "po", "ba", "na", "tell", "me", "again"];

fn meaning(words: &[String]) -> Vec<&str> {
    words.iter().map(String::as_str).filter(|w| !FILLER.contains(w)).map(|w| if matches!(w, "are" | "am") { "is" } else { w }).collect()
}

fn near(a: &str, b: &str) -> bool {
    a == b || a.chars().count() >= 4 && b.chars().count() >= 3 && chat::distance(a, b) <= 1
}

/// How well a message fits the words a lesson was taught with, from 0 to 1.
fn fits(said: &[String], want: &[String]) -> f64 {
    if said == want {
        return 1.0;
    }
    let (s, w) = (meaning(said), meaning(want));
    if s.is_empty() || w.is_empty() {
        return 0.0;
    }
    if s == w {
        return 0.95;
    }
    // The same sentence with a slip or two in it.
    if s.len() == w.len() && s.iter().zip(&w).all(|(a, b)| near(a, b)) {
        return 0.9;
    }
    // Most of the same words, in any order: every one that was taught, and hardly anything more.
    let found = w.iter().filter(|a| s.iter().any(|b| near(a, b))).count();
    let extra = s.iter().filter(|b| !w.iter().any(|a| near(a, b))).count();
    if found >= 2 && found == w.len() && extra <= 1 {
        return 0.8;
    }
    // A few common words may be missing or added, never one that says what it is about.
    let telling = |x: &&str| !COMMON.contains(x);
    let all_there = w.iter().filter(|x| telling(x)).all(|a| s.iter().any(|b| near(a, b))) && s.iter().filter(|x| telling(x)).all(|b| w.iter().any(|a| near(a, b)));
    let share = found as f64 / (w.len() + extra) as f64;
    if found >= 3 && share >= 0.7 && all_there {
        return 0.7;
    }
    0.0
}

/// Your own answer for this, when you have taught one that fits. The best fit wins, then the newest.
pub fn find<'a>(typed: &str, lessons: &'a [(String, String)]) -> Option<&'a str> {
    let said = chat::words(typed);
    if said.is_empty() {
        return None;
    }
    lessons
        .iter()
        .enumerate()
        .map(|(i, (heard, answer))| (fits(&said, &chat::words(heard)), i, answer))
        .filter(|(score, ..)| *score >= 0.7)
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, _, answer)| answer.as_str())
}

/// A question about yourself answered from what you asked to be remembered: "where are my keys".
pub fn recall<'a>(typed: &str, notes: &'a [String]) -> Option<&'a str> {
    let said = chat::words(typed);
    let asks = typed.trim().ends_with('?') || said.first().is_some_and(|w| ["who", "what", "where", "when", "how", "which", "do", "did", "is"].contains(&w.as_str()));
    let mine = said.iter().any(|w| ["my", "i", "our", "me"].contains(&w.as_str()));
    if !asks || !mine {
        return None;
    }
    const SMALL: &[&str] = &["who", "what", "where", "when", "how", "which", "is", "are", "am", "was", "were", "the", "a", "an", "my", "our", "your", "do", "did", "does", "i", "me", "you", "of", "in", "on", "to", "can", "tell", "about", "again", "it", "that", "this", "please", "have", "has"];
    let wanted: Vec<&String> = said.iter().filter(|w| !SMALL.contains(&w.as_str())).collect();
    if wanted.is_empty() {
        return None;
    }
    notes.iter().rev().find(|note| {
        let have = chat::words(note);
        wanted.iter().all(|w| have.iter().any(|h| near(w, h) || h.strip_suffix('s') == Some(w.as_str()) || w.strip_suffix('s') == Some(h.as_str())))
    })
    .map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taught() -> Vec<(String, String)> {
        let mut all = Vec::new();
        for said in ["when i say gg say good game", "when i ask where the keys are, answer in the blue bowl", "teach: what is my cat's name = Miso", "if i ask what is my dog's name, say Bruno"] {
            let Some(Teach::Add(heard, answer)) = parse(said) else { panic!("{said}") };
            assert!(add(&mut all, &heard, &answer));
        }
        all
    }

    #[test]
    fn what_is_taught_is_found_even_worded_a_little_differently() {
        let all = taught();
        assert_eq!(find("gg", &all), Some("good game"));
        assert_eq!(find("where are the keys?", &all), Some("in the blue bowl"));
        assert_eq!(find("hey, where is the keys", &all), Some("in the blue bowl"));
        assert_eq!(find("wat is my cats name", &all), Some("Miso"));
        assert_eq!(find("what is my dog's name please", &all), Some("Bruno"));
        for other in ["what is my name", "where are you", "good game", "what is the weather"] {
            assert_eq!(find(other, &all), None, "{other}");
        }
    }

    #[test]
    fn corrections_and_forgetting_are_understood() {
        assert_eq!(parse("That is wrong."), Some(Teach::Wrong));
        assert_eq!(parse("thats wrong"), Some(Teach::Wrong));
        assert_eq!(parse("No, the answer is Canberra"), Some(Teach::Correct("Canberra".into())));
        assert_eq!(parse("you should say Hi boss"), Some(Teach::Correct("Hi boss".into())));
        assert_eq!(parse("remember that my locker is 42"), Some(Teach::Remember("my locker is 42".into())));
        assert_eq!(parse("forget when i say gg"), Some(Teach::Forget("gg".into())));
        assert_eq!(parse("what have you learned?"), Some(Teach::List));
        assert_eq!(parse("do you remember that song?"), None);
        assert_eq!(parse("when i say hello"), None);
        let mut all = taught();
        assert!(remove(&mut all, "GG") && !remove(&mut all, "gg"));
        assert!(!add(&mut all, "?!", "x"));
    }

    #[test]
    fn notes_answer_questions_about_yourself_only() {
        let notes = vec!["my keys are in the blue bowl".to_string(), "Dentist on friday".to_string()];
        assert_eq!(recall("where are my keys?", &notes), Some("my keys are in the blue bowl"));
        assert_eq!(recall("when is my dentist", &notes), Some("Dentist on friday"));
        assert_eq!(recall("where are the keys", &notes), None);
        assert_eq!(recall("what is my name", &notes), None);
    }
}
