//! Google Cast: finding the TVs and speakers on the home network, and telling them what to play.
//!
//! They announce themselves with mDNS. Commands go over an encrypted connection to the device.
//! Casting is live (see `live`); a device that will not do that plays the stream in Google's
//! standard media player, which fetches it from this computer and runs a few seconds behind.
//! Devices sign their own certificates, so the connection is private but the device's identity is
//! not proven: casting is for a home network you trust.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::{json, Value};

use super::live;

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// It has a screen (a speaker does not).
    pub video: bool,
    pub at: SocketAddr,
    /// What it is doing, for example "Spotify". Empty when free.
    pub busy: String,
}

const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
/// Google's standard player.
const PLAYER: &str = "CC1AD845";
const ME: &str = "sender-thoren";
const HOME: &str = "receiver-0";

// ---------------------------------------------------------------------- finding

fn question() -> Vec<u8> {
    let mut q = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in ["_googlecast", "_tcp", "local"] {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    // A pointer record, answered to us rather than to everyone.
    q.extend_from_slice(&[0, 0, 12, 0x80, 1]);
    q
}

fn skip_name(p: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let n = *p.get(i)? as usize;
        if n == 0 {
            return Some(i + 1);
        }
        if n & 0xC0 == 0xC0 {
            return Some(i + 2);
        }
        i += 1 + n;
    }
}

fn word(p: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*p.get(i)?, *p.get(i + 1)?]) as usize)
}

/// Reads one answer: who it is and on which port it listens.
fn parse(p: &[u8], from: IpAddr) -> Option<Device> {
    let questions = word(p, 4)?;
    let records = word(p, 6)? + word(p, 8)? + word(p, 10)?;
    let mut i = 12;
    for _ in 0..questions {
        i = skip_name(p, i)? + 4;
    }
    let (mut id, mut name, mut abilities, mut port) = (String::new(), String::new(), None, 8009u16);
    for _ in 0..records {
        i = skip_name(p, i)?;
        let (kind, length) = (word(p, i)?, word(p, i + 8)?);
        let data = p.get(i + 10..i + 10 + length)?;
        i += 10 + length;
        if kind == 33 {
            port = word(data, 4)? as u16;
        } else if kind == 16 {
            let mut j = 0;
            while let Some(&n) = data.get(j) {
                let text = String::from_utf8_lossy(data.get(j + 1..j + 1 + n as usize)?).into_owned();
                j += 1 + n as usize;
                match text.split_once('=') {
                    Some(("id", v)) => id = v.to_string(),
                    Some(("fn", v)) => name = v.chars().filter(|c| !c.is_control()).take(60).collect(),
                    Some(("ca", v)) => abilities = v.parse::<u64>().ok(),
                    _ => {}
                }
            }
        }
    }
    if name.is_empty() {
        return None;
    }
    if id.is_empty() {
        id = from.to_string();
    }
    Some(Device { id, name, video: abilities.is_none_or(|a| a & 1 != 0), at: SocketAddr::new(from, port), busy: String::new() })
}

/// Asks the network who can play. Takes about two seconds.
pub fn find(own: Ipv4Addr) -> Vec<Device> {
    let mut found: Vec<Device> = Vec::new();
    let Ok(socket) = UdpSocket::bind((own, 0)) else { return found };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(200)));
    let started = Instant::now();
    let mut asked = 0;
    let mut packet = [0u8; 4096];
    while started.elapsed() < Duration::from_millis(2200) {
        if asked < 3 && started.elapsed() >= Duration::from_millis(600 * asked) {
            let _ = socket.send_to(&question(), (Ipv4Addr::new(224, 0, 0, 251), 5353));
            asked += 1;
        }
        let Ok((length, from)) = socket.recv_from(&mut packet) else { continue };
        if let Some(d) = parse(&packet[..length], from.ip()) {
            if super::local(from.ip()) && !found.iter().any(|f| f.id == d.id) {
                found.push(d);
            }
        }
    }
    found.sort_by_key(|d| (!d.video, d.name.to_lowercase()));
    found
}

// ---------------------------------------------------------------------- the messages

fn varint(out: &mut Vec<u8>, mut n: usize) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7F) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

/// One message: its length, then Google's CastMessage.
fn encode(to: &str, space: &str, payload: &str) -> Vec<u8> {
    let mut m = vec![0x08, 0x00];
    for (tag, text) in [(0x12, ME), (0x1A, to), (0x22, space)] {
        m.push(tag);
        varint(&mut m, text.len());
        m.extend_from_slice(text.as_bytes());
    }
    m.extend_from_slice(&[0x28, 0x00, 0x32]);
    varint(&mut m, payload.len());
    m.extend_from_slice(payload.as_bytes());
    let mut out = (m.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&m);
    out
}

fn read_varint(m: &[u8], i: &mut usize) -> Option<usize> {
    let (mut n, mut shift) = (0usize, 0);
    loop {
        let b = *m.get(*i)?;
        *i += 1;
        n |= usize::from(b & 0x7F) << shift;
        if b < 0x80 {
            return Some(n);
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
}

/// (namespace, payload) of a message without its length.
fn decode(m: &[u8]) -> Option<(String, Value)> {
    let (mut i, mut space, mut payload) = (0, String::new(), Value::Null);
    while i < m.len() {
        let key = read_varint(m, &mut i)?;
        if key & 7 == 0 {
            read_varint(m, &mut i)?;
            continue;
        }
        if key & 7 != 2 {
            return None;
        }
        let n = read_varint(m, &mut i)?;
        let data = m.get(i..i.checked_add(n)?)?;
        i += n;
        match key >> 3 {
            4 => space = String::from_utf8_lossy(data).into_owned(),
            6 => payload = serde_json::from_slice(data).unwrap_or(Value::Null),
            _ => {}
        }
    }
    Some((space, payload))
}

#[derive(Debug)]
struct SelfSigned(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for SelfSigned {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

struct Link {
    tls: StreamOwned<ClientConnection, TcpStream>,
    buffer: Vec<u8>,
}

impl Link {
    fn open(at: SocketAddr) -> io::Result<Link> {
        // The same encryption library the rest of the browser already uses.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(SelfSigned(provider)))
            .with_no_client_auth();
        let session = ClientConnection::new(Arc::new(config), ServerName::IpAddress(at.ip().into())).map_err(io::Error::other)?;
        let socket = TcpStream::connect_timeout(&at, Duration::from_secs(3))?;
        socket.set_read_timeout(Some(Duration::from_millis(300)))?;
        socket.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut link = Link { tls: StreamOwned::new(session, socket), buffer: Vec::new() };
        link.send(HOME, CONNECTION, &json!({"type": "CONNECT"}))?;
        Ok(link)
    }

    fn send(&mut self, to: &str, space: &str, payload: &Value) -> io::Result<()> {
        self.tls.write_all(&encode(to, space, &payload.to_string()))?;
        self.tls.flush()
    }

    /// The next message, or None if none arrived just now. The device's pings are answered here.
    fn receive(&mut self) -> io::Result<Option<(String, Value)>> {
        loop {
            if let Some(head) = self.buffer.get(..4) {
                let length = u32::from_be_bytes(head.try_into().unwrap()) as usize;
                if length > 1 << 20 {
                    return Err(io::Error::other("message too long"));
                }
                if self.buffer.len() >= 4 + length {
                    let message: Vec<u8> = self.buffer.drain(..4 + length).skip(4).collect();
                    match decode(&message) {
                        Some((space, payload)) if space == HEARTBEAT => {
                            if payload["type"] == "PING" {
                                self.send(HOME, HEARTBEAT, &json!({"type": "PONG"}))?;
                            }
                            continue;
                        }
                        other => return Ok(other),
                    }
                }
            }
            let mut part = [0u8; 4096];
            match self.tls.read(&mut part) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.buffer.extend_from_slice(&part[..n]),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }
}

/// The app a status report says is running: (app id, name, session, address for messages).
fn running(status: &Value) -> Option<(&str, &str, &str, &str)> {
    let app = status["status"]["applications"].get(0)?;
    if app["isIdleScreen"] == true {
        return None;
    }
    let text = |k: &str| app[k].as_str().unwrap_or("");
    Some((text("appId"), text("displayName"), text("sessionId"), text("transportId")))
}

/// What the device is doing now. Changes nothing on it.
pub fn busy_with(at: SocketAddr) -> io::Result<String> {
    let mut link = Link::open(at)?;
    link.send(HOME, RECEIVER, &json!({"type": "GET_STATUS", "requestId": 1}))?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(3) {
        if let Some((space, m)) = link.receive()? {
            if space == RECEIVER && m["type"] == "RECEIVER_STATUS" {
                return Ok(running(&m).map(|(_, name, _, _)| name.chars().take(40).collect()).unwrap_or_default());
            }
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

/// Mirrors live until `stop` is set or the device moves on. `join` is handed the sender once the
/// device is ready for frames. None: it would not do it live, so the other way should be tried.
///
/// Wi-Fi and speakers hiccup, so a failed start is tried again, and a lost connection is made
/// again, a few times before giving up.
pub fn mirror(at: SocketAddr, screen: bool, picture: bool, stop: &AtomicBool, join: &dyn Fn(Arc<live::Mirror>), report: &dyn Fn(&str)) -> Option<&'static str> {
    let (mut failed, mut played_before) = (0usize, false);
    loop {
        // Fresh keys for every connection.
        let offer = live::Offer::new(picture)?;
        let apps = offer.apps(screen);
        let mut sender: Option<Arc<live::Mirror>> = None;
        let mut playing = false;
        let ended = mirroring(at, apps[failed % apps.len()], &offer, stop, join, report, &mut sender, &mut playing);
        if let Some(m) = sender {
            m.stop();
        }
        let lost = match ended {
            Ok(Some(why)) => return Some(why),
            Ok(None) => false,
            Err(_) => playing || played_before,
        };
        if playing {
            (failed, played_before) = (0, true);
        } else {
            failed += 1;
        }
        if stop.load(Ordering::Relaxed) {
            return Some("");
        }
        // Each player twice before giving up on the live way.
        if failed >= apps.len() * 2 {
            return (lost || played_before).then_some("Lost the device");
        }
        report("connecting");
        std::thread::sleep(Duration::from_millis(800));
    }
}

fn mirroring(at: SocketAddr, app_id: &str, offer: &live::Offer, stop: &AtomicBool, join: &dyn Fn(Arc<live::Mirror>), report: &dyn Fn(&str), sender: &mut Option<Arc<live::Mirror>>, playing: &mut bool) -> io::Result<Option<&'static str>> {
    let mut link = Link::open(at)?;
    link.send(HOME, RECEIVER, &json!({"type": "LAUNCH", "appId": app_id, "requestId": 1}))?;
    let mut session = String::new();
    let (mut transport, mut offered) = (String::new(), Instant::now());
    let (started, mut pinged, mut sending) = (Instant::now(), Instant::now(), Instant::now());
    let give_up = |link: &mut Link, session: &str| -> io::Result<Option<&'static str>> {
        if !session.is_empty() {
            link.send(HOME, RECEIVER, &json!({"type": "STOP", "sessionId": session, "requestId": 9}))?;
        }
        Ok(None)
    };
    loop {
        if stop.load(Ordering::Relaxed) {
            give_up(&mut link, &session)?;
            return Ok(Some(""));
        }
        if pinged.elapsed() > Duration::from_secs(5) {
            link.send(HOME, HEARTBEAT, &json!({"type": "PING"}))?;
            pinged = Instant::now();
        }
        match sender {
            Some(m) if !*playing && m.heard() => {
                *playing = true;
                report("playing");
            }
            // Frames are going out and nothing comes back: the network does not carry them.
            Some(_) if !*playing && sending.elapsed() > Duration::from_secs(8) => return give_up(&mut link, &session),
            None if started.elapsed() > Duration::from_secs(12) => return give_up(&mut link, &session),
            // A player that has only just opened can miss the first offer: it is made again.
            None if !transport.is_empty() && offered.elapsed() > Duration::from_secs(3) => {
                link.send(&transport, live::NAMESPACE, &offer.message())?;
                offered = Instant::now();
            }
            _ => {}
        }
        let Some((space, m)) = link.receive()? else { continue };
        match (space.as_str(), m["type"].as_str().unwrap_or("")) {
            (RECEIVER, "LAUNCH_ERROR") => return Ok(None),
            (RECEIVER, "RECEIVER_STATUS") => match running(&m) {
                Some((app, _, s, t)) if app == app_id && session.is_empty() => {
                    session = s.to_string();
                    transport = t.to_string();
                    link.send(&transport, CONNECTION, &json!({"type": "CONNECT"}))?;
                    link.send(&transport, live::NAMESPACE, &offer.message())?;
                    offered = Instant::now();
                }
                Some((_, _, s, _)) if !session.is_empty() && s != session => return Ok(Some("Something else started on it")),
                None if *playing => return Ok(Some("Stopped on the device")),
                _ => {}
            },
            (live::NAMESPACE, "ANSWER") if sender.is_none() => {
                if m["result"] != "ok" {
                    return give_up(&mut link, &session);
                }
                let mirror = live::Mirror::start(at.ip(), offer, &m["answer"])?;
                join(mirror.clone());
                *sender = Some(mirror);
                sending = Instant::now();
            }
            (CONNECTION, "CLOSE") if *playing => return Ok(Some("Stopped on the device")),
            _ => {}
        }
    }
}

/// What the device can fetch and play by itself: no recording here, so no delay (as when a
/// video's own Cast button is used).
pub enum Own {
    YouTube { video: String, at: f64 },
    File { url: String, kind: &'static str, at: f64 },
}

/// YouTube's player on Cast devices, and how it is told which screen it is.
const YOUTUBE: &str = "233637DE";
const MDX: &str = "urn:x-cast:com.google.youtube.mdx";

/// Has the device play it until `stop` is set or the device moves on. None: it did not start,
/// so mirroring should be used instead.
pub fn own(at: SocketAddr, what: &Own, stop: &AtomicBool, report: &dyn Fn(&str)) -> Option<&'static str> {
    let mut playing = false;
    match owning(at, what, stop, report, &mut playing) {
        Ok(why) => why,
        Err(_) if playing => Some("Lost the device"),
        Err(_) => None,
    }
}

fn owning(at: SocketAddr, what: &Own, stop: &AtomicBool, report: &dyn Fn(&str), playing: &mut bool) -> io::Result<Option<&'static str>> {
    let app = match what {
        Own::YouTube { .. } => YOUTUBE,
        Own::File { .. } => PLAYER,
    };
    let mut link = Link::open(at)?;
    link.send(HOME, RECEIVER, &json!({"type": "LAUNCH", "appId": app, "requestId": 1}))?;
    let (mut session, mut told) = (String::new(), false);
    let (started, mut pinged) = (Instant::now(), Instant::now());
    loop {
        if stop.load(Ordering::Relaxed) {
            if !session.is_empty() {
                link.send(HOME, RECEIVER, &json!({"type": "STOP", "sessionId": session, "requestId": 9}))?;
            }
            return Ok(Some(""));
        }
        if pinged.elapsed() > Duration::from_secs(5) {
            link.send(HOME, HEARTBEAT, &json!({"type": "PING"}))?;
            pinged = Instant::now();
        }
        if !*playing && started.elapsed() > Duration::from_secs(15) {
            if !session.is_empty() {
                link.send(HOME, RECEIVER, &json!({"type": "STOP", "sessionId": session, "requestId": 9}))?;
            }
            return Ok(None);
        }
        let Some((space, m)) = link.receive()? else { continue };
        match (space.as_str(), m["type"].as_str().unwrap_or("")) {
            (RECEIVER, "LAUNCH_ERROR") => return Ok(None),
            (RECEIVER, "RECEIVER_STATUS") => match running(&m) {
                Some((id, _, s, t)) if id == app && session.is_empty() => {
                    session = s.to_string();
                    let transport = t.to_string();
                    link.send(&transport, CONNECTION, &json!({"type": "CONNECT"}))?;
                    match what {
                        Own::YouTube { .. } => link.send(&transport, MDX, &json!({"type": "getMdxSessionStatus"}))?,
                        Own::File { url, kind, at } => link.send(&transport, MEDIA, &json!({
                            "type": "LOAD", "requestId": 2, "sessionId": session, "autoplay": true, "currentTime": at,
                            "media": {"contentId": url, "contentType": kind, "streamType": "BUFFERED", "metadata": {"metadataType": 0, "title": "Thoren Browser"}},
                        }))?,
                    }
                }
                Some((_, _, s, _)) if !session.is_empty() && s != session => return Ok(Some("Something else started on it")),
                None if *playing => return Ok(Some("Stopped on the device")),
                _ => {}
            },
            (MDX, "mdxSessionStatus") if !told => {
                told = true;
                let Own::YouTube { video, at } = what else { continue };
                let screen = m["data"]["screenId"].as_str().unwrap_or("");
                if screen.is_empty() || !lounge(screen, video, *at) {
                    link.send(HOME, RECEIVER, &json!({"type": "STOP", "sessionId": session, "requestId": 9}))?;
                    return Ok(None);
                }
                *playing = true;
                report("direct");
            }
            (MEDIA, "LOAD_FAILED" | "LOAD_CANCELLED" | "INVALID_REQUEST") if !*playing => return Ok(None),
            (MEDIA, "MEDIA_STATUS") => {
                let state = &m["status"][0];
                if state["playerState"] == "PLAYING" && !*playing {
                    *playing = true;
                    report("direct");
                } else if state["playerState"] == "IDLE" && state["idleReason"] == "ERROR" {
                    return Ok(playing.then_some("The device could not play it"));
                }
            }
            (CONNECTION, "CLOSE") if *playing => return Ok(Some("Stopped on the device")),
            _ => {}
        }
    }
}

/// Tells the YouTube player on the TV which video to play, the way YouTube's own remote does.
/// Only the video's number, the place in it and the TV's screen number are sent to YouTube.
fn lounge(screen: &str, video: &str, at: f64) -> bool {
    const API: &str = "https://www.youtube.com/api/lounge";
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).https_only(true).build();
    let post = |url: &str| agent.post(url).set("Origin", "https://www.youtube.com");
    let run = || -> Option<()> {
        let answer = post(&format!("{API}/pairing/get_lounge_token_batch")).send_form(&[("screen_ids", screen)]).ok()?.into_string().ok()?;
        let token = serde_json::from_str::<Value>(&answer).ok()?["screens"][0]["loungeToken"].as_str()?.to_string();
        let answer = post(&format!("{API}/bc/bind?RID=1&VER=8&CVER=1"))
            .set("X-YouTube-LoungeId-Token", &token)
            .send_form(&[("device", "REMOTE_CONTROL"), ("id", "thorenbrowserthorenbrowser"), ("name", "Thoren Browser"), ("mdx-version", "3"), ("pairing_type", "cast"), ("app", "android-phone-13.14.55")])
            .ok()?
            .into_string()
            .ok()?;
        let after = |mark: &str| Some(answer.split_once(mark)?.1.split_once('"')?.0.to_string());
        let (sid, session) = (after("[\"c\",\"")?, after("[\"S\",\"")?);
        post(&format!("{API}/bc/bind?RID=2&VER=8&CVER=1"))
            .query("SID", &sid)
            .query("gsessionid", &session)
            .set("X-YouTube-LoungeId-Token", &token)
            .send_form(&[("count", "1"), ("req0__sc", "setPlaylist"), ("req0_videoId", video), ("req0_currentTime", &format!("{}", at as u64)), ("req0_currentIndex", "-1"), ("req0_listId", "")])
            .ok()?;
        Some(())
    };
    run().is_some()
}

/// Plays a stream on the device until `stop` is set or the device moves on to something else.
/// `report` is told "playing" once it plays. Returns why it ended, empty when asked to stop.
pub fn play(at: SocketAddr, url: &str, kind: &str, stop: &AtomicBool, report: &dyn Fn(&str)) -> &'static str {
    match session(at, url, kind, stop, report) {
        Ok(why) => why,
        Err(_) => "Lost the device",
    }
}

fn session(at: SocketAddr, url: &str, kind: &str, stop: &AtomicBool, report: &dyn Fn(&str)) -> io::Result<&'static str> {
    let mut link = Link::open(at)?;
    link.send(HOME, RECEIVER, &json!({"type": "LAUNCH", "appId": PLAYER, "requestId": 1}))?;
    let mut session = String::new();
    let (started, mut pinged, mut playing) = (Instant::now(), Instant::now(), false);
    loop {
        if stop.load(Ordering::Relaxed) {
            if !session.is_empty() {
                link.send(HOME, RECEIVER, &json!({"type": "STOP", "sessionId": session, "requestId": 9}))?;
            }
            return Ok("");
        }
        if pinged.elapsed() > Duration::from_secs(5) {
            link.send(HOME, HEARTBEAT, &json!({"type": "PING"}))?;
            pinged = Instant::now();
        }
        if !playing && started.elapsed() > Duration::from_secs(30) {
            return Ok("It did not start. Check that Windows allows Thoren on this network");
        }
        let Some((space, m)) = link.receive()? else { continue };
        match (space.as_str(), m["type"].as_str().unwrap_or("")) {
            (RECEIVER, "LAUNCH_ERROR") => return Ok("The device could not open its player"),
            (RECEIVER, "RECEIVER_STATUS") => match running(&m) {
                Some((app, _, s, t)) if app == PLAYER && session.is_empty() => {
                    session = s.to_string();
                    let transport = t.to_string();
                    link.send(&transport, CONNECTION, &json!({"type": "CONNECT"}))?;
                    link.send(&transport, MEDIA, &json!({
                        "type": "LOAD", "requestId": 2, "sessionId": session, "autoplay": true,
                        "media": {"contentId": url, "contentType": kind, "streamType": "LIVE", "metadata": {"metadataType": 0, "title": "Thoren Browser"}},
                    }))?;
                }
                Some((_, _, s, _)) if !session.is_empty() && s != session => return Ok("Something else started on it"),
                None if playing => return Ok("Stopped on the device"),
                _ => {}
            },
            (MEDIA, "LOAD_FAILED" | "LOAD_CANCELLED" | "INVALID_REQUEST") => return Ok("The device could not play it"),
            (MEDIA, "MEDIA_STATUS") => {
                let state = &m["status"][0];
                if state["playerState"] == "PLAYING" && !playing {
                    playing = true;
                    report("playing");
                } else if state["playerState"] == "IDLE" && state["idleReason"] == "ERROR" {
                    return Ok("The device could not play it");
                }
            }
            (CONNECTION, "CLOSE") if playing => return Ok("Stopped on the device"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_go_there_and_back() {
        let long = "x".repeat(400);
        let m = encode("receiver-0", RECEIVER, &json!({"type": "LAUNCH", "note": long}).to_string());
        assert_eq!(u32::from_be_bytes(m[..4].try_into().unwrap()) as usize, m.len() - 4);
        let (space, payload) = decode(&m[4..]).unwrap();
        assert_eq!(space, RECEIVER);
        assert_eq!(payload["type"], "LAUNCH");
        assert_eq!(decode(&[0x32, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F]), None);
    }

    #[test]
    fn an_announcement_is_read() {
        let mut p = vec![0, 0, 0x84, 0, 0, 0, 0, 2, 0, 0, 0, 0];
        let mut txt = Vec::new();
        for s in ["id=abc", "fn=Bedroom speaker", "ca=198660"] {
            txt.push(s.len() as u8);
            txt.extend_from_slice(s.as_bytes());
        }
        for (kind, data) in [(16u16, txt), (33, vec![0, 0, 0, 0, 0x1F, 0x49, 0])] {
            p.extend_from_slice(&[1, b'a', 0]);
            p.extend_from_slice(&kind.to_be_bytes());
            p.extend_from_slice(&[0, 1, 0, 0, 0, 120]);
            p.extend_from_slice(&(data.len() as u16).to_be_bytes());
            p.extend_from_slice(&data);
        }
        let d = parse(&p, "192.168.1.9".parse().unwrap()).unwrap();
        assert_eq!((d.name.as_str(), d.video, d.at.port()), ("Bedroom speaker", false, 8009));
        assert_eq!(parse(&p[..20], "192.168.1.9".parse().unwrap()), None);
    }

    /// Looks at the real network and asks what each device is doing; nothing is played.
    /// cargo test -p thoren-browser what_is_on_this_network -- --ignored --nocapture
    #[test]
    #[ignore]
    fn what_is_on_this_network() {
        let IpAddr::V4(own) = super::super::own_address().unwrap() else { panic!("no IPv4") };
        for d in find(own) {
            println!("{} video={} busy={:?}", d.name, d.video, busy_with(d.at).map_err(|e| e.to_string()));
        }
    }
}
