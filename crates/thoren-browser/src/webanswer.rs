//! Answers from the web for the basic helper. It searches, reads the first pages, and keeps the
//! sentences that answer the question: no model, and nothing leaves the PC except the search and
//! the page requests themselves. It is used only when the person asks the helper a question.

use std::io::Read;
use std::time::Duration;

/// What was found: the points worth showing, and where each came from.
pub struct Found {
    pub points: Vec<String>,
    /// Site name and address of each page that gave something.
    pub sources: Vec<(String, String)>,
}

const SEARCH: &str = "https://html.duckduckgo.com/html/?q=";
const WIKI: &str = "https://en.wikipedia.org/w/api.php";
/// A page larger than this is read only as far as this.
const PAGE_LIMIT: u64 = 1_500_000;
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";

#[derive(Debug, PartialEq, Clone)]
struct Hit {
    title: String,
    url: String,
    snippet: String,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(6)).timeout(Duration::from_secs(10)).redirects(0).https_only(true).user_agent(AGENT).build()
}

// ---- small text tools

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(v) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..end];
        let found = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('\u{2013}'),
            "mdash" => Some('\u{2014}'),
            "hellip" => Some('\u{2026}'),
            "rsquo" | "lsquo" => Some('\''),
            "ldquo" | "rdquo" => Some('"'),
            _ => name.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => n.parse().ok(),
            }).and_then(char::from_u32),
        };
        match found {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of some HTML: tags gone, entities read, one line per block.
fn strip(html: &str) -> String {
    const BLOCKS: &[&str] = &["p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "ul", "ol", "table", "blockquote", "dd", "dt", "pre"];
    let mut out = String::with_capacity(html.len() / 2);
    let mut tag = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                let name = tag.trim_start_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("").to_ascii_lowercase();
                if BLOCKS.contains(&name.as_str()) {
                    out.push('\n');
                }
            }
            (true, c) => {
                if tag.len() < 24 {
                    tag.push(c);
                }
            }
            (false, c) => out.push(c),
        }
    }
    entities(&out)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `html` without every `<tag ...>...</tag>`.
fn cut(html: &str, tag: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    while let Some(i) = lower[at..].find(&open).map(|i| i + at) {
        let after = lower.as_bytes().get(i + open.len()).copied().unwrap_or(b'>');
        if !matches!(after, b'>' | b' ' | b'/' | b'\n' | b'\t' | b'\r') {
            out.push_str(&html[at..i + open.len()]);
            at = i + open.len();
            continue;
        }
        out.push_str(&html[at..i]);
        match lower[i..].find(&close) {
            Some(j) => at = i + j + close.len(),
            None => {
                at = html.len();
                break;
            }
        }
    }
    out.push_str(&html[at..]);
    out
}

/// What is between `<tag ...>` and `</tag>`, the first time.
fn inner(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find(&format!("<{tag}"))?;
    let open_end = lower[start..].find('>')? + start + 1;
    let end = lower[open_end..].find(&format!("</{tag}>"))? + open_end;
    Some(html[open_end..end].to_string())
}

/// What a page says, without its menus, scripts and forms; the article when it has one.
fn page_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["script", "style", "noscript", "nav", "header", "footer", "aside", "form", "svg", "template", "iframe", "button"] {
        s = cut(&s, tag);
    }
    while let (Some(a), Some(b)) = (s.find("<!--"), s.find("-->")) {
        if b < a {
            break;
        }
        s.replace_range(a..b + 3, "");
    }
    for tag in ["article", "main"] {
        if let Some(text) = inner(&s, tag).map(|i| strip(&i)).filter(|t| t.chars().count() > 600) {
            return text;
        }
    }
    strip(&s)
}

// ---- reading

fn public_host(host: &str) -> bool {
    !host.is_empty()
        && host.contains('.')
        && host.parse::<std::net::IpAddr>().is_err()
        && !host.starts_with('[')
        && !host.ends_with(".local")
        && !host.ends_with(".internal")
        && !host.ends_with(".localhost")
        && host != "localhost"
}

fn host_of(url: &str) -> String {
    crate::shields::host_of(url).trim_start_matches("www.").to_string()
}

/// A page's HTML or text, if it can be read safely: only https, only public sites, and never
/// more than a few redirects.
fn fetch(agent: &ureq::Agent, url: &str, allow: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut url = url.to_string();
    for _ in 0..4 {
        let before_path = url.strip_prefix("https://")?.split('/').next()?;
        if before_path.contains('@') || !public_host(&crate::shields::host_of(&url)) || !allow(&url) {
            return None;
        }
        match agent.get(&url).set("Accept", "text/html,text/plain;q=0.9").call() {
            Ok(reply) => {
                let kind = reply.content_type().to_ascii_lowercase();
                if !(kind.contains("text/html") || kind.contains("text/plain") || kind.contains("xhtml")) {
                    return None;
                }
                let mut body = Vec::new();
                reply.into_reader().take(PAGE_LIMIT).read_to_end(&mut body).ok()?;
                return Some(String::from_utf8_lossy(&body).into_owned());
            }
            Err(ureq::Error::Status(301 | 302 | 303 | 307 | 308, reply)) => {
                let to = reply.header("location")?.to_string();
                url = if to.starts_with("https://") {
                    to
                } else if to.starts_with('/') {
                    format!("https://{before_path}{to}")
                } else {
                    return None;
                };
            }
            Err(_) => return None,
        }
    }
    None
}

// ---- the search

fn tag_text(from: &str) -> String {
    let Some(open) = from.find('>') else { return String::new() };
    let rest = &from[open + 1..];
    let end = rest.find("</a>").unwrap_or(rest.len());
    strip(&rest[..end]).replace('\n', " ")
}

/// The real address behind a search result link.
fn real_address(href: &str) -> Option<String> {
    let href = entities(href);
    let url = match href.find("uddg=") {
        Some(i) => decode(href[i + 5..].split('&').next()?),
        None if href.starts_with("//") => format!("https:{href}"),
        None => href,
    };
    (url.starts_with("https://") && !host_of(&url).ends_with("duckduckgo.com")).then_some(url)
}

fn parse_results(html: &str) -> Vec<Hit> {
    let mut starts = Vec::new();
    let mut from = 0;
    while let Some(at) = html[from..].find("class=\"result__a\"") {
        starts.push(from + at);
        from += at + 10;
    }
    let mut hits = Vec::new();
    for (n, &start) in starts.iter().enumerate() {
        let block = &html[start..starts.get(n + 1).copied().unwrap_or(html.len())];
        let Some(href) = block.find("href=\"").and_then(|p| block[p + 6..].split('"').next()) else { continue };
        let Some(url) = real_address(href) else { continue };
        let snippet = block.find("result__snippet").map(|p| tag_text(&block[p..])).unwrap_or_default();
        hits.push(Hit { title: tag_text(block), url, snippet });
    }
    hits
}

fn search(agent: &ureq::Agent, question: &str) -> Vec<Hit> {
    let Ok(reply) = agent.get(&format!("{SEARCH}{}", encode(question))).call() else { return Vec::new() };
    let mut body = String::new();
    if reply.into_reader().take(PAGE_LIMIT).read_to_string(&mut body).is_err() {
        return Vec::new();
    }
    parse_results(&body)
}

// ---- choosing

const SMALL: &[&str] = &[
    "what", "whats", "who", "whom", "when", "where", "why", "how", "which", "is", "are", "was", "were", "be", "do", "does", "did", "can", "could", "should", "would", "will", "a", "an", "the", "of", "in", "on", "at", "to", "for", "from", "by", "with", "about", "me", "my", "please", "tell",
    "explain", "define", "meaning", "give", "find", "out", "look", "up", "search", "web", "internet", "online", "and", "or", "it", "its", "this", "that", "there", "their", "them", "they", "you", "your", "i", "we", "us", "answer", "information", "info", "some", "any",
];

/// The words of a question that matter.
pub fn keywords(question: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for w in question.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if w.chars().count() > 1 && !SMALL.contains(&w) && !words.iter().any(|x| x == w) {
            words.push(w.to_string());
        }
    }
    words
}

fn stem(word: &str) -> &str {
    if word.len() > 3 {
        word.strip_suffix('s').unwrap_or(word)
    } else {
        word
    }
}

fn sentences(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    for line in text.lines() {
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        let mut start = 0;
        for (n, (at, c)) in chars.iter().enumerate() {
            let last = n + 1 == chars.len();
            let ends = matches!(c, '.' | '!' | '?') && chars.get(n + 1).is_none_or(|(_, next)| next.is_whitespace()) && chars.get(n + 2).is_none_or(|(_, next)| next.is_uppercase() || next.is_ascii_digit() || matches!(next, '"' | '\'' | '('));
            if ends || last {
                let end = at + c.len_utf8();
                all.push(line[start..end].trim().to_string());
                start = end;
            }
        }
    }
    all
}

const JUNK: &[&str] = &["cookie", "subscribe", "sign up", "sign in", "log in", "privacy policy", "terms of", "\u{a9}", "all rights reserved", "newsletter", "advertis", "click here"];

/// The sentences of a text that carry the most of the words asked about, best first.
fn best_sentences(text: &str, words: &[String], most: usize) -> Vec<String> {
    if words.is_empty() {
        return Vec::new();
    }
    // Pages say "they" after the first sentence, so a short question needs only one of its words.
    let need = if words.len() <= 3 { 1 } else { words.len() / 2 };
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    for (at, s) in sentences(text).into_iter().enumerate() {
        let lower = s.to_lowercase();
        let hits = words.iter().filter(|w| lower.contains(stem(w))).count();
        let length = s.chars().count();
        if hits >= need && (40..=320).contains(&length) && !JUNK.iter().any(|j| lower.contains(j)) && !found.iter().any(|(_, _, f)| *f == s) {
            found.push((hits, at, s));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().take(most).map(|(_, _, s)| s).collect()
}

fn shorten(text: &str) -> String {
    if text.chars().count() <= 300 {
        return text.to_string();
    }
    let cut: String = text.chars().take(300).collect();
    format!("{}\u{2026}", cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a))
}

// ---- Wikipedia

/// The first sentences of the article that best fits the question: (address, points).
fn wikipedia(agent: &ureq::Agent, words: &[String], define: bool) -> Option<(String, Vec<String>)> {
    let find = format!("{WIKI}?action=query&list=search&srsearch={}&srlimit=1&format=json&utf8=1", encode(&words.join(" ")));
    let found: serde_json::Value = serde_json::from_str(&agent.get(&find).call().ok()?.into_string().ok()?).ok()?;
    let title = found["query"]["search"][0]["title"].as_str()?.to_string();
    // An article that has none of the words in its name is probably not what was asked about.
    let lower = title.to_lowercase();
    if !words.iter().any(|w| lower.contains(stem(w))) {
        return None;
    }
    let read = format!("{WIKI}?action=query&prop=extracts&exintro=1&explaintext=1&redirects=1&exsentences=5&titles={}&format=json&utf8=1", encode(&title));
    let page: serde_json::Value = serde_json::from_str(&agent.get(&read).call().ok()?.into_string().ok()?).ok()?;
    let extract = page["query"]["pages"].as_object()?.values().next()?["extract"].as_str()?.to_string();
    let url = format!("https://en.wikipedia.org/wiki/{}", encode(&title.replace(' ', "_")).replace("%28", "(").replace("%29", ")"));
    // "What is a red panda" wants the definition; "what do red pandas eat", the sentences that fit.
    let points = if define { sentences(&extract).into_iter().filter(|s| s.chars().count() >= 30).take(2).collect() } else { best_sentences(&extract, words, 2) };
    (!points.is_empty()).then_some((url, points))
}

/// Whether the question asks what something is, not how, why or when.
fn asks_what_it_is(question: &str) -> bool {
    let q = question.trim().to_lowercase();
    !["how ", "why ", "when ", "where ", "which ", "what do ", "what does ", "what did ", "can ", "do ", "does ", "did ", "is ", "are ", "will ", "should ", "how"].iter().any(|l| q.starts_with(l)) && keywords(&q).len() <= 3
}

// ---- the whole lookup

/// Looks the question up on the web. `allow` says whether a page may be opened (Site Watch).
pub fn lookup(question: &str, allow: &dyn Fn(&str) -> bool) -> Result<Found, String> {
    let words = keywords(question);
    if words.is_empty() {
        return Err("Tell me what to look up.".into());
    }
    let agent = agent();
    let hits = search(&agent, question);
    let wiki = wikipedia(&agent, &words, asks_what_it_is(question));
    if hits.is_empty() && wiki.is_none() {
        return Err("I could not get answers from the web just now. Check your connection, or try again in a moment.".into());
    }
    let mut points: Vec<String> = Vec::new();
    let mut sources: Vec<(String, String)> = Vec::new();
    if let Some((url, lead)) = wiki {
        points.extend(lead);
        sources.push(("wikipedia.org".into(), url));
    }
    // What the search itself showed under each result.
    for hit in hits.iter().take(4).filter(|h| allow(&h.url)) {
        let lower = hit.snippet.to_lowercase();
        let matched = words.iter().filter(|w| lower.contains(stem(w))).count();
        if hit.snippet.chars().count() >= 40 && matched >= if words.len() <= 3 { 1 } else { words.len() / 2 } && points.len() < 5 {
            points.push(hit.snippet.clone());
            if !sources.iter().any(|(h2, _)| *h2 == host_of(&hit.url)) {
                sources.push((host_of(&hit.url), hit.url.clone()));
            }
        }
    }
    // And the pages themselves: the first two that can be read.
    let mut read = 0;
    for hit in hits.iter().filter(|h| !host_of(&h.url).ends_with("wikipedia.org")).take(4) {
        if read == 2 {
            break;
        }
        let Some(html) = fetch(&agent, &hit.url, allow) else { continue };
        let best = best_sentences(&page_text(&html), &words, 2);
        if !best.is_empty() {
            read += 1;
            points.extend(best);
            if !sources.iter().any(|(h2, _)| *h2 == host_of(&hit.url)) {
                sources.push((host_of(&hit.url), hit.url.clone()));
            }
        }
    }
    // The same thing said twice is said once.
    let mut kept: Vec<String> = Vec::new();
    for p in points {
        let p = shorten(p.trim());
        let key = p.to_lowercase();
        let head = |s: &str| s.chars().take(60).collect::<String>();
        let dull = |a: &str, b: &str| a.contains(&head(b)) || b.contains(&head(a));
        if !kept.iter().any(|k| dull(&k.to_lowercase(), &key)) {
            kept.push(p);
        }
    }
    // Those that carry most of the question's words first.
    let score = |p: &String| {
        let lower = p.to_lowercase();
        words.iter().filter(|w| lower.contains(stem(w))).count()
    };
    kept.sort_by_key(|p| std::cmp::Reverse(score(p)));
    kept.truncate(4);
    if kept.is_empty() {
        let pages: Vec<(String, String)> = hits.iter().filter(|h| allow(&h.url)).take(3).map(|h| (host_of(&h.url), h.url.clone())).collect();
        return Err(if pages.is_empty() { "I found nothing that answers that.".into() } else { format!("I found pages, but none that answers that clearly. Try {}.", pages.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>().join(", ")) });
    }
    sources.truncate(4);
    Ok(Found { points: kept, sources })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESULTS: &str = r#"<div class="result results_links"><h2 class="result__title"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.worldatlas.com%2Fanimals%2Fwhat%2Ddo%2Dred%2Dpandas%2Deat.html&amp;rut=abc">What Do <b>Red</b> Pandas Eat?</a></h2><a class="result__snippet" href="//duckduckgo.com/l/?uddg=x">Red pandas are voracious bamboo eaters. Bamboo is 95% of their diet &amp; they eat shoots.</a></div>
<div class="result"><a rel="nofollow" class="result__a" href="//duckduckgo.com/y.js?ad_domain=shop.example&amp;ad_provider=bing">An ad</a><a class="result__snippet" href="x">Buy now</a></div>
<div class="result"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fanimalcorner.org%2Fanimals%2Fred-panda%2F&amp;rut=def">Red Panda</a><a class="result__snippet" href="y">They live in the Himalayas.</a></div>"#;

    #[test]
    fn the_search_page_is_read_and_ads_are_left_out() {
        let hits = parse_results(RESULTS);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].url, "https://www.worldatlas.com/animals/what-do-red-pandas-eat.html");
        assert_eq!(hits[0].title, "What Do Red Pandas Eat?");
        assert_eq!(hits[0].snippet, "Red pandas are voracious bamboo eaters. Bamboo is 95% of their diet & they eat shoots.");
        assert_eq!(hits[1].url, "https://animalcorner.org/animals/red-panda/");
    }

    #[test]
    fn a_page_is_read_without_its_menus_and_scripts() {
        let page = "<html><head><script>var a = 'Red pandas hidden';</script><style>p{}</style></head><body><nav><a>Home</a><a>About us</a></nav><p>Red pandas eat mostly bamboo, and also eggs, birds and insects when they can.</p><footer>All rights reserved</footer></body></html>";
        let text = page_text(page);
        assert!(text.contains("Red pandas eat mostly bamboo"), "{text}");
        assert!(!text.contains("hidden") && !text.contains("Home") && !text.contains("rights"), "{text}");
    }

    #[test]
    fn the_sentences_that_answer_come_first() {
        let text = "Red pandas live in the mountains of Nepal and China, high in the trees.\nTheir diet is mostly bamboo, which makes up about ninety five percent of what they eat.\nSubscribe to our newsletter for more bamboo and diet news every week.\nThey also eat eggs, berries and insects now and then.";
        let words = keywords("what do red pandas eat");
        assert_eq!(words, ["red", "pandas", "eat"]);
        let best = best_sentences(text, &words, 3);
        assert_eq!(best.len(), 3, "{best:?}");
        assert!(best[0].starts_with("Red pandas live"), "the one with most of the words is first: {best:?}");
        assert!(best.iter().all(|s| !s.contains("newsletter")));
        assert!(best.iter().any(|s| s.contains("eggs")), "{best:?}");
    }

    #[test]
    fn only_public_sites_are_read() {
        for no in ["localhost", "192.168.1.1", "router", "printer.local", "nas.internal", "[::1]", "10.0.0.2", ""] {
            assert!(!public_host(no), "{no}");
        }
        assert!(public_host("en.wikipedia.org"));
        let agent = agent();
        let yes = |_: &str| true;
        for url in ["http://example.com/", "https://127.0.0.1/", "https://user@example.com/", "https://192.168.0.1/admin", "ftp://example.com/"] {
            assert!(fetch(&agent, url, &yes).is_none(), "{url}");
        }
        assert!(fetch(&agent, "https://example.com/", &|_: &str| false).is_none(), "a flagged site is not opened");
    }

    #[test]
    fn text_is_encoded_and_decoded() {
        assert_eq!(encode("who was Ada Lovelace?"), "who%20was%20Ada%20Lovelace%3F");
        assert_eq!(decode("https%3A%2F%2Fa.b%2Fc%2D1"), "https://a.b/c-1");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(entities("Tom &amp; Jerry &#39;s &#x41; &bogus; &"), "Tom & Jerry 's A &bogus; &");
    }

    #[test]
    fn what_something_is_differs_from_how_or_why() {
        assert!(asks_what_it_is("red pandas") && asks_what_it_is("who was Ada Lovelace?") && asks_what_it_is("what is a red panda"));
        assert!(!asks_what_it_is("what do red pandas eat") && !asks_what_it_is("how tall is Everest") && !asks_what_it_is("why is the sky blue"));
    }

    #[test]
    fn long_points_are_cut_at_a_word() {
        let long = "word ".repeat(100);
        let short = shorten(&long);
        assert!(short.chars().count() <= 301 && short.ends_with('\u{2026}'));
    }

    /// Needs the internet: `cargo test -p thoren-browser live_ -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_a_real_question_gets_an_answer() {
        let asked = std::env::var("LIVEQ").unwrap_or_else(|_| "what do red pandas eat".into());
        let found = lookup(&asked, &|_: &str| true).expect("an answer");
        for p in &found.points {
            println!("- {p}");
        }
        println!("{:?}", found.sources);
        if std::env::var("LIVEQ").is_err() {
            assert!(found.points.iter().any(|p| p.to_lowercase().contains("bamboo")));
        }
    }
}
