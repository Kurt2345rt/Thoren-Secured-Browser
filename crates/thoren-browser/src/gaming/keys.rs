//! Typing and mouse click sounds for gaming mode. They are worked out here from scratch, with no sound files, and
//! played by the browser itself, so a page cannot hear them and no tab counts as "playing".

use std::time::{Duration, Instant};

use windows::core::PSTR;
use windows::Win32::Media::Audio::{waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM, WAVE_MAPPER};

use crate::App;

/// Added to every page. It says only that something was typed into a text box, and whether it was
/// a letter (0), Space (1), Enter (2) or a delete key (3), never which letter, or that the left
/// mouse button was pressed (4), never where.
pub const SCRIPT: &str = r#"
(() => {
  // Taken before the page runs. A text box inside another site's frame cannot reach the top page,
  // so it speaks to the browser through its own frame.
  const view = window.ipc, own = view && view.postMessage.bind(view);
  const tell = (kind) => {
    try { window.top.ipc.postMessage('thoren-key:' + kind); } catch (error) { try { own('thoren-key:' + kind); } catch (e) {} }
  };
  let held = 0;
  addEventListener('mousedown', (e) => { if (e.isTrusted && e.button === 0) tell(4); }, true);
  addEventListener('keydown', (e) => {
    if (!e.isTrusted || e.metaKey) return;
    const kind = e.key === 'Enter' ? 2 : e.key === 'Backspace' || e.key === 'Delete' ? 3 : e.key === ' ' ? 1 : e.key.length === 1 || e.key === 'Process' ? 0 : -1;
    // Ctrl and Alt are shortcuts, except with the delete keys, where they delete whole words.
    if (kind < 0 || (kind !== 3 && (e.ctrlKey || e.altKey) && !e.getModifierState('AltGraph'))) return;
    // A held key stays quiet, except the delete keys, which keep working while held.
    if (e.repeat && (kind !== 3 || e.timeStamp - held < 55)) return;
    held = e.timeStamp;
    const box = e.composedPath()[0];
    if (!box || !(box.isContentEditable || box.tagName === 'TEXTAREA' || (box.tagName === 'INPUT' && !/^(button|checkbox|radio|range|submit|reset|color|file|image)$/.test(box.type)))) return;
    tell(kind);
  }, true);
})();
"#;

/// The kind of key in a page's message, if that is what the message is.
pub fn message(body: &str) -> Option<u8> {
    body.strip_prefix("thoren-key:")?.parse().ok().filter(|k| *k <= CLICK)
}

const RATE: u32 = 44_100;
/// Letters come in several slightly different pitches and strengths, picked in no fixed order, so
/// typing does not sound like a machine.
const VARIANTS: u32 = 8;
pub(super) const CLICK: u8 = 4;
/// Sounds that can overlap when typing fast.
const VOICES: usize = 4;
/// This many sounds can follow at once, and this many more each second: more than any typist
/// needs, and still too few for a page to turn it into a buzz.
const BURST: f32 = 8.0;
const PER_SECOND: f32 = 30.0;
/// How long after the last key the speakers are still kept awake.
const AWAKE: Duration = Duration::from_secs(30);
/// Windows' flags for a sound that repeats.
const LOOP_FLAGS: u32 = 0x4 | 0x8;

/// Takes one sound from the allowance, after refilling it for the seconds waited.
fn spend(have: f32, waited: f32) -> (f32, bool) {
    let have = (have + waited * PER_SECOND).min(BURST);
    if have >= 1.0 { (have - 1.0, true) } else { (have, false) }
}

/// One key sound: 16 bit, one channel.
/// `click` is the sound of the mouse button (tick, soft, pop, snap, clack or glass).
fn sound(style: &str, kind: u8, variant: u32, volume: i64, click: &str) -> Vec<i16> {
    // No two keys of a real keyboard are struck exactly alike.
    let strength = 1.0 - 0.18 * ((variant * 5 % VARIANTS) as f32 / VARIANTS as f32);
    let level = 0.6 * volume.clamp(0, 100) as f32 / 100.0 * if kind == 0 { strength } else { 1.0 };
    let pitch = match kind {
        1 => 0.68,
        2 => 0.84,
        3 => 1.2,
        CLICK => 1.0,
        _ => 1.0 + (variant as f32 - 3.5) * 0.028,
    };
    // Enter rings a little longer; switches with a release click need more room.
    let (length, stretch) = match (kind, style) {
        (CLICK, _) => (0.03, 1.0),
        (2, _) => (0.095, 2.0),
        (1, _) => (0.07, 1.3),
        (_, "thock" | "blue" | "typewriter" | "cream" | "marble") => (0.065, 1.0),
        _ => (0.045, 1.0),
    };
    let n = (RATE as f32 * length) as usize;
    let mut seed = 0x2545_f491u32 ^ (variant * 7919 + u32::from(kind) * 104_729 + 1);
    let (mut low, mut phase) = (0.0f32, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let hiss = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
            low += (hiss - low) * 0.18;
            let fade = |ms: f32| (-t * 1000.0 / (ms * stretch)).exp();
            let tone = |hz: f32| (std::f32::consts::TAU * hz * pitch * t).sin();
            // A second, later tap: the key hitting the bottom or coming back up.
            let later = |at_ms: f32, ms: f32| if t * 1000.0 >= at_ms { (-(t * 1000.0 - at_ms) / ms).exp() } else { 0.0 };
            let x = match style {
                // The mouse button: a small crisp tick and its spring a moment later.
                _ if kind == CLICK => match click {
                    // A rounded, quiet press.
                    "soft" => low * fade(2.4) * 1.1 + tone(1400.0) * fade(3.0) * 0.3 + tone(380.0) * fade(6.0) * 0.25,
                    // A small bubble that pops.
                    "pop" => {
                        phase += (720.0 + 7000.0 * t) / RATE as f32;
                        (std::f32::consts::TAU * phase).sin() * fade(5.0) * 0.8 * (t * 900.0).min(1.0)
                    }
                    // A dry, bright snap.
                    "snap" => (hiss - low) * fade(0.8) + tone(5200.0) * fade(1.6) * 0.4 + tone(2100.0) * fade(2.4) * 0.25,
                    // A firm press and its release.
                    "clack" => (hiss - low) * (fade(1.6) + later(8.0, 1.4) * 0.6) + tone(1800.0) * fade(4.0) * 0.35 + tone(420.0) * fade(7.0) * 0.3,
                    // A clear little chime.
                    "glass" => tone(2600.0) * fade(9.0) * 0.5 + tone(3900.0) * fade(6.0) * 0.3 + (hiss - low) * fade(0.8) * 0.3,
                    // The classic: a crisp tick and its spring.
                    _ => (hiss - low) * (fade(1.1) + later(9.0, 0.8) * 0.35) + tone(3400.0) * fade(2.0) * 0.35 + tone(900.0) * fade(3.0) * 0.2,
                },                // A deep, rounded mechanical key.
                "thock" => low * (fade(5.0) * 1.6 + later(30.0, 3.0) * 0.5) + tone(105.0) * fade(16.0) * 0.55 + tone(235.0) * fade(9.0) * 0.3,
                // A switch that clicks, then lands.
                "blue" => (hiss - low) * (fade(1.4) * 0.7 + later(13.0, 1.6)) + tone(3900.0) * later(13.0, 3.0) * 0.3 + low * later(15.0, 6.0) * 0.9 + tone(210.0) * later(15.0, 10.0) * 0.3,
                // A metal arm on paper; Enter rings the bell.
                "typewriter" => {
                    let bell = if kind == 2 { tone(2480.0) * fade(24.0) * 0.4 } else { 0.0 };
                    (hiss - low) * (fade(2.2) + later(24.0, 2.0) * 0.4) * 0.8 + tone(1250.0) * fade(5.0) * 0.3 + tone(3150.0) * fade(7.0) * 0.18 + bell
                }
                // A soft pop that rises.
                "bubble" => {
                    phase += (330.0 + 11_000.0 * t) * pitch / RATE as f32;
                    (std::f32::consts::TAU * phase).sin() * fade(11.0) * 0.8 * (t * 400.0).min(1.0)
                }
                // A wood block.
                "wood" => tone(790.0) * fade(8.0) * 0.6 + tone(1880.0) * fade(3.5) * 0.35 + (hiss - low) * fade(1.0) * 0.35,
                // A sharp tick with a small bright ring.
                "clicky" => (hiss - low) * fade(2.5) * 0.8 + tone(2300.0) * fade(6.0) * 0.45 + tone(190.0) * fade(12.0) * 0.3,
                // A short rising note, like an old game.
                "arcade" => {
                    phase += (520.0 + 5200.0 * t) * pitch / RATE as f32;
                    (if phase.fract() < 0.5 { 0.4 } else { -0.4 }) * fade(18.0)
                }
                // A creamy, deep key: round and quiet.
                "cream" => low * (fade(6.0) * 1.3 + later(26.0, 3.0) * 0.4) + tone(140.0) * fade(14.0) * 0.5 + tone(520.0) * fade(5.0) * 0.18,
                // A smooth switch: a light, even tap.
                "linear" => low * fade(4.0) * 1.2 + tone(260.0) * fade(9.0) * 0.4 + (hiss - low) * fade(1.2) * 0.25,
                // Crystal: bright and short.
                "glass" => tone(2100.0) * fade(10.0) * 0.5 + tone(3300.0) * fade(7.0) * 0.3 + tone(5100.0) * fade(4.0) * 0.15 + (hiss - low) * fade(0.9) * 0.3,
                // A marble dropped on stone.
                "marble" => tone(520.0) * fade(7.0) * 0.55 + tone(1330.0) * fade(5.0) * 0.3 + tone(2750.0) * fade(3.0) * 0.15 + (hiss - low) * fade(1.0) * 0.4,
                // A water drop that falls in pitch.
                "droplet" => {
                    phase += (1500.0 - 9000.0 * t).max(380.0) * pitch / RATE as f32;
                    (std::f32::consts::TAU * phase).sin() * fade(12.0) * 0.8 * (t * 600.0).min(1.0)
                }
                // A plucked metal tongue: a clear note with a soft overtone.
                "kalimba" => tone(880.0) * fade(26.0) * 0.5 + tone(2640.0) * fade(10.0) * 0.18 + (hiss - low) * fade(0.8) * 0.2,
                // A hollow bamboo knock.
                "bamboo" => tone(340.0) * fade(15.0) * 0.55 + tone(1020.0) * fade(6.0) * 0.25 + low * fade(2.0) * 0.5,
                // A muted thud.
                _ => low * fade(7.0) * 1.5 + tone(160.0) * fade(14.0) * 0.55,
            };
            // Ease in and out, so no sound starts or ends with a crack.
            let edge = (i as f32 / 40.0).min(1.0) * ((n - i) as f32 / 200.0).min(1.0);
            ((x * edge * level).clamp(-1.0, 1.0) * 32_767.0) as i16
        })
        .collect()
}

struct Voice {
    out: HWAVEOUT,
    /// Boxed: Windows keeps its address while the sound plays.
    header: Box<WAVEHDR>,
}

/// The style, volume and click sound a player was made for.
type Style = (String, i64, String);

/// Key and click sounds play on a thread of their own: a sound device can take a while to answer
/// (Bluetooth headphones, a device waking up), and typing must never wait for it. Dropping this
/// ends the thread and closes the device.
pub struct Sounds(std::sync::mpsc::Sender<(u8, Style)>);

impl Sounds {
    fn start() -> Sounds {
        let (send, hear) = std::sync::mpsc::channel::<(u8, Style)>();
        std::thread::spawn(move || {
            let mut player: Option<Player> = None;
            loop {
                match hear.recv_timeout(Duration::from_secs(1)) {
                    Ok(mut key) => {
                        // Behind a slow device: only the latest key is worth a sound.
                        while let Ok(later) = hear.try_recv() {
                            key = later;
                        }
                        let (kind, wanted) = key;
                        if player.as_ref().is_none_or(|p| p.made_for != wanted) {
                            player = Player::new(&wanted.0, wanted.1, &wanted.2);
                        }
                        if player.as_mut().is_some_and(|p| !p.play(kind)) {
                            // The sound device changed: open the new one and play there.
                            player = Player::new(&wanted.0, wanted.1, &wanted.2);
                            if let Some(p) = &mut player {
                                p.play(kind);
                            }
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(p) = &mut player {
                            p.rest();
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Sounds(send)
    }

    fn play(&self, kind: u8, style: Style) {
        let _ = self.0.send((kind, style));
    }
}

struct Player {
    made_for: (String, i64, String),
    sounds: Vec<Vec<i16>>,
    voices: Vec<Voice>,
    next: usize,
    letter: u32,
    last: Option<Instant>,
    allowance: f32,
    /// A sound too faint to hear, repeated while you type. Many speakers and headphones doze off
    /// in silence and swallow the first click or two when they wake.
    hum: Vec<i16>,
    humming: Option<Voice>,
}

fn open_voice() -> Option<Voice> {
    let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
    let mut out = HWAVEOUT::default();
    let result = unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) };
    (result == 0).then(|| Voice { out, header: Box::default() })
}

/// Stops what the voice was playing and plays `samples`, which must outlive it. False when the
/// sound device is gone, such as unplugged headphones.
fn write(voice: &mut Voice, samples: &[i16], repeat: bool) -> bool {
    let size = std::mem::size_of::<WAVEHDR>() as u32;
    unsafe {
        // Hands the header back first.
        let _ = waveOutReset(voice.out);
        let _ = waveOutUnprepareHeader(voice.out, &mut *voice.header, size);
        *voice.header = WAVEHDR { lpData: PSTR(samples.as_ptr() as *mut u8), dwBufferLength: (samples.len() * 2) as u32, ..Default::default() };
        if waveOutPrepareHeader(voice.out, &mut *voice.header, size) != 0 {
            return false;
        }
        if repeat {
            voice.header.dwFlags |= LOOP_FLAGS;
            voice.header.dwLoops = u32::MAX;
        }
        waveOutWrite(voice.out, &mut *voice.header, size) == 0
    }
}

fn close(voice: &mut Voice) {
    unsafe {
        let _ = waveOutReset(voice.out);
        let _ = waveOutUnprepareHeader(voice.out, &mut *voice.header, std::mem::size_of::<WAVEHDR>() as u32);
        let _ = waveOutClose(voice.out);
    }
}

impl Player {
    fn new(style: &str, volume: i64, click: &str) -> Option<Player> {
        let voices: Vec<Voice> = (0..VOICES).filter_map(|_| open_voice()).collect();
        if voices.is_empty() {
            return None; // no speakers or headphones
        }
        let sounds = (0..VARIANTS).map(|v| sound(style, 0, v, volume, click)).chain((1..=CLICK).map(|kind| sound(style, kind, 0, volume, click))).collect();
        let hum = (0..RATE).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
        Some(Player { made_for: (style.to_string(), volume, click.to_string()), sounds, voices, next: 0, letter: 0, last: None, allowance: BURST, hum, humming: None })
    }

    /// False when the sound could not be played and the player should be made again.
    fn play(&mut self, kind: u8) -> bool {
        let waited = self.last.map_or(Duration::from_secs(1), |t| t.elapsed());
        let (left, allowed) = spend(self.allowance, waited.as_secs_f32());
        self.allowance = left;
        self.last = Some(Instant::now());
        if !allowed {
            return true;
        }
        if self.humming.is_none() {
            self.humming = open_voice().map(|mut v| {
                write(&mut v, &self.hum, true);
                v
            });
        }
        let index = if kind == 0 {
            // Never the same one twice in a row; which one follows depends on your timing.
            self.letter = (self.letter + 1 + (waited.subsec_nanos() / 977) % (VARIANTS - 1)) % VARIANTS;
            self.letter as usize
        } else {
            (VARIANTS + u32::from(kind) - 1) as usize
        };
        let (turn, count) = (self.next, self.voices.len());
        self.next = (turn + 1) % count;
        write(&mut self.voices[turn], &self.sounds[index], false)
    }

    /// Lets the speakers rest once you have stopped typing.
    fn rest(&mut self) {
        if self.last.is_none_or(|t| t.elapsed() > AWAKE) {
            if let Some(mut v) = self.humming.take() {
                close(&mut v);
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Before the sounds are freed.
        self.voices.iter_mut().chain(self.humming.as_mut()).for_each(close);
    }
}
impl App {
    /// Plays the sound for a key, if typing sounds are wanted right now.
    pub(crate) fn typed(&mut self, kind: u8) {
        // Passed to the sound thread: nothing here may wait for the sound device while you type.
        let wanted_kind = self.settings.b(if kind == CLICK { "gx_clicks" } else { "gx_keys" });
        if !self.gaming_on() || self.gx.side.mute_all {
            self.gx.keys = None;
            return;
        }
        if !wanted_kind {
            return;
        }
        let wanted = (self.settings.s("gx_keys_sound").to_string(), self.settings.n("gx_keys_volume"), self.settings.s("gx_click_sound").to_string());
        self.gx.keys.get_or_insert_with(Sounds::start).play(kind, wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_sound_is_short_and_audible() {
        for style in ["soft", "clicky", "thock", "blue", "typewriter", "bubble", "wood", "arcade", "cream", "linear", "glass", "marble", "droplet", "kalimba", "bamboo"] {
            for kind in 0..=CLICK {
                let samples = sound(style, kind, 0, 60, "tick");
                let peak = samples.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0);
                assert!(samples.len() < RATE as usize / 10, "{style} {kind} is too long");
                assert!(peak > 1500 && peak < 32_000, "{style} {kind} peaks at {peak}");
                assert!(i32::from(samples[0]).abs() < 400 && i32::from(*samples.last().unwrap()).abs() < 400, "{style} {kind} would crack");
            }
        }
        assert!(sound("soft", 0, 0, 0, "tick").iter().all(|s| *s == 0));
    }

    #[test]
    fn every_click_sound_is_short_and_audible() {
        for click in ["tick", "soft", "pop", "snap", "clack", "glass"] {
            let samples = sound("soft", CLICK, 0, 60, click);
            let peak = samples.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0);
            assert!(samples.len() < RATE as usize / 10, "{click} is too long");
            assert!(peak > 1500 && peak < 32_000, "{click} peaks at {peak}");
            assert!(i32::from(samples[0]).abs() < 400 && i32::from(*samples.last().unwrap()).abs() < 400, "{click} would crack");
        }
    }

    #[test]
    fn fast_typing_is_heard_and_a_flood_is_not() {
        // Ten keys a second, and two struck almost together, all sound.
        let mut have = BURST;
        for waited in [1.0, 0.1, 0.1, 0.001, 0.1, 0.002, 0.1] {
            let (left, heard) = spend(have, waited);
            assert!(heard);
            have = left;
        }
        // A page sending a thousand a second gets little more than thirty of them.
        let mut have = BURST;
        let heard = (0..1000).filter(|_| { let (left, heard) = spend(have, 0.001); have = left; heard }).count();
        assert!((30..=40).contains(&heard), "{heard}");
    }

    #[test]
    fn only_the_key_messages_are_taken() {
        assert_eq!(message("thoren-key:2"), Some(2));
        for other in ["thoren-key:9", "thoren-key:", r#"{"cmd":"x"}"#] {
            assert_eq!(message(other), None);
        }
    }
}
