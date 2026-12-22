//! What makes the basic helper hold a conversation: it follows on from what was just said ("are you
//! sure?", "why?", "and in London?"), remembers what you tell it about yourself, plays small games,
//! knows a handful of facts without going online, and answers talk it cannot place by asking about
//! it. All of it runs here. It is still not a chat model.

use std::collections::BTreeMap;

use crate::chat::{self, Reply};

/// What is kept while you talk. `facts` is saved only when "Remember our chats" is on.
#[derive(Default)]
pub struct Mind {
    pub facts: BTreeMap<String, String>,
    game: Option<Game>,
    /// Turns through the replies to talk it cannot place, so two are not alike.
    turn: usize,
}

enum Game {
    Hands { you: u32, me: u32 },
    Number { secret: usize, tries: u32 },
    Trivia(usize),
    Rather(usize),
}

/// What was said just before this message.
#[derive(Default, Clone, Copy)]
pub struct Before<'a> {
    pub asked: Option<&'a str>,
    pub answered: Option<&'a str>,
}

/// The last real question and its answer. "are you sure?" and "why?" are skipped over, so asking
/// twice still means the same thing. `said` is (by you, words), oldest first.
pub fn before<'a>(said: &[(bool, &'a str)]) -> Before<'a> {
    let asks = Before { asked: Some("x"), answered: Some("y") };
    let real = |text: &str| {
        let words = chat::words(text);
        follow(&words.join(" "), &chat::mended(&words).join(" "), text, asks).is_none()
    };
    let Some(at) = said.iter().rposition(|(me, text)| *me && real(text)) else { return Before::default() };
    Before { asked: Some(said[at].1), answered: said[at + 1..].iter().find(|(me, _)| !me).map(|(_, text)| *text) }
}

pub enum Out {
    Say(Reply),
    /// The message means this once what came before is added to it.
    Mean(String),
}

fn say(text: impl Into<String>) -> Option<Out> {
    Some(Out::Say(Reply { text: text.into(), buttons: Vec::new() }))
}

fn with(text: impl Into<String>, buttons: &[(&str, &str)]) -> Option<Out> {
    Some(Out::Say(Reply { text: text.into(), buttons: buttons.iter().map(|(l, a)| (l.to_string(), a.to_string())).collect() }))
}

/// Cut for showing back.
fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    format!("{}...", text.chars().take(most).collect::<String>().trim_end())
}

/// The question without "what is" and the like: what was actually asked about.
fn bare(asked: &str) -> &str {
    let t = asked.trim().trim_end_matches(['?', '.', '!', ' ', '=']);
    let lower = t.to_ascii_lowercase();
    ["what is ", "whats ", "what's ", "calculate ", "how much is "].iter().find(|l| lower.starts_with(**l)).map_or(t, |l| &t[l.len()..])
}

fn capitals(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or_else(String::new, |c| c.to_uppercase().chain(all).collect())
}

fn is_sum(answer: &str) -> bool {
    answer.starts_with("= ")
}

/// "are you sure?", "why?", "that's wrong", "and in London?": about what was just said.
fn follow(plain: &str, mended: &str, typed: &str, before: Before) -> Option<Out> {
    let is = |list: &[&str]| list.contains(&plain) || list.contains(&mended);
    let sure = is(&["are you sure", "you sure", "are you sure about that", "sure about that", "are you certain", "you certain", "really", "for real", "is that right", "is that correct", "is that true", "is that so", "seriously", "are you serious", "legit", "talaga", "sigurado ka", "sure ka", "no way", "are you positive", "double check", "check again", "are you really sure"]);
    let why = is(&["why", "why is that", "how come", "why so", "how", "how so", "how did you get that", "explain", "explain that", "explain it", "show me how", "how did you do that", "how do you know", "why though", "bakit", "paano"]);
    let again = is(&["what", "huh", "what do you mean", "i do not understand", "i dont get it", "i do not get it", "come again", "say that again", "repeat", "repeat that", "pardon", "what did you say", "can you repeat that", "ano"]);
    let wrong = is(&["wrong", "that is wrong", "you are wrong", "incorrect", "that is incorrect", "that is not right", "not true", "that is not true", "that is not what i asked", "not what i meant", "that is not what i meant", "you did not answer", "mali", "no that is wrong", "nope that is wrong", "that is false"]);
    let more = is(&["tell me more", "more about that", "go on", "what else", "continue", "and then", "tell me more about that", "can you say more"]);
    let (Some(asked), Some(answered)) = (before.asked, before.answered) else {
        return if sure || wrong || more { say("About what? Ask me something first and I will stand by it.") } else { None };
    };
    let search = format!("search {}", bare(asked));
    let look: &[(&str, &str)] = &[("Check on the web", &search)];
    if sure {
        return if is_sum(answered) {
            say(format!("Yes, I checked it again: {} {answered}. Sums are one thing I do carefully.", bare(asked)))
        } else if answered.starts_with("From the web:") {
            say("That is what those pages say. I only read them, so open a source if it matters.")
        } else if answered.starts_with("It is ") && answered.ends_with("M.") || answered.starts_with("Today is ") {
            say("Yes, I read it straight from your PC's clock.")
        } else if answered.contains(" = ") {
            say(format!("Yes: {answered}. That is a fixed rule of the units, so it will not change."))
        } else {
            with("I think so, but I am a small helper and I can be wrong. For anything important, check it.", look)
        };
    }
    if why {
        return if is_sum(answered) {
            say(format!("I worked out {} on this PC, doing multiply and divide before add and take away. That comes to {}.", bare(asked), &answered[2..]))
        } else {
            with("I only know that much myself. Want the fuller story from the web?", look)
        };
    }
    if again {
        return say(format!("I said: \"{}\"\nAsk it another way if that was not clear.", short(answered, 220)));
    }
    if wrong {
        return with("Sorry about that. Say it another way and I will try again, or I can check it on the web.", look);
    }
    if more {
        return with(format!("That is about all I know on \"{}\" by myself. The web will have more.", short(bare(asked), 60)), look);
    }
    // "and in london?", "what about 5+5", "and in feet?": the same question with one part changed.
    let lower = typed.trim().to_lowercase();
    let lower = lower.trim_end_matches(['?', '.', '!', ' ']);
    let rest = ["what about ", "how about ", "and what about ", "and in ", "and "].iter().find_map(|l| lower.strip_prefix(l))?.trim();
    let was = asked.to_lowercase();
    let rest_in = rest.strip_prefix("in ").unwrap_or(rest);
    if was.contains("time in ") {
        return Some(Out::Mean(format!("time in {rest_in}")));
    }
    if let Some((from, _)) = was.trim_end_matches(['?', ' ']).rsplit_once(" to ").filter(|_| answered.contains(" = ")) {
        return Some(Out::Mean(format!("{from} to {rest_in}")));
    }
    if was.contains("capital of ") {
        return Some(Out::Mean(format!("capital of {}", rest.strip_prefix("of ").unwrap_or(rest))));
    }
    if is_sum(answered) && rest.chars().any(|c| c.is_ascii_digit()) {
        return Some(Out::Mean(format!("what is {rest}")));
    }
    None
}

/// Notes what someone says about themselves without answering, for when a model does the talking.
pub fn learn(mind: &mut Mind, typed: &str) {
    let plain = chat::words(typed).join(" ");
    let _ = about_you(mind, typed, &plain, None);
}

fn keep(mind: &mut Mind, key: &str, value: String) {
    if mind.facts.len() < 60 || mind.facts.contains_key(key) {
        mind.facts.insert(key.to_string(), value);
    }
}

/// "my name is Sam", "i like drawing", "what is my favorite color": about you.
fn about_you(mind: &mut Mind, typed: &str, plain: &str, name: Option<&str>) -> Option<Out> {
    let clean = typed.trim().replace(['\'', '\u{2019}'], "");
    let clean = clean.trim_end_matches(['.', '!']).trim();
    let lower = clean.to_ascii_lowercase();
    let after = |leads: &[&str]| leads.iter().find_map(|l| lower.starts_with(l).then(|| clean[l.len()..].trim())).filter(|r| !r.is_empty() && r.len() <= 60 && !r.ends_with('?'));
    let first = |r: &str| r.split([',', '.']).next().unwrap_or(r).trim().to_string();

    if ["what is my name", "who am i", "do you know my name", "do you remember my name"].contains(&plain) {
        return match mind.facts.get("name").map(String::as_str).or(name) {
            Some(n) => say(format!("You are {n}.")),
            None => say("You have not told me yet. Say \"my name is ...\"."),
        };
    }
    if let Some(rest) = plain.strip_prefix("what is my ") {
        // "what is my cat called" asks about the cat.
        let named = rest.strip_suffix(" called").or_else(|| rest.strip_suffix(" named"));
        let thing = named.unwrap_or(rest);
        if let Some(v) = mind.facts.get(thing) {
            return say(format!("Your {thing} is {v}."));
        }
        let what = if named.is_some() { format!("your {thing}\u{2019}s name") } else { format!("your {thing}") };
        return say(format!("You have not told me {what} yet. Say \"my {thing} is ...\", or press Teach under this."));
    }
    if ["what do i like", "what are my hobbies", "what do you know about me", "what have i told you", "do you remember me"].contains(&plain) {
        if mind.facts.is_empty() {
            return say("Not much yet. Tell me things like \"my name is ...\", \"I like ...\" or \"my favorite color is ...\".");
        }
        let all: Vec<String> = mind.facts.iter().map(|(k, v)| format!("• {k}: {v}")).collect();
        return say(format!("Here is what you have told me:\n{}", all.join("\n")));
    }
    if ["where do i live", "where am i from"].contains(&plain) {
        return say(mind.facts.get("home").map_or("You have not told me. Say \"I live in ...\".".to_string(), |h| format!("You told me: {h}.")));
    }
    if ["how old am i", "what is my age"].contains(&plain) {
        return say(mind.facts.get("age").map_or("You have not told me your age.".to_string(), |a| format!("You told me you are {a}.")));
    }
    if let Some(r) = after(&["my name is ", "call me ", "i am called "]) {
        let n = first(r);
        keep(mind, "name", n.clone());
        return say(format!("Nice to meet you, {n}! I will call you that."));
    }
    if let Some(r) = after(&["my favorite ", "my favourite ", "my fav "]) {
        if let Some((thing, value)) = r.split_once(" is ") {
            keep(mind, &format!("favorite {}", thing.to_lowercase()), first(value));
            return say(format!("{}: good choice. I will remember your favorite {}.", capitals(&first(value)), thing.to_lowercase()));
        }
    }
    if let Some(r) = after(&["i live in ", "i am from ", "im from "]) {
        keep(mind, "home", first(r));
        return say(format!("{}! What is the best thing about it?", first(r)));
    }
    if let Some(years) = plain.strip_prefix("i am ").and_then(|r| r.strip_suffix(" years old")).and_then(|n| n.parse::<u32>().ok()).filter(|n| (3..=120).contains(n)) {
        keep(mind, "age", format!("{years} years old"));
        return say(format!("{years}! A good age to stay curious."));
    }
    let personal = |r: &str| !r.split_whitespace().any(|w| ["you", "u", "this", "that", "it", "myself", "to"].contains(&w.to_lowercase().as_str()));
    if let Some(r) = after(&["i like ", "i love ", "i really like ", "i really love ", "i enjoy "]).filter(|r| personal(r)) {
        let thing = first(r);
        let all = match mind.facts.get("likes") {
            Some(had) if had.to_lowercase().contains(&thing.to_lowercase()) => had.clone(),
            Some(had) if had.len() < 200 => format!("{had}, {thing}"),
            _ => thing.clone(),
        };
        keep(mind, "likes", all);
        return say(format!("{}! Nice. What do you enjoy most about it?", capitals(&thing)));
    }
    if let Some(r) = after(&["i hate ", "i do not like ", "i dont like "]).filter(|r| personal(r)) {
        return say(format!("Fair. What puts you off {}?", first(r)));
    }
    None
}

const RATHER: &[(&str, &str)] = &[
    ("fly", "be invisible"), ("live by the sea", "live in the mountains"), ("never use a phone again", "never watch a video again"),
    ("have a pet dragon", "have a pet wolf"), ("be very rich but busy", "have less money and lots of free time"), ("talk to animals", "speak every language"),
    ("always be a bit cold", "always be a bit warm"), ("see the future", "change one thing in the past"), ("only eat sweet food", "only eat salty food"),
];

const TRIVIA: &[(&str, &[&str], &str)] = &[
    ("What is the largest planet in our solar system?", &["jupiter"], "Jupiter"),
    ("How many continents are there?", &["7", "seven"], "seven"),
    ("What is the largest animal alive today?", &["whale"], "the blue whale"),
    ("Which planet is called the red planet?", &["mars"], "Mars"),
    ("What do plants take from the air to grow?", &["carbon", "co2", "dioxide"], "carbon dioxide"),
    ("What is the capital of Japan?", &["tokyo"], "Tokyo"),
    ("How many sides does a hexagon have?", &["6", "six"], "six"),
    ("What is the hardest natural material?", &["diamond"], "diamond"),
    ("Who is the national hero of the Philippines?", &["rizal"], "Jose Rizal"),
    ("What gas do people need to breathe?", &["oxygen", "o2"], "oxygen"),
    ("How many minutes are in three hours?", &["180"], "180"),
    ("What is the fastest land animal?", &["cheetah"], "the cheetah"),
    ("Which ocean is the biggest?", &["pacific"], "the Pacific"),
    ("What colour do you get from blue and yellow?", &["green"], "green"),
    ("What is frozen water called?", &["ice"], "ice"),
    ("How many legs does a spider have?", &["8", "eight"], "eight"),
];

const TRUTHS: &[&str] = &["What is something small that made you happy this week?", "What is a food you pretend to like?", "What was your most embarrassing autocorrect?", "Which app do you open without thinking?", "What did you want to be when you were little?"];
const DARES: &[&str] = &["Stand up and stretch for ten seconds.", "Drink a glass of water right now.", "Send a kind message to someone you have not spoken to in a while.", "Close five tabs you do not need.", "Say a tongue twister three times, fast."];

fn games(mind: &mut Mind, plain: &str, words: &[String], random: &mut dyn FnMut(usize) -> usize) -> Option<Out> {
    let is = |list: &[&str]| list.contains(&plain);
    let asked = plain.trim_start_matches("can we ").trim_start_matches("let us ").trim_start_matches("lets ").trim_start_matches("i want to ");
    let asked = asked.strip_prefix("play ").unwrap_or(asked);
    if ["a game", "games", "game", "a game with me", "with me"].contains(&asked) && plain.contains("play") {
        return with("Sure! Pick one.", &[("Rock paper scissors", "rock paper scissors"), ("Guess the number", "guess the number"), ("Trivia", "trivia"), ("Would you rather", "would you rather")]);
    }
    if ["rock paper scissors", "rock paper scissor", "rps", "jack en poy", "bato bato pick"].contains(&asked) {
        mind.game = Some(Game::Hands { you: 0, me: 0 });
        return with("Ready. Pick your hand!", &[("Rock", "rock"), ("Paper", "paper"), ("Scissors", "scissors")]);
    }
    if ["guess the number", "guessing game", "number game", "guess a number"].contains(&asked) {
        mind.game = Some(Game::Number { secret: random(100) + 1, tries: 0 });
        return say("I am thinking of a number from 1 to 100. Your guess?");
    }
    if ["trivia", "quiz", "quiz me", "trivia game", "ask me a question", "test my knowledge", "another question", "next question"].contains(&asked) {
        let n = random(TRIVIA.len());
        mind.game = Some(Game::Trivia(n));
        return with(TRIVIA[n].0, &[("I give up", "i give up")]);
    }
    if ["would you rather", "another would you rather"].contains(&asked) {
        let n = random(RATHER.len());
        mind.game = Some(Game::Rather(n));
        let (a, b) = RATHER[n];
        return with(format!("Would you rather {a}, or {b}?"), &[("The first", "the first"), ("The second", "the second")]);
    }
    if is(&["truth or dare", "play truth or dare"]) {
        return with("Truth or dare?", &[("Truth", "truth"), ("Dare", "dare")]);
    }
    if is(&["truth", "dare"]) {
        let list = if plain == "truth" { TRUTHS } else { DARES };
        return with(list[random(list.len())], &[("Truth", "truth"), ("Dare", "dare")]);
    }
    let stop = is(&["stop", "quit", "stop the game", "i am done", "no more", "exit game"]);
    match mind.game.take()? {
        Game::Hands { mut you, mut me } => {
            if stop {
                return say(format!("Good game! You {you}, me {me}."));
            }
            const HANDS: [&str; 3] = ["rock", "paper", "scissors"];
            let Some(mine) = HANDS.iter().position(|h| *h == plain) else {
                mind.game = Some(Game::Hands { you, me });
                return None;
            };
            let its = random(3) % 3;
            let result = match (mine + 3 - its) % 3 {
                0 => "A draw.",
                1 => {
                    you += 1;
                    "You win!"
                }
                _ => {
                    me += 1;
                    "I win!"
                }
            };
            mind.game = Some(Game::Hands { you, me });
            with(format!("I picked {}. {result} (You {you}, me {me}.)", HANDS[its]), &[("Rock", "rock"), ("Paper", "paper"), ("Scissors", "scissors"), ("Stop", "stop the game")])
        }
        Game::Number { secret, mut tries } => {
            if stop || is(&["i give up", "give up"]) {
                return say(format!("It was {secret}. Good try!"));
            }
            let Some(guess) = plain.trim_start_matches("is it ").parse::<usize>().ok() else {
                mind.game = Some(Game::Number { secret, tries });
                return None;
            };
            tries += 1;
            if guess == secret {
                return with(format!("Yes, {secret}! You got it in {tries} {}.", if tries == 1 { "try" } else { "tries" }), &[("Play again", "guess the number")]);
            }
            mind.game = Some(Game::Number { secret, tries });
            say(if guess < secret { "Higher." } else { "Lower." })
        }
        Game::Trivia(n) => {
            let (_, answers, said) = TRIVIA[n];
            let right = words.iter().any(|w| answers.contains(&w.as_str()));
            let gave_up = stop || is(&["i give up", "give up", "idk", "i do not know", "skip", "pass", "tell me the answer"]);
            if right || gave_up {
                let text = if right { format!("Correct! It is {said}.") } else { format!("The answer is {said}.") };
                return with(text, &[("Next question", "next question")]);
            }
            if words.len() > 4 {
                return None;
            }
            mind.game = Some(Game::Trivia(n));
            with("Not that one. Try again, or give up.", &[("I give up", "i give up")])
        }
        Game::Rather(n) => {
            let (a, b) = RATHER[n];
            let pick = if plain.contains("first") || plain.contains(a) { a } else if plain.contains("second") || plain.contains(b) { b } else { return None };
            with(format!("So you would {pick}. Bold! I would pick the other one, just to keep it interesting."), &[("Another one", "would you rather")])
        }
    }
}

const CAPITALS: &str = "afghanistan:Kabul,albania:Tirana,algeria:Algiers,argentina:Buenos Aires,australia:Canberra,austria:Vienna,bahrain:Manama,bangladesh:Dhaka,belgium:Brussels,bolivia:Sucre,brazil:Brasilia,brunei:Bandar Seri Begawan,bulgaria:Sofia,cambodia:Phnom Penh,cameroon:Yaounde,canada:Ottawa,chile:Santiago,china:Beijing,colombia:Bogota,costa rica:San Jose,croatia:Zagreb,cuba:Havana,cyprus:Nicosia,czechia:Prague,denmark:Copenhagen,ecuador:Quito,egypt:Cairo,england:London,estonia:Tallinn,ethiopia:Addis Ababa,fiji:Suva,finland:Helsinki,france:Paris,germany:Berlin,ghana:Accra,greece:Athens,guatemala:Guatemala City,hungary:Budapest,iceland:Reykjavik,india:New Delhi,indonesia:Jakarta,iran:Tehran,iraq:Baghdad,ireland:Dublin,israel:Jerusalem (not agreed by every country),italy:Rome,jamaica:Kingston,japan:Tokyo,jordan:Amman,kazakhstan:Astana,kenya:Nairobi,kuwait:Kuwait City,laos:Vientiane,latvia:Riga,lebanon:Beirut,libya:Tripoli,lithuania:Vilnius,malaysia:Kuala Lumpur,maldives:Male,malta:Valletta,mexico:Mexico City,mongolia:Ulaanbaatar,morocco:Rabat,myanmar:Naypyidaw,nepal:Kathmandu,netherlands:Amsterdam,new zealand:Wellington,nigeria:Abuja,north korea:Pyongyang,norway:Oslo,oman:Muscat,pakistan:Islamabad,panama:Panama City,paraguay:Asuncion,peru:Lima,philippines:Manila,poland:Warsaw,portugal:Lisbon,qatar:Doha,romania:Bucharest,russia:Moscow,saudi arabia:Riyadh,scotland:Edinburgh,serbia:Belgrade,singapore:Singapore,slovakia:Bratislava,slovenia:Ljubljana,south korea:Seoul,spain:Madrid,sri lanka:Sri Jayawardenepura Kotte,sweden:Stockholm,switzerland:Bern,syria:Damascus,taiwan:Taipei,thailand:Bangkok,tunisia:Tunis,turkey:Ankara,uganda:Kampala,ukraine:Kyiv,united arab emirates:Abu Dhabi,uae:Abu Dhabi,united kingdom:London,uk:London,united states:Washington, D.C.;usa:Washington, D.C.;uruguay:Montevideo,venezuela:Caracas,vietnam:Hanoi,yemen:Sanaa,zimbabwe:Harare";

fn capital(of: &str) -> Option<String> {
    // The two entries with a comma in their answer end with a semicolon.
    let of = of.trim_start_matches("the ").trim();
    let needle = format!("{of}:");
    let at = CAPITALS.match_indices(&needle).find(|(i, _)| *i == 0 || matches!(CAPITALS.as_bytes()[i - 1], b',' | b';'))?.0 + needle.len();
    let rest = &CAPITALS[at..];
    let end = if rest.starts_with("Washington") { rest.find(';')? } else { rest.find(',').unwrap_or(rest.len()) };
    Some(rest[..end].to_string())
}

/// Things asked about often: "what is a ...".
const MEANINGS: &[(&[&str], &str)] = &[
    (&["vpn"], "A VPN sends your traffic through another computer in a locked tunnel, so your network cannot see which sites you visit. The VPN company can, so pick one you trust."),
    (&["cookie", "cookies"], "A cookie is a small note a website keeps in your browser, such as that you are signed in. Some cookies are used to follow you from site to site."),
    (&["tracker", "trackers"], "A tracker is code on a page that reports what you do, often to build an advert profile. Thoren blocks many of them."),
    (&["ad blocker", "adblocker"], "An ad blocker stops adverts and their scripts before they load, so pages are cleaner and often faster."),
    (&["browser", "web browser"], "A browser is the app that fetches websites and draws them. You are using one: Thoren."),
    (&["internet"], "The internet is the worldwide network that joins computers together. The web is one of the things that runs on it."),
    (&["https"], "HTTPS locks the connection between you and a site, so others cannot read or change it on the way. It does not mean the site itself is honest."),
    (&["dns"], "DNS is the internet's phone book: it turns a name like example.com into the number a computer needs."),
    (&["malware"], "Malware is software made to harm you: viruses, spyware, ransomware and the like."),
    (&["virus", "computer virus"], "A computer virus is a program that copies itself into other files and does things you did not ask for."),
    (&["ransomware"], "Ransomware locks your files and asks for money. Backups kept somewhere else are the best defence."),
    (&["phishing"], "Phishing is a fake message or page that copies a real one to get your password. Type the address yourself instead of following the link."),
    (&["password manager"], "A password manager keeps a different strong password for every site, locked behind one you remember."),
    (&["two factor", "two factor authentication", "2fa", "two step verification"], "Two-step sign-in asks for a second proof, such as a code on your phone, so a stolen password is not enough."),
    (&["ram"], "RAM is your computer's short-term memory: what is open now. More of it means more apps and tabs at once."),
    (&["cpu", "processor"], "The CPU is the part that does the computer's thinking, one instruction after another, very fast."),
    (&["gpu", "graphics card"], "The GPU draws pictures. Games and video lean on it."),
    (&["wifi", "wi fi"], "Wi-Fi joins your device to a router by radio, without a cable."),
    (&["ai", "artificial intelligence"], "AI is software that does things we think of as needing thought, such as understanding words. I am a very small example."),
    (&["gravity"], "Gravity is the pull between things that have mass. It keeps your feet on the floor and the Moon going round the Earth."),
    (&["photosynthesis"], "Photosynthesis is how plants make food from sunlight, water and carbon dioxide, giving off oxygen."),
    (&["love"], "Love is caring about someone so much that their good matters to you like your own. Poets are still working on the rest."),
    (&["friendship"], "Friendship is liking someone, trusting them and showing up for each other."),
    (&["happiness"], "Happiness is often less a big event than many small good things: sleep, people, something to do and something to look forward to."),
    (&["atom", "an atom"], "An atom is the smallest piece of an element: a tiny centre with electrons around it."),
    (&["dna"], "DNA is the long molecule that carries the instructions for building a living thing."),
    (&["democracy"], "Democracy is government by the people, usually by voting for who decides."),
    (&["recycling"], "Recycling turns used things into material for new ones, so less is thrown away."),
];

/// Facts asked about often: every one of these words has to be there.
const FACTS: &[(&[&str], &str)] = &[
    (&["how", "many", "continents"], "Seven: Africa, Antarctica, Asia, Australia, Europe, North America and South America."),
    (&["how", "many", "planets"], "Eight: Mercury, Venus, Earth, Mars, Jupiter, Saturn, Uranus and Neptune."),
    (&["how", "many", "oceans"], "Five: Pacific, Atlantic, Indian, Southern and Arctic."),
    (&["how", "many", "bones"], "An adult human has 206 bones."),
    (&["how", "many", "days", "year"], "365, or 366 in a leap year."),
    (&["how", "many", "hours", "day"], "24."),
    (&["how", "many", "letters", "alphabet"], "26 in the English alphabet."),
    (&["largest", "planet"], "Jupiter."),
    (&["smallest", "planet"], "Mercury."),
    (&["closest", "planet", "sun"], "Mercury."),
    (&["largest", "ocean"], "The Pacific."),
    (&["largest", "country"], "Russia, by area."),
    (&["smallest", "country"], "Vatican City."),
    (&["largest", "animal"], "The blue whale."),
    (&["fastest", "animal"], "The peregrine falcon when diving; on land, the cheetah."),
    (&["tallest", "animal"], "The giraffe."),
    (&["tallest", "mountain"], "Mount Everest, about 8,849 metres above the sea."),
    (&["longest", "river"], "The Nile is usually named; some measurements give it to the Amazon."),
    (&["speed", "of", "light"], "About 299,792 kilometres a second."),
    (&["boiling", "point", "water"], "100 °C (212 °F) at sea level."),
    (&["freezing", "point", "water"], "0 °C (32 °F)."),
    (&["why", "sky", "blue"], "Sunlight scatters off the air, and blue light scatters the most, so it reaches your eyes from all over the sky."),
    (&["why", "we", "sleep"], "Sleep lets the body repair itself and the brain sort and keep what you learned."),
    (&["how", "far", "moon"], "About 384,000 kilometres."),
    (&["who", "painted", "mona", "lisa"], "Leonardo da Vinci."),
    (&["who", "invented", "telephone"], "Alexander Graham Bell is credited with it."),
    (&["who", "invented", "light", "bulb"], "Several people; Thomas Edison made the one that caught on."),
    (&["who", "discovered", "gravity"], "Isaac Newton described the law of gravity."),
    (&["national", "hero", "philippines"], "Jose Rizal."),
    (&["when", "world", "war", "2", "end"], "1945."),
    (&["when", "world", "war", "1", "start"], "1914."),
];

/// How to do things in the browser, each with a button that does it.
const HOW: &[(&[&str], &str, (&str, &str))] = &[
    (&["history"], "Your history lists where you have been; you can clear it from there.", ("Open history", "open history")),
    (&["download", "downloads"], "Files you download are listed in Downloads.", ("Open downloads", "open downloads")),
    (&["bookmark", "bookmarks"], "Press the star by the address to save a page, or say \"bookmark this\".", ("Show bookmarks", "open bookmarks")),
    (&["ads", "ad", "popup", "popups", "block"], "Shields block ads and pop-ups for you. You can see and change what they do.", ("Open Shields", "open ad settings")),
    (&["theme", "color", "dark", "background"], "Themes and colours are under Appearance in Settings.", ("Open themes", "open theme settings")),
    (&["private", "incognito"], "A private tab keeps no history.", ("New private tab", "open private tab")),
    (&["password", "passwords"], "Saved passwords are in Settings. I can also make a strong one.", ("Make a password", "new strong password")),
    (&["translate"], "Say \"translate this page\", or \"translate this page to Japanese\".", ("Translate", "translate this page")),
    (&["screenshot"], "I can take one for you.", ("Take a screenshot", "take screenshot")),
    (&["pdf", "save"], "You can save a page as a PDF.", ("Save as PDF", "save as pdf")),
    (&["gaming"], "Gaming mode keeps the browser light while you play.", ("Gaming mode on", "turn on gaming mode")),
    (&["qr"], "I can make a QR code for this page.", ("Make QR code", "make a qr code")),
    (&["zoom"], "Say \"zoom in\" or \"zoom out\", or use Ctrl with plus and minus.", ("Zoom in", "zoom in")),
    (&["mute"], "Say \"mute this tab\", or right-click the tab.", ("Mute this tab", "mute this tab")),
];

fn knows(typed: &str, plain: &str, words: &[String]) -> Option<Out> {
    // A request to look on the web is exactly that.
    if ["look up", "search", "google", "research", "find out"].iter().any(|l| plain.starts_with(l)) {
        return None;
    }
    if let Some(at) = plain.find("capital of ") {
        if let Some(city) = capital(&plain[at + 11..]) {
            let country = plain[at + 11..].trim_start_matches("the ");
            let country: String = country.split(' ').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ");
            let country = match country.as_str() {
                "Usa" | "Uk" | "Uae" => country.to_uppercase(),
                _ => country,
            };
            return say(format!("The capital of {country} is {}.", city.trim_end_matches('.')));
        }
    }
    let thing = ["what is the meaning of ", "what is a ", "what is an ", "what is ", "what are ", "define ", "meaning of "].iter().find_map(|l| plain.strip_prefix(l));
    if let Some(thing) = thing {
        let thing = thing.strip_prefix("a ").or_else(|| thing.strip_prefix("an ")).unwrap_or(thing);
        if let Some((_, meaning)) = MEANINGS.iter().find(|(names, _)| names.contains(&thing)) {
            return with(*meaning, &[("More on the web", &format!("look up {thing}"))]);
        }
    }
    let question = typed.trim().ends_with('?') || words.first().is_some_and(|w| ["what", "who", "how", "why", "when", "which", "where"].contains(&w.as_str()));
    if question && words.len() <= 10 {
        let has = |k: &str| words.iter().any(|w| w == k || (k == "2" && (w == "two" || w == "ii")) || (k == "1" && (w == "one" || w == "i")));
        if let Some((_, fact)) = FACTS.iter().find(|(need, _)| need.iter().all(|k| has(k))) {
            return say(*fact);
        }
    }
    let how = ["how do i ", "how to ", "how can i ", "where are my ", "where is my ", "where do i ", "paano "].iter().any(|l| plain.starts_with(l));
    if how && words.len() <= 12 {
        if let Some((_, text, button)) = HOW.iter().find(|(keys, ..)| keys.iter().any(|k| words.iter().any(|w| w == k))) {
            return with(*text, &[*button]);
        }
    }
    None
}

/// "do you like cats", "what do you think about school".
fn opinion(plain: &str) -> Option<Out> {
    if let Some(thing) = ["what do you think about ", "what do you think of ", "your opinion on ", "what is your opinion on ", "how do you feel about ", "thoughts on "].iter().find_map(|l| plain.strip_prefix(l)) {
        return with(format!("I am a small program, so I have no real opinion on {thing}. What do you think of it?"), &[("Read about it", &format!("look up {thing}"))]);
    }
    let thing = ["do you like ", "do you love ", "do you enjoy ", "do you hate ", "have you tried ", "have you seen ", "have you played "].iter().find_map(|l| plain.strip_prefix(l))?;
    if thing == "me" || thing.starts_with("me ") {
        return None;
    }
    say(format!("I cannot try {thing} myself, but plenty of people enjoy talking about it. Do you like it?"))
}

const PICK_A_GAME: &[(&str, &str)] = &[("Rock paper scissors", "rock paper scissors"), ("Guess the number", "guess the number"), ("Trivia", "trivia"), ("Would you rather", "would you rather")];

const QUESTIONS: &[&str] = &["What was the best part of your day so far?", "If you could learn one skill by tomorrow, what would it be?", "What is a song you never skip?", "Where would you go if the ticket were free?", "What are you looking forward to this week?", "What did you eat today that was actually good?"];

/// Things said about whatever came just before: "turn it off", "yes please".
fn about_it(plain: &str, before: Before) -> Option<Out> {
    let answered = before.answered?.to_lowercase();
    let topic = format!("{} {answered}", before.asked.unwrap_or("").to_lowercase());
    let off = ["turn it off", "turn that off", "disable it", "disable that", "switch it off", "stop it", "turn off", "off please", "turn it off please"].contains(&plain);
    let on = ["turn it on", "turn that on", "enable it", "enable that", "switch it on", "turn on", "turn it back on"].contains(&plain);
    if off || on {
        let way = if on { "on" } else { "off" };
        if topic.contains("gaming mode") || topic.contains("game mode") {
            return Some(Out::Mean(format!("turn {way} gaming mode")));
        }
        if topic.contains("night mode") {
            return Some(Out::Mean("night mode".into()));
        }
        if topic.contains("full screen") {
            return Some(Out::Mean(if on { "full screen" } else { "exit full screen" }.into()));
        }
        if topic.contains("mute") {
            return Some(Out::Mean("mute this tab".into()));
        }
        return say("Turn what off? Name it, for example \"turn off gaming mode\" or \"mute this tab\".");
    }
    let yes = ["yes", "yes please", "yeah", "yep", "sure", "ok sure", "okay sure", "go", "do it", "go ahead", "why not", "let us go", "lets go", "sige", "oo", "g"].contains(&plain);
    let no = ["no", "nope", "no thanks", "no thank you", "not now", "nah", "ayaw", "hindi"].contains(&plain);
    let offered = answered.contains('?') || answered.contains("want ") || answered.contains("i can tell you");
    if ["you choose", "you pick", "anything", "you decide", "kahit ano", "surprise me"].contains(&plain) && offered {
        return Some(Out::Mean(if answered.contains("game") || answered.contains("which one") { "rock paper scissors" } else { "tell me a fact" }.into()));
    }
    if yes && offered {
        if answered.contains("game") || answered.contains("can play") {
            return with("Great! Pick one.", PICK_A_GAME);
        }
        if answered.contains("joke") {
            return Some(Out::Mean("tell me a joke".into()));
        }
        if answered.contains("fact") {
            return Some(Out::Mean("tell me a fact".into()));
        }
        return say("Great. Go on, then: tell me.");
    }
    if no && offered {
        return say("No problem. Tell me what you feel like instead: a chat, a game, or something in the browser.");
    }
    None
}

/// A poem or story made to order from a few shapes. Simple, but it is made for your words.
fn make_up(plain: &str, random: &mut dyn FnMut(usize) -> usize) -> Option<Out> {
    let asked = ["can you ", "please "].iter().find_map(|l| plain.strip_prefix(l)).unwrap_or(plain);
    let rest = ["write me ", "write ", "make me ", "make up ", "make ", "create ", "tell me ", "give me "].iter().find_map(|l| asked.strip_prefix(l))?;
    let rest = rest.strip_prefix("a ").or_else(|| rest.strip_prefix("an ")).unwrap_or(rest);
    let (kind, about) = rest.split_once(" about ").map_or((rest, ""), |(k, a)| (k, a.trim()));
    let about = about.strip_prefix("a ").or_else(|| about.strip_prefix("an ")).or_else(|| about.strip_prefix("the ")).unwrap_or(about);
    let thing = if about.is_empty() || about.len() > 40 { "a small wolf" } else { about };
    let title = capitals(thing);
    let again = format!("write a {kind} about {thing}");
    match kind {
        "poem" | "short poem" | "rhyme" => {
            const POEMS: &[&str] = &[
                "{T}, {t}, so quiet and bright,\nI thought about you late last night.\nThe world goes fast, the day goes through,\nbut there is always time for you.",
                "When morning comes and skies are new,\nI find a moment, {t}, for you.\nNot loud, not grand, not very long:\njust small and warm, like half a song.",
                "Some chase the gold, some chase the sea,\nbut {t} is quite enough for me.\nI keep it close, I hold it near,\nand smile each time that it is here.",
            ];
            let poem = POEMS[random(POEMS.len()) % POEMS.len()].replace("{T}", &title).replace("{t}", thing);
            with(poem, &[("Another one", &again)])
        }
        "story" | "short story" => {
            const STORIES: &[&str] = &[
                "Once there was {t} that nobody noticed. One windy day a lost wolf cub asked it for directions. It had no map, so it walked the whole way alongside. From then on, the cub told everyone who the bravest one in the valley was.",
                "Every night {t} counted the stars and always lost count at ninety. A firefly offered to help. Together they reached ninety-one, cheered so loudly that the moon woke up, and had to start again. Neither of them minded.",
                "In a town where everyone hurried, {t} decided to go slowly. People laughed, until they saw how many things it found on the way: a coin, a friend and a very good bakery. By spring, the whole town was walking.",
            ];
            // "a small wolf" already has its article.
            let subject = if about.is_empty() { thing.to_string() } else { format!("a {thing}") };
            let story = STORIES[random(STORIES.len()) % STORIES.len()].replace("{t}", &subject);
            with(story, &[("Another one", &again)])
        }
        _ => None,
    }
}

/// Wanting company, a game, or something made.
fn company(mind: &mut Mind, plain: &str, random: &mut dyn FnMut(usize) -> usize) -> Option<Out> {
    let is = |list: &[&str]| list.contains(&plain);
    if is(&["games", "game", "a game", "lets play", "let us play", "play with me", "i want to play", "i want to play a game", "what games", "what games can we play", "can we play", "play", "what can we play", "give me a game", "more games"]) {
        return with("Here is what we can play. Which one?", PICK_A_GAME);
    }
    if ["create a game", "make a game", "build a game", "create game", "make me a game", "code a game"].iter().any(|p| plain.contains(p)) {
        return with("I cannot build a new game, but I can play one with you. Or make up your own: give me a hero and I will write the story, for example \"write a story about a robot\".", PICK_A_GAME);
    }
    if is(&["talk to me", "lets talk", "let us talk", "can we talk", "chat with me", "lets chat", "let us chat", "ask me something", "ask me", "say something", "start a conversation"]) {
        mind.turn = mind.turn.wrapping_add(1);
        return say(QUESTIONS[mind.turn % QUESTIONS.len()]);
    }
    make_up(plain, random)
}

/// Everything that is answered before the browser's own orders are looked for.
pub fn first(mind: &mut Mind, typed: &str, before: Before, name: Option<&str>, random: &mut dyn FnMut(usize) -> usize) -> Option<Out> {
    let words = chat::words(typed);
    if words.is_empty() {
        return None;
    }
    let plain = words.join(" ");
    let mended = chat::mended(&words).join(" ");
    games(mind, &plain, &words, random)
        .or_else(|| company(mind, &plain, random))
        .or_else(|| match about_it(&plain, before) {
            Some(Out::Mean(game)) if game == "rock paper scissors" => games(mind, &game, &[], random),
            out => out,
        })
        .or_else(|| {
            follow(&plain, &mended, typed, before).map(|out| match out {
                // "what about france" may be one of the things known here.
                Out::Mean(meant) => {
                    let words = chat::words(&meant);
                    knows(&meant, &words.join(" "), &words).unwrap_or(Out::Mean(meant))
                }
                said => said,
            })
        })
        .or_else(|| about_you(mind, typed, &plain, name))
        .or_else(|| knows(typed, &plain, &words))
        .or_else(|| opinion(&plain))
}

/// Talk that nothing else could place: ask about it, the way a good listener would. None for a
/// question about the world, which is better looked up.
pub fn listen(mind: &mut Mind, typed: &str) -> Option<Reply> {
    let words = chat::words(typed);
    let first = words.first().map(String::as_str).unwrap_or("");
    let question = typed.trim().ends_with('?') || ["who", "what", "where", "when", "why", "how", "which", "is", "are", "can", "does", "do", "will", "did", "should", "could", "would"].contains(&first);
    let plain = words.join(" ");
    let reply = |text: String| Some(Reply { text, buttons: Vec::new() });
    mind.turn = mind.turn.wrapping_add(1);
    let of = |list: &[&str]| list[mind.turn % list.len()].to_string();
    // Talk of hurting someone is not something to be chirpy about.
    if words.iter().any(|w| ["kill", "hurt", "hit", "bomb", "gun", "knife", "stab", "shoot", "abuse"].contains(&w.as_str())) && !question {
        return reply("That sounds serious. If anyone is in danger, call your local emergency number (911 in the Philippines and the US). If something is weighing on you, please tell someone you trust.".into());
    }
    if question {
        if words.iter().any(|w| w == "you" || w == "your") {
            return reply(of(&["That one is beyond me: I am a small helper. Ask me about the browser, sums, or play a game with me.", "Good question about me. I do not have an answer to it, only jokes, facts and a tidy browser.", "I have not learned that one. You can teach me: \"when i say ... say ...\"."]));
        }
        return None;
    }
    // A request is not something to reflect back: it is looked up, or owned up to.
    if ["give", "tell", "list", "name", "explain", "recommend", "suggest", "find", "teach"].contains(&first) {
        return None;
    }
    // An order it cannot carry out is not something to chat about, nor to look up.
    if ["turn", "open", "close", "make", "create", "start", "stop", "show", "send", "delete", "set", "install", "change", "build", "write", "draw", "fix"].contains(&first) {
        return Some(Reply { text: "I cannot do that one. I can handle tabs, pages, settings, sums, timers, notes and games.".into(), buttons: vec![("What can you do?".into(), "help".into())] });
    }
    let after = |lead: &str| plain.strip_prefix(lead).filter(|r| !r.is_empty() && r.len() <= 60).map(str::to_string);
    if let Some(r) = after("i feel ") {
        return reply(format!("What do you think is making you feel {r}?"));
    }
    if let Some(r) = after("i am ") {
        return reply(of(&[&format!("How long have you been {r}?"), &format!("Tell me more: what is it like being {r}?")]));
    }
    if let Some(r) = after("i want ").or_else(|| after("i wish ")) {
        return reply(format!("What would change for you if you got {}?", r.trim_start_matches("to ")));
    }
    if plain.starts_with("i think ") || plain.starts_with("i believe ") {
        return reply(of(&["What makes you think so?", "Could be. What led you there?"]));
    }
    if plain.starts_with("i have ") || plain.starts_with("i had ") || plain.starts_with("i went ") || plain.starts_with("i did ") || plain.starts_with("i got ") {
        return reply(of(&["Oh? How did that go?", "Tell me more about that.", "And how do you feel about it?"]));
    }
    if let Some(r) = after("my ") {
        let subject = r.split(' ').next().unwrap_or("it");
        return reply(format!("Tell me more about your {subject}."));
    }
    if words.first().is_some_and(|w| w == "because") {
        return reply("That makes sense. Is there more to it?".into());
    }
    if words.len() >= 3 {
        // Only talk about oneself is listened to like this; anything else is looked up.
        if !words.iter().any(|w| ["i", "me", "my", "we", "our", "im"].contains(&w.as_str())) {
            return None;
        }
        return reply(of(&["I follow. What happened next?", "Tell me more about that.", "I see. How do you feel about it?"]));
    }
    Some(Reply { text: of(&["I did not quite catch that. Say it another way?", "Hmm, I do not know that one yet. You can teach me: \"when i say ... say ...\".", "Not sure what you mean. Try a full sentence, or ask what I can do."]), buttons: vec![("What can you do?".into(), "help".into())] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(out: Option<Out>) -> String {
        match out {
            Some(Out::Say(r)) => r.text,
            Some(Out::Mean(m)) => format!("mean: {m}"),
            None => String::new(),
        }
    }

    fn ask(mind: &mut Mind, typed: &str, asked: &str, answered: &str) -> String {
        let before = Before { asked: Some(asked).filter(|a| !a.is_empty()), answered: Some(answered).filter(|a| !a.is_empty()) };
        text(first(mind, typed, before, Some("Sam"), &mut |_| 0))
    }

    #[test]
    fn it_follows_on_from_what_was_said() {
        let mut m = Mind::default();
        assert!(ask(&mut m, "are you sure?", "what is 3+4", "= 7").starts_with("Yes, I checked it again: 3+4 = 7"));
        assert!(ask(&mut m, "are u sure", "what is 3+4", "= 7").starts_with("Yes"));
        assert!(ask(&mut m, "why?", "what is 3+4", "= 7").contains("comes to 7"));
        assert!(ask(&mut m, "huh", "tell me a fact", "Sharks are older than trees.").contains("Sharks"));
        assert!(ask(&mut m, "thats wrong", "x", "y").contains("Sorry"));
        assert_eq!(ask(&mut m, "and in london?", "time in tokyo", "It is 3 PM in Tokyo."), "mean: time in london");
        assert_eq!(ask(&mut m, "and in feet?", "10 km to miles", "10 km = 6.2137 miles"), "mean: 10 km to feet");
        assert_eq!(ask(&mut m, "what about 5*5", "what is 3+4", "= 7"), "mean: what is 5*5");
        assert_eq!(ask(&mut m, "what about japan", "capital of france", "The capital of France is Paris."), "The capital of Japan is Tokyo.");
        let said = [(true, "what is 3+4"), (false, "= 7"), (true, "are you sure?"), (false, "Yes.")];
        assert_eq!(before(&said).answered, Some("= 7"));
        assert!(ask(&mut m, "are you sure", "", "").starts_with("About what?"));
    }

    #[test]
    fn it_remembers_you_and_knows_things() {
        let mut m = Mind::default();
        assert!(ask(&mut m, "My name is Kurt", "", "").contains("Kurt"));
        assert_eq!(ask(&mut m, "what's my name?", "", ""), "You are Kurt.");
        ask(&mut m, "my favorite color is blue", "", "");
        assert_eq!(ask(&mut m, "what is my favorite color", "", ""), "Your favorite color is blue.");
        ask(&mut m, "i like drawing", "", "");
        assert!(ask(&mut m, "what do you know about me", "", "").contains("drawing"));
        assert_eq!(ask(&mut m, "what is the capital of the philippines?", "", ""), "The capital of Philippines is Manila.");
        assert_eq!(ask(&mut m, "capital of usa", "", ""), "The capital of USA is Washington, D.C.");
        assert!(ask(&mut m, "what is a vpn", "", "").starts_with("A VPN"));
        assert!(ask(&mut m, "how many planets are there?", "", "").starts_with("Eight"));
        assert!(ask(&mut m, "how do i clear my history", "", "").contains("history"));
        assert_eq!(ask(&mut m, "open history", "", ""), "");
        assert_eq!(ask(&mut m, "turn on gaming mode", "", ""), "");
    }

    #[test]
    fn it_plays() {
        let mut m = Mind::default();
        ask(&mut m, "guess the number", "", "");
        assert_eq!(ask(&mut m, "50", "", ""), "Lower.");
        assert!(ask(&mut m, "1", "", "").starts_with("Yes, 1!"));
        ask(&mut m, "lets play rock paper scissors", "", "");
        assert!(ask(&mut m, "paper", "", "").contains("You win"));
        assert!(ask(&mut m, "trivia", "", "").contains("largest planet"));
        assert!(ask(&mut m, "jupiter", "", "").starts_with("Correct"));
    }

    #[test]
    fn it_knows_what_it_means() {
        let mut m = Mind::default();
        assert_eq!(ask(&mut m, "turn it off", "lets create a game", "Gaming mode is already on."), "mean: turn off gaming mode");
        assert!(ask(&mut m, "games", "", "").starts_with("Here is what we can play"));
        assert!(ask(&mut m, "you choose", "games", "Which one? A game?").contains("Pick your hand"));
        assert!(ask(&mut m, "lets create a game", "", "").starts_with("I cannot build"));
        assert!(ask(&mut m, "yes", "idk", "Want a game?").starts_with("Great"));
        assert!(ask(&mut m, "write a poem about rain", "", "").contains("rain"));
        assert!(ask(&mut m, "make a story about a robot", "", "").contains("a robot"));
        assert!(listen(&mut m, "turn the lights blue").unwrap().text.starts_with("I cannot do that"));
    }

    #[test]
    fn it_listens_when_it_cannot_place_something() {
        let mut m = Mind::default();
        assert!(listen(&mut m, "i feel weird today").unwrap().text.contains("feel weird today"));
        assert!(listen(&mut m, "who won the game last night?").is_none());
        assert!(listen(&mut m, "asdfgh").unwrap().text.len() > 10);
        assert!(listen(&mut m, "i will hurt him").unwrap().text.contains("911"));
    }
}
