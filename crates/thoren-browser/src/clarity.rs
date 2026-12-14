//! Clarity: makes videos and large pictures on websites look sharper.
//!
//! A small sharpening filter is laid over each video and large picture of the page, drawn by the
//! graphics card. It is off by default, because it makes the card work a little harder. Soft, Sharp
//! and Ultra are three strengths. The player for your own files has the same control.

use crate::App;

/// Added to the top frame of every page. It waits for the browser to say how sharp to make things.
pub const SCRIPT: &str = r#"
(() => {
  if (window !== window.top) return;
  const w = window.chrome && window.chrome.webview, send = w && w.postMessage.bind(w);
  const NS = 'http://www.w3.org/2000/svg', AMOUNT = [0, 0.25, 0.55, 1];
  let level = 0, svg = null, kernel = null, watching = null;
  const filter = () => level ? 'url(#thoren-clarity) contrast(' + (1 + 0.03 * level) + ') saturate(' + (1 + 0.04 * level) + ')' : '';
  const ensure = () => {
    if (svg && svg.isConnected) return;
    svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('width', '0'); svg.setAttribute('height', '0'); svg.setAttribute('aria-hidden', 'true'); svg.style.position = 'absolute';
    svg.innerHTML = '<filter id="thoren-clarity" color-interpolation-filters="sRGB"><feConvolveMatrix order="3" preserveAlpha="true" kernelMatrix="0 0 0 0 1 0 0 0 0"/></filter>';
    kernel = svg.querySelector('feConvolveMatrix');
    (document.body || document.documentElement).appendChild(svg);
  };
  const big = (el) => el.tagName === 'VIDEO' || (el.tagName === 'IMG' && el.getBoundingClientRect().width >= 200);
  const apply = (el) => {
    if (!el || el.nodeType !== 1 || !/^(VIDEO|IMG)$/.test(el.tagName)) return;
    if (level && big(el)) {
      if (!('thorenFilter' in el.dataset)) el.dataset.thorenFilter = el.style.filter || '';
      el.style.setProperty('filter', (el.dataset.thorenFilter ? el.dataset.thorenFilter + ' ' : '') + filter(), 'important');
    } else if ('thorenFilter' in el.dataset) {
      el.style.removeProperty('filter');
      if (el.dataset.thorenFilter) el.style.filter = el.dataset.thorenFilter;
      delete el.dataset.thorenFilter;
    }
  };
  const all = () => document.querySelectorAll('video, img').forEach(apply);
  // Called by the browser with 0 (off) to 3 (Ultra).
  window.__thorenClarity = (n) => {
    level = Math.max(0, Math.min(3, n | 0));
    if (level) {
      ensure();
      const a = AMOUNT[level];
      kernel.setAttribute('kernelMatrix', [0, -a, 0, -a, 1 + 4 * a, -a, 0, -a, 0].map((x) => +x.toFixed(3)).join(' '));
      if (!watching) {
        watching = new MutationObserver((changes) => { for (const c of changes) c.addedNodes.forEach((n) => { apply(n); if (n.querySelectorAll) n.querySelectorAll('video, img').forEach(apply); }); });
        watching.observe(document.documentElement, { childList: true, subtree: true });
      }
    } else if (watching) { watching.disconnect(); watching = null; }
    all();
  };
  addEventListener('load', (e) => { if (level && e.target && e.target.tagName === 'IMG') apply(e.target); }, true);
  const ask = () => { try { send && send(JSON.stringify({ cmd: 'clarity-ask' })); } catch (e) {} };
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', ask, { once: true }); else ask();
})();
"#;

/// The strengths, by the name in the settings.
pub fn level(name: &str) -> u8 {
    match name {
        "soft" => 1,
        "sharp" => 2,
        "ultra" => 3,
        _ => 0,
    }
}

impl App {
    /// A page loaded and asks how sharp to be.
    pub(crate) fn clarity_for(&self, tab: u32) {
        let n = level(self.settings.s("clarity"));
        if n > 0 {
            self.tab_script(tab, &format!("window.__thorenClarity && __thorenClarity({n})"));
        }
    }

    /// The setting changed: every open page follows at once.
    pub(crate) fn clarity_changed(&mut self) {
        let n = level(self.settings.s("clarity"));
        if n == self.clarity_sent {
            return;
        }
        self.clarity_sent = n;
        for t in &self.tabs {
            if !crate::pages::is_internal(&t.url) {
                let _ = t.view.evaluate_script(&format!("window.__thorenClarity && __thorenClarity({n})"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_in_settings_are_strengths() {
        assert_eq!((level("off"), level("soft"), level("sharp"), level("ultra"), level("nonsense")), (0, 1, 2, 3, 0));
    }
}