//! Live casting, the way Chrome mirrors to a TV ("Cast Streaming"): each moment of picture and
//! sound is sent to the device as soon as it is recorded, and shows there a fraction of a second
//! later. Pieces that get lost on the way are asked for and sent again.
//!
//! The layout of the messages follows Google's open source "Open Screen" library. Everything sent
//! is encrypted with keys made for this one cast and given to the device over its secure link.

use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes128;
use serde_json::{json, Value};

pub const NAMESPACE: &str = "urn:x-cast:com.google.cast.webrtc";
/// Google's mirroring players: with a picture, and for sound alone.
const PICTURE_APP: &str = "0F5096E8";
const SOUND_APP: &str = "85CDB22F";
/// How far behind the device plays, so that a lost piece can still be sent again. A shorter delay
/// reacts sooner but has less time to mend a lost piece; the setting "Cast delay" chooses.
static DELAY_MS: AtomicU16 = AtomicU16::new(150);

pub fn set_delay(choice: &str) {
    DELAY_MS.store(delay_for(choice), Ordering::Relaxed);
}

fn delay_for(choice: &str) -> u16 {
    match choice {
        "lowest" => 50,
        "fast" => 90,
        "smooth" => 300,
        _ => 150,
    }
}
/// What fits in one network packet beside the headers.
const MOST_PAYLOAD: usize = 1472 - 23;
/// Frames kept in case the device asks for them again.
const KEPT: usize = 120;
/// Sound arrives in pieces of 20 ms.
const SOUND_STEP: u32 = 960;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One of the two streams, as offered to the device.
#[derive(Clone)]
struct Setup {
    video: bool,
    ssrc: u32,
    key: [u8; 16],
    mask: [u8; 16],
}

pub struct Offer {
    streams: Vec<Setup>,
}

impl Offer {
    pub fn new(picture: bool) -> Option<Offer> {
        let mut streams = Vec::new();
        for video in [false, true] {
            if video && !picture {
                continue;
            }
            let r = super::random::<36>()?;
            // The low numbers are for sound, which the device gives priority.
            let n = u32::from_be_bytes(r[32..].try_into().unwrap()) % 50_000 + 1;
            streams.push(Setup { video, ssrc: if video { n + 50_000 } else { n }, key: r[..16].try_into().unwrap(), mask: r[16..32].try_into().unwrap() });
        }
        Some(Offer { streams })
    }

    /// The players to try, in order. A TV may only have the one with a picture, even for sound
    /// alone; a speaker only has the one for sound.
    pub fn apps(&self, screen: bool) -> &'static [&'static str] {
        match (self.streams.iter().any(|s| s.video), screen) {
            (true, _) => &[PICTURE_APP],
            (false, true) => &[PICTURE_APP, SOUND_APP],
            (false, false) => &[SOUND_APP],
        }
    }

    pub fn message(&self) -> Value {
        let streams: Vec<Value> = self
            .streams
            .iter()
            .enumerate()
            .map(|(index, s)| {
                let mut o = json!({
                    "index": index, "rtpProfile": "cast", "ssrc": s.ssrc, "targetDelay": DELAY_MS.load(Ordering::Relaxed),
                    "aesKey": hex(&s.key), "aesIvMask": hex(&s.mask), "receiverRtcpEventLog": false,
                });
                // These two numbers are the ones every receiver understands, older TVs included.
                let more = if s.video {
                    json!({"type": "video_source", "codecName": "vp8", "rtpPayloadType": 96, "timeBase": "1/90000", "channels": 1,
                        "maxFrameRate": "30000/1000", "maxBitRate": 6_000_000, "resolutions": [{"width": 1280, "height": 720}]})
                } else {
                    json!({"type": "audio_source", "codecName": "opus", "rtpPayloadType": 127, "timeBase": "1/48000", "channels": 2, "bitRate": 128_000})
                };
                for (k, v) in more.as_object().into_iter().flatten() {
                    o[k] = v.clone();
                }
                o
            })
            .collect();
        json!({"type": "OFFER", "seqNum": 1, "offer": {"castMode": "mirroring", "supportedStreams": streams}})
    }
}

/// Scrambles one frame (AES in counter mode, the counter starting from the frame's number).
fn scramble(cipher: &Aes128, mask: &[u8; 16], frame: u32, data: &mut [u8]) {
    let mut start = [0u8; 16];
    start[8..12].copy_from_slice(&frame.to_be_bytes());
    for (b, m) in start.iter_mut().zip(mask) {
        *b ^= m;
    }
    let mut counter = u128::from_be_bytes(start);
    for chunk in data.chunks_mut(16) {
        let mut block = counter.to_be_bytes().into();
        cipher.encrypt_block(&mut block);
        for (d, k) in chunk.iter_mut().zip(block.iter()) {
            *d ^= k;
        }
        counter = counter.wrapping_add(1);
    }
}

struct Frame {
    number: u32,
    packets: Vec<Vec<u8>>,
    resent: Instant,
    /// When its packets were made, to see how long the device took to say it has them all.
    made: Instant,
}

/// A running total of milliseconds: how many, the sum and the worst.
#[derive(Default, Clone, Copy)]
struct Acc {
    n: u32,
    sum: f64,
    max: f64,
}

impl Acc {
    fn add(&mut self, ms: f64) {
        self.n += 1;
        self.sum += ms;
        self.max = self.max.max(ms);
    }

    /// "average / worst", or a dash when nothing was measured.
    fn text(&self) -> String {
        if self.n == 0 { "-".into() } else { format!("{:.1} / {:.1}", self.sum / f64::from(self.n), self.max) }
    }
}

/// What the last few seconds of casting took, stage by stage. Where the picture is made on this
/// side (the page that records the screen), the milliseconds are reported along with each frame.
#[derive(Default)]
struct Stats {
    pictures: u32,
    /// From the screen making the picture to the encoder handing it back.
    captured_to_encoded: Acc,
    encoding: Acc,
    /// Cutting into packets and scrambling, including any wait for the lock.
    packing: Acc,
    /// From the first packet to the last, pacing included.
    sending: Acc,
    /// From the packets being made to the device saying it has the whole frame. This is the way
    /// there and back, not the time until it is on the screen.
    acknowledged: Acc,
    sounds: u32,
    sound_packing: Acc,
    sound_sending: Acc,
    resent: u32,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The numbers are always kept; they are written to the log only for a test build, or when
/// THOREN_CAST_TIMING is set.
fn timing_logged() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| cfg!(debug_assertions) || std::env::var_os("THOREN_CAST_TIMING").is_some())
}

struct Track {
    video: bool,
    ssrc: u32,
    /// The number the device signs its answers with.
    theirs: u32,
    cipher: Aes128,
    mask: [u8; 16],
    sequence: u16,
    next: u32,
    packets_sent: u32,
    bytes_sent: u32,
    /// The time mark of the last frame, and when it was sent.
    last: Option<(u32, Instant)>,
    kept: VecDeque<Frame>,
    /// The newest frame the device said it has, and how long each such answer took.
    acked: Option<u32>,
    acks: Vec<f64>,
}

impl Track {
    fn new(s: &Setup, theirs: u32) -> Track {
        Track { video: s.video, ssrc: s.ssrc, theirs, cipher: Aes128::new(&s.key.into()), mask: s.mask, sequence: 0, next: 0, packets_sent: 0, bytes_sent: 0, last: None, kept: VecDeque::new(), acked: None, acks: Vec::new() }
    }

    fn rate(&self) -> f64 {
        if self.video {
            90_000.0
        } else {
            48_000.0
        }
    }

    /// Cuts one recorded frame into packets, remembers them and returns them to be sent.
    fn frame(&mut self, key: bool, time: u32, data: &[u8]) -> Vec<Vec<u8>> {
        // A picture can only start from a whole one.
        if self.video && self.next == 0 && !key {
            return Vec::new();
        }
        let number = self.next;
        self.next = self.next.wrapping_add(1);
        let mut data = data.to_vec();
        scramble(&self.cipher, &self.mask, number, &mut data);
        let count = data.len().div_ceil(MOST_PAYLOAD).max(1);
        // Sound frames stand alone; a picture frame builds on the one before.
        let (key, builds_on) = if key || !self.video { (true, number) } else { (false, number.wrapping_sub(1)) };
        let packets: Vec<Vec<u8>> = (0..count)
            .map(|i| {
                let part = &data[i * MOST_PAYLOAD..((i + 1) * MOST_PAYLOAD).min(data.len())];
                let mut p = Vec::with_capacity(19 + part.len());
                p.push(0x80);
                p.push(if self.video { 96 } else { 127 } | if i + 1 == count { 0x80 } else { 0 });
                p.extend_from_slice(&[0, 0]);
                p.extend_from_slice(&time.to_be_bytes());
                p.extend_from_slice(&self.ssrc.to_be_bytes());
                p.push(0x40 | if key { 0x80 } else { 0 });
                p.push(number as u8);
                p.extend_from_slice(&(i as u16).to_be_bytes());
                p.extend_from_slice(&((count - 1) as u16).to_be_bytes());
                p.push(builds_on as u8);
                p.extend_from_slice(part);
                p
            })
            .collect();
        self.last = Some((time, Instant::now()));
        self.kept.push_back(Frame { number, packets: packets.clone(), resent: Instant::now(), made: Instant::now() });
        if self.kept.len() > KEPT {
            self.kept.pop_front();
        }
        packets.into_iter().map(|p| self.numbered(p)).collect()
    }

    /// Every packet that leaves gets the next number, also one sent a second time.
    fn numbered(&mut self, mut packet: Vec<u8>) -> Vec<u8> {
        packet[2..4].copy_from_slice(&self.sequence.to_be_bytes());
        self.sequence = self.sequence.wrapping_add(1);
        self.packets_sent = self.packets_sent.wrapping_add(1);
        self.bytes_sent = self.bytes_sent.wrapping_add(packet.len().saturating_sub(19) as u32);
        packet
    }

    /// The regular note that ties the frames' time marks to the clock.
    fn report(&self, now: SystemTime) -> Option<Vec<u8>> {
        let (time, sent) = self.last?;
        let since = now.duration_since(UNIX_EPOCH).ok()?;
        // Internet time counts from 1900, with the fraction of a second as its own 32 bits.
        let seconds = since.as_secs() + 2_208_988_800;
        let fraction = (u64::from(since.subsec_nanos()) << 32) / 1_000_000_000;
        let time = time.wrapping_add((sent.elapsed().as_secs_f64() * self.rate()) as u32);
        let mut p = vec![0x80, 200, 0, 6];
        p.extend_from_slice(&self.ssrc.to_be_bytes());
        p.extend_from_slice(&(seconds as u32).to_be_bytes());
        p.extend_from_slice(&(fraction as u32).to_be_bytes());
        for n in [time, self.packets_sent, self.bytes_sent] {
            p.extend_from_slice(&n.to_be_bytes());
        }
        Some(p)
    }

    /// The device lists pieces it did not get: (frame, packet or 0xFFFF for all, the next eight).
    fn again(&mut self, checkpoint: u8, lost: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let latest = self.next.wrapping_sub(1);
        let done = latest.wrapping_sub(u32::from((latest as u8).wrapping_sub(checkpoint)));
        // The device says it has everything up to `done`: how long that took for the newest of them.
        if self.video && self.acked != Some(done) {
            if let Some(f) = self.kept.iter().find(|f| f.number == done) {
                self.acks.push(ms(f.made.elapsed()));
            }
            self.acked = Some(done);
        }
        for entry in lost.chunks_exact(4) {
            let number = done.wrapping_add(u32::from(entry[0].wrapping_sub(checkpoint)));
            let first = u16::from_be_bytes([entry[1], entry[2]]);
            let Some(frame) = self.kept.iter_mut().find(|f| f.number == number) else { continue };
            // It repeats its list until the piece arrives, so give the last copy time to get there.
            if frame.resent.elapsed() < Duration::from_millis(30) {
                continue;
            }
            let wanted = |i: usize| match first {
                0xFFFF => true,
                _ => i == usize::from(first) || (i > usize::from(first) && i <= usize::from(first) + 8 && entry[3] & (1 << (i - usize::from(first) - 1)) != 0),
            };
            out.extend(frame.packets.iter().enumerate().filter(|(i, _)| wanted(*i)).map(|(_, p)| p.clone()));
            frame.resent = Instant::now();
        }
        out.into_iter().map(|p| self.numbered(p)).collect()
    }
}

/// What one packet from the device holds: for which stream, and what to do.
enum Said<'a> {
    Feedback { theirs: u32, ours: u32, checkpoint: u8, lost: &'a [u8] },
    /// It lost the picture and needs a whole one.
    Picture,
}

/// Reads the device's answers, which come several to a packet.
fn listen(mut packet: &[u8]) -> Vec<Said<'_>> {
    let mut out = Vec::new();
    let word = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    while packet.len() >= 4 && packet[0] >> 6 == 2 {
        let length = (usize::from(u16::from_be_bytes([packet[2], packet[3]])) + 1) * 4;
        let Some(one) = packet.get(..length) else { break };
        let (kind, what) = (one[1], one[0] & 0x1F);
        if kind == 206 && what == 1 {
            out.push(Said::Picture);
        } else if kind == 206 && what == 15 && one.len() >= 20 && &one[12..16] == b"CAST" {
            let lost = one.get(20..20 + usize::from(one[17]) * 4).unwrap_or_default();
            out.push(Said::Feedback { theirs: word(one, 4), ours: word(one, 8), checkpoint: one[16], lost });
        }
        packet = &packet[length..];
    }
    out
}

pub struct Mirror {
    socket: UdpSocket,
    tracks: Mutex<Vec<Track>>,
    started: Instant,
    wants_picture: AtomicBool,
    heard: AtomicBool,
    stopped: AtomicBool,
    stats: Mutex<Stats>,
}

/// Packets sent in one go before a short rest, so Wi-Fi is not given a whole picture at once.
const BURST: usize = 20;

impl Mirror {
    /// Starts sending to what the device answered with.
    pub fn start(device: IpAddr, offer: &Offer, answer: &Value) -> io::Result<Arc<Mirror>> {
        let bad = || io::Error::other("the device's answer made no sense");
        let port = answer["udpPort"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).ok_or_else(bad)?;
        let indexes = answer["sendIndexes"].as_array().ok_or_else(bad)?;
        let ssrcs = answer["ssrcs"].as_array().ok_or_else(bad)?;
        let tracks: Vec<Track> = indexes
            .iter()
            .zip(ssrcs)
            .filter_map(|(i, theirs)| Some(Track::new(offer.streams.get(i.as_u64()? as usize)?, theirs.as_u64()? as u32)))
            .collect();
        // Both the picture and the sound that were offered, or neither.
        if tracks.len() != offer.streams.len() {
            return Err(bad());
        }
        let socket = UdpSocket::bind(("0.0.0.0", 0))?;
        socket.connect((device, port))?;
        socket.set_read_timeout(Some(Duration::from_millis(20)))?;
        let mirror = Arc::new(Mirror { socket, tracks: Mutex::new(tracks), started: Instant::now(), wants_picture: AtomicBool::new(true), heard: AtomicBool::new(false), stopped: AtomicBool::new(false), stats: Mutex::new(Stats::default()) });
        let theirs = mirror.clone();
        std::thread::spawn(move || theirs.attend());
        Ok(mirror)
    }

    /// Sends the regular reports and answers what the device says, until stopped.
    fn attend(&self) {
        let mut packet = [0u8; 2048];
        let mut reported = Instant::now() - Duration::from_secs(1);
        let mut summed = Instant::now();
        while !self.stopped.load(Ordering::Relaxed) {
            if summed.elapsed() >= Duration::from_secs(5) {
                self.sum_up(ms(summed.elapsed()) / 1000.0);
                summed = Instant::now();
            }
            if reported.elapsed() >= Duration::from_millis(500) {
                reported = Instant::now();
                let reports: Vec<Vec<u8>> = self.tracks.lock().unwrap().iter().filter_map(|t| t.report(SystemTime::now())).collect();
                self.send(&reports);
            }
            let Ok(n) = self.socket.recv(&mut packet) else { continue };
            let mut again = Vec::new();
            for said in listen(&packet[..n]) {
                match said {
                    Said::Picture => self.wants_picture.store(true, Ordering::Relaxed),
                    Said::Feedback { theirs, ours, checkpoint, lost } => {
                        let mut tracks = self.tracks.lock().unwrap();
                        if let Some(t) = tracks.iter_mut().find(|t| t.ssrc == ours && t.theirs == theirs) {
                            self.heard.store(true, Ordering::Relaxed);
                            again.extend(t.again(checkpoint, lost));
                        }
                    }
                }
            }
            if !again.is_empty() {
                self.stats.lock().unwrap().resent += again.len() as u32;
            }
            self.send(&again);
        }
    }

    /// Takes in the device's answers of the last seconds, and writes the stage times to the log.
    fn sum_up(&self, seconds: f64) {
        let acks: Vec<f64> = self.tracks.lock().unwrap().iter_mut().flat_map(|t| std::mem::take(&mut t.acks)).collect();
        let mut s = self.stats.lock().unwrap();
        for a in acks {
            s.acknowledged.add(a);
        }
        let done = std::mem::take(&mut *s);
        drop(s);
        if timing_logged() && done.pictures + done.sounds > 0 {
            thoren_core::log::write(format!(
                "Thoren Browser: cast timing over {seconds:.0} s, milliseconds as average / worst: {} pictures ({:.0} a second): screen to encoded {}, encoding {}, packing {}, sending {}, device has the frame {}; {} sound pieces: packing {}, sending {}; {} packets sent again",
                done.pictures,
                f64::from(done.pictures) / seconds,
                done.captured_to_encoded.text(),
                done.encoding.text(),
                done.packing.text(),
                done.sending.text(),
                done.acknowledged.text(),
                done.sounds,
                done.sound_packing.text(),
                done.sound_sending.text(),
                done.resent,
            ));
        }
    }

    fn send(&self, packets: &[Vec<u8>]) {
        self.send_in_bursts(packets, BURST);
    }

    fn send_in_bursts(&self, packets: &[Vec<u8>], burst: usize) {
        for (i, p) in packets.iter().enumerate() {
            let _ = self.socket.send(p);
            // A large picture is spread out a little, so Wi-Fi is not given it all at once.
            if i % burst == burst - 1 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// One frame from the recorder: a VP8 picture, or 20 ms of Opus sound. `page` is what the
    /// recording page measured for a picture: milliseconds from the screen to the encoded frame,
    /// and the encoding itself.
    pub fn frame(&self, video: bool, key: bool, data: &[u8], page: Option<(f64, f64)>) {
        let start = Instant::now();
        let packets = {
            let mut tracks = self.tracks.lock().unwrap();
            let Some(t) = tracks.iter_mut().find(|t| t.video == video) else { return };
            let time = if video { (self.started.elapsed().as_secs_f64() * 90_000.0) as u32 } else { t.next.wrapping_mul(SOUND_STEP) };
            t.frame(key, time, data)
        };
        let packed = start.elapsed();
        self.send(&packets);
        let sending = start.elapsed().saturating_sub(packed);
        let mut s = self.stats.lock().unwrap();
        if video {
            s.pictures += 1;
            s.packing.add(ms(packed));
            s.sending.add(ms(sending));
            if let Some((lag, encoding)) = page {
                s.captured_to_encoded.add(lag);
                s.encoding.add(encoding);
            }
        } else {
            s.sounds += 1;
            s.sound_packing.add(ms(packed));
            s.sound_sending.add(ms(sending));
        }
    }

    /// True once when the recorder should make a whole picture.
    pub fn wants_picture(&self) -> bool {
        self.wants_picture.swap(false, Ordering::Relaxed)
    }

    /// The device has answered what was sent to it.
    pub fn heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn scrambling_matches_the_published_example() {
        // NIST SP 800-38A, F.5.1: AES-128 in counter mode.
        let cipher = Aes128::new_from_slice(&bytes("2b7e151628aed2a6abf7158809cf4f3c")).unwrap();
        let mask: [u8; 16] = bytes("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff").try_into().unwrap();
        let mut data = bytes("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51");
        scramble(&cipher, &mask, 0, &mut data);
        assert_eq!(data, bytes("874d6191b620e3261bef6864990db6ce9806f66b7970fdff8617187bb9fffdff"));
    }

    /// What the sending side costs per frame on this PC, with the packets going to a socket on
    /// this PC (so the network itself is left out): `cargo test -p thoren-browser sending_costs --release -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement, not a check"]
    fn sending_costs() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let at = receiver.local_addr().unwrap();
        let drain = std::thread::spawn(move || {
            let (mut buffer, mut count) = ([0u8; 2048], 0u32);
            while receiver.recv(&mut buffer).is_ok() {
                count += 1;
            }
            count
        });
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.connect(at).unwrap();
        let mirror = Mirror { socket, tracks: Mutex::new(vec![track(true), track(false)]), started: Instant::now(), wants_picture: AtomicBool::new(true), heard: AtomicBool::new(false), stopped: AtomicBool::new(false), stats: Mutex::new(Stats::default()) };
        let measure = |label: &str, size: usize, key: bool, video: bool, burst: usize| {
            let data = vec![7u8; size];
            let (mut pack, mut send) = (Acc::default(), Acc::default());
            for _ in 0..60 {
                let t = Instant::now();
                let packets = {
                    let mut tracks = mirror.tracks.lock().unwrap();
                    let t = tracks.iter_mut().find(|t| t.video == video).unwrap();
                    t.frame(key, 0, &data)
                };
                pack.add(ms(t.elapsed()));
                let t = Instant::now();
                mirror.send_in_bursts(&packets, burst);
                send.add(ms(t.elapsed()));
            }
            println!("{label:<34} packing {:>13} ms   sending {:>13} ms   ({} packets)", pack.text(), send.text(), size.div_ceil(MOST_PAYLOAD).max(1));
        };
        println!("average / worst over 60 frames");
        // The first picture must be a whole one.
        mirror.tracks.lock().unwrap()[0].frame(true, 0, &[0; 10]);
        for burst in [20, 40, 1_000_000] {
            let name = if burst == 1_000_000 { "no rests".to_string() } else { format!("a rest every {burst} packets") };
            println!("-- {name}");
            measure("whole picture, 150 KB", 150_000, true, true, burst);
            measure("next picture, 25 KB", 25_000, false, true, burst);
        }
        measure("20 ms of sound", 320, true, false, BURST);
        drop(mirror);
        println!("packets that reached the socket: {}", drain.join().unwrap());
    }

    #[test]
    fn the_cast_delay_follows_the_setting() {
        assert_eq!((delay_for("lowest"), delay_for("fast"), delay_for("balanced"), delay_for("smooth")), (50, 90, 150, 300));
        assert_eq!(delay_for("something else"), 150, "an unknown choice keeps the usual delay");
        set_delay("fast");
        assert_eq!(DELAY_MS.load(Ordering::Relaxed), 90);
        set_delay("balanced");
    }

    fn track(video: bool) -> Track {
        Track::new(&Setup { video, ssrc: 50_007, key: [1; 16], mask: [2; 16] }, 9)
    }

    #[test]
    fn a_frame_is_cut_into_numbered_packets() {
        let mut t = track(true);
        assert!(t.frame(false, 0, &[0; 10]).is_empty(), "a picture starts with a whole frame");
        let packets = t.frame(true, 0x0102_0304, &vec![5; MOST_PAYLOAD * 2 + 10]);
        assert_eq!(packets.iter().map(Vec::len).collect::<Vec<_>>(), [19 + MOST_PAYLOAD, 19 + MOST_PAYLOAD, 29]);
        let p = &packets[2];
        assert_eq!(&p[..4], &[0x80, 96 | 0x80, 0, 2]);
        assert_eq!(&p[4..12], &[1, 2, 3, 4, 0, 0, 0xC3, 0x57]);
        assert_eq!(&p[12..19], &[0xC0, 0, 0, 2, 0, 2, 0]);
        let next = t.frame(false, 1, &[0; 10]);
        assert_eq!(&next[0][12..19], &[0x40, 1, 0, 0, 0, 0, 0]);
        assert_eq!(track(false).frame(false, 0, &[]).len(), 1);
    }

    #[test]
    fn lost_packets_are_sent_again() {
        let mut t = track(true);
        for i in 0..300 {
            t.frame(i == 0, i, &vec![0; MOST_PAYLOAD * 3]);
        }
        for f in &mut t.kept {
            f.resent = Instant::now() - Duration::from_secs(1);
        }
        // Everything up to frame 297 arrived; of frame 298, packets 0 and 2 did not.
        let again = t.again(297u32 as u8, &[298u32 as u8, 0, 0, 0b10]);
        assert_eq!(again.iter().map(|p| (p[13], p[15])).collect::<Vec<_>>(), [(42, 0), (42, 2)]);
        // All of frame 299.
        assert_eq!(t.again(297u32 as u8, &[299u32 as u8, 0xFF, 0xFF, 0]).len(), 3);
        // Asked again at once: the copy is still on its way.
        assert!(t.again(297u32 as u8, &[299u32 as u8, 0xFF, 0xFF, 0]).is_empty());
    }

    #[test]
    fn the_devices_answers_are_read() {
        let mut p = vec![0x80, 201, 0, 1, 0, 0, 0, 9];
        p.extend_from_slice(&[0x8F, 206, 0, 5, 0, 0, 0, 9, 0, 0, 0xC3, 0x57, b'C', b'A', b'S', b'T', 7, 1, 0, 200, 8, 0xFF, 0xFF, 0]);
        p.extend_from_slice(&[0x81, 206, 0, 2, 0, 0, 0, 9, 0, 0, 0xC3, 0x57]);
        let said = listen(&p);
        assert!(matches!(said[0], Said::Feedback { theirs: 9, ours: 50_007, checkpoint: 7, lost: [8, 0xFF, 0xFF, 0] }));
        assert!(matches!(said[1], Said::Picture) && said.len() == 2);
        assert!(listen(&p[..7]).is_empty() && listen(&[0xFF; 3]).is_empty());
    }

    #[test]
    fn the_offer_and_the_answer_fit() {
        let offer = Offer::new(true).unwrap();
        let o = offer.message();
        assert_eq!(offer.apps(true), [PICTURE_APP]);
        assert_eq!(o["offer"]["supportedStreams"][0]["codecName"], "opus");
        assert_eq!(o["offer"]["supportedStreams"][1]["index"], 1);
        assert_eq!(o["offer"]["supportedStreams"][1]["aesKey"].as_str().unwrap().len(), 32);
        assert_eq!(Offer::new(false).unwrap().apps(false), [SOUND_APP]);
        // A TV asked for sound alone: its main player first.
        assert_eq!(Offer::new(false).unwrap().apps(true), [PICTURE_APP, SOUND_APP]);
        let device: IpAddr = "127.0.0.1".parse().unwrap();
        assert!(Mirror::start(device, &offer, &json!({"udpPort": 9, "sendIndexes": [0], "ssrcs": [4]})).is_err());
        let m = Mirror::start(device, &offer, &json!({"udpPort": 9, "sendIndexes": [0, 1], "ssrcs": [4, 5]})).unwrap();
        m.stop();
    }
}
