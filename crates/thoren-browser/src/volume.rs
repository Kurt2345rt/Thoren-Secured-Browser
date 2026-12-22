//! The sound of each tab: its own volume, a speaker on the tab while it plays, and the volume
//! booster (more than 100%).
//!
//! The browser engine can only mute a page, so the volume is set by a small script in the page:
//! it scales the volume of every video and audio element (what the site asks for is kept and is
//! still what it reads back), and for more than 100% it passes the sound through a gain control.
//! Sound a site makes by other means (a game drawing its own noise) is not changed. A gain control
//! cannot be used on media from another site without its permission, so those are left alone.

use std::time::{Duration, Instant};

use serde_json::json;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows::core::HSTRING;

use crate::{gaming, App};

/// Added to every frame of every page. It asks the browser for this tab's level once loaded.
pub const SCRIPT: &str = r#"
(() => {
  if (window.__thorenVol) return;
  let tab = 1, boost = 1, ctx = null, installed = false;
  const top = window === window.top;
  const proto = HTMLMediaElement.prototype;
  const real = Object.getOwnPropertyDescriptor(proto, 'volume');
  const site = new WeakMap(), nodes = new WeakMap();
  // Every player seen, also those inside a component's own hidden tree and sounds never put on the
  // page, so a new level reaches all of them without loading the page again.
  const seen = new Set(), known = new WeakSet();
  const remember = (el) => {
    if (el instanceof HTMLMediaElement && !known.has(el)) { known.add(el); if (window.WeakRef) seen.add(new WeakRef(el)); }
  };
  const all = () => {
    document.querySelectorAll('video, audio').forEach(remember);
    for (const r of seen) { const el = r.deref(); if (el) apply(el); else seen.delete(r); }
  };
  const apply = (el) => {
    if (!(el instanceof HTMLMediaElement)) return;
    if (!site.has(el)) site.set(el, real.get.call(el));
    real.set.call(el, Math.min(1, site.get(el) * tab));
    if (boost > 1 || nodes.has(el)) lift(el);
  };
  // More than 100%: through a gain control. Only for sound the page may touch, and only once the
  // page has been used, because a sleeping audio engine would make it silent.
  const lift = (el) => {
    let n = nodes.get(el);
    if (!n) {
      if (!(navigator.userActivation && navigator.userActivation.hasBeenActive)) return;
      const src = el.currentSrc || el.src || '';
      let open = !!el.srcObject || !src;
      // A player marked crossorigin only loads media that may be processed.
      try { open = open || el.crossOrigin !== null || src.startsWith('blob:') || new URL(src, location.href).origin === location.origin; } catch (e) {}
      if (!open) return;
      try {
        ctx = ctx || new (window.AudioContext || window.webkitAudioContext)();
        const gain = ctx.createGain();
        ctx.createMediaElementSource(el).connect(gain);
        gain.connect(ctx.destination);
        n = { gain };
        nodes.set(el, n);
      } catch (e) { return; }
    }
    n.gain.gain.value = boost;
    if (ctx && ctx.state === 'suspended') ctx.resume().catch(() => {});
  };
  const install = () => {
    if (installed) return;
    installed = true;
    Object.defineProperty(proto, 'volume', {
      configurable: true, enumerable: true,
      get() { return site.has(this) ? site.get(this) : real.get.call(this); },
      set(v) { v = Math.max(0, Math.min(1, +v)); site.set(this, v); real.set.call(this, Math.min(1, v * tab)); if (boost > 1) lift(this); },
    });
    const gesture = () => { if (boost > 1) all(); };
    addEventListener('pointerdown', gesture, true);
    addEventListener('keydown', gesture, true);
  };
  const heard = (e) => { remember(e.target); if (installed) apply(e.target); };
  const play = proto.play;
  proto.play = function () { remember(this); if (installed) apply(this); return play.apply(this, arguments); };
  const shadow = Element.prototype.attachShadow;
  if (shadow) Element.prototype.attachShadow = function () { const root = shadow.apply(this, arguments); try { root.addEventListener('play', heard, true); } catch (e) {} return root; };
  document.addEventListener('play', heard, true);
  const frames = () => { for (const f of document.querySelectorAll('iframe')) { try { f.contentWindow.postMessage({ __thorenVol: [tab, boost] }, '*'); } catch (e) {} } };
  // Called by the browser: this tab's volume (0 to 1) and the booster (1 to 3).
  window.__thorenVol = (v, b) => {
    if (v === tab && b === boost && installed) return;
    tab = Math.max(0, Math.min(1, +v)); boost = Math.max(1, Math.min(3, +b));
    if (tab !== 1 || boost !== 1) install();
    if (installed) all();
    frames();
  };
  addEventListener('message', (e) => {
    const d = e.data;
    if (d && Array.isArray(d.__thorenVol) && e.source === window.parent && !top) window.__thorenVol(d.__thorenVol[0], d.__thorenVol[1]);
    else if (d && d.__thorenAsk && e.source && e.source !== window.parent) { try { e.source.postMessage({ __thorenVol: [tab, boost] }, '*'); } catch (x) {} }
  });
  if (top) {
    const w = window.chrome && window.chrome.webview;
    const ask = () => { try { w && w.postMessage(JSON.stringify({ cmd: 'volume-ask' })); } catch (e) {} };
    if (document.readyState === 'loading') addEventListener('DOMContentLoaded', ask, { once: true }); else ask();
  } else {
    try { window.parent.postMessage({ __thorenAsk: 1 }, '*'); } catch (e) {}
  }
})();
"#;

/// How often the tabs are asked whether they make sound.
const LOOK_EVERY: Duration = Duration::from_millis(700);

/// 0 to 100 as the page script wants it: 0.0 to 1.0.
pub fn level(percent: u8) -> f64 {
    f64::from(percent.min(100)) / 100.0
}

/// The booster setting (100 to 300) as 1.0 to 3.0.
pub fn boost(percent: u32) -> f64 {
    f64::from(percent.clamp(100, 300)) / 100.0
}

impl App {
    /// What a tab's page is told.
    fn volume_js(&self, tab: u32) -> String {
        let v = level(self.volumes.get(&tab).copied().unwrap_or(100));
        format!("window.__thorenVol && __thorenVol({v},{})", boost(self.settings.n("gx_boost") as u32))
    }

    /// A page loaded and asks for its level. Nothing is sent while all is as it was.
    pub(crate) fn volume_for(&self, tab: u32) {
        if self.volumes.get(&tab).is_some_and(|v| *v != 100) || self.settings.n("gx_boost") > 100 {
            self.tab_script(tab, &self.volume_js(tab));
        }
    }

    /// The slider in the tab menu.
    pub(crate) fn set_tab_volume(&mut self, tab: u32, percent: u8) {
        if self.tab_index(tab).is_none() {
            return;
        }
        self.volumes.insert(tab, percent.min(100));
        self.tab_script(tab, &self.volume_js(tab));
        // Turning it down to nothing is a mute, and turning it up again is not.
        let muted = self.tabs.iter().find(|t| t.id == tab).is_some_and(|t| t.muted);
        if percent > 0 && muted {
            self.toggle_mute(tab);
        }
    }

    pub(crate) fn tab_volume(&self, tab: u32) -> u8 {
        self.volumes.get(&tab).copied().unwrap_or(100)
    }

    /// The booster changed: every page follows.
    pub(crate) fn boost_changed(&mut self) {
        let now = self.settings.n("gx_boost") as u16;
        if now == self.boost_sent {
            return;
        }
        self.boost_sent = now;
        let ids: Vec<u32> = self.tabs.iter().filter(|t| !crate::pages::is_internal(&t.url)).map(|t| t.id).collect();
        for id in ids {
            // A page that is making sound now gets it as if it followed a click: it may only start
            // its sound engine after one, and you did click, on the slider.
            if self.audio_ids.contains(&id) {
                self.tab_script_as_click(id, &self.volume_js(id));
            } else {
                self.tab_script(id, &self.volume_js(id));
            }
        }
    }

    fn tab_script_as_click(&self, tab: u32, js: &str) {
        let Some(core) = self.tab_index(tab).and_then(|i| self.tabs[i].view.webview()) else { return };
        let args = json!({"expression": js, "userGesture": true}).to_string();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Runtime.evaluate"), &HSTRING::from(args), &done);
        }
    }

    /// Which tabs are making sound right now, for the speaker on the tab.
    pub(crate) fn watch_audio(&mut self) {
        if self.audio_looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
            return;
        }
        self.audio_looked = Some(Instant::now());
        let playing: Vec<u32> = self.tabs.iter().filter(|t| !t.asleep && gaming::playing_audio(t)).map(|t| t.id).collect();
        if playing != self.audio_ids {
            self.audio_ids = playing;
            self.last_state.clear();
            self.push_side(); // calm sounds step aside for a video
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_kept_in_range() {
        assert_eq!((level(0), level(50), level(100), level(250)), (0.0, 0.5, 1.0, 1.0));
        assert_eq!((boost(100), boost(150), boost(300), boost(900), boost(5)), (1.0, 1.5, 3.0, 3.0, 1.0));
    }
}