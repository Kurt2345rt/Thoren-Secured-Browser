//! Pictures, videos and music from this PC, shown in Thoren's own player (ui/player.html).
//!
//! Drop a file on a page, or open one, and it plays here instead of in the engine's plain viewer.
//! The player page reads the file from `https://thoren.player/file/<secret>`: a secret made when you
//! chose the file, for that file only. Nothing but the files you chose can be read this way, a page
//! on the web cannot guess a secret, and only picture, video and audio types are ever served.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde_json::json;
use wry::http::{HeaderValue, Request, Response};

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
        _ => return None,
    })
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
    /// Makes a secret for a file and remembers it. None if it is not a media file or not there.
    fn add(&self, path: &Path) -> Option<(String, &'static str)> {
        let (kind, _) = kind_of(path)?;
        if !path.is_file() {
            return None;
        }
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
    let Some((kind, mime)) = kind_of(&path) else { return plain(404, "Not found") };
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

/// The file an address of the form `file:///C:/Users/me/a.mp4` names, when it is one the player shows.
pub fn media_path(url: &str) -> Option<PathBuf> {
    let path = url::Url::parse(url).ok().filter(|u| u.scheme() == "file")?.to_file_path().ok()?;
    kind_of(&path).map(|_| path)
}

impl App {
    /// Shows files in the player, in the tab that asked. Several make a playlist.
    pub(crate) fn open_media(&mut self, tab: u32, paths: Vec<PathBuf>) {
        let list: Vec<serde_json::Value> = paths
            .iter()
            .filter_map(|p| {
                let (token, kind) = self.assets.media.add(p)?;
                Some(json!({"t": token, "n": p.file_name()?.to_string_lossy(), "k": kind}))
            })
            .collect();
        if list.is_empty() {
            return;
        }
        let url = format!("https://thoren.player/?l={}", url::form_urlencoded::byte_serialize(serde_json::Value::Array(list).to_string().as_bytes()).collect::<String>());
        self.load_in(tab, &url);
    }

    /// "Open file…": choose pictures, videos or music from this PC.
    pub(crate) fn pick_media(&mut self) {
        let proxy = self.proxy.clone();
        let tab = self.active;
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Open a picture, video or song")
                .add_filter("Pictures, videos and music", &["mp4", "m4v", "webm", "mkv", "mov", "ogv", "mp3", "wav", "ogg", "oga", "opus", "flac", "m4a", "aac", "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif"])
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
        for no in ["page.html", "logo.svg", "tool.exe", "notes.txt", "noextension", "a.mp4.exe"] {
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
    fn a_file_address_names_a_media_file_or_nothing() {
        assert!(media_path("https://example.com/a.mp4").is_none());
        assert!(media_path("file:///C:/Users/me/Videos/a.mp4").is_some());
        assert!(media_path("file:///C:/Users/me/Documents/a.html").is_none());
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
