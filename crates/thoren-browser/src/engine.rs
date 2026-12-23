//! The program that runs the free model (Ollama, MIT licence), fetched by Thoren itself the way it
//! fetches an update: one version, chosen here, and checked against its fingerprint before any of
//! it is run. It goes in Thoren's own folder, adds nothing to Windows and leaves with Thoren.
//! To hand out our own build of it, only the three lines below have to change.

use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const URL: &str = "https://github.com/ollama/ollama/releases/download/v0.40.22/ollama-windows-amd64.zip";
const SHA256: &str = "8c07d3b7cdc20d8d5a5e129b44f2001e1bd55a06623c448ddcfa91673103f0a8";
pub const SIZE: u64 = 1_770_695_005;

/// What is to be fetched.
pub struct Source {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

pub fn source() -> Source {
    // Development builds only: a small stand-in instead of the real thing.
    #[cfg(debug_assertions)]
    if let (Ok(url), Ok(sha256), Ok(size)) = (std::env::var("THOREN_ENGINE_URL"), std::env::var("THOREN_ENGINE_SHA"), std::env::var("THOREN_ENGINE_SIZE")) {
        return Source { url, sha256, size: size.parse().unwrap_or(0) };
    }
    Source { url: URL.into(), sha256: SHA256.into(), size: SIZE }
}

fn folder() -> PathBuf {
    crate::store::root_dir().join("engine")
}

/// What it is called on this PC.
pub const PROGRAM: &str = "thoren-engine.exe";

/// Ollama's licence asks that this goes with every copy of it.
const NOTICE: &str = "Thoren Engine is built on Ollama (https://github.com/ollama/ollama).\r\n\r\nMIT License\r\n\r\nCopyright (c) Ollama\r\n\r\nPermission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:\r\n\r\nThe above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.\r\n\r\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.\r\n";

/// The one Thoren fetched, if it has.
pub fn program() -> Option<PathBuf> {
    Some(folder().join(PROGRAM)).filter(|p| p.is_file())
}

/// Takes the engine Thoren fetched off this PC.
pub fn remove() -> Result<(), String> {
    remove_at(&folder())
}

fn remove_at(at: &Path) -> Result<(), String> {
    if !at.exists() {
        return Ok(());
    }
    let busy = |_| "Close the other Thoren windows first, then try again.".to_string();
    // The program first: while it runs it cannot go, and then nothing else is touched.
    let program = at.join(PROGRAM);
    if program.exists() {
        std::fs::remove_file(&program).map_err(busy)?;
    }
    std::fs::remove_dir_all(at).map_err(busy)?;
    let _ = std::fs::remove_file(at.with_extension("lock"));
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Got(u64, u64),
    Unpacking,
    /// Done, or why not.
    End(Option<String>),
}

pub fn fetch(source: &Source, stale: &dyn Fn() -> bool, send: &mut dyn FnMut(Step)) {
    fetch_into(source, &folder(), stale, send)
}

fn fetch_into(source: &Source, into: &Path, stale: &dyn Fn() -> bool, send: &mut dyn FnMut(Step)) {
    // Each profile runs by itself: only one of them may be fetching it.
    let _ = into.parent().map(std::fs::create_dir_all);
    let Ok(_only) = std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(into.with_extension("lock")) else {
        return send(Step::End(Some("Another Thoren window is already getting it.".into())));
    };
    let part = into.with_extension("part");
    let _ = std::fs::remove_dir_all(&part);
    let done = install(source, &part, into, stale, send);
    let _ = std::fs::remove_dir_all(&part);
    if !stale() {
        send(Step::End(done.err()));
    }
}

fn install(source: &Source, part: &Path, into: &Path, stale: &dyn Fn() -> bool, send: &mut dyn FnMut(Step)) -> Result<(), String> {
    let cannot = |e: std::io::Error| format!("It could not be saved. Is the disk full? ({e})");
    let files = part.join("files");
    std::fs::create_dir_all(&files).map_err(cannot)?;
    let zip = part.join("engine.zip");

    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).user_agent("ThorenBrowser").build();
    let response = agent.get(&source.url).call().map_err(|_| "The download could not be started. Check the internet connection.".to_string())?;
    let mut from = response.into_reader().take(source.size + 1);
    let mut file = std::fs::File::create(&zip).map_err(cannot)?;
    let (mut got, mut told, mut block) = (0u64, u64::MAX, vec![0u8; 256 * 1024]);
    loop {
        if stale() {
            return Ok(());
        }
        let n = from.read(&mut block).map_err(|_| "The download stopped early. Try again.".to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&block[..n]).map_err(cannot)?;
        got += n as u64;
        let hundredth = got.saturating_mul(100) / source.size.max(1);
        if hundredth != told {
            told = hundredth;
            send(Step::Got(got, source.size));
        }
    }
    drop(file);
    send(Step::Unpacking);
    if got != source.size || thoren_core::scanner::sha256(&zip).is_none_or(|h| !h.eq_ignore_ascii_case(&source.sha256)) {
        return Err("What arrived is not the file Thoren expected, so none of it was used.".into());
    }

    // Windows' own unpacker: the file is several gigabytes once unpacked.
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\tar.exe");
    let mut unpacking = Command::new(tar).arg("-xf").arg(&zip).arg("-C").arg(&files).creation_flags(0x0800_0000).spawn().map_err(|_| "Windows could not unpack it.".to_string())?;
    let unpacked = loop {
        if stale() {
            let _ = unpacking.kill();
            let _ = unpacking.wait();
            return Ok(());
        }
        match unpacking.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(_) => break false,
        }
    };
    // Ollama's own build names it ollama.exe; one of our own may already have our name.
    let ours = files.join(PROGRAM);
    if !ours.is_file() {
        let _ = std::fs::rename(files.join("ollama.exe"), &ours);
    }
    if !unpacked || !ours.is_file() {
        return Err("It could not be unpacked. Is the disk full?".into());
    }
    std::fs::write(files.join("NOTICE.txt"), NOTICE).map_err(cannot)?;
    let _ = std::fs::remove_dir_all(into);
    std::fs::rename(&files, into).map_err(cannot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Hands out the same file, `times` times.
    fn serve(bytes: Vec<u8>, times: usize) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/engine.zip", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming().take(times) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&bytes);
            }
        });
        url
    }

    #[test]
    fn only_the_expected_file_is_unpacked() {
        let dir = std::env::temp_dir().join(format!("thoren-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("inside")).unwrap();
        std::fs::write(dir.join("inside/ollama.exe"), "a stand-in").unwrap();
        let zip = dir.join("e.zip");
        let made = Command::new("C:\\Windows\\System32\\tar.exe").args(["-a", "-c", "-f"]).arg(&zip).arg("-C").arg(dir.join("inside")).arg("ollama.exe").status().unwrap();
        assert!(made.success());
        let bytes = std::fs::read(&zip).unwrap();
        let (size, sha256) = (bytes.len() as u64, thoren_core::scanner::sha256(&zip).unwrap());
        let url = serve(bytes, 3);
        let into = dir.join("engine");
        let run = |sha256: &str, size: u64| {
            let mut steps = Vec::new();
            fetch_into(&Source { url: url.clone(), sha256: sha256.into(), size }, &into, &|| false, &mut |s| steps.push(s));
            steps.pop().unwrap()
        };
        // another file, or one longer than it should be, is never unpacked
        assert!(matches!(run(&"0".repeat(64), size), Step::End(Some(_))) && !into.exists());
        assert!(matches!(run(&sha256, size - 1), Step::End(Some(_))) && !into.exists());
        assert_eq!(run(&sha256, size), Step::End(None));
        assert_eq!(std::fs::read_to_string(into.join(PROGRAM)).unwrap(), "a stand-in");
        assert!(into.join("NOTICE.txt").is_file() && !into.join("ollama.exe").exists());
        assert!(!into.with_extension("part").exists());
        assert!(remove_at(&into).is_ok() && !into.exists() && remove_at(&into).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
