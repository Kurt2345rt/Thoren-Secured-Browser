//! FeedTool: creates the update signing key pair and signs signature feeds.
//!
//!   FeedTool keygen <folder>          writes private.key (locked with your password, keep it to
//!                                     yourself) and public.xml (build into Thoren)
//!   FeedTool sign <private.key> <feed> [version]
//!                                     optionally stamps "#version N" and writes <feed>.sig
//!   FeedTool verify <public.xml> <feed>
//!   FeedTool release <private.key> <ThorenBrowserSetup.exe> <version>
//!                                     writes update.txt and update.txt.sig, to upload with the installer
//!
//! Keys use the .NET RSAKeyValue XML layout, so keys made by the 4.x C# FeedTool keep working.

mod ask;
mod lock;

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rsa::traits::{PrivateKeyParts, PublicKeyParts};
use rsa::{BigUint, Pkcs1v15Sign, RsaPrivateKey, RsaPublicKey};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Long enough that guessing a stolen key's password is hopeless in practice.
const SHORTEST: usize = 10;

type Ask<'a> = dyn FnMut(&str) -> Result<Option<Zeroizing<String>>> + 'a;

fn field(xml: &str, tag: &str) -> Result<BigUint> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let s = xml.find(&open).with_context(|| format!("{tag} missing"))? + open.len();
    let e = xml[s..].find(&close).with_context(|| format!("{tag} not closed"))? + s;
    Ok(BigUint::from_bytes_be(&B64.decode(xml[s..e].trim())?))
}

fn b64(n: &BigUint) -> String {
    B64.encode(n.to_bytes_be())
}

fn private_xml(k: &RsaPrivateKey) -> String {
    let p = &k.primes()[0];
    let q = &k.primes()[1];
    let one = BigUint::from(1u8);
    let dp = k.d() % (p - &one);
    let dq = k.d() % (q - &one);
    let qinv = k.crt_coefficient().unwrap_or_default();
    format!(
        "<RSAKeyValue><Modulus>{}</Modulus><Exponent>{}</Exponent><P>{}</P><Q>{}</Q><DP>{}</DP><DQ>{}</DQ><InverseQ>{}</InverseQ><D>{}</D></RSAKeyValue>",
        b64(k.n()), b64(k.e()), b64(p), b64(q), b64(&dp), b64(&dq), b64(&qinv), b64(k.d())
    )
}

fn public_xml(k: &RsaPublicKey) -> String {
    format!("<RSAKeyValue><Modulus>{}</Modulus><Exponent>{}</Exponent></RSAKeyValue>", b64(k.n()), b64(k.e()))
}

/// A new password, typed twice.
fn new_password(ask: &mut Ask) -> Result<Zeroizing<String>> {
    let mut why = String::new();
    for _ in 0..3 {
        let Some(first) = ask(&format!("{why}Choose a password for your update key ({SHORTEST} characters or more). Nobody can get it back if you forget it."))? else {
            bail!("Cancelled. No key was made.");
        };
        if first.chars().count() < SHORTEST {
            why = "That was too short. ".into();
            continue;
        }
        let Some(again) = ask("Type the same password again.")? else { bail!("Cancelled. No key was made.") };
        if *again == *first {
            return Ok(first);
        }
        why = "The two did not match. ".into();
    }
    bail!("No key was made. Run the command again when you are ready.")
}

/// The key text of a locked file, asking for its password. An old unlocked key is read as it is.
fn open_key(file: &str, ask: &mut Ask) -> Result<Zeroizing<String>> {
    if !file.starts_with(lock::HEADER) {
        return Ok(Zeroizing::new(file.to_string()));
    }
    let mut why = "";
    for _ in 0..3 {
        let Some(password) = ask(&format!("{why}Type the password of your update key."))? else { bail!("Cancelled. Nothing was signed.") };
        match lock::unlock(file, &password) {
            Ok(key) => return Ok(key),
            Err(e) if e.to_string() == "Wrong password." => why = "That password was wrong. ",
            Err(e) => return Err(e),
        }
    }
    bail!("Wrong password three times. Nothing was signed.")
}

fn load_private(path: &Path, ask: &mut Ask) -> Result<RsaPrivateKey> {
    let x = open_key(&std::fs::read_to_string(path)?, ask)?;
    let k = RsaPrivateKey::from_components(field(&x, "Modulus")?, field(&x, "Exponent")?, field(&x, "D")?, vec![field(&x, "P")?, field(&x, "Q")?])?;
    k.validate()?;
    Ok(k)
}

/// Makes `private.key` (locked) and `public.xml` in `dir`, and never replaces a key.
fn make_key(dir: &Path, bits: usize, rounds: u32, ask: &mut Ask) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let private = dir.join("private.key");
    for old in [&private, &dir.join("private.xml")] {
        if old.exists() {
            bail!("{} already exists. Move it away first; replacing the key breaks updates for installed copies.", old.display());
        }
    }
    let password = new_password(ask)?;
    println!("Generating a {bits}-bit RSA key...");
    let k = RsaPrivateKey::new(&mut rand::rngs::OsRng, bits)?;
    std::fs::write(&private, lock::lock(&Zeroizing::new(private_xml(&k)), &password, rounds))?;
    std::fs::write(dir.join("public.xml"), public_xml(&k.to_public_key()))?;
    println!("Wrote {} (locked with your password; keep it to yourself and never commit it)", private.display());
    println!("Wrote {}", dir.join("public.xml").display());
    println!("public.xml is safe to share; it goes into the program that should trust this key, which is then rebuilt.");
    Ok(())
}

fn load_public(path: &Path) -> Result<RsaPublicKey> {
    let x = std::fs::read_to_string(path)?;
    Ok(RsaPublicKey::new(field(&x, "Modulus")?, field(&x, "Exponent")?)?)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("keygen") => {
            let dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("."));
            make_key(&dir, 3072, lock::ROUNDS, &mut ask::password)?;
        }
        Some("sign") if args.len() >= 3 => {
            let k = load_private(Path::new(&args[1]), &mut ask::password)?;
            let feed_path = PathBuf::from(&args[2]);
            let mut feed = std::fs::read_to_string(&feed_path)?;
            if let Some(v) = args.get(3) {
                let v: i64 = v.parse().context("version must be a number")?;
                let body: Vec<&str> = feed.lines().filter(|l| !l.starts_with("#version ")).collect();
                feed = format!("#version {v}\n{}\n", body.join("\n"));
                std::fs::write(&feed_path, &feed)?;
            }
            if !feed.lines().find(|l| !l.trim().is_empty()).unwrap_or("").starts_with("#version ") {
                bail!("The feed must start with a '#version N' line. Pass the version as the third argument.");
            }
            let sig = k.sign(Pkcs1v15Sign::new::<Sha256>(), &Sha256::digest(feed.as_bytes()))?;
            let sig_path = PathBuf::from(format!("{}.sig", feed_path.display()));
            std::fs::write(&sig_path, sig)?;
            println!("Signed. Upload {} and {} together.", feed_path.display(), sig_path.display());
        }
        Some("release") if args.len() >= 4 => {
            let k = load_private(Path::new(&args[1]), &mut ask::password)?;
            let installer = PathBuf::from(&args[2]);
            let version = args[3].as_str();
            if !(3..=4).contains(&version.split('.').count()) || !version.split('.').all(|p| p.parse::<u32>().is_ok()) {
                bail!("The version must look like 1.8.0 (or 1.8.0.1 for a patch).");
            }
            let manifest = thoren_core::updater::release_manifest(version, &std::fs::read(&installer)?);
            let sig = k.sign(Pkcs1v15Sign::new::<Sha256>(), &Sha256::digest(manifest.as_bytes()))?;
            std::fs::write(installer.with_file_name("update.txt"), &manifest)?;
            std::fs::write(installer.with_file_name("update.txt.sig"), sig)?;
            println!("Signed version {version}. Upload the installer, update.txt and update.txt.sig together.");
        }
        Some("verify") if args.len() >= 3 => {
            let k = load_public(Path::new(&args[1]))?;
            let feed = std::fs::read(&args[2])?;
            let sig = std::fs::read(format!("{}.sig", args[2]))?;
            match k.verify(Pkcs1v15Sign::new::<Sha256>(), &Sha256::digest(&feed), &sig) {
                Ok(()) => println!("Signature OK."),
                Err(_) => bail!("Signature INVALID."),
            }
        }
        _ => {
            println!("FeedTool {}\n", env!("CARGO_PKG_VERSION"));
            println!("  FeedTool keygen <folder>");
            println!("  FeedTool sign <private.key> <feed.txt> [version]");
            println!("  FeedTool verify <public.xml> <feed.txt>");
            println!("  FeedTool release <private.key> <ThorenBrowserSetup.exe> <version>");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_is_locked_and_opens_with_its_password() {
        let dir = std::env::temp_dir().join(format!("thoren-key-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let typed = |answers: &'static [&'static str]| {
            let mut left = answers.iter();
            move |_: &str| Ok(left.next().map(|a| Zeroizing::new(a.to_string())))
        };
        // Too short, then not matching, then good.
        make_key(&dir, 1024, 2, &mut typed(&["short", "long enough one", "something else", "long enough one", "long enough one"])).unwrap();
        let file = std::fs::read_to_string(dir.join("private.key")).unwrap();
        assert!(file.starts_with(lock::HEADER) && !file.contains("RSAKeyValue"));
        assert!(!dir.join("private.xml").exists());
        assert!(load_private(&dir.join("private.key"), &mut typed(&["wrong password!", "long enough one"])).is_ok());
        assert!(load_private(&dir.join("private.key"), &mut typed(&["a", "b", "c", "long enough one"])).is_err());
        assert!(load_private(&dir.join("private.key"), &mut typed(&[])).is_err());
        // A second run must not replace the key.
        assert!(make_key(&dir, 1024, 2, &mut typed(&["long enough one", "long enough one"])).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
