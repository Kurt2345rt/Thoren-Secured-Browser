//! Opens an extension that came as a .zip or a .crx file (what the web stores give out), so it
//! does not have to be unzipped by hand first. Only plain and deflated entries are read, the
//! names are checked so nothing can be written outside the target folder, and the size is capped.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_FILES: usize = 5000;

fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

/// A .crx file is a small header and then a zip. Returns where the zip starts.
fn zip_start(data: &[u8]) -> Option<usize> {
    if data.starts_with(b"Cr24") {
        return match u32_at(data, 4)? {
            2 => Some(16 + u32_at(data, 8)? + u32_at(data, 12)?),
            3 => Some(12 + u32_at(data, 8)?),
            _ => None,
        };
    }
    Some(0)
}

/// A name inside the archive, made safe: relative, with no `..`. None for anything else.
fn safe_name(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty() && !name.contains('\\') && !name.contains(':')).then_some(out)
}

/// Unpacks `archive` into `to`. `left` is how many bytes may still be written.
pub fn unpack(archive: &Path, to: &Path, left: &mut u64) -> Result<(), String> {
    let all = std::fs::read(archive).map_err(|_| "The file could not be read.".to_string())?;
    if all.len() > 200 * 1024 * 1024 {
        return Err("That file is too big to be an extension.".into());
    }
    let data = &all[zip_start(&all).filter(|s| *s < all.len()).ok_or("That is not an extension file.")?..];
    // The end-of-directory record is in the last 64 KB.
    let tail = data.len().saturating_sub(66_000);
    let end = (tail..data.len().saturating_sub(21)).rev().find(|&i| data[i..].starts_with(&[0x50, 0x4b, 5, 6])).ok_or("That is not a zip file.")?;
    let count = u16_at(data, end + 10).ok_or("The zip file is damaged.")?;
    let mut at = u32_at(data, end + 16).ok_or("The zip file is damaged.")?;
    if count > MAX_FILES {
        return Err("That zip has too many files to be an extension.".into());
    }
    std::fs::create_dir_all(to).map_err(|_| "A folder could not be made.".to_string())?;
    for _ in 0..count {
        if data.get(at..at + 4) != Some(&[0x50, 0x4b, 1, 2]) {
            return Err("The zip file is damaged.".into());
        }
        let (method, packed, size) = (u16_at(data, at + 10).ok_or("The zip file is damaged.")?, u32_at(data, at + 20).ok_or("damaged")?, u32_at(data, at + 24).ok_or("damaged")?);
        let (name_len, extra_len, note_len) = (u16_at(data, at + 28).ok_or("damaged")?, u16_at(data, at + 30).ok_or("damaged")?, u16_at(data, at + 32).ok_or("damaged")?);
        let local = u32_at(data, at + 42).ok_or("damaged")?;
        let name = String::from_utf8_lossy(data.get(at + 46..at + 46 + name_len).ok_or("The zip file is damaged.")?).to_string();
        at += 46 + name_len + extra_len + note_len;
        if name.ends_with('/') {
            continue;
        }
        let Some(rel) = safe_name(&name) else { return Err("That zip has a file with an unsafe name, so it was not opened.".into()) };
        if data.get(local..local + 4) != Some(&[0x50, 0x4b, 3, 4]) {
            return Err("The zip file is damaged.".into());
        }
        let body = local + 30 + u16_at(data, local + 26).ok_or("damaged")? + u16_at(data, local + 28).ok_or("damaged")?;
        let packed = data.get(body..body + packed).ok_or("The zip file is damaged.")?;
        *left = left.checked_sub(size as u64).ok_or("That zip is too big to be an extension.")?;
        let mut out = Vec::with_capacity(size.min(1 << 24));
        match method {
            0 => out.extend_from_slice(packed),
            // The size is checked while reading, so a lying header cannot make it grow.
            8 => {
                flate2::read::DeflateDecoder::new(packed).take(size as u64 + 1).read_to_end(&mut out).map_err(|_| "The zip file is damaged.".to_string())?;
            }
            _ => return Err("That zip uses a packing this browser cannot open. Unzip it yourself and add the folder.".into()),
        }
        if out.len() != size {
            return Err("The zip file is damaged.".into());
        }
        let target = to.join(rel);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|_| "A folder could not be made.".to_string())?;
        }
        std::fs::write(target, out).map_err(|_| "A file could not be saved.".to_string())?;
    }
    Ok(())
}

/// The files inside a zip held in memory, to be looked at and never written. Capped, so a zip
/// built to swell cannot fill the memory; what cannot be read (a password, an odd packing) is skipped.
pub fn contents(data: &[u8]) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    let mut left: usize = 64 * 1024 * 1024;
    let tail = data.len().saturating_sub(66_000);
    let Some(end) = (tail..data.len().saturating_sub(21)).rev().find(|&i| data[i..].starts_with(&[0x50, 0x4b, 5, 6])) else { return found };
    let (Some(count), Some(mut at)) = (u16_at(data, end + 10), u32_at(data, end + 16)) else { return found };
    for _ in 0..count.min(MAX_FILES) {
        if data.get(at..at + 4) != Some(&[0x50, 0x4b, 1, 2]) {
            break;
        }
        let (Some(method), Some(packed), Some(name_len), Some(extra_len), Some(note_len), Some(local)) =
            (u16_at(data, at + 10), u32_at(data, at + 20), u16_at(data, at + 28), u16_at(data, at + 30), u16_at(data, at + 32), u32_at(data, at + 42))
        else {
            break;
        };
        at += 46 + name_len + extra_len + note_len;
        let (Some(a), Some(b)) = (u16_at(data, local + 26), u16_at(data, local + 28)) else { continue };
        let body = local + 30 + a + b;
        let Some(packed) = data.get(body..body.saturating_add(packed)) else { continue };
        let mut out = Vec::new();
        match method {
            0 if packed.len() <= left => out.extend_from_slice(packed),
            8 => {
                if flate2::read::DeflateDecoder::new(packed).take(left as u64).read_to_end(&mut out).is_err() {
                    continue;
                }
            }
            _ => continue,
        }
        left -= out.len();
        found.push(out);
    }
    found
}

/// A zip holding one file as it is, for tests.
#[cfg(test)]
pub fn stored(name: &str, body: &[u8]) -> Vec<u8> {
    tests::tiny_zip(name, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip with one stored file, made by hand.
    pub(super) fn tiny_zip(name: &str, body: &[u8]) -> Vec<u8> {
        let mut z = Vec::new();
        let crc = 0u32; // not checked here
        z.extend_from_slice(&[0x50, 0x4b, 3, 4, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend_from_slice(&crc.to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z.extend_from_slice(name.as_bytes());
        z.extend_from_slice(body);
        let dir = z.len();
        z.extend_from_slice(&[0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend_from_slice(&crc.to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0; 12]);
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(name.as_bytes());
        let size = z.len() - dir;
        z.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]);
        z.extend_from_slice(&(size as u32).to_le_bytes());
        z.extend_from_slice(&(dir as u32).to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z
    }

    #[test]
    fn a_zip_and_a_crx_are_opened_and_bad_names_refused() {
        let base = std::env::temp_dir().join(format!("thoren-zip-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let zip = tiny_zip("sub/manifest.json", b"{\"a\":1}");
        let file = base.join("e.zip");
        std::fs::write(&file, &zip).unwrap();
        let mut left = 1000;
        unpack(&file, &base.join("out1"), &mut left).unwrap();
        assert_eq!(std::fs::read(base.join("out1/sub/manifest.json")).unwrap(), b"{\"a\":1}");
        assert_eq!(left, 1000 - 7);
        // A version 3 .crx: magic, version, header length, header, then the zip.
        let mut crx = b"Cr24".to_vec();
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&5u32.to_le_bytes());
        crx.extend_from_slice(&[9; 5]);
        crx.extend_from_slice(&zip);
        let file = base.join("e.crx");
        std::fs::write(&file, crx).unwrap();
        unpack(&file, &base.join("out2"), &mut 1000).unwrap();
        assert!(base.join("out2/sub/manifest.json").is_file());
        for bad in ["../evil.js", "/abs.js", "a/../../b.js", "c:evil.js", "a\\b.js"] {
            std::fs::write(&file, tiny_zip(bad, b"x")).unwrap();
            assert!(unpack(&file, &base.join("out3"), &mut 1000).is_err(), "{bad}");
        }
        assert!(unpack(&file, &base.join("out4"), &mut 0).is_err());
        std::fs::write(&file, b"not a zip at all, just words").unwrap();
        assert!(unpack(&file, &base.join("out5"), &mut 1000).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}