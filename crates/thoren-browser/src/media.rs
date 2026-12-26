//! Files from this PC, shown in Thoren's own viewer (ui/player.html).
//!
//! Drop a file on a page, or open one, and it shows here: pictures, videos, music, text and code.
//! PDF files and web pages are left to the engine's own viewer. Anything else gets a card with its
//! name and size. The page reads a file from `https://thoren.player/file/<secret>`: a secret made
//! when you chose the file, for that file only. Nothing but the files you chose can be read this
//! way, a page on the web cannot guess a secret, and nothing served this way can run.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde_json::json;
use thoren_engine::http::{HeaderValue, Request, Response};

use crate::{App, Ev};

/// The most sent for one request. A video asks for more as it plays, so a huge file is never read whole.
const CHUNK: u64 = 4 * 1024 * 1024;
/// A picture is sent whole, up to this size.
const IMAGE_MAX: u64 = 64 * 1024 * 1024;
/// How many files may be open at once.
const KEPT: usize = 200;

/// What a file is, and the type to send it as. Only things a page can show without running anything.
pub fn kind_of(path: &Path) -> Option<(&'static str, &'static str)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "m4v" => ("video", "video/mp4"),
        "webm" => ("video", "video/webm"),
        "mkv" => ("video", "video/x-matroska"),
        "mov" => ("video", "video/quicktime"),
        "ogv" => ("video", "video/ogg"),
        "mp3" => ("audio", "audio/mpeg"),
        "wav" => ("audio", "audio/wav"),
        "ogg" | "oga" | "opus" => ("audio", "audio/ogg"),
        "flac" => ("audio", "audio/flac"),
        "m4a" => ("audio", "audio/mp4"),
        "aac" => ("audio", "audio/aac"),
        "png" => ("image", "image/png"),
        "jpg" | "jpeg" => ("image", "image/jpeg"),
        "gif" => ("image", "image/gif"),
        "webp" => ("image", "image/webp"),
        "bmp" => ("image", "image/bmp"),
        "avif" => ("image", "image/avif"),
        "svg" => ("image", "image/svg+xml"),
        "ico" => ("image", "image/x-icon"),
        "jfif" => ("image", "image/jpeg"),
        // The engine plays few of these; the viewer says so and offers the app that does.
        "avi" => ("video", "video/x-msvideo"),
        "wmv" => ("video", "video/x-ms-wmv"),
        _ => return None,
    })
}

/// Shown by the engine itself: its PDF viewer, or a web page as any browser would.
const ENGINE: &[&str] = &["pdf", "html", "htm", "xhtml", "shtml", "mht", "mhtml"];
/// Read as words. A script is only shown, never run.
const TEXT: &[&str] = &[
    "txt", "md", "markdown", "log", "csv", "tsv", "json", "jsonl", "xml", "yaml", "yml", "toml", "ini", "cfg", "conf", "properties", "env", "rs", "py", "js", "mjs", "cjs", "ts", "jsx", "tsx", "css", "scss", "c", "h", "cpp",
    "hpp", "cc", "cs", "java", "kt", "go", "rb", "php", "swift", "dart", "lua", "luau", "sh", "bat", "cmd", "ps1", "vbs", "sql", "srt", "vtt", "gitignore", "diff", "patch", "reg", "nfo",
];
/// Files another app may be asked to open from the viewer. No programs and no scripts.
const APPS: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "epub", "zip", "7z", "rar", "psd", "tif", "tiff", "heic", "mp4", "m4v", "webm", "mkv", "mov", "ogv", "avi", "wmv", "flv", "mp3", "wav", "ogg", "oga", "opus",
    "flac", "m4a", "aac", "wma", "mid",
];

/// How a file is shown.
#[derive(Debug, PartialEq)]
pub enum View {
    /// Picture, video or song: (kind, type it is sent as).
    Media(&'static str, &'static str),
    Text,
    /// The engine's own viewer.
    Engine,
    /// A card: name, size, and where it is.
    Card,
}

fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// Do these first bytes read as text? A file with no telling name is looked at, not guessed.
fn reads_as_text(start: &[u8]) -> bool {
    !start.contains(&0)
        && match std::str::from_utf8(start) {
            Ok(_) => true,
            // Cut in the middle of a letter at the end of the piece that was read.
            Err(e) => e.error_len().is_none() && e.valid_up_to() + 4 > start.len(),
        }
}

pub fn view_of(path: &Path) -> View {
    if let Some((kind, mime)) = kind_of(path) {
        return View::Media(kind, mime);
    }
    let ext = extension(path);
    if ENGINE.contains(&ext.as_str()) {
        View::Engine
    } else if TEXT.contains(&ext.as_str()) {
        View::Text
    } else if APPS.contains(&ext.as_str()) {
        View::Card
    } else {
        let mut start = Vec::new();
        match std::fs::File::open(path).and_then(|f| f.take(4096).read_to_end(&mut start)) {
            Ok(_) if reads_as_text(&start) => View::Text,
            _ => View::Card,
        }
    }
}

/// The part of a file a `Range` header asks for, as (first, last) byte, limited to one chunk.
/// None when the header makes no sense or asks beyond the end.
pub fn parse_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    // Only the first range of a list.
    let (from, to) = spec.split(',').next()?.trim().split_once('-')?;
    if len == 0 {
        return None;
    }
    let (start, end) = if from.is_empty() {
        // The last N bytes.
        let n: u64 = to.parse().ok().filter(|n| *n > 0)?;
        (len.saturating_sub(n), len - 1)
    } else {
        let start: u64 = from.parse().ok()?;
        let end = if to.is_empty() { len - 1 } else { to.parse().ok()? };
        (start, end.min(len - 1))
    };
    (start <= end && start < len).then_some((start, end.min(start + CHUNK - 1)))
}

/// The files you chose, by secret.
#[derive(Default)]
pub struct Files(RwLock<HashMap<String, PathBuf>>);

impl Files {
    /// Makes a secret for a file and remembers it. None if it is not there, or the engine shows it.
    fn add(&self, path: &Path) -> Option<(String, &'static str)> {
        if !path.is_file() {
            return None;
        }
        let kind = match view_of(path) {
            View::Media(kind, _) => kind,
            View::Text => "text",
            View::Card => "other",
            View::Engine => return None,
        };
        use std::hash::{BuildHasher, Hasher};
        let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        let token = format!("{:016x}{:016x}", part(), part());
        let mut all = self.0.write().unwrap();
        if all.len() >= KEPT {
            all.clear();
        }
        all.insert(token.clone(), path.to_path_buf());
        Some((token, kind))
    }

    fn get(&self, token: &str) -> Option<PathBuf> {
        self.0.read().unwrap().get(token).cloned()
    }
}

fn plain(status: u16, text: &'static str) -> Response<std::borrow::Cow<'static, [u8]>> {
    Response::builder().status(status).header("Content-Type", "text/plain").body(std::borrow::Cow::Borrowed(text.as_bytes())).unwrap()
}

/// Answers a request of the player page for one of your files.
pub fn serve(req: &Request<Vec<u8>>, files: &Files, token: &str) -> Response<std::borrow::Cow<'static, [u8]>> {
    let token = token.split(['?', '#']).next().unwrap_or("");
    let Some(path) = files.get(token) else { return plain(404, "Not found") };
    let (kind, mime) = match view_of(&path) {
        View::Media(kind, mime) => (kind, mime),
        // Always as plain words, whatever is in it.
        View::Text => ("text", "text/plain; charset=utf-8"),
        View::Engine | View::Card => return plain(404, "Not found"),
    };
    let Ok(mut file) = std::fs::File::open(&path) else { return plain(404, "That file is gone") };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return plain(404, "Not found") };
    let asked = req.headers().get("range").and_then(|v| v.to_str().ok()).and_then(|v| parse_range(v, len));
    let (start, end, partial) = match asked {
        Some((s, e)) => (s, e, true),
        None if kind == "image" && len <= IMAGE_MAX => (0, len.saturating_sub(1), false),
        // Something that is not a picture should be asked for in pieces.
        None if len <= CHUNK => (0, len.saturating_sub(1), false),
        None => (0, CHUNK - 1, true),
    };
    let mut body = Vec::new();
    if len > 0 && (file.seek(SeekFrom::Start(start)).is_err() || file.take(end - start + 1).read_to_end(&mut body).is_err()) {
        return plain(500, "The file could not be read");
    }
    let mut response = Response::builder().status(if partial { 206 } else { 200 }).header("Content-Type", mime).header("Accept-Ranges", "bytes").header("Cache-Control", "no-store").header("X-Content-Type-Options", "nosniff");
    if partial {
        response = response.header("Content-Range", format!("bytes {start}-{end}/{len}"));
    }
    let mut r = response.body(std::borrow::Cow::Owned(body)).unwrap();
    r.headers_mut().insert("Content-Security-Policy", HeaderValue::from_static("sandbox; default-src 'none'"));
    r
}

/// The file a `file:` address names.
pub fn file_of(url: &str) -> Option<PathBuf> {
    url::Url::parse(url).ok().filter(|u| u.scheme() == "file")?.to_file_path().ok()
}

/// The same, when it is one our viewer shows and not the engine.
pub fn viewer_path(url: &str) -> Option<PathBuf> {
    let path = file_of(url)?;
    (kind_of(&path).is_some() || path.is_file() && view_of(&path) != View::Engine).then_some(path)
}

/// Files named on a command line: what Windows passes when a file is opened with Thoren.
pub fn files_in<'a>(arguments: impl Iterator<Item = &'a String>) -> Vec<PathBuf> {
    arguments.filter(|a| !a.starts_with('-')).map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file()).collect()
}

/// How many opened files the taskbar menu remembers.
const RECENT_FILES: usize = 8;

fn recent_list() -> PathBuf {
    crate::store::browser_dir().join("recent-files.json")
}

/// The files opened lately that are still there, newest first.
pub fn recent_files() -> Vec<PathBuf> {
    let text = std::fs::read_to_string(recent_list()).unwrap_or_default();
    serde_json::from_str::<Vec<String>>(&text).unwrap_or_default().into_iter().map(PathBuf::from).filter(|p| p.is_file()).take(RECENT_FILES).collect()
}

fn remember_files(paths: &[PathBuf]) {
    let mut list = recent_files();
    for path in paths.iter().rev().filter(|p| p.is_file()) {
        list.retain(|p| p != path);
        list.insert(0, path.clone());
    }
    list.truncate(RECENT_FILES);
    let names: Vec<String> = list.iter().filter_map(|p| p.to_str().map(String::from)).collect();
    let _ = std::fs::write(recent_list(), serde_json::to_string(&names).unwrap_or_default());
    crate::jumplist::refresh_later();
}

/// With the history, when it is cleared.
pub fn forget_files() {
    let _ = std::fs::remove_file(recent_list());
}

impl App {
    /// Shows files in the tab that asked. Several make a playlist.
    pub(crate) fn open_media(&mut self, tab: u32, paths: Vec<PathBuf>) {
        let private = self.tab_index(tab).is_some_and(|i| self.tabs[i].private);
        if !private && !crate::tor::is_window() && !crate::family::window_is_kid() {
            remember_files(&paths);
        }
        if let Some(first) = paths.first().filter(|p| p.is_file() && view_of(p) == View::Engine) {
            if let Ok(url) = url::Url::from_file_path(first) {
                self.load_in(tab, url.as_str());
            }
            return;
        }
        let list: Vec<serde_json::Value> = paths
            .iter()
            .filter_map(|p| {
                let (token, kind) = self.assets.media.add(p)?;
                let size = p.metadata().map(|m| m.len()).unwrap_or(0);
                Some(json!({"t": token, "n": p.file_name()?.to_string_lossy(), "k": kind, "s": size, "o": APPS.contains(&extension(p).as_str())}))
            })
            .collect();
        if list.is_empty() {
            return;
        }
        let url = format!("https://thoren.player/?l={}", url::form_urlencoded::byte_serialize(serde_json::Value::Array(list).to_string().as_bytes()).collect::<String>());
        self.load_in(tab, &url);
    }

    /// The viewer's "Show in folder" and "Open in its app", for a file you gave it.
    pub(crate) fn viewer_file(&mut self, open: bool, token: &str) {
        let Some(path) = self.assets.media.get(token).filter(|p| p.is_file()) else { return };
        let mut explorer = std::process::Command::new("explorer.exe");
        if !open {
            explorer.arg(format!("/select,{}", path.display()));
        } else if APPS.contains(&extension(&path).as_str()) {
            explorer.arg(&path);
        } else {
            return;
        }
        crate::limits::spawn_outside(&mut explorer);
    }

    /// "Open file…": choose files from this PC.
    pub(crate) fn pick_media(&mut self) {
        let proxy = self.proxy.clone();
        let tab = self.active;
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Open a file")
                .add_filter("All files", &["*"])
                .add_filter("Pictures, videos and music", &["mp4", "m4v", "webm", "mkv", "mov", "ogv", "mp3", "wav", "ogg", "oga", "opus", "flac", "m4a", "aac", "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "svg"])
                .pick_files();
            if let Some(paths) = picked {
                let _ = proxy.send_event(Ev::OpenFile(tab, paths));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_videos_and_music_are_shown() {
        assert_eq!(kind_of(Path::new("C:\\a\\Holiday.MP4")), Some(("video", "video/mp4")));
        assert_eq!(kind_of(Path::new("song.flac")).map(|k| k.0), Some("audio"));
        assert_eq!(kind_of(Path::new("photo.JPG")).map(|k| k.0), Some("image"));
        for no in ["page.html", "tool.exe", "notes.txt", "noextension", "a.mp4.exe"] {
            assert_eq!(kind_of(Path::new(no)), None, "{no}");
        }
    }

    #[test]
    fn a_range_asks_for_a_piece_of_the_file() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        // Asking past the end is cut, and never more than one chunk.
        assert_eq!(parse_range("bytes=900-5000", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-", 100 * 1024 * 1024), Some((0, CHUNK - 1)));
        assert_eq!(parse_range("bytes=2000-", 1000), None);
        assert_eq!(parse_range("bytes=9-3", 1000), None);
        assert_eq!(parse_range("items=0-3", 1000), None);
        assert_eq!(parse_range("bytes=0-3", 0), None);
    }

    #[test]
    fn a_file_address_names_a_file_for_the_viewer_or_nothing() {
        assert!(viewer_path("https://example.com/a.mp4").is_none());
        assert!(viewer_path("file:///C:/Users/me/Videos/a.mp4").is_some());
        assert!(viewer_path("file:///C:/Users/me/Documents/a.html").is_none());
        assert!(viewer_path("file:///C:/nothing/here.txt").is_none(), "no such file");
    }

    #[test]
    fn each_file_gets_the_right_view() {
        let folder = std::env::temp_dir().join(format!("thoren-view-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let p = folder.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        assert_eq!(view_of(&file("a.pdf", b"%PDF-1.7")), View::Engine);
        assert_eq!(view_of(&file("a.html", b"<p>hi</p>")), View::Engine);
        assert_eq!(view_of(&file("run.bat", b"echo hi")), View::Text);
        assert_eq!(view_of(&file("README", "Read me \u{2014} first".as_bytes())), View::Text);
        assert_eq!(view_of(&file("setup.exe", b"MZ\0\0")), View::Card);
        assert_eq!(view_of(&file("report.docx", b"PK\x03\x04")), View::Card);
        // A script is served as words, and a program is not served at all.
        let files = Files::default();
        let ask = |token: &str| serve(&Request::builder().uri("https://thoren.player/file/x").body(Vec::new()).unwrap(), &files, token);
        let (token, kind) = files.add(&folder.join("run.bat")).unwrap();
        assert_eq!(kind, "text");
        assert_eq!(ask(&token).headers()["content-type"], "text/plain; charset=utf-8");
        let (token, kind) = files.add(&folder.join("setup.exe")).unwrap();
        assert_eq!(kind, "other");
        assert_eq!(ask(&token).status().as_u16(), 404);
        for program in ["exe", "msi", "bat", "cmd", "ps1", "vbs", "js", "lnk", "scr", "reg", "html"] {
            assert!(!APPS.contains(&program), "{program}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_secret_opens_only_its_own_file() {
        let folder = std::env::temp_dir().join(format!("thoren-media-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let clip = folder.join("clip.mp4");
        std::fs::write(&clip, vec![7u8; 5000]).unwrap();
        let page = folder.join("page.html");
        std::fs::write(&page, "<script>alert(1)</script>").unwrap();
        let files = Files::default();
        assert!(files.add(&page).is_none(), "a web page is not media");
        let (token, kind) = files.add(&clip).unwrap();
        assert_eq!(kind, "video");
        let ask = |range: Option<&str>, token: &str| {
            let mut b = Request::builder().uri("https://thoren.player/file/x");
            if let Some(r) = range {
                b = b.header("range", r);
            }
            serve(&b.body(Vec::new()).unwrap(), &files, token)
        };
        let whole = ask(None, &token);
        assert_eq!((whole.status().as_u16(), whole.body().len()), (200, 5000));
        let part = ask(Some("bytes=10-19"), &token);
        assert_eq!((part.status().as_u16(), part.body().len()), (206, 10));
        assert_eq!(part.headers()["content-range"], "bytes 10-19/5000");
        assert_eq!(ask(None, "not-a-secret").status().as_u16(), 404);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
