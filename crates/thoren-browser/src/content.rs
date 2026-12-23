//! The script every page starts with. No Windows here, so the Linux browser builds this same file
//! (for its fingerprint protection) and the two can never drift apart.

/// Runs at the start of every page: Global Privacy Control, fingerprinting
/// protection and hiding of empty ad slots. `__THOREN_FP__` is replaced with true/false.
pub const CONTENT_JS: &str = r#"
(() => {
  // Once per page. The mark's name changes with every start, so it names nobody.
  if (window.__THOREN_MARK__) return; Object.defineProperty(window, '__THOREN_MARK__', { value: true });
  const fp = __THOREN_FP__, cosmetic = __THOREN_ADS__, gpc = __THOREN_GPC__, preload = __THOREN_PRELOAD__;
  if (gpc) try { Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true }); } catch (e) {}
  if (fp) {
    // A randomised fingerprint. What a page can measure is changed a little, the same way for one
    // site while Thoren is open, differently for another site, and anew after a restart.
    const site = (() => {
      let host = location.hostname;
      try { if (!host) host = window.parent.location.hostname; } catch (e) {}
      if (!host || /^[\d.]+$|:/.test(host)) return host || '';
      const p = host.split('.');
      const two = p.length > 2 && p[p.length - 1].length === 2 && /^(co|com|net|org|gov|edu|ac)$/.test(p[p.length - 2]);
      return p.slice(two ? -3 : -2).join('.');
    })();
    const seed = (() => { let h = 2166136261; const s = '__THOREN_SEED__' + site; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); } return h >>> 0; })();
    const rand = (i) => { let x = (seed ^ Math.imul(i + 1, 2654435761)) >>> 0; x ^= x << 13; x >>>= 0; x ^= x >>> 17; x ^= x << 5; return x >>> 0; };
    const pick = (list, salt) => list[rand(salt) % list.length];
    const attempt = (f) => { try { f(); } catch (e) {} };
    const fixed = (proto, name, value) => attempt(() => Object.defineProperty(proto, name, { get: () => value, configurable: true }));
    const patch = (proto, name, make) => attempt(() => { const real = proto[name]; if (real) proto[name] = make(real); });

    // Pictures. Only the last bit of a few colours changes, and only in larger reads: a colour
    // picker or a click test reading a few pixels gets them exactly.
    const dirty = (data, width, height) => {
      if (width * height < 256) return;
      const step = 23 + (seed % 17);
      for (let i = rand(1) % step; i < data.length >> 2; i += step) { const p = i * 4; if (data[p + 3]) data[p + (rand(i) % 3)] ^= 1; }
    };
    // The changes go into a copy, so the picture on the page stays as it was and reading it twice
    // cannot take them out again.
    const copy = (canvas, make) => {
      try {
        if (!canvas.width || !canvas.height) return canvas;
        const c = make(canvas.width, canvas.height), pen = c.getContext('2d');
        pen.drawImage(canvas, 0, 0);
        // getImageData, patched below, changes what it reads, once.
        const d = pen.getImageData(0, 0, c.width, c.height);
        pen.putImageData(d, 0, 0);
        return c;
      } catch (e) { return canvas; }
    };
    const onPage = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; };
    patch(window.CanvasRenderingContext2D && CanvasRenderingContext2D.prototype || {}, 'getImageData', (real) => function (...a) { const d = real.apply(this, a); attempt(() => dirty(d.data, d.width, d.height)); return d; });
    if (window.OffscreenCanvasRenderingContext2D) patch(OffscreenCanvasRenderingContext2D.prototype, 'getImageData', (real) => function (...a) { const d = real.apply(this, a); attempt(() => dirty(d.data, d.width, d.height)); return d; });
    if (window.HTMLCanvasElement) {
      patch(HTMLCanvasElement.prototype, 'toDataURL', (real) => function (...a) { return real.apply(copy(this, onPage), a); });
      patch(HTMLCanvasElement.prototype, 'toBlob', (real) => function (...a) { return real.apply(copy(this, onPage), a); });
    }
    if (window.OffscreenCanvas) patch(OffscreenCanvas.prototype, 'convertToBlob', (real) => function (...a) { return real.apply(copy(this, (w, h) => new OffscreenCanvas(w, h)), a); });

    // The graphics card: one of a few very common ones.
    const gpu = pick([
      ['Google Inc. (Intel)', 'ANGLE (Intel, Intel(R) UHD Graphics 620 (0x00005917) Direct3D11 vs_5_0 ps_5_0, D3D11)'],
      ['Google Inc. (Intel)', 'ANGLE (Intel, Intel(R) UHD Graphics 630 (0x00003E9B) Direct3D11 vs_5_0 ps_5_0, D3D11)'],
      ['Google Inc. (Intel)', 'ANGLE (Intel, Intel(R) Iris(R) Xe Graphics (0x000046A6) Direct3D11 vs_5_0 ps_5_0, D3D11)'],
      ['Google Inc. (AMD)', 'ANGLE (AMD, AMD Radeon(TM) Graphics (0x00001638) Direct3D11 vs_5_0 ps_5_0, D3D11)'],
    ], 2);
    for (const P of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) {
      if (!P) continue;
      patch(P.prototype, 'getParameter', (real) => function (p) { const v = real.call(this, p); return v && p === 37445 ? gpu[0] : v && p === 37446 ? gpu[1] : v; });
      patch(P.prototype, 'readPixels', (real) => function (...a) { real.apply(this, a); attempt(() => { if (a.length === 7 && a[6] instanceof Uint8Array && a[6].length >= a[2] * a[3] * 4) dirty(a[6], a[2], a[3]); }); });
    }

    // Sound: a ripple far too small to hear.
    const ripple = (d) => { for (let i = rand(5) % 97; i < d.length; i += 97) d[i] += d[i] * (rand(i) & 1 ? 2e-7 : -2e-7); };
    const done = new WeakMap(), fresh = (buffer, channel) => { let set = done.get(buffer); if (!set) done.set(buffer, set = new Set()); if (set.has(channel)) return false; set.add(channel); return true; };
    if (window.AudioBuffer) {
      patch(AudioBuffer.prototype, 'getChannelData', (real) => function (channel) { const d = real.call(this, channel); attempt(() => { if (fresh(this, channel | 0)) ripple(d); }); return d; });
      patch(AudioBuffer.prototype, 'copyFromChannel', (real) => function (...a) { real.apply(this, a); attempt(() => { const set = done.get(this); if (!set || !set.has(a[1] | 0)) ripple(a[0]); }); });
    }
    if (window.AnalyserNode) {
      patch(AnalyserNode.prototype, 'getFloatFrequencyData', (real) => function (out) { real.call(this, out); attempt(() => ripple(out)); });
      for (const name of ['getByteFrequencyData', 'getByteTimeDomainData']) patch(AnalyserNode.prototype, name, (real) => function (out) { real.call(this, out); attempt(() => { for (let i = rand(6) % 61; i < out.length; i += 61) if (out[i]) out[i] ^= 1; }); });
    }

    // The computer: its processor, memory, screen, system version, connection and disk.
    const cores = navigator.hardwareConcurrency || 8;
    fixed(Navigator.prototype, 'hardwareConcurrency', Math.min(cores, pick([4, 6, 8], 3)));
    fixed(Navigator.prototype, 'deviceMemory', pick([4, 8], 4));
    attempt(() => { delete Navigator.prototype.getBattery; });
    if (window.Screen) {
      // The room taken by the taskbar says which computer this is.
      attempt(() => Object.defineProperty(Screen.prototype, 'availWidth', { get() { return this.width; }, configurable: true }));
      attempt(() => Object.defineProperty(Screen.prototype, 'availHeight', { get() { return this.height; }, configurable: true }));
      fixed(Screen.prototype, 'availLeft', 0);
      fixed(Screen.prototype, 'availTop', 0);
    }
    if (window.NavigatorUAData) patch(NavigatorUAData.prototype, 'getHighEntropyValues', (real) => function (hints) { return real.call(this, hints).then((v) => { if ('platformVersion' in v) v.platformVersion = '15.0.0'; if ('model' in v) v.model = ''; return v; }); });
    if (window.NetworkInformation) { fixed(NetworkInformation.prototype, 'effectiveType', '4g'); fixed(NetworkInformation.prototype, 'downlink', 10); fixed(NetworkInformation.prototype, 'rtt', 50); }
    if (window.StorageManager) patch(StorageManager.prototype, 'estimate', (real) => function () { return real.call(this).then((v) => Object.assign(v, { quota: Math.min(v.quota, 4294967296) })); });
  }
  if (preload && window.top === window && /^https?:$/.test(location.protocol)) {
    // Links that could do something just by being opened are never loaded early.
    const skip = ['logout', 'log-out', 'signout', 'sign-out', 'delete', 'remove', 'unsubscribe', 'checkout', 'cart', 'download'].map((w) => ({ href_matches: '/*' + w + '*' }));
    const rules = () => {
      try {
        if (!document.head || !HTMLScriptElement.supports || !HTMLScriptElement.supports('speculationrules') || document.querySelector('script[type="speculationrules"]')) return;
        const s = document.createElement('script');
        s.type = 'speculationrules';
        // Links with a ? are left out by what the link says: a URL pattern for "has a query" also
        // matches an empty one, so it left out every link.
        s.textContent = JSON.stringify({ prefetch: [{ where: { and: [{ href_matches: '/*' }, { not: { or: skip } }, { not: { selector_matches: '[href*="?"], [rel~="nofollow"], [download], [data-method]' } }] }, eagerness: 'moderate' }] });
        document.head.appendChild(s);
      } catch (e) {}
    };
    if (document.readyState === 'loading') addEventListener('DOMContentLoaded', rules, { once: true }); else rules();
    // Another site: only connect to it, and only once you press the mouse on the link.
    const joined = new Set();
    addEventListener('pointerdown', (e) => {
      const a = e.isTrusted && e.button === 0 && e.target && e.target.closest && e.target.closest('a[href]');
      if (!a || !/^https?:$/.test(a.protocol) || a.origin === location.origin || joined.has(a.origin) || joined.size > 8) return;
      joined.add(a.origin);
      const l = document.createElement('link');
      l.rel = 'preconnect'; l.href = a.origin;
      (document.head || document.documentElement).appendChild(l);
    }, { capture: true, passive: true });
  }
  if (cosmetic && window.top === window) {
    const css = `ins.adsbygoogle,[id^="google_ads_iframe"],[id^="div-gpt-ad"],iframe[src*="doubleclick.net"],iframe[src*="googlesyndication"],.ad-slot,.adslot,.ad-banner,.advertisement,.sponsored-ad,amp-ad,[data-ad-slot],[data-google-query-id]{display:none!important}`;
    const add = () => { const s = document.createElement('style'); s.id = '__thoren_cosmetic'; s.textContent = css; (document.head || document.documentElement).appendChild(s); };
    if (document.documentElement) add(); else addEventListener('DOMContentLoaded', add);
  }
})();
"#;

pub fn content_script(fingerprint: bool, ads: bool, gpc: bool, preload: bool, private: bool) -> String {
    let b = |v: bool| if v { "true" } else { "false" };
    // One secret for this run of Thoren. A private tab gets its own, so it cannot be matched to the
    // others.
    static RUN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    // Unpredictable without a new dependency: the standard library keys each of these at random.
    let secret = || std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), std::time::SystemTime::now());
    let run = *RUN.get_or_init(secret);
    let seed = format!("{:016x}", if private { secret() } else { run });
    CONTENT_JS
        .replace("__THOREN_FP__", b(fingerprint))
        .replace("__THOREN_ADS__", b(ads))
        .replace("__THOREN_GPC__", b(gpc))
        .replace("__THOREN_PRELOAD__", b(preload))
        .replace("__THOREN_SEED__", &seed)
        .replace("__THOREN_MARK__", &format!("_{:016x}", run.wrapping_mul(0x9E37_79B9_7F4A_7C15)))
}
