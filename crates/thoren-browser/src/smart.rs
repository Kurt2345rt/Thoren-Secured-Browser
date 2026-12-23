//! More that Thoren AI's basic helper can do, all on this PC: follow-up sums ("times 3"), maths and
//! measures, dates and world clocks, timers and reminders, private notes, and more tab and page
//! orders. ai.rs asks here first; `None` means this is not one of these.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc, Weekday};

/// What one of these requests asks for.
#[derive(Debug, PartialEq)]
pub enum Smart {
    /// Words to say, and the number in them, for a follow-up sum.
    Answer(String, Option<f64>),
    /// Seconds from now, and what to say then.
    Remind(u64, String),
    Note(String),
    /// The notes, or only those with these words.
    ShowNotes(Option<String>),
    /// One note by its number, or all of them.
    ForgetNotes(Option<usize>),
    /// An action of the tab menu, on the tab in front.
    Tab(&'static str),
    /// Something done with the page in front.
    Page(&'static str, String),
}

pub fn parse(typed: &str, last: Option<f64>, now: DateTime<Utc>, today: NaiveDate) -> Option<Smart> {
    let mut text = typed.trim().to_lowercase();
    for polite in ["hey thoren", "ok thoren", "thoren,", "please ", "can you ", "could you ", "will you "] {
        if let Some(rest) = text.strip_prefix(polite) {
            text = rest.trim_start_matches([',', ' ']).to_string();
        }
    }
    let text = text.trim_end_matches(" please").trim().trim_end_matches(['.', '!', '?']).trim();
    if text.is_empty() {
        return None;
    }
    // Notes keep the words as typed, capitals and all.
    let typed_tail = |lead: &str| {
        let t = typed.trim();
        let at = t.to_lowercase().find(lead)?;
        t.get(at + lead.len()..).map(|r| r.trim().trim_end_matches(['.', '!']).to_string()).filter(|r| !r.is_empty())
    };
    reminder(text, typed)
        .or_else(|| notes(text, &typed_tail))
        .or_else(|| orders(text))
        .or_else(|| follow_up(text, last))
        .or_else(|| more_maths(text))
        .or_else(|| dates(text, today))
        .or_else(|| clock(text, now))
}

/// "for 5 minutes", "in an hour and 30 minutes", "1h 20m".
fn duration(text: &str) -> Option<(u64, &str)> {
    let mut seconds = 0u64;
    let mut rest = text.trim();
    let mut found = false;
    loop {
        let trimmed = rest.trim_start_matches("and ").trim_start_matches(',').trim_start();
        let digits = trimmed.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(trimmed.len());
        let (amount, after) = if digits > 0 {
            (trimmed[..digits].parse::<f64>().ok()?, trimmed[digits..].trim_start())
        } else if let Some(after) = trimmed.strip_prefix("an ").or_else(|| trimmed.strip_prefix("a ")) {
            (1.0, after)
        } else if let Some(after) = trimmed.strip_prefix("half an ") {
            (0.5, after)
        } else {
            break;
        };
        let end = after.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(after.len());
        let size = match &after[..end] {
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
            _ => break,
        };
        seconds = seconds.saturating_add((amount * size as f64) as u64);
        found = true;
        rest = after[end..].trim_start();
    }
    (found && (1..=24 * 3600).contains(&seconds)).then_some((seconds, rest))
}

fn said_time(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    let part = |n: u64, word: &str| (n > 0).then(|| format!("{n} {word}{}", if n == 1 { "" } else { "s" }));
    [part(h, "hour"), part(m, "minute"), part(s, "second")].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

fn reminder(text: &str, typed: &str) -> Option<Smart> {
    // "remind me in 10 minutes to stretch" or "remind me to stretch in 10 minutes"
    if let Some(rest) = text.strip_prefix("remind me ") {
        let (seconds, what) = if let Some(after) = rest.strip_prefix("in ").or_else(|| rest.strip_prefix("after ")) {
            let (seconds, tail) = duration(after)?;
            (seconds, tail.trim_start_matches("to ").trim_start_matches("that ").to_string())
        } else {
            let what = rest.strip_prefix("to ").or_else(|| rest.strip_prefix("that ")).unwrap_or(rest);
            let (what, when) = what.rsplit_once(" in ").or_else(|| what.rsplit_once(" after "))?;
            let (seconds, tail) = duration(when)?;
            if !tail.is_empty() {
                return None;
            }
            (seconds, what.to_string())
        };
        // The words as typed, when they can be found.
        let lower = typed.to_lowercase();
        let what = lower.find(&what).and_then(|at| typed.get(at..at + what.len())).map(str::to_string).unwrap_or(what);
        let what = if what.trim().is_empty() { "Your reminder".to_string() } else { what.trim().to_string() };
        return Some(Smart::Remind(seconds, what));
    }
    let rest = ["set a timer for ", "set timer for ", "start a timer for ", "timer for ", "timer ", "set an alarm in ", "wake me in ", "count down "].iter().find_map(|lead| text.strip_prefix(lead))?;
    let (seconds, tail) = duration(rest)?;
    let what = tail.trim_start_matches("for ").trim_start_matches("to ");
    Some(Smart::Remind(seconds, if what.is_empty() { format!("Your {} timer is done.", said_time(seconds)) } else { what.to_string() }))
}

pub fn set_message(seconds: u64, what: &str) -> String {
    format!("Okay, in {}: {what}\nThoren has to stay open for it.", said_time(seconds))
}

fn notes(text: &str, tail: &dyn Fn(&str) -> Option<String>) -> Option<Smart> {
    if ["show my notes", "show notes", "my notes", "list my notes", "what are my notes", "what do you remember", "what did i tell you"].contains(&text) {
        return Some(Smart::ShowNotes(None));
    }
    if let Some(about) = ["what did i say about ", "what did i tell you about ", "do you remember anything about ", "find my note about ", "notes about "].iter().find_map(|l| text.strip_prefix(l)) {
        return Some(Smart::ShowNotes(Some(about.trim_start_matches("my ").to_string())));
    }
    if ["forget my notes", "delete my notes", "clear my notes", "delete all notes", "forget everything i told you"].contains(&text) {
        return Some(Smart::ForgetNotes(None));
    }
    if let Some(n) = ["delete note ", "forget note ", "remove note "].iter().find_map(|l| text.strip_prefix(l)) {
        return n.trim().trim_start_matches('#').parse().ok().map(|n| Smart::ForgetNotes(Some(n)));
    }
    for lead in ["note: ", "note that ", "take a note: ", "take a note that ", "remember that ", "remember: ", "save a note: ", "write down "] {
        if text.starts_with(lead) {
            return tail(lead).map(|words| Smart::Note(words.chars().take(500).collect()));
        }
    }
    None
}

/// Tab and page orders the basic helper did not know.
fn orders(text: &str) -> Option<Smart> {
    let tab = |a| Some(Smart::Tab(a));
    match text {
        "close all other tabs" | "close other tabs" | "close the other tabs" | "close all tabs except this one" => return tab("tab-closeothers"),
        "close tabs to the right" => return tab("tab-closeright"),
        "close duplicate tabs" | "close duplicates" => return tab("tab-closedupes"),
        "duplicate tab" | "duplicate this tab" | "copy this tab" => return tab("tab-dup"),
        "pin this tab" | "pin tab" | "unpin this tab" | "unpin tab" => return tab("tab-pin"),
        "mute this tab" | "mute tab" | "mute" | "unmute this tab" | "unmute tab" | "unmute" => return tab("tab-mute"),
        "bookmark all tabs" => return tab("tab-bookmarkall"),
        "read this later" | "save this page for later" => return tab("tab-later"),
        _ => {}
    }
    let page = |a: &'static str, what: &str| Some(Smart::Page(a, what.to_string()));
    match text {
        "qr code" | "qr code for this page" | "make a qr code" | "show a qr code" | "send this page to my phone" => return page("qr", ""),
        "save as pdf" | "save this page as pdf" | "save this page as a pdf" | "make a pdf" | "make a pdf of this page" => return page("pdf", ""),
        "night mode" | "night mode on this page" | "make this page dark" | "darken this page" => return page("night", ""),
        "copy the link" | "copy this link" | "copy the address" | "copy this address" | "copy page link" => return page("copy", ""),
        "picture in picture" | "pip" | "pop out the video" => return page("pip", ""),
        "translate this page" | "translate this" | "translate the page" => return page("translate", ""),
        _ => {}
    }
    let language = text.strip_prefix("translate this page to ").or_else(|| text.strip_prefix("translate this page into ")).or_else(|| text.strip_prefix("translate this to "))?;
    crate::pagemenu::LANGUAGES.iter().find(|(_, name)| name.eq_ignore_ascii_case(language) || (language == "tagalog" && *name == "Filipino")).map(|(code, _)| Smart::Page("translate", code.to_string()))
}

fn number(n: f64) -> String {
    let text = if n.abs() >= 100.0 { format!("{n:.2}") } else { format!("{n:.4}") };
    let text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    if text == "-0" { "0".into() } else { text }
}

fn answer(n: f64, say: String) -> Option<Smart> {
    n.is_finite().then(|| Smart::Answer(say, Some(n)))
}

fn one(n: f64) -> Option<Smart> {
    answer(n, format!("= {}", number(n)))
}

/// "times 3", "plus 20%", "and half of that", "double it": the last answer, changed.
fn follow_up(text: &str, last: Option<f64>) -> Option<Smart> {
    let last = last?;
    let text = text.strip_prefix("and ").or_else(|| text.strip_prefix("then ")).unwrap_or(text).trim();
    let value = |s: &str| s.trim().trim_end_matches(" of that").trim_end_matches(" of it").replace(',', "").parse::<f64>().ok();
    match text {
        "double it" | "double that" | "twice that" => return one(last * 2.0),
        "triple it" | "triple that" => return one(last * 3.0),
        "half of that" | "half it" | "halve it" | "halve that" => return one(last / 2.0),
        "square it" | "squared" | "square that" => return one(last * last),
        "square root of that" | "square root of it" => return one(last.sqrt()),
        _ => {}
    }
    for (leads, op) in [(["plus ", "+ ", "add "], '+'), (["minus ", "- ", "subtract "], '-'), (["times ", "* ", "x "], '*'), (["divided by ", "/ ", "divide by "], '/'), (["multiply by ", "multiplied by ", "× "], '*')] {
        if let Some(rest) = leads.iter().find_map(|l| text.strip_prefix(l)) {
            // "plus 20%" adds a fifth of what there is.
            if let Some(percent) = rest.trim().strip_suffix('%').and_then(|p| p.trim().parse::<f64>().ok()) {
                return match op {
                    '+' => one(last * (1.0 + percent / 100.0)),
                    '-' => one(last * (1.0 - percent / 100.0)),
                    '*' => one(last * percent / 100.0),
                    _ => None,
                };
            }
            let by = value(rest)?;
            return one(match op {
                '+' => last + by,
                '-' => last - by,
                '*' => last * by,
                _ if by != 0.0 => last / by,
                _ => return Some(Smart::Answer("Nothing can be divided by zero.".into(), Some(last))),
            });
        }
    }
    let percent = text.strip_suffix("% of that").or_else(|| text.strip_suffix("% of it")).and_then(|p| p.trim_start_matches("what is ").trim().parse::<f64>().ok())?;
    one(last * percent / 100.0)
}

fn numbers(list: &str) -> Option<Vec<f64>> {
    let all: Vec<&str> = list.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|w| !w.is_empty() && *w != "and").collect();
    let parsed: Vec<f64> = all.iter().filter_map(|w| w.trim_start_matches(['$', '₱']).parse().ok()).collect();
    (parsed.len() == all.len() && (2..=200).contains(&parsed.len())).then_some(parsed)
}

fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (value, letters) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= value {
            out.push_str(letters);
            n -= value;
        }
    }
    out
}

fn more_maths(text: &str) -> Option<Smart> {
    let t = text.trim_start_matches("what is ").trim_start_matches("what's ").trim_start_matches("calculate ").trim_start_matches("the ").trim();
    let num = |s: &str| s.trim().trim_start_matches(['$', '₱']).replace(',', "").parse::<f64>().ok();
    for lead in ["square root of ", "sqrt ", "sqrt of ", "root of "] {
        if let Some(n) = t.strip_prefix(lead).and_then(num).filter(|n| *n >= 0.0) {
            return one(n.sqrt());
        }
    }
    if let Some(n) = t.strip_prefix("cube root of ").and_then(num) {
        return one(n.cbrt());
    }
    if let Some(n) = t.strip_prefix("factorial of ").or_else(|| t.strip_suffix(" factorial")).and_then(num).filter(|n| *n >= 0.0 && *n <= 170.0 && n.fract() == 0.0) {
        return one((1..=n as u64).map(|i| i as f64).product());
    }
    for (lead, what) in [("average of ", 0), ("mean of ", 0), ("average ", 0), ("sum of ", 1), ("total of ", 1), ("add up ", 1), ("biggest of ", 2), ("largest of ", 2), ("max of ", 2), ("smallest of ", 3), ("min of ", 3), ("median of ", 4)] {
        if let Some(mut all) = t.strip_prefix(lead).and_then(numbers) {
            let n = match what {
                0 => all.iter().sum::<f64>() / all.len() as f64,
                1 => all.iter().sum(),
                2 => all.iter().cloned().fold(f64::MIN, f64::max),
                3 => all.iter().cloned().fold(f64::MAX, f64::min),
                _ => {
                    all.sort_by(f64::total_cmp);
                    let mid = all.len() / 2;
                    if all.len() % 2 == 0 { (all[mid - 1] + all[mid]) / 2.0 } else { all[mid] }
                }
            };
            return one(n);
        }
    }
    // "increase 200 by 15%", "decrease 80 by 25 percent"
    for (lead, sign) in [("increase ", 1.0), ("decrease ", -1.0), ("reduce ", -1.0)] {
        if let Some((base, by)) = t.strip_prefix(lead).and_then(|r| r.split_once(" by ")) {
            let by = by.trim();
            let percent = by.strip_suffix('%').or_else(|| by.strip_suffix(" percent"));
            let base = num(base)?;
            return one(match percent {
                Some(p) => base * (1.0 + sign * num(p)? / 100.0),
                None => base + sign * num(by)?,
            });
        }
    }
    // "tip 15% on 480", "15% tip on 480 split between 4"
    if t.contains("tip") {
        let words: Vec<&str> = t.split_whitespace().collect();
        let percent = words.iter().find_map(|w| w.strip_suffix('%').and_then(num))?;
        let bill = t.split_once(" on ").and_then(|(_, r)| r.split_whitespace().next()).and_then(num)?;
        let tip = bill * percent / 100.0;
        let people = t.split_once("between ").or_else(|| t.split_once("by ")).and_then(|(_, r)| r.split_whitespace().next()).and_then(num).filter(|p| *p >= 1.0);
        let mut say = format!("Tip: {}. Total: {}.", number(tip), number(bill + tip));
        if let Some(p) = people {
            say.push_str(&format!(" That is {} each.", number((bill + tip) / p)));
        }
        return answer(bill + tip, say);
    }
    if let Some(rest) = t.strip_prefix("is ") {
        if let Some(n) = rest.strip_suffix(" prime").or_else(|| rest.strip_suffix(" a prime number")).or_else(|| rest.strip_suffix(" a prime")).and_then(num).filter(|n| *n >= 0.0 && *n <= 1e14 && n.fract() == 0.0) {
            let n = n as u64;
            let divisor = if n < 2 { None } else { (2..).take_while(|d| d * d <= n).find(|d| n % d == 0) };
            return Some(Smart::Answer(match (n, divisor) {
                (0 | 1, _) => format!("No, {n} is not a prime number."),
                (_, None) => format!("Yes, {n} is a prime number."),
                (_, Some(d)) => format!("No, {n} is {d} × {}.", n / d),
            }, Some(n as f64)));
        }
    }
    // Other ways of writing a number.
    for (tail, base) in [(" in hex", 16), (" in hexadecimal", 16), (" to hex", 16), (" in binary", 2), (" to binary", 2), (" in roman numerals", 0), (" in roman", 0), (" in decimal", 10), (" to decimal", 10)] {
        if let Some(value) = t.strip_suffix(tail).map(|v| v.trim_start_matches("convert ").trim()) {
            let n = if let Some(hex) = value.strip_prefix("0x") {
                u64::from_str_radix(hex, 16).ok()?
            } else if let Some(bin) = value.strip_prefix("0b") {
                u64::from_str_radix(bin, 2).ok()?
            } else {
                value.parse::<u64>().ok()?
            };
            let written = match base {
                16 => format!("0x{n:X}"),
                2 => format!("0b{n:b}"),
                10 => n.to_string(),
                _ if (1..=3999).contains(&n) => roman(n as u32),
                _ => return Some(Smart::Answer("Roman numerals go from 1 to 3999.".into(), None)),
            };
            return Some(Smart::Answer(format!("{value} = {written}"), Some(n as f64)));
        }
    }
    // "bmi 70 kg 175 cm"
    if let Some(rest) = t.strip_prefix("bmi ") {
        let words: Vec<String> = rest.replace("kg", " kg ").replace("cm", " cm ").split_whitespace().map(str::to_string).collect();
        let before = |unit: &str| words.iter().position(|w| w == unit).and_then(|i| i.checked_sub(1)).and_then(|i| num(&words[i]));
        let (kg, cm) = (before("kg")?, before("cm")?);
        let bmi = kg / (cm / 100.0).powi(2);
        let band = if bmi < 18.5 { "under the usual range" } else if bmi < 25.0 { "in the usual range" } else if bmi < 30.0 { "over the usual range" } else { "well over the usual range" };
        return answer(bmi, format!("BMI {bmi:.1}: {band} for adults. It is only a rough guide."));
    }
    None
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// "june 12 1998", "12 june", "christmas 2027", "2027-03-01".
fn date_of(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let text = text.trim().trim_start_matches("the ").replace(',', " ");
    match text.as_str() {
        "today" | "now" => return Some(today),
        "tomorrow" => return Some(today + Duration::days(1)),
        "yesterday" => return Some(today - Duration::days(1)),
        _ => {}
    }
    if let Ok(d) = NaiveDate::parse_from_str(&text, "%Y-%m-%d") {
        return Some(d);
    }
    let mut words: Vec<&str> = text.split_whitespace().filter(|w| *w != "of").collect();
    let year = words.last().and_then(|w| w.parse::<i32>().ok()).filter(|y| (1000..=2999).contains(y));
    if year.is_some() {
        words.pop();
    }
    let year = year.unwrap_or_else(|| today.year());
    let named: Option<(u32, u32)> = match words.join(" ").as_str() {
        "christmas" | "xmas" => Some((12, 25)),
        "new year" | "new year's day" | "new years" => Some((1, 1)),
        "new year's eve" => Some((12, 31)),
        "halloween" => Some((10, 31)),
        "valentine's day" | "valentines day" | "valentines" => Some((2, 14)),
        _ => None,
    };
    if let Some((m, d)) = named {
        return NaiveDate::from_ymd_opt(year, m, d);
    }
    let [a, b] = words[..] else { return None };
    let month = |w: &str| MONTHS.iter().position(|m| *m == w || (w.len() >= 3 && m.starts_with(w))).map(|i| i as u32 + 1);
    let day = |w: &str| w.trim_end_matches("st").trim_end_matches("nd").trim_end_matches("rd").trim_end_matches("th").parse::<u32>().ok();
    match (month(a), month(b)) {
        (Some(m), _) => NaiveDate::from_ymd_opt(year, m, day(b)?),
        (_, Some(m)) => NaiveDate::from_ymd_opt(year, m, day(a)?),
        _ => None,
    }
}

fn long_date(d: NaiveDate) -> String {
    d.format("%A, %-d %B %Y").to_string()
}

fn dates(text: &str, today: NaiveDate) -> Option<Smart> {
    let say = |s: String| Some(Smart::Answer(s, None));
    if let Some(rest) = ["what day is ", "what day was ", "what day of the week is ", "what day of the week was ", "which day is "].iter().find_map(|l| text.strip_prefix(l)) {
        let d = date_of(rest, today)?;
        return say(format!("{} is a {}.", d.format("%-d %B %Y"), d.format("%A")));
    }
    if let Some((a, b)) = text.strip_prefix("how many days between ").or_else(|| text.strip_prefix("days between ")).and_then(|r| r.split_once(" and ")) {
        let (a, b) = (date_of(a, today)?, date_of(b, today)?);
        let n = (b - a).num_days().abs();
        return Some(Smart::Answer(format!("{n} {} between {} and {}.", if n == 1 { "day" } else { "days" }, long_date(a), long_date(b)), Some(n as f64)));
    }
    if let Some(rest) = text.strip_prefix("how old is someone born ").or_else(|| text.strip_prefix("how old am i if i was born ")).or_else(|| text.strip_prefix("age of someone born ")) {
        let rest = rest.trim_start_matches("in ").trim_start_matches("on ");
        if let Ok(year) = rest.parse::<i32>() {
            let age = today.year() - year;
            return (0..=130).contains(&age).then(|| Smart::Answer(format!("{} or {age}, depending on whether the birthday has passed this year.", age - 1), Some(age as f64)));
        }
        let born = date_of(rest, today)?;
        let mut age = today.year() - born.year();
        if (today.month(), today.day()) < (born.month(), born.day()) {
            age -= 1;
        }
        return (0..=130).contains(&age).then(|| Smart::Answer(format!("{age} years old."), Some(age as f64)));
    }
    // "what date is 90 days from now", "3 weeks ago"
    let t = ["what date is ", "what day is it ", "what is the date ", "date "].iter().find_map(|l| text.strip_prefix(l)).unwrap_or(text);
    let words: Vec<&str> = t.trim_start_matches("in ").split_whitespace().collect();
    let [amount, unit, ref tail @ ..] = words[..] else { return None };
    let amount: i64 = if matches!(amount, "a" | "an") { 1 } else { amount.parse().ok()? };
    let days = match unit {
        "day" | "days" => 1,
        "week" | "weeks" => 7,
        _ => return None,
    };
    let sign = match tail.join(" ").as_str() {
        "from now" | "from today" | "later" => 1,
        "ago" | "before today" => -1,
        "" if t.starts_with("in ") => 1,
        _ => return None,
    };
    if amount > 100_000 {
        return None;
    }
    let d = today.checked_add_signed(Duration::days(amount * days * sign))?;
    say(format!("{}.", long_date(d)))
}

/// Summer time by the usual rule of each part of the world.
#[derive(Clone, Copy)]
enum Summer {
    None,
    /// Last Sunday of March to last Sunday of October.
    Europe,
    /// Second Sunday of March to first Sunday of November.
    America,
    /// First Sunday of October to first Sunday of April.
    Australia,
}

/// City, minutes ahead of UTC in winter, and its summer time rule.
const CITIES: &[(&str, i64, Summer)] = &[
    ("manila", 480, Summer::None), ("philippines", 480, Summer::None), ("singapore", 480, Summer::None), ("hong kong", 480, Summer::None), ("beijing", 480, Summer::None), ("china", 480, Summer::None), ("taipei", 480, Summer::None), ("perth", 480, Summer::None),
    ("tokyo", 540, Summer::None), ("japan", 540, Summer::None), ("seoul", 540, Summer::None), ("korea", 540, Summer::None), ("bangkok", 420, Summer::None), ("jakarta", 420, Summer::None), ("vietnam", 420, Summer::None), ("hanoi", 420, Summer::None),
    ("india", 330, Summer::None), ("delhi", 330, Summer::None), ("mumbai", 330, Summer::None), ("dubai", 240, Summer::None), ("uae", 240, Summer::None), ("riyadh", 180, Summer::None), ("saudi arabia", 180, Summer::None), ("qatar", 180, Summer::None), ("moscow", 180, Summer::None),
    ("london", 0, Summer::Europe), ("uk", 0, Summer::Europe), ("lisbon", 0, Summer::Europe), ("paris", 60, Summer::Europe), ("berlin", 60, Summer::Europe), ("madrid", 60, Summer::Europe), ("rome", 60, Summer::Europe), ("amsterdam", 60, Summer::Europe),
    ("new york", -300, Summer::America), ("toronto", -300, Summer::America), ("miami", -300, Summer::America), ("chicago", -360, Summer::America), ("denver", -420, Summer::America), ("los angeles", -480, Summer::America), ("san francisco", -480, Summer::America), ("seattle", -480, Summer::America), ("vancouver", -480, Summer::America),
    ("sydney", 600, Summer::Australia), ("melbourne", 600, Summer::Australia), ("utc", 0, Summer::None), ("gmt", 0, Summer::None),
];

fn sunday(year: i32, month: u32, nth: i32) -> Option<NaiveDate> {
    if nth > 0 {
        NaiveDate::from_weekday_of_month_opt(year, month, Weekday::Sun, nth as u8)
    } else {
        (1..=5).rev().find_map(|n| NaiveDate::from_weekday_of_month_opt(year, month, Weekday::Sun, n))
    }
}

/// Minutes ahead of UTC on that day. The hour summer time changes is not counted.
fn offset(base: i64, rule: Summer, day: NaiveDate) -> i64 {
    let y = day.year();
    let summer = match rule {
        Summer::None => false,
        Summer::Europe => sunday(y, 3, -1).zip(sunday(y, 10, -1)).is_some_and(|(a, b)| day >= a && day < b),
        Summer::America => sunday(y, 3, 2).zip(sunday(y, 11, 1)).is_some_and(|(a, b)| day >= a && day < b),
        Summer::Australia => sunday(y, 10, 1).zip(sunday(y, 4, 1)).is_some_and(|(a, b)| day >= a || day < b),
    };
    base + if summer { 60 } else { 0 }
}

fn clock(text: &str, now: DateTime<Utc>) -> Option<Smart> {
    let place = ["what time is it in ", "what is the time in ", "whats the time in ", "what's the time in ", "time in ", "current time in "].iter().find_map(|l| text.strip_prefix(l))?;
    let place = place.trim().trim_start_matches("the ");
    let (name, base, rule) = CITIES.iter().find(|(c, ..)| *c == place)?;
    let there = now + Duration::minutes(offset(*base, *rule, now.date_naive()));
    let (pm, hour) = there.hour12();
    let name: String = name.split(' ').map(|w| if matches!(w, "uk" | "uae" | "utc" | "gmt") { w.to_uppercase() } else { w[..1].to_uppercase() + &w[1..] }).collect::<Vec<_>>().join(" ");
    Some(Smart::Answer(format!("It is {hour}:{:02} {} on {} in {name}.", there.minute(), if pm { "PM" } else { "AM" }, there.format("%A")), None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ask(text: &str, last: Option<f64>) -> Option<Smart> {
        parse(text, last, Utc.with_ymd_and_hms(2026, 12, 16, 3, 0, 0).unwrap(), NaiveDate::from_ymd_opt(2026, 12, 16).unwrap())
    }
    fn said(text: &str) -> String {
        match ask(text, None) {
            Some(Smart::Answer(words, _)) => words,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn follow_ups_change_the_last_answer() {
        assert_eq!(ask("times 3", Some(30.0)), Some(Smart::Answer("= 90".into(), Some(90.0))));
        assert_eq!(ask("and plus 20%", Some(50.0)), Some(Smart::Answer("= 60".into(), Some(60.0))));
        assert_eq!(ask("half of that", Some(9.0)), Some(Smart::Answer("= 4.5".into(), Some(4.5))));
        assert_eq!(ask("10% of that", Some(200.0)), Some(Smart::Answer("= 20".into(), Some(20.0))));
        assert_eq!(ask("times 3", None), None);
    }

    #[test]
    fn harder_sums_and_other_ways_of_writing_numbers() {
        assert_eq!(said("what is the square root of 144?"), "= 12");
        assert_eq!(said("average of 4, 8 and 15"), "= 9");
        assert_eq!(said("increase 200 by 15%"), "= 230");
        assert_eq!(said("tip 10% on 500 split between 4"), "Tip: 50. Total: 550. That is 137.5 each.");
        assert_eq!(said("is 97 prime"), "Yes, 97 is a prime number.");
        assert_eq!(said("is 91 prime"), "No, 91 is 7 × 13.");
        assert_eq!(said("255 in hex"), "255 = 0xFF");
        assert_eq!(said("2026 in roman numerals"), "2026 = MMXXVI");
        assert_eq!(said("0xff to decimal"), "0xff = 255");
        assert!(said("bmi 70kg 175cm").starts_with("BMI 22.9"));
    }

    #[test]
    fn dates_and_clocks() {
        assert_eq!(said("what day is christmas 2027"), "25 December 2027 is a Saturday.");
        assert_eq!(said("days between june 1 and june 30"), "29 days between Monday, 1 June 2026 and Tuesday, 30 June 2026.");
        assert_eq!(said("what date is 30 days from now"), "Friday, 15 January 2027.");
        assert_eq!(said("how old is someone born june 12 2000"), "26 years old.");
        assert_eq!(said("time in tokyo"), "It is 12:00 PM on Wednesday in Tokyo.");
        // Winter: no summer time in London or New York.
        assert_eq!(said("what time is it in new york"), "It is 10:00 PM on Tuesday in New York.");
    }

    #[test]
    fn timers_reminders_and_notes() {
        assert_eq!(ask("set a timer for 5 minutes", None), Some(Smart::Remind(300, "Your 5 minutes timer is done.".into())));
        assert_eq!(ask("Remind me in 1 hour and 30 minutes to Call Mom", None), Some(Smart::Remind(5400, "Call Mom".into())));
        assert_eq!(ask("remind me to drink water in 20 min", None), Some(Smart::Remind(1200, "drink water".into())));
        assert_eq!(ask("note: Locker code is A42", None), Some(Smart::Note("Locker code is A42".into())));
        assert_eq!(ask("what did I say about locker?", None), Some(Smart::ShowNotes(Some("locker".into()))));
        assert_eq!(ask("delete note 2", None), Some(Smart::ForgetNotes(Some(2))));
        assert_eq!(ask("close all other tabs", None), Some(Smart::Tab("tab-closeothers")));
        assert_eq!(ask("translate this page to Japanese", None), Some(Smart::Page("translate", "ja".into())));
        assert_eq!(ask("open youtube", None), None);
    }
}
