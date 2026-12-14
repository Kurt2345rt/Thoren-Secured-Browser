//! Choosing the microphone and camera.
//!
//! When a page asks for the microphone or camera, Thoren asks first and lets you pick which
//! one, the way it already does for sound and video. The page script below holds the request,
//! the browser asks you, and the page then opens the device you chose. Your choice is kept for
//! that site until you close Thoren.

use serde_json::{json, Value};
use windows::Devices::Enumeration::{DeviceClass, DeviceInformation};

use crate::{App, Ev};

/// Added to the top page. A site's request for the microphone or camera waits for the answer.
pub const SCRIPT: &str = r#"
(() => {
  const md = navigator.mediaDevices;
  if (!md || !md.getUserMedia || window.__thorenMedia) return;
  const real = md.getUserMedia.bind(md);
  const waiting = new Map();
  let seq = 0;
  window.__thorenMedia = (id, pick) => { const f = waiting.get(id); if (f) { waiting.delete(id); f(pick); } };
  const post = (o) => { try { window.chrome.webview.postMessage(JSON.stringify(o)); return true; } catch (e) { return false; } };
  const ask = (audio, video) => new Promise((done) => {
    const id = ++seq;
    waiting.set(id, done);
    if (!post({ cmd: 'media-ask', id, audio, video, host: location.hostname })) { waiting.delete(id); done({ same: true }); return; }
    setTimeout(() => { if (waiting.delete(id)) done(null); }, 120000);
  });
  const plain = (s) => String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');
  const find = (list, kind, name) => {
    const want = plain(name);
    const all = list.filter((d) => d.kind === kind && d.deviceId && d.deviceId !== 'default' && d.deviceId !== 'communications');
    return all.find((d) => plain(d.label) === want) || all.find((d) => plain(d.label).includes(want) || want.includes(plain(d.label)));
  };
  md.getUserMedia = async function (c) {
    c = c || {};
    if (!c.audio && !c.video) return real(c);
    const pick = await ask(!!c.audio, !!c.video);
    if (!pick || pick.deny) throw new DOMException('Permission denied', 'NotAllowedError');
    const stream = await real(c);
    if (pick.same || (!pick.audio && !pick.video)) return stream;
    try {
      const list = await md.enumerateDevices();
      const next = Object.assign({}, c);
      let changed = false;
      for (const [key, kind, name] of [['audio', 'audioinput', pick.audio], ['video', 'videoinput', pick.video]]) {
        if (!c[key] || !name) continue;
        const given = typeof c[key] === 'object' ? c[key] : {};
        if (given.deviceId && (given.deviceId.exact || typeof given.deviceId === 'string')) continue;
        const d = find(list, kind, name);
        const now = stream.getTracks().find((t) => t.kind === key);
        if (d && now && (now.getSettings().deviceId !== d.deviceId)) { next[key] = Object.assign({}, given, { deviceId: { exact: d.deviceId } }); changed = true; }
      }
      if (!changed) return stream;
      const second = await real(next);
      stream.getTracks().forEach((t) => t.stop());
      return second;
    } catch (e) { return stream; }
  };
})();
"#;

/// The names of the devices of one kind, with the system one first.
fn names(class: DeviceClass) -> Vec<String> {
    let Ok(found) = DeviceInformation::FindAllAsyncDeviceClass(class).and_then(|o| o.join()) else { return Vec::new() };
    let mut out: Vec<(bool, String)> = Vec::new();
    for d in found {
        let (Ok(name), Ok(default)) = (d.Name(), d.IsDefault()) else { continue };
        let name = name.to_string();
        if !name.is_empty() && !out.iter().any(|(_, n)| *n == name) {
            out.push((default, name));
        }
    }
    out.sort_by_key(|(d, _)| !*d);
    out.into_iter().map(|(_, n)| n).collect()
}

impl App {
    /// A page asked for the microphone and/or camera.
    pub(crate) fn media_asked(&mut self, tab: u32, page_host: &str, v: &Value) {
        let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
        let (audio, video) = (v.get("audio").and_then(Value::as_bool).unwrap_or(false), v.get("video").and_then(Value::as_bool).unwrap_or(false));
        if self.settings.b("block_camera") {
            self.tab_script(tab, &format!("__thorenMedia({id},{{\"deny\":true}})"));
            return;
        }
        // Chosen already on this site: the same devices again, without asking.
        if let Some((mic, cam)) = self.media_pick.get(page_host).cloned() {
            self.media_ok();
            let reply = json!({"audio": mic, "video": cam});
            self.tab_script(tab, &format!("__thorenMedia({id},{reply})"));
            return;
        }
        let proxy = self.proxy.clone();
        let host = page_host.to_string();
        std::thread::spawn(move || {
            let mics = if audio { names(DeviceClass::AudioCapture) } else { Vec::new() };
            let cams = if video { names(DeviceClass::VideoCapture) } else { Vec::new() };
            let _ = proxy.send_event(Ev::MediaDevices(tab, id, host, mics, cams));
        });
    }

    /// The devices are known: ask which to use.
    pub(crate) fn media_devices(&mut self, tab: u32, id: u64, host: String, mics: Vec<String>, cams: Vec<String>) {
        if tab != self.active || !matches!(self.mode, crate::Mode::None | crate::Mode::LinkTip | crate::Mode::Notice) {
            // Not in front: wait until the page is, by letting the request time out in the page.
            self.tab_script(tab, &format!("__thorenMedia({id},{{\"same\":true}})"));
            self.media_ok();
            return;
        }
        let what = match (!mics.is_empty(), !cams.is_empty()) {
            (true, true) => "the microphone and camera",
            (false, true) => "the camera",
            _ => "the microphone",
        };
        self.media_ask = Some((tab, id, host.clone()));
        let o = json!({
            "title": format!("{host} wants to use {what}"),
            "text": "Choose which one to use. The site can only use what you allow.",
            "pick": [
                {"key": "mic", "label": "Microphone", "items": mics},
                {"key": "cam", "label": "Camera", "items": cams},
            ],
            "buttons": [{"cmd": "media-allow", "label": "Allow"}, {"cmd": "media-block", "label": "Block"}],
        });
        let (w, _) = self.size();
        let (e, top) = (self.edge(), self.top_h());
        self.show_overlay(crate::Mode::Notice, w - e - 376.0, e + top + 8.0, 360.0, 220.0, format!("showAsk({o})"));
    }

    /// Allow or Block was pressed.
    pub(crate) fn media_answer(&mut self, allow: bool, v: &Value) {
        let Some((tab, id, host)) = self.media_ask.take() else { return };
        self.hide_overlay(true);
        if !allow {
            self.tab_script(tab, &format!("__thorenMedia({id},{{\"deny\":true}})"));
            return;
        }
        let pick = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let (mic, cam) = (pick("mic"), pick("cam"));
        self.media_pick.insert(host, (mic.clone(), cam.clone()));
        self.media_ok();
        let reply = json!({"audio": mic, "video": cam});
        self.tab_script(tab, &format!("__thorenMedia({id},{reply})"));
    }

    /// For a few seconds the engine's own question is answered yes: Thoren has already asked.
    fn media_ok(&self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        self.nav.media_ok_until.store(now + 15_000, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_devices_without_crashing() {
        // Whatever this PC has: the call must answer.
        let _ = super::names(windows::Devices::Enumeration::DeviceClass::AudioCapture);
    }
}