//! The cleverer part of Thoren AI's basic helper: what it understands beyond single words, all on
//! this PC and without any model. ai.rs asks these in turn and does what they say.

use chrono::{Datelike, NaiveDate};

use crate::suggest;

/// Sites that can be searched by name, with where their search is.
const SEARCHES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com/results?search_query="),
    ("google", "https://www.google.com/search?q="),
    ("wikipedia", "https://en.wikipedia.org/w/index.php?search="),
    ("github", "https://github.com/search?q="),
    ("reddit", "https://www.reddit.com/search/?q="),
    ("spotify", "https://open.spotify.com/search/"),
    ("steam", "https://store.steampowered.com/search/?term="),
    ("twitch", "https://www.twitch.tv/search?term="),
    ("tiktok", "https://www.tiktok.com/search?q="),
];

/// "search youtube for lofi", "play lofi on spotify", "open youtube and search lofi": the site, and
/// the address of what it finds.
pub fn site_search(text: &str) -> Option<(&'static str, String)> {
    for (site, at) in SEARCHES {
        let leads = [format!("search {site} for "), format!("search on {site} for "), format!("{site} search "), format!("open {site} and search for "), format!("open {site} and search "), format!("go to {site} and search for "), format!("go to {site} and search ")];
        let what = leads.iter().find_map(|lead| text.strip_prefix(lead.as_str())).or_else(|| {
            let rest = ["search for ", "search ", "play ", "find ", "look up "].iter().find_map(|lead| text.strip_prefix(lead))?;
            rest.strip_suffix(&format!(" on {site}"))
        });
        let Some(what) = what.map(str::trim).map(|w| w.strip_prefix("it for ").or_else(|| w.strip_prefix("for ")).unwrap_or(w)).filter(|w| !w.is_empty()) else { continue };
        // More to do after the search is for a model to work through.
        if what.contains(" then ") || what.contains(" and click") || what.contains(" and open") {
            return None;
        }
        let mut words: String = url::form_urlencoded::byte_serialize(what.as_bytes()).collect();
        if *site == "spotify" {
            words = words.replace('+', "%20");
        }
        return Some((site, format!("{at}{words}")));
    }
    None
}

fn number(n: f64) -> String {
    let text = format!("{n:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn plain_number(text: &str) -> Option<f64> {
    text.trim().trim_start_matches(['$', '₱']).trim_end_matches(" pesos").trim_end_matches(" dollars").replace(',', "").trim().parse().ok()
}

/// Sums said the way people say them: "20% of 150", "15% off 80", "what percent is 30 of 200",
/// "12 times 9 plus 4", "split 1200 between 4".
pub fn maths(text: &str) -> Option<String> {
    let mut text = text.trim().to_lowercase();
    text = text.trim_end_matches(['?', '=', '.', ' ']).to_string();
    for lead in ["what is ", "what's ", "whats ", "calculate ", "compute ", "how much is ", "solve "] {
        if let Some(rest) = text.strip_prefix(lead) {
            text = rest.to_string();
        }
    }
    if let Some((off, price)) = text.split_once("% off ") {
        let (off, price) = (plain_number(off)?, plain_number(price)?);
        let saved = price * off / 100.0;
        return Some(format!("{} (you save {})", number(price - saved), number(saved)));
    }
    let share = ["what percent is ", "what percentage is ", "percent is ", "percentage is "].iter().find_map(|lead| text.strip_prefix(lead));
    if let Some((part, whole)) = share.and_then(|rest| rest.split_once(" of ")) {
        let (part, whole) = (plain_number(part)?, plain_number(whole)?);
        return (whole != 0.0).then(|| format!("{}%", number(part / whole * 100.0)));
    }
    for (lead, between) in [("split ", " between "), ("split ", " by "), ("divide ", " by ")] {
        if let Some((all, by)) = text.strip_prefix(lead).and_then(|rest| rest.split_once(between)) {
            let (all, by) = (plain_number(all)?, plain_number(by.trim_end_matches(" people"))?);
            return (by != 0.0).then(|| format!("{} each", number(all / by)));
        }
    }
    for (said, sign) in [(" multiplied by ", "*"), (" divided by ", "/"), (" to the power of ", "^"), (" plus ", "+"), (" minus ", "-"), (" times ", "*"), (" squared", "^2"), ("% of ", "%*"), ("half of ", "0.5*"), (" pesos", ""), (" dollars", ""), ("$", ""), ("₱", "")] {
        text = text.replace(said, sign);
    }
    suggest::calculate(&text).map(|answer| format!("= {answer}"))
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// The month and day a phrase names.
fn day_of_year(text: &str) -> Option<(u32, u32)> {
    let text = text.trim().trim_start_matches("the ");
    let known = match text {
        "christmas" | "xmas" | "christmas day" => Some((12, 25)),
        "new year" | "new year's" | "new years" | "new year's day" => Some((1, 1)),
        "new year's eve" => Some((12, 31)),
        "halloween" => Some((10, 31)),
        "valentines" | "valentine's" | "valentine's day" | "valentines day" => Some((2, 14)),
        _ => None,
    };
    if known.is_some() {
        return known;
    }
    let words: Vec<&str> = text.split_whitespace().filter(|w| *w != "of").collect();
    let [a, b] = words[..] else { return None };
    let month = |w: &str| MONTHS.iter().position(|m| *m == w || (w.len() == 3 && m.starts_with(w))).map(|i| i as u32 + 1);
    let day = |w: &str| w.trim_end_matches("st").trim_end_matches("nd").trim_end_matches("rd").trim_end_matches("th").trim_end_matches(',').parse::<u32>().ok().filter(|d| (1..=31).contains(d));
    Some(match (month(a), month(b)) {
        (Some(m), _) => (m, day(b)?),
        (_, Some(m)) => (m, day(a)?),
        _ => return None,
    })
}

/// "how many days until christmas", "days since june 1".
pub fn days(text: &str, today: NaiveDate) -> Option<String> {
    let text = text.trim().trim_end_matches(['?', '.', '!']);
    let (ahead, what) = ["how many days until ", "how many days till ", "how many days to ", "how long until ", "how long till ", "days until ", "days till "]
        .iter()
        .find_map(|lead| text.strip_prefix(lead).map(|w| (true, w)))
        .or_else(|| ["how many days since ", "how long since ", "days since "].iter().find_map(|lead| text.strip_prefix(lead).map(|w| (false, w))))?;
    let (month, day) = day_of_year(what)?;
    let year = today.year();
    let this = NaiveDate::from_ymd_opt(year, month, day);
    let date = match this {
        Some(d) if (ahead && d >= today) || (!ahead && d <= today) => d,
        _ => NaiveDate::from_ymd_opt(if ahead { year + 1 } else { year - 1 }, month, day)?,
    };
    let count = (date - today).num_days().abs();
    let named = date.format("%A, %-d %B %Y");
    Some(match (count, ahead) {
        (0, _) => format!("That is today, {named}."),
        (_, true) => format!("{count} {} until {named}.", if count == 1 { "day" } else { "days" }),
        (_, false) => format!("{count} {} since {named}.", if count == 1 { "day" } else { "days" }),
    })
}

/// "pick pizza or burger", "choose between a, b or c": what there is to choose from.
pub fn choices(text: &str) -> Option<Vec<String>> {
    let text = text.trim().trim_end_matches(['?', '.', '!']);
    let rest = ["pick between ", "choose between ", "pick one: ", "choose one: ", "pick ", "choose "].iter().find_map(|lead| text.strip_prefix(lead))?;
    let all: Vec<String> = rest.replace(" or ", ",").replace(" and ", ",").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    (rest.contains(" or ") || rest.contains(',') || text.contains("between")).then_some(all).filter(|all| (2..=12).contains(&all.len()))
}

/// Words that mean the question is about the browser or the person, not the world.
const OURS: &[&str] = &["this", "page", "site", "tab", "tabs", "article", "you", "your", "yourself", "my", "thoren", "time", "date", "today", "browser", "password", "passwords", "history", "download", "downloads", "bookmark", "bookmarks", "settings", "gaming", "game", "theme", "mode", "screen", "window", "scroll", "zoom", "safe", "summarize"];

/// Asked outright to look something up: "look up red pandas", "search the web for the tallest tree".
pub fn web_request(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(['.', '!']).trim();
    const LEADS: &[&str] = &["search the web and tell me about ", "search the web and summarize ", "search the web and summarise ", "search the web for ", "search the internet for ", "search online for ", "look online for ", "what does the web say about ", "find information about ", "find information on ", "find out about ", "find out ", "look up ", "lookup ", "research ", "tell me about "];
    let rest = LEADS.iter().find_map(|lead| text.strip_prefix(lead))?.trim().trim_end_matches('?').trim();
    let rest = rest.strip_prefix("the ").unwrap_or(rest);
    (!rest.is_empty() && rest.chars().count() <= 200 && !rest.split(|c: char| !c.is_alphanumeric()).any(|w| OURS.contains(&w))).then(|| rest.to_string())
}

/// A question about the world: "who was Ada Lovelace?", "how tall is Everest". The whole question.
pub fn web_question(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(['.', '!']).trim();
    const LEADS: &[&str] = &["what is ", "what are ", "what was ", "what were ", "what's ", "who is ", "who was ", "who are ", "who were ", "who's ", "when did ", "when was ", "when is ", "where is ", "where are ", "where was ", "why is ", "why are ", "why do ", "why does ", "why did ", "how many ", "how much ", "how old ", "how tall ", "how far ", "how long ", "how does ", "how did ", "define ", "meaning of "];
    if !LEADS.iter().any(|l| text.starts_with(l)) || text.chars().count() > 200 || text.split_whitespace().count() < 2 {
        return None;
    }
    (!text.split(|c: char| !c.is_alphanumeric()).any(|w| OURS.contains(&w.to_lowercase().as_str()))).then(|| text.to_string())
}

/// Talk the helper cannot place that is still a question or a sentence: worth a look on the web.
pub fn askable(text: &str) -> bool {
    let text = text.trim();
    text.chars().count() <= 200 && (text.ends_with('?') || text.split_whitespace().count() >= 3) && !text.split(|c: char| !c.is_alphanumeric()).any(|w| OURS.contains(&w.to_lowercase().as_str()))
}

/// "what does this page say about shipping": the thing asked about.
pub fn page_topic(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(['?', '.', '!']);
    let about = ["what does this page say about ", "what does the page say about ", "what does this article say about ", "what does it say about ", "does this page mention ", "does it mention "]
        .iter()
        .find_map(|lead| text.strip_prefix(lead))?;
    Some(about.trim().to_string()).filter(|a| !a.is_empty())
}

/// "find refunds on this page": the words to find and mark on it.
pub fn page_words(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(['?', '.', '!']);
    let words = ["search this page for ", "search the page for ", "find on this page ", "find on page ", "highlight "]
        .iter()
        .find_map(|lead| text.strip_prefix(lead))
        .or_else(|| {
            let rest = text.strip_prefix("find ")?;
            [" on this page", " on the page", " in this page", " in the page"].iter().find_map(|tail| rest.strip_suffix(tail))
        })?;
    let words = words.trim().trim_matches('"');
    Some(words.to_string()).filter(|w| !w.is_empty() && w.chars().count() <= 200)
}

/// The sentences of a page that speak of `topic`, those with most of its words first.
pub fn sentences_about(text: &str, topic: &str, most: usize) -> Vec<String> {
    let wanted: Vec<String> = topic.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !["the", "and", "for", "about"].contains(w)).map(|w| w.trim_end_matches('s').to_string()).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    for (at, line) in text.lines().flat_map(|l| l.split_inclusive(['.', '!', '?'])).map(str::trim).enumerate() {
        let lower = line.to_lowercase();
        let hits = wanted.iter().filter(|w| lower.contains(w.as_str())).count();
        if hits > 0 && (25..=400).contains(&line.chars().count()) && !found.iter().any(|(_, _, s)| s == line) {
            found.push((hits, at, line.to_string()));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().take(most).map(|(_, _, s)| s).collect()
}

/// Words the helper acts on, to mend a slip of the finger in.
const KNOWN: &[&str] = &["open", "visit", "search", "youtube", "google", "gmail", "facebook", "messenger", "instagram", "discord", "reddit", "github", "wikipedia", "twitch", "tiktok", "spotify", "steam", "whatsapp", "settings", "downloads", "bookmarks", "bookmark", "history", "screenshot", "gaming", "password", "summarize", "summary", "reload", "refresh", "scroll", "close", "switch", "zoom", "print", "reader", "private", "incognito", "fullscreen", "translate", "timer", "remind", "remember", "screenshot", "calculate", "summarise", "tabs", "mute"];

/// One letter wrong, missing or extra, or two beside each other swapped.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a == b || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if a.len() == b.len() {
        let swapped = same + 1 < a.len() && a[same] == b[same + 1] && a[same + 1] == b[same] && a[same + 2..] == b[same + 2..];
        return swapped || a[same + 1..] == b[same + 1..];
    }
    let (short, long) = if a.len() < b.len() { (&a, &b) } else { (&b, &a) };
    short[same..] == long[same + 1..]
}

/// "opne yotube" as "open youtube". None when there is nothing to mend.
pub fn mended(text: &str) -> Option<String> {
    let mut changed = false;
    let words: Vec<String> = text
        .split_whitespace()
        .map(|word| {
            // Short words are too easily each other: only a swap of letters counts there.
            let fit = (word.len() >= 4 && !KNOWN.contains(&word)).then(|| {
                KNOWN.iter().find(|known| {
                    one_slip(word, known) && (word.len() >= 5 || {
                        let mut a: Vec<char> = word.chars().collect();
                        let mut b: Vec<char> = known.chars().collect();
                        a.sort_unstable();
                        b.sort_unstable();
                        a == b
                    })
                })
            });
            match fit.flatten() {
                Some(known) => {
                    changed = true;
                    known.to_string()
                }
                None => word.to_string(),
            }
        })
        .collect();
    changed.then(|| words.join(" "))
}

/// What is said about the person asking, by the name of their profile.
pub fn about_me(typed: &str, name: Option<&str>) -> Option<String> {
    let text = typed.trim().to_lowercase();
    let text = text.trim_end_matches(['.', '!', '?', ' ']);
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let asks = ["what", "whats", "do", "tell", "say", "know"].iter().any(|w| words.first() == Some(w));
    if text == "who am i" || (asks && (text.ends_with("my name") || text.ends_with("my name is"))) {
        return Some(match name {
            Some(name) => format!("You are {name}."),
            None => "I do not know your name yet. Give your profile one with the round button on the toolbar.".into(),
        });
    }
    let greets = words.len() <= 3 && words.first().is_some_and(|w| ["hi", "hello", "hey", "yo", "hiya"].contains(w));
    name.filter(|_| greets && words.iter().all(|w| ["hi", "hello", "hey", "yo", "hiya", "there", "thoren"].contains(w))).map(|name| format!("Hello, {name}! What can I do for you?"))
}

#[cfg(test)]mod tests {
    use super::*;

    #[test]
    fn knows_who_is_asking() {
        for asked in ["what is my name?", "What's my name", "who am I", "do you know my name"] {
            assert_eq!(about_me(asked, Some("Sam")).as_deref(), Some("You are Sam."), "{asked}");
        }
        assert!(about_me("who am i", None).unwrap().contains("do not know"));
        assert_eq!(about_me("hey thoren", Some("Sam")).as_deref(), Some("Hello, Sam! What can I do for you?"));
        assert_eq!(about_me("hello", None), None);
        for other in ["search my name", "hi, open youtube", "what is the name of this page"] {
            assert_eq!(about_me(other, Some("Sam")), None, "{other}");
        }
    }

    #[test]
    fn a_site_is_searched_by_name() {
        assert_eq!(site_search("search youtube for lofi beats"), Some(("youtube", "https://www.youtube.com/results?search_query=lofi+beats".into())));
        assert_eq!(site_search("play daft punk on spotify"), Some(("spotify", "https://open.spotify.com/search/daft%20punk".into())));
        assert_eq!(site_search("open wikipedia and search for red pandas").map(|s| s.0), Some("wikipedia"));
        assert_eq!(site_search("search youtube for lofi then play the first"), None);
        assert_eq!(site_search("search tom and jerry"), None);
        assert_eq!(site_search("go to wikipedia and search it for red pandas").map(|s| s.1), Some("https://en.wikipedia.org/w/index.php?search=red+pandas".into()));
    }

    #[test]
    fn sums_as_people_say_them() {
        assert_eq!(maths("what is 20% of 150?"), Some("= 30".into()));
        assert_eq!(maths("15% off 80"), Some("68 (you save 12)".into()));
        assert_eq!(maths("what percent is 30 of 200"), Some("15%".into()));
        assert_eq!(maths("12 times 9 plus 4"), Some("= 112".into()));
        assert_eq!(maths("split 1,200 pesos between 4 people"), Some("300 each".into()));
        assert_eq!(maths("(249*3)*0.85"), Some("= 634.95".into()));
        assert_eq!(maths("what is love"), None);
    }

    #[test]
    fn days_are_counted() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(days("how many days until christmas?", today), Some("11 days until Friday, 25 December 2026.".into()));
        assert_eq!(days("days until january 1", today), Some("18 days until Friday, 1 January 2027.".into()));
        assert_eq!(days("days since 1 dec", today), Some("13 days since Tuesday, 1 December 2026.".into()));
        assert_eq!(days("how long until lunch", today), None);
    }

    #[test]
    fn choosing_and_page_topics_are_understood() {
        assert_eq!(choices("pick pizza or burger"), Some(vec!["pizza".into(), "burger".into()]));
        assert_eq!(choices("choose between red, green and blue"), Some(vec!["red".into(), "green".into(), "blue".into()]));
        assert_eq!(choices("pick a number"), None);
        assert_eq!(page_topic("what does this page say about shipping?"), Some("shipping".into()));
        assert_eq!(page_words("find refunds on this page"), Some("refunds".into()));
        assert_eq!(page_words("highlight free returns"), Some("free returns".into()));
        assert_eq!(page_words("find me a recipe"), None);
        let page = "We sell shoes of every size. Shipping takes five working days to arrive.\nReturns are free within a month.";
        assert_eq!(sentences_about(page, "shipping", 3), ["Shipping takes five working days to arrive."]);
    }

    #[test]
    fn slips_of_the_finger_are_mended() {
        assert_eq!(mended("opne youtube"), Some("open youtube".into()));
        assert_eq!(mended("open yotube"), Some("open youtube".into()));
        assert_eq!(mended("show my downlaods"), Some("show my downloads".into()));
        assert_eq!(mended("open youtube"), None);
        assert_eq!(mended("is this safe"), None);
    }
}
