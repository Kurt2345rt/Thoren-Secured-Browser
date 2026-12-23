//! The signing key is kept locked with a password: a copied key file is useless without it.
//!
//! PBKDF2-HMAC-SHA256 turns the password into keys (slowly, so guessing is slow), AES-256-CBC
//! hides the key, and an HMAC over the whole file notices a wrong password or any change.

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use zeroize::Zeroizing;

pub const HEADER: &str = "thoren-locked-key 1";
pub const ROUNDS: u32 = 600_000;

fn hmac(key: &[u8], parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in parts {
        mac.update(part);
    }
    mac
}

/// The first block of PBKDF2 (RFC 8018), which is all 32 bytes need.
fn pbkdf2(password: &[u8], salt: &[u8], rounds: u32) -> Zeroizing<[u8; 32]> {
    let mut last: [u8; 32] = hmac(password, &[salt, &1u32.to_be_bytes()]).finalize().into_bytes().into();
    let mut key = Zeroizing::new(last);
    for _ in 1..rounds {
        last = hmac(password, &[&last]).finalize().into_bytes().into();
        key.iter_mut().zip(last).for_each(|(k, l)| *k ^= l);
    }
    key
}

/// One key to hide with and another to check with, both from the password.
fn keys(password: &str, salt: &[u8], rounds: u32) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>) {
    let master = pbkdf2(password.as_bytes(), salt, rounds);
    let derive = |name: &[u8]| Zeroizing::new(<[u8; 32]>::from(hmac(master.as_slice(), &[name]).finalize().into_bytes()));
    (derive(b"hide"), derive(b"check"))
}

/// The text that is checked: everything in the file above the check itself.
fn body(rounds: u32, salt: &[u8], iv: &[u8], data: &[u8]) -> String {
    format!("{HEADER}\nrounds {rounds}\nsalt {}\niv {}\ndata {}\n", B64.encode(salt), B64.encode(iv), B64.encode(data))
}

pub fn lock(secret: &str, password: &str, rounds: u32) -> String {
    let (mut salt, mut iv) = ([0u8; 16], [0u8; 16]);
    rand::rngs::OsRng.fill_bytes(&mut salt);
    rand::rngs::OsRng.fill_bytes(&mut iv);
    let (hide, check) = keys(password, &salt, rounds);
    let data = cbc::Encryptor::<aes::Aes256>::new(hide.as_slice().into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(secret.as_bytes());
    let body = body(rounds, &salt, &iv, &data);
    let mac = hmac(check.as_slice(), &[body.as_bytes()]).finalize().into_bytes();
    format!("{body}check {}\n", B64.encode(mac))
}

/// The key inside, or an error for a wrong password or a damaged file.
pub fn unlock(file: &str, password: &str) -> Result<Zeroizing<String>> {
    let mut lines = file.lines();
    if lines.next() != Some(HEADER) {
        bail!("This is not a locked Thoren key.");
    }
    let mut field = |name: &str| -> Result<&str> { lines.next().and_then(|l| l.strip_prefix(name)).and_then(|l| l.strip_prefix(' ')).context("The key file is damaged.") };
    let rounds: u32 = field("rounds")?.parse().context("The key file is damaged.")?;
    let salt = B64.decode(field("salt")?)?;
    let iv: [u8; 16] = B64.decode(field("iv")?)?.try_into().ok().context("The key file is damaged.")?;
    let data = B64.decode(field("data")?)?;
    let mac = B64.decode(field("check")?)?;
    // A file made to take for ever is refused rather than tried.
    if rounds == 0 || rounds > 10_000_000 {
        bail!("The key file is damaged.");
    }
    let (hide, check) = keys(password, &salt, rounds);
    if hmac(check.as_slice(), &[body(rounds, &salt, &iv, &data).as_bytes()]).verify_slice(&mac).is_err() {
        bail!("Wrong password.");
    }
    let plain = cbc::Decryptor::<aes::Aes256>::new(hide.as_slice().into(), &iv.into()).decrypt_padded_vec_mut::<Pkcs7>(&data).ok().context("The key file is damaged.")?;
    Ok(Zeroizing::new(String::from_utf8(plain).context("The key file is damaged.")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_matches_the_published_answers() {
        let hex = |rounds| pbkdf2(b"password", b"salt", rounds).iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(1), "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
        assert_eq!(hex(2), "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43");
    }

    #[test]
    fn only_the_right_password_opens_an_unchanged_file() {
        let secret = "<RSAKeyValue><D>very secret</D></RSAKeyValue>";
        let file = lock(secret, "correct horse battery", 2);
        assert!(!file.contains("secret") && !file.contains("RSAKeyValue"));
        assert_eq!(unlock(&file, "correct horse battery").unwrap().as_str(), secret);
        assert!(unlock(&file, "correct horse batterY").is_err());
        // Any change is noticed, the round count included.
        assert!(unlock(&file.replace("rounds 2", "rounds 3"), "correct horse battery").is_err());
        let data = file.lines().find(|l| l.starts_with("data ")).unwrap();
        let other = format!("data {}{}", if &data[5..6] == "A" { "B" } else { "A" }, &data[6..]);
        assert!(unlock(&file.replace(data, &other), "correct horse battery").is_err());
        assert!(unlock(secret, "correct horse battery").is_err());
    }
}
