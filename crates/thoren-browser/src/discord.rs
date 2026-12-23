//! "Show on Discord" (off until turned on in Settings): tells the Discord program on this PC what
//! is open, over its local pipe. Thoren itself sends nothing over the internet for this.
//!
//! What can be seen is kept narrow on purpose:
//! - private tabs: nothing at all;
//! - adult pages: only "Browsing" and a timer;
//! - video and music sites, and public pages such as a Roblox game: the title (drug words
//!   blanked), a picture and a link to that page;
//! - every other site: its name and a link to its front page only, never the page you are on.
//! Sites that could break Discord's rules (gambling, drugs, piracy, cheats, IP loggers) get no link.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::{pages, shields, App};

/// The Discord application this shows up as (discord.com/developers, "Application ID"). It is not
/// a secret. While it is empty nothing is sent.
pub const APP_ID: &str = "1581854924705108131";
const DOWNLOAD: &str = "https://github.com/Kurt2345rt/Thoren-Secured-Browser/releases/latest";
const LOGO: &str = "https://raw.githubusercontent.com/Kurt2345rt/Thoren-Secured-Browser/main/assets/logo.png";

/// Sites whose page titles and links may be shown.
const MEDIA: &[(&str, &str)] = &[
    ("youtube.com", "YouTube"), ("youtu.be", "YouTube"), ("music.youtube.com", "YouTube Music"), ("twitch.tv", "Twitch"), ("kick.com", "Kick"),
    ("netflix.com", "Netflix"), ("primevideo.com", "Prime Video"), ("disneyplus.com", "Disney+"), ("crunchyroll.com", "Crunchyroll"),
    ("vimeo.com", "Vimeo"), ("dailymotion.com", "Dailymotion"), ("bilibili.com", "Bilibili"), ("tiktok.com", "TikTok"),
    ("spotify.com", "Spotify"), ("soundcloud.com", "SoundCloud"),
];
/// Pages anyone can open and that carry nothing personal: the start of the path, per site.
const PUBLIC: &[(&str, &str, &str)] = &[
    ("roblox.com", "/games/", "Roblox"), ("store.steampowered.com", "/app/", "Steam"), ("wikipedia.org", "/wiki/", "Wikipedia"),
];
/// In a site's name, these mean: say the name, but give no link to click.
const NO_LINK: &[&str] = &["casino", "gambl", "poker", "bet365", "1xbet", "stake.", "torrent", "pirate", "warez", "crack", "cheat", "exploit", "hack", "grabify", "iplogger", "nitro", "weed", "cannabis", "drug", "shabu", "kush"];
/// Anywhere in an address, these mean "show nothing about it". Better to hide one site too many.
const ADULT_HOST: &[&str] = &["porn", "xvideos", "xnxx", "xhamster", "redtube", "spankbang", "hentai", "rule34", "onlyfans", "chaturbate", "stripchat", "brazzers", "xxx", "sex", "fapello", "eporner", "motherless", "camsoda", "livejasmin", "erome", "nsfw", "fansly", "xnudes", "javhd", "missav"];
/// Whole words in a title or path.
const ADULT_WORDS: &[&str] = &["porn", "porno", "sex", "sexy", "sexual", "nude", "nudes", "nudity", "naked", "xxx", "hentai", "nsfw", "onlyfans", "erotic", "boobs", "milf", "blowjob", "fuck", "fucking", "jav", "18+", "r18", "kantot", "kantutan", "iyot", "jakol", "libog", "bastos", "bold"];
/// Blanked out of titles, so nothing about drugs is posted to Discord in words.
const DRUG_WORDS: &[&str] = &["drug", "drugs", "cocaine", "heroin", "meth", "methamphetamine", "shabu", "marijuana", "marihuana", "weed", "cannabis", "kush", "ganja", "thc", "lsd", "mdma", "ecstasy", "ketamine", "fentanyl", "opium", "xanax", "oxycodone", "shrooms", "psilocybin", "dmt", "adderall", "droga"];

/// What is to be shown, without the timer.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub details: String,
    pub state: String,
    pub link: Option<String>,
    /// A picture of what is open (a video's own), shown large with the logo in its corner.
    pub picture: Option<String>,
    /// Discord's kind of activity: 0 playing, 2 listening, 3 watching.
    pub kind: u8,
    /// The timer starts again when this changes.
    pub site: String,
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '+')).filter(|w| !w.is_empty())
}

fn adult(host: &str, path: &str, title: &str) -> bool {
    ADULT_HOST.iter().any(|w| host.contains(w)) || words(path).chain(words(title)).any(|w| ADULT_WORDS.contains(&w.to_lowercase().as_str()))
}

fn blank_drugs(text: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once('\0')) {
        if c.is_alphanumeric() {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            out.push_str(if DRUG_WORDS.contains(&word.to_lowercase().as_str()) { "\u{2022}\u{2022}\u{2022}" } else { &word });
            word.clear();
        }
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

/// Discord takes 2 to 128 characters.
fn fit(text: &str) -> String {
    let t: String = text.chars().take(128).collect();
    if t.chars().count() < 2 { "Browsing".into() } else { t }
}

fn plain(site: &str) -> Card {
    Card { details: "Browsing".into(), state: String::new(), link: None, picture: None, kind: 0, site: site.into() }
}

/// What a Tor window shows: that it is open, and nothing about what is in it.
fn tor_card() -> Card {
    Card { details: "Using Thoren with Tor".into(), state: "Private browsing".into(), link: None, picture: None, kind: 0, site: "tor".into() }
}

/// A site that is only named, with a way to its front page.
fn named(host: String) -> Card {
    let link = (!NO_LINK.iter().any(|w| host.contains(w)) && host.len() <= 100).then(|| format!("https://{host}/"));
    Card { details: fit(&format!("Browsing {host}")), state: "with Thoren Browser".into(), link, picture: None, kind: 0, site: host }
}

/// What to show for the tab in front. None: show nothing.
pub fn card(address: &str, title: &str, private: bool) -> Option<Card> {
    if private {
        return None;
    }
    let Ok(url) = url::Url::parse(address) else { return Some(plain("")) };
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    // Thoren's own pages, files and home-network devices are nobody's business.
    if !matches!(url.scheme(), "http" | "https") || pages::is_internal(address) || !host.contains('.') || host.ends_with(".local") || host.parse::<std::net::IpAddr>().is_ok() {
        return Some(plain(""));
    }
    if adult(&host, url.path(), title) {
        return Some(plain("hidden"));
    }
    let media = MEDIA.iter().filter(|(d, _)| host == *d || host.ends_with(&format!(".{d}"))).max_by_key(|(d, _)| d.len());
    let Some((_, name)) = media else {
        let public = PUBLIC.iter().find(|(d, start, _)| (host == *d || host.ends_with(&format!(".{d}"))) && url.path().starts_with(start) && url.path().len() <= 300);
        let Some((_, _, name)) = public else { return Some(named(host)) };
        let title = title.trim().strip_suffix(&format!(" - {name}")).unwrap_or(title.trim());
        let link = Some(format!("https://{host}{}", url.path()));
        return Some(Card { details: fit(&blank_drugs(title)), state: format!("on {name}"), link, picture: None, kind: 0, site: host });
    };
    let mut video = None;
    let link = if name.starts_with("YouTube") {
        let id = url.query_pairs().find(|(k, _)| k == "v").map(|(_, v)| v.into_owned()).filter(|v| v.len() <= 20 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        match id {
            Some(v) if url.path() == "/watch" => {
                let link = format!("https://{host}/watch?v={v}");
                video = Some(v);
                Some(link)
            }
            _ if url.path().starts_with("/shorts/") || host == "youtu.be" => Some(format!("https://{host}{}", url.path())),
            _ => None,
        }
    } else {
        (url.path().len() > 1).then(|| format!("https://{host}{}", url.path()))
    };
    let link = link.filter(|l| l.len() <= 500);
    // A title is only shown for something being watched or heard, not for feeds and searches.
    let Some(link) = link else {
        return Some(Card { details: format!("Browsing {name}"), state: "with Thoren Browser".into(), link: Some(format!("https://{host}/")), picture: None, kind: 0, site: host });
    };
    // "(3) Song - YouTube" is "Song".
    let title = title.trim();
    let title = match title.split_once(") ") {
        Some((n, rest)) if n.starts_with('(') && n[1..].chars().all(|c| c.is_ascii_digit() || c == '+') => rest,
        _ => title,
    };
    let title = title.strip_suffix(&format!(" - {name}")).unwrap_or(title);
    let clean = blank_drugs(title);
    // No picture for a title that had to be blanked.
    let picture = video.filter(|_| clean == title).map(|v| format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg"));
    let kind = if matches!(*name, "Spotify" | "SoundCloud" | "YouTube Music") { 2 } else { 3 };
    Some(Card { details: fit(&clean), state: format!("on {name}"), link: Some(link), picture, kind, site: host })
}

/// What may be added to the card. Each one is a switch of its own in Settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extras {
    /// Ads and trackers stopped this session (0: not shown).
    pub blocked: u64,
    pub gaming: bool,
    /// Tabs open (0: not shown).
    pub tabs: usize,
    pub button: bool,
    pub timer: bool,
}

/// A count that changed every few seconds would change the card just as often, so it is shown in steps.
fn steps(n: u64) -> Option<String> {
    const STEPS: &[(u64, &str)] = &[(10, "10+"), (50, "50+"), (100, "100+"), (250, "250+"), (500, "500+"), (1000, "1,000+"), (2500, "2,500+"), (5000, "5,000+"), (10000, "10,000+")];
    STEPS.iter().rev().find(|(at, _)| n >= *at).map(|(_, text)| (*text).to_string())
}

/// The card with what the person chose to add. A page that is hidden gets nothing added.
pub fn decorate(mut card: Card, ex: &Extras) -> Card {
    if card.site == "hidden" {
        return card;
    }
    let mut parts: Vec<String> = Vec::new();
    if !card.state.is_empty() {
        parts.push(card.state.clone());
    }
    if ex.gaming {
        parts.push("Gaming mode".into());
    }
    if ex.tabs > 1 {
        parts.push(format!("{} tabs", ex.tabs));
    }
    if let Some(n) = steps(ex.blocked) {
        parts.push(format!("{n} blocked"));
    }
    card.state = parts.join(" \u{b7} ").chars().take(128).collect();
    card
}
fn activity(card: &Card, since: u64, ex: &Extras) -> Value {
    let mut a = json!({
        // Always "playing": Discord leaves "watching" and "listening" out from under your name
        // in a voice channel.
        "type": 0,
        "details": card.details,
        "assets": {"large_image": LOGO, "large_text": "Thoren Browser"},
    });
    if ex.timer {
        a["timestamps"] = json!({"start": since});
    }
    if !card.state.is_empty() {
        a["state"] = card.state.clone().into();
    }
    // The site's own icon sits in the corner; a video's picture takes the big place instead.
    if let Some(picture) = &card.picture {
        a["assets"] = json!({"large_image": picture, "large_text": card.details, "small_image": LOGO, "small_text": "Thoren Browser"});
    } else if card.site.contains('.') {
        a["assets"]["small_image"] = format!("https://www.google.com/s2/favicons?domain={}&sz=128", card.site).into();
        a["assets"]["small_text"] = card.site.clone().into();
    }
    if let Some(link) = &card.link {
        let label = match (card.kind, format!("Visit {}", card.site)) {
            (3, _) => "Watch this".to_string(),
            (2, _) => "Listen too".to_string(),
            (_, visit) if visit.chars().count() <= 32 => visit,
            _ => "Visit this site".to_string(),
        };
        a["buttons"] = if ex.button { json!([{"label": label, "url": link}, {"label": "Get Thoren Browser", "url": DOWNLOAD}]) } else { json!([{"label": label, "url": link}]) };
        // Newer Discord also opens it from the title and the picture.
        a["details_url"] = link.clone().into();
        a["assets"]["large_url"] = link.clone().into();
    }
    a
}

/// For a Discord that does not know the newer fields.
fn simpler(mut activity: Value) -> Value {
    if let Some(a) = activity.as_object_mut() {
        a.remove("details_url");
        if let Some(assets) = a.get_mut("assets").and_then(Value::as_object_mut) {
            assets.remove("large_url");
        }
    }
    activity
}

/// Sends one message and reads the answer. False: Discord answered that it would not take it.
fn exchange(pipe: &mut File, op: u32, body: &Value) -> std::io::Result<bool> {
    let body = body.to_string().into_bytes();
    let mut frame = op.to_le_bytes().to_vec();
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body);
    pipe.write_all(&frame)?;
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]).min(1 << 20);
    let mut answer = vec![0u8; length as usize];
    pipe.read_exact(&mut answer)?;
    // 2 is Discord closing the connection.
    if u32::from_le_bytes([head[0], head[1], head[2], head[3]]) == 2 {
        return Err(std::io::ErrorKind::ConnectionAborted.into());
    }
    Ok(!String::from_utf8_lossy(&answer).contains("\"evt\":\"ERROR\""))
}

fn connect() -> Option<File> {
    (0..10).find_map(|n| {
        let mut pipe = OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()?;
        exchange(&mut pipe, 0, &json!({"v": 1, "client_id": APP_ID})).ok()?;
        Some(pipe)
    })
}

/// Talks to Discord on a thread of its own. Dropping the sender ends it, which clears the card.
fn run() -> Sender<Option<Value>> {
    let (tx, rx) = channel::<Option<Value>>();
    std::thread::spawn(move || {
        let (mut pipe, mut want, mut dirty, mut sent, mut nonce) = (None::<File>, None::<Value>, false, None::<Instant>, 0u64);
        loop {
            match rx.recv_timeout(Duration::from_secs(2)) {
                Ok(next) => (want, dirty) = (next, true),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            // Said again now and then: if Discord was restarted (or had only just started, as after
            // an update), the card comes back without having to open another page.
            dirty |= want.is_some() && sent.is_some_and(|t| t.elapsed() > Duration::from_secs(20));
            // Discord allows only a few changes a minute, and may not be running at all.
            if !dirty || sent.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
                continue;
            }
            sent = Some(Instant::now());
            if pipe.is_none() {
                pipe = connect();
            }
            let Some(open) = pipe.as_mut() else { continue };
            nonce += 1;
            let body = |activity: &Option<Value>| json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": activity}, "nonce": nonce.to_string()});
            let mut answer = exchange(open, 1, &body(&want));
            if matches!(answer, Ok(false)) {
                answer = exchange(open, 1, &body(&want.clone().map(simpler)));
            }
            if answer.is_ok() {
                dirty = false;
            } else {
                pipe = None;
            }
        }
    });
    tx
}

#[derive(Default)]
pub struct Presence {
    tx: Option<Sender<Option<Value>>>,
    last: Option<Card>,
    since: u64,
    timer: bool,
    button: bool,
    /// The last real web page, as the card would show it: what Settings previews.
    web: Option<Card>,
}

impl App {
    fn presence_extras(&self) -> Extras {
        let s = &self.settings;
        Extras {
            blocked: if s.b("discord_stats") { self.shared.total_blocked.load(std::sync::atomic::Ordering::Relaxed) } else { 0 },
            gaming: s.b("discord_gaming") && self.gaming_on(),
            tabs: if s.b("discord_tabs") { self.tabs.len() } else { 0 },
            button: s.b("discord_button"),
            timer: s.b("discord_timer"),
        }
    }

    /// Exactly what friends would see, for Settings: the card's text, without any picture.
    pub(crate) fn discord_preview(&self) -> Value {
        let ex = self.presence_extras();
        let base = self.presence.web.clone().unwrap_or_else(|| named("example.com".into()));
        let base = if self.settings.b("discord_sites") { base } else { Card { details: "Browsing".into(), state: "with Thoren Browser".into(), link: None, picture: None, kind: 0, site: String::new() } };
        let shown = decorate(base, &ex);
        let a = activity(&shown, 0, &ex);
        let buttons: Vec<Value> = a.get("buttons").and_then(Value::as_array).map(|b| b.iter().map(|x| x["label"].clone()).collect()).unwrap_or_default();
        json!({"details": a["details"], "state": a.get("state").cloned().unwrap_or(Value::Null), "timer": a.get("timestamps").is_some(), "buttons": buttons})
    }

    /// Called every tick: hands Discord the tab in front, when it changed.
    pub(crate) fn update_presence(&mut self) {
        if APP_ID.is_empty() {
            return;
        }
        let tab = self.active_tab().map(|t| {
            let title = if t.title.is_empty() { shields::host_of(&t.url) } else { t.title.clone() };
            card(&t.url, &title, t.private)
        });
        // Remembered for the preview in Settings, which is a page of Thoren's own and would show nothing.
        if let Some(Some(c)) = &tab {
            if !c.site.is_empty() {
                self.presence.web = Some(c.clone());
            }
        }
        if !self.settings.b("discord_presence") {
            self.presence.tx = None;
            self.presence.last = None;
            self.presence.since = 0;
            return;
        }
        let ex = self.presence_extras();
        let sites = self.settings.b("discord_sites");
        // A Tor window says only that it is open: never a site, a title, a count or a link.
        if crate::tor::is_window() {
            let card = tor_card();
            if self.presence.tx.is_some() && self.presence.last.as_ref() == Some(&card) && self.presence.timer == ex.timer {
                return;
            }
            if self.presence.since == 0 {
                self.presence.since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            }
            let shown = activity(&card, self.presence.since, &ex);
            let _ = self.presence.tx.get_or_insert_with(run).send(Some(shown));
            self.presence.last = Some(card);
            self.presence.timer = ex.timer;
            return;
        }
        let now = tab.flatten().map(|c| {
            // Without the sites, only that Thoren is open.
            let c = if sites || c.site.is_empty() || c.site == "hidden" { c } else { Card { details: "Browsing".into(), state: "with Thoren Browser".into(), link: None, picture: None, kind: 0, site: String::new() } };
            decorate(c, &ex)
        });
        if self.presence.tx.is_some() && self.presence.last == now && self.presence.timer == ex.timer && self.presence.button == ex.button {
            return;
        }
        if self.presence.since == 0 || self.presence.last.as_ref().map(|c| &c.site) != now.as_ref().map(|c| &c.site) {
            self.presence.since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        }
        let shown = now.as_ref().map(|c| activity(c, self.presence.since, &ex));
        let _ = self.presence.tx.get_or_insert_with(run).send(shown);
        self.presence.last = now;
        (self.presence.timer, self.presence.button) = (ex.timer, ex.button);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_shown_with_its_title_and_a_clean_link() {
        let c = card("https://www.youtube.com/watch?v=abc123&list=PL1&t=5", "(2) A song - YouTube", false).unwrap();
        assert_eq!((c.details.as_str(), c.state.as_str(), c.kind), ("A song", "on YouTube", 3));
        assert_eq!(c.picture.as_deref(), Some("https://i.ytimg.com/vi/abc123/hqdefault.jpg"));
        assert_eq!(c.link.as_deref(), Some("https://youtube.com/watch?v=abc123"));
        let home = card("https://www.youtube.com/", "YouTube", false).unwrap();
        assert_eq!((home.details.as_str(), home.link.as_deref()), ("Browsing YouTube", Some("https://youtube.com/")));
    }

    #[test]
    fn adult_private_and_personal_pages_give_nothing_away() {
        assert_eq!(card("https://www.youtube.com/watch?v=x", "a video", true), None);
        for (url, title) in [("https://somepornsite.com/v/1", "x"), ("https://www.youtube.com/watch?v=x", "Sexy dance 18+"), ("https://www.reddit.com/r/nsfw/", "reddit")] {
            let c = card(url, title, false).unwrap();
            assert_eq!((c.details.as_str(), c.state.as_str(), c.link), ("Browsing", "", None), "{url}");
        }
        let mail = card("https://mail.google.com/mail/u/0/#inbox/secret", "Inbox - someone@example.com", false).unwrap();
        // Only the front page: never the page that is open.
        assert_eq!((mail.details.as_str(), mail.link.as_deref()), ("Browsing mail.google.com", Some("https://mail.google.com/")));
        let game = card("https://www.roblox.com/games/920587237/Adopt-Me?privateServerLinkCode=secret", "Adopt Me! - Roblox", false).unwrap();
        assert_eq!((game.details.as_str(), game.link.as_deref()), ("Adopt Me!", Some("https://roblox.com/games/920587237/Adopt-Me")));
        for url in ["https://bigcasino.com/play", "https://grabify.link/x", "https://thepiratebay.org/"] {
            assert_eq!(card(url, "x", false).unwrap().link, None, "{url}");
        }
        for url in ["http://192.168.1.1/admin", "file:///C:/secret.txt", "http://localhost:3000/"] {
            assert_eq!(card(url, "secret", false).unwrap().state, "", "{url}");
        }
    }

    /// Only the hello: nothing is put on anyone's profile.
    #[test]
    #[ignore = "needs the Discord program running on this PC"]
    fn discord_accepts_the_application() {
        assert!(connect().is_some());
    }

    #[test]
    fn drug_words_are_blanked_but_other_words_are_not() {
        assert_eq!(blank_drugs("Weed, meth and a method"), "\u{2022}\u{2022}\u{2022}, \u{2022}\u{2022}\u{2022} and a method");
        let c = card("https://youtu.be/abc", "How shabu is made", false).unwrap();
        assert_eq!(c.details, "How \u{2022}\u{2022}\u{2022} is made");
    }
    #[test]
    fn extras_are_added_in_steps_and_never_to_a_hidden_page() {
        let ex = Extras { blocked: 137, gaming: true, tabs: 6, button: true, timer: true };
        let c = decorate(card("https://www.youtube.com/", "YouTube", false).unwrap(), &ex);
        assert_eq!(c.state, "with Thoren Browser \u{b7} Gaming mode \u{b7} 6 tabs \u{b7} 100+ blocked");
        // The same card for 137 and 190 blocked: the card is not changed every few seconds.
        assert_eq!(decorate(card("https://www.youtube.com/", "YouTube", false).unwrap(), &Extras { blocked: 190, ..ex.clone() }), c);
        let hidden = card("https://somepornsite.com/v/1", "x", false).unwrap();
        assert_eq!(decorate(hidden.clone(), &ex), hidden);
        assert_eq!(decorate(plain(""), &Extras::default()).state, "");
    }

    #[test]
    fn a_tor_window_shows_only_that_it_is_open() {
        let a = activity(&tor_card(), 5, &Extras { button: true, timer: true, blocked: 500, gaming: true, tabs: 9 });
        assert_eq!(a["details"], "Using Thoren with Tor");
        assert!(a.get("buttons").is_none() && a.get("details_url").is_none());
        let text = a.to_string();
        assert!(!text.contains("google.com") && !text.contains("blocked") && !text.contains("tabs"), "{text}");
    }
    #[test]
    fn the_timer_and_the_download_button_can_be_left_out() {
        let c = card("https://www.youtube.com/watch?v=abc123", "A song - YouTube", false).unwrap();
        let on = activity(&c, 5, &Extras { button: true, timer: true, ..Default::default() });
        assert!(on.get("timestamps").is_some() && on["buttons"].as_array().unwrap().len() == 2);
        let off = activity(&c, 5, &Extras::default());
        assert!(off.get("timestamps").is_none() && off["buttons"].as_array().unwrap().len() == 1);
    }
}
