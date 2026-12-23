//! Profiles: each person has their own history, bookmarks, sign-ins, passwords and settings. The
//! first one stays where the browser always kept its data; the others have a folder of their own
//! beside it. Which one a window shows is fixed when it starts.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

pub const FIRST: &str = "first";
pub const MOST: usize = 12;
pub const COLOURS: &[&str] = &["#3d7bff", "#8b5cf6", "#ec4899", "#f43f5e", "#f59e0b", "#10b981", "#06b6d4", "#64748b"];
/// A picture is cut to 256 by 256 before it gets here, which is well under this.
const PICTURE_MOST: usize = 600_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub colour: String,
    /// A file in the pictures folder, or nothing.
    pub picture: String,
}

#[derive(Debug, PartialEq)]
pub struct People {
    pub list: Vec<Profile>,
    /// Who was browsing last.
    pub last: String,
    /// Ask who is browsing when Thoren starts and there is more than one.
    pub ask: bool,
    pub welcomed: bool,
    /// The version whose welcome or "What's new" was last gone through.
    pub seen: String,
}

static CURRENT: OnceLock<String> = OnceLock::new();

/// Who this window belongs to.
pub fn current() -> &'static str {
    CURRENT.get().map(String::as_str).unwrap_or(FIRST)
}

/// Chosen once, before anything of a profile is read.
pub fn use_profile(id: &str) {
    let _ = CURRENT.set(if valid_id(id) { id.to_string() } else { FIRST.to_string() });
}

/// What a new window of the same profile is started with.
pub fn args() -> [String; 2] {
    ["--profile".into(), current().into()]
}

pub fn valid_id(id: &str) -> bool {
    id == FIRST || ((8..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// Where a profile keeps its things, under the browser's own folder.
pub fn folder(root: &Path, id: &str) -> PathBuf {
    if id == FIRST || !valid_id(id) {
        root.to_path_buf()
    } else {
        root.join("People").join(id)
    }
}

fn list_file(root: &Path) -> PathBuf {
    root.join("profiles.json")
}

pub fn picture_file(root: &Path, name: &str) -> Option<PathBuf> {
    let stem = name.strip_suffix(".png")?;
    let ours = !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    ours.then(|| root.join("pictures").join(name))
}

fn tidy_name(name: &str, number: usize) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(30).collect();
    if name.is_empty() {
        format!("Person {number}")
    } else {
        name
    }
}

fn tidy_colour(colour: &str) -> String {
    COLOURS.iter().find(|c| **c == colour).unwrap_or(&COLOURS[0]).to_string()
}

impl People {
    pub fn load(root: &Path) -> People {
        let v: Value = std::fs::read_to_string(list_file(root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let mut list: Vec<Profile> = Vec::new();
        for p in v.get("people").and_then(Value::as_array).into_iter().flatten().take(MOST) {
            let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("");
            let id = text("id");
            if valid_id(id) && !list.iter().any(|o| o.id == id) {
                let picture = Some(text("picture")).filter(|n| picture_file(root, n).is_some()).unwrap_or("");
                list.push(Profile { id: id.to_string(), name: tidy_name(text("name"), list.len() + 1), colour: tidy_colour(text("colour")), picture: picture.to_string() });
            }
        }
        // There is always the first one.
        if !list.iter().any(|p| p.id == FIRST) {
            list.insert(0, Profile { id: FIRST.into(), name: "Person 1".into(), colour: COLOURS[0].into(), picture: String::new() });
        }
        let last = v.get("last").and_then(Value::as_str).filter(|l| list.iter().any(|p| p.id == *l)).unwrap_or(FIRST).to_string();
        People { list, last, ask: v.get("ask").and_then(Value::as_bool).unwrap_or(true), welcomed: v.get("welcomed").and_then(Value::as_bool).unwrap_or(false), seen: v.get("seen").and_then(Value::as_str).unwrap_or("").to_string() }
    }

    pub fn save(&self, root: &Path) {
        let _ = std::fs::create_dir_all(root);
        let people: Vec<Value> = self.list.iter().map(|p| json!({"id": p.id, "name": p.name, "colour": p.colour, "picture": p.picture})).collect();
        let text = serde_json::to_string_pretty(&json!({"people": people, "last": self.last, "ask": self.ask, "welcomed": self.welcomed, "seen": self.seen})).unwrap_or_default();
        let tmp = list_file(root).with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, list_file(root));
        }
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.list.iter().find(|p| p.id == id)
    }

    /// The name its person chose, not the one a profile has until then.
    pub fn given_name(&self, id: &str) -> Option<&str> {
        let name = self.get(id)?.name.as_str();
        let numbered = name.strip_prefix("Person ").is_some_and(|n| n.parse::<u32>().is_ok());
        (!numbered).then_some(name)
    }

    /// A new, empty profile. None when there are as many as there can be.
    pub fn add(&mut self, root: &Path, name: &str, colour: &str, picture: Option<&[u8]>) -> Option<String> {
        if self.list.len() >= MOST {
            return None;
        }
        let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64) ^ ((std::process::id() as u64) << 40);
        let id = loop {
            let id = format!("{seed:016x}");
            if self.get(&id).is_none() && !folder(root, &id).exists() {
                break id;
            }
            seed = seed.wrapping_add(1);
        };
        self.list.push(Profile { id: id.clone(), name: tidy_name(name, self.list.len() + 1), colour: tidy_colour(colour), picture: String::new() });
        self.change(root, &id, name, colour, picture);
        Some(id)
    }

    /// A new name, colour and picture. `picture` None keeps the one there is; an empty one removes it.
    pub fn change(&mut self, root: &Path, id: &str, name: &str, colour: &str, picture: Option<&[u8]>) {
        let Some(at) = self.list.iter().position(|p| p.id == id) else { return };
        self.list[at].name = tidy_name(name, at + 1);
        self.list[at].colour = tidy_colour(colour);
        let Some(bytes) = picture else { return };
        let old = picture_file(root, &self.list[at].picture);
        let mut new = String::new();
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() <= PICTURE_MOST {
            // A new file name for each picture, so that no page shows the old one from memory.
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            let name = format!("{id}-{stamp}.png");
            let _ = std::fs::create_dir_all(root.join("pictures"));
            if picture_file(root, &name).is_some_and(|f| std::fs::write(f, bytes).is_ok()) {
                new = name;
            }
        } else if !bytes.is_empty() {
            return; // not a picture: keep what there was
        }
        self.list[at].picture = new;
        if let Some(old) = old {
            let _ = std::fs::remove_file(old);
        }
    }

    /// Takes a profile away with everything it kept. The first one stays.
    pub fn remove(&mut self, root: &Path, id: &str) -> Result<(), &'static str> {
        if id == FIRST || self.get(id).is_none() {
            return Err("This profile cannot be removed.");
        }
        let dir = folder(root, id);
        if dir == root || thoren_core::paths::is_reparse_point(&dir) {
            return Err("This profile cannot be removed.");
        }
        if dir.exists() && std::fs::remove_dir_all(&dir).is_err() {
            return Err("Some of its files are still in use. Close its windows and try again.");
        }
        self.change(root, id, "", "", Some(&[]));
        self.list.retain(|p| p.id != id);
        if self.last == id {
            self.last = FIRST.into();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_kept_apart_and_remembered() {
        let root = std::env::temp_dir().join(format!("thoren-people-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut people = People::load(&root);
        assert_eq!((people.list.len(), people.last.as_str(), people.ask, people.welcomed), (1, FIRST, true, false));
        assert_eq!(people.given_name(FIRST), None, "not chosen yet");
        let png = [b"\x89PNG\r\n\x1a\n".as_slice(), b"picture"].concat();
        let id = people.add(&root, "  Kid  ", "#10b981", Some(&png)).unwrap();
        assert!(valid_id(&id) && folder(&root, &id) != root && folder(&root, FIRST) == root);
        people.save(&root);
        let again = People::load(&root);
        assert_eq!(again, people);
        let kid = again.get(&id).unwrap().clone();
        assert_eq!((kid.name.as_str(), kid.colour.as_str()), ("Kid", "#10b981"));
        assert!(picture_file(&root, &kid.picture).unwrap().is_file());
        assert_eq!(again.given_name(&id), Some("Kid"));
        // Something that is not a picture changes nothing; an empty one takes the picture away.
        people.change(&root, &id, "Kid", "nonsense", Some(b"<svg>"));
        assert_eq!((people.get(&id).unwrap().picture.clone(), people.get(&id).unwrap().colour.as_str()), (kid.picture.clone(), COLOURS[0]));
        std::fs::create_dir_all(folder(&root, &id).join("Profile")).unwrap();
        assert!(people.remove(&root, FIRST).is_err());
        people.remove(&root, &id).unwrap();
        assert!(!folder(&root, &id).exists() && !picture_file(&root, &kid.picture).unwrap().exists() && people.list.len() == 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_our_own_names_become_folders() {
        for bad in ["", "..", "a/b", "C:", "0123456789abcdefg", "ABCDEF12"] {
            assert!(!valid_id(bad), "{bad}");
            assert_eq!(folder(Path::new("x"), bad), PathBuf::from("x"));
        }
        assert!(picture_file(Path::new("x"), "../../a.png").is_none() && picture_file(Path::new("x"), "a.exe").is_none());
    }
}
