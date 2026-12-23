// Thoren Copy Guard: a page may not quietly put a command on your clipboard.
// Fake "prove you are human" and "fix this error" pages copy one, then ask you to paste it into
// Run or a terminal. Copying text you selected yourself is never touched.
// Used by the Windows and Linux browsers.
(() => {
  if (window.__copyGuard) return;
  Object.defineProperty(window, '__copyGuard', { value: true });

  const RISKY = [
    /\b(powershell|pwsh)(\.exe)?\b.*(\s[-\/](e|ec|en|enc|enco|encodedcommand)\s|\s[-\/]w(in|indowstyle)?\s+(h|hidden|1)\b|\b(iex|iwr|irm|invoke-expression|invoke-webrequest|invoke-restmethod|downloadstring|downloadfile|frombase64string)\b)/,
    /\b(irm|iwr|invoke-restmethod|invoke-webrequest|curl|wget)\b[^|]*\|\s*(iex|invoke-expression)\b/,
    /\b(iex|invoke-expression)\b\s*[(&$]/,
    /\b(curl|wget)\b[^|;&]*\|\s*(sudo\s+)?(ba|z|da)?sh\b/,
    /\b(ba|z)?sh\s+(-c\s+)?["']?(\$\(|<\()\s*(curl|wget)\b/,
    /\bbase64\s+(-d|--decode)\b.*\|\s*(sudo\s+)?(ba|z|da)?sh\b/,
    /\bmshta(\.exe)?["']?\s+["']?(https?:|javascript:|vbscript:|\\\\)/,
    /\bcmd(\.exe)?["']?\s+(\/\w\s+)*\/[ck]\b.*\b(curl|powershell|mshta|bitsadmin|certutil|msiexec)\b/,
    /\bcertutil(\.exe)?\b.*[-\/]urlcache\b/,
    /\bbitsadmin(\.exe)?\s+\/transfer\b/,
    /\bmsiexec(\.exe)?\b.*\/(i|package)\s*["']?https?:/,
    /\b(rundll32|regsvr32)(\.exe)?\b.*(https?:|\\\\[\w.-]+\\)/,
    /\bconhost(\.exe)?\s+--headless\b/,
  ];

  // Scam pages hide words with ^ and ` marks, which Windows ignores.
  const risky = (text) => {
    if (typeof text !== 'string' || text.length < 8) return false;
    const plain = text.slice(0, 6000).replace(/[\^`]/g, '').replace(/\s+/g, ' ').toLowerCase();
    return RISKY.some((r) => r.test(plain));
  };

  // The wolf, drawn with shapes: a page may forbid pictures and HTML text, but not these.
  const HALF = [['M58 22L180 110L112 160L80 206Z', 0], ['M92 82L150 122L100 158Z', 2], ['M194 110L256 94V196L238 210L128 164Z', 1],
    ['M116 176L230 226L218 272L172 240L96 214Z', 0], ['M138 250L204 278L168 288Z', 1], ['M84 222L130 262L196 300L150 316L46 318L88 284Z', 2],
    ['M66 336L158 330L218 306L226 396L170 428L126 380Z', 0], ['M256 212L240 226L228 300L238 404L256 414Z', 1], ['M226 422L256 430V462L234 448Z', 2],
    ['M180 438L222 428L228 456L256 474V494Z', 0]];
  const svg = (tag, attrs, into) => {
    const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const k in attrs) e.setAttribute(k, attrs[k]);
    into.appendChild(e);
    return e;
  };
  const wolf = (into, size) => {
    const art = svg('svg', { viewBox: '12 14 488 488', width: size, height: size }, into);
    for (const [flip, shades] of [[false, ['#ffd23f', '#ffe681', '#ffbf26']], [true, ['#f0a51a', '#ffc531', '#dd8c0b']]]) {
      const half = svg('g', flip ? { transform: 'translate(512 0) scale(-1 1)' } : {}, art);
      for (const [d, shade] of HALF) svg('path', { d, fill: shades[shade] }, half);
    }
  };

  let box = null;
  const warn = (text, copyAnyway) => {
    if (box) box.remove();
    box = document.createElement('div');
    box.style.cssText = 'all:initial;position:fixed;top:14px;left:0;right:0;z-index:2147483647;display:flex;justify-content:center;pointer-events:none';
    // Closed, so the page cannot reach the buttons.
    const root = box.attachShadow({ mode: 'closed' });
    const part = (tag, css, words, into) => {
      const e = document.createElement(tag);
      e.style.cssText = css;
      if (words) e.textContent = words;
      into.appendChild(e);
      return e;
    };
    const card = part('div', 'pointer-events:auto;box-sizing:border-box;width:min(440px,94vw);overflow:hidden;border-radius:12px;background:#2c2f34;color:#eceef2;border:1px solid #41454e;box-shadow:0 12px 40px rgba(0,0,0,.45);font:13px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;text-align:left;user-select:none', '', root);
    const inside = part('div', 'padding:13px 18px 16px', '', card);
    const brand = part('div', 'display:flex;align-items:center;gap:8px;font-size:12px;font-weight:600;color:#b9bdc7', '', inside);
    wolf(brand, 16);
    part('span', '', 'Thoren Copy Guard', brand);
    part('div', 'margin-top:10px;font-size:15px;font-weight:600;line-height:1.35', 'Suspicious command blocked', inside);
    part('div', 'margin-top:5px;font-size:12.5px;color:#b9bdc7', 'This page tried to copy a command to your clipboard. If it asks you to paste it into Run, PowerShell or a terminal, it is very likely a scam.', inside);
    part('div', 'margin-top:12px;padding:8px 11px;border-radius:6px;background:#17181b;border:1px solid #3b3f47;font:11.5px/1.55 "Cascadia Mono",Consolas,monospace;color:#d6d9e0;word-break:break-all;max-height:54px;overflow:hidden;user-select:text', text.slice(0, 200), inside);
    const row = part('div', 'display:flex;gap:8px;justify-content:flex-end;flex-wrap:wrap;padding:11px 18px;border-top:1px solid #3b3f47;background:#26282d', '', card);
    const button = (words, colour, over, act) => {
      const b = part('button', 'all:initial;cursor:pointer;box-sizing:border-box;height:32px;min-width:84px;padding:0 14px;border-radius:6px;text-align:center;font:600 12.5px/30px "Segoe UI",system-ui,sans-serif;border:1px solid;transition:background-color .12s;', words, row);
      b.style.cssText += colour;
      const rest = b.style.backgroundColor;
      b.addEventListener('pointerenter', () => { b.style.backgroundColor = over; });
      b.addEventListener('pointerleave', () => { b.style.backgroundColor = rest; });
      // Only a real click counts, never one made by the page's code.
      b.addEventListener('click', (e) => { if (!e.isTrusted) return; box.remove(); box = null; act(); });
    };
    button('Copy anyway', 'color:#eceef2;background-color:#373b42;border-color:#454a53', '#424750', copyAnyway);
    button('Keep blocked', 'color:#1c1400;background-color:#eeb42b;border-color:#eeb42b', '#f7c451', () => {});
    (document.body || document.documentElement).appendChild(box);
    if (card.animate && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
      card.animate([{ opacity: 0, transform: 'translateY(-6px)' }, { opacity: 1, transform: 'none' }], { duration: 160, easing: 'ease-out' });
    }
  };

  // Kept before the page can change them.
  const Board = window.Clipboard && window.Clipboard.prototype;
  const writeText = Board && Board.writeText;
  const write = Board && Board.write;
  const later = (text) => () => { if (writeText) writeText.call(navigator.clipboard, text).catch(() => {}); };

  if (writeText) {
    Board.writeText = function (text) {
      const words = String(text);
      if (!risky(words)) return writeText.call(this, text);
      warn(words, later(words));
      return Promise.resolve();
    };
  }
  if (write) {
    Board.write = function (items) {
      const list = Array.from(items || []);
      const plain = list.find((i) => i && i.types && Array.from(i.types).includes('text/plain'));
      if (!plain) return write.call(this, list);
      return plain.getType('text/plain').then((blob) => blob.text()).then((words) => {
        if (!risky(words)) return write.call(this, list);
        warn(words, later(words));
      });
    };
  }

  // Pages that fill the clipboard from inside a "copy" event.
  const Data = window.DataTransfer && window.DataTransfer.prototype;
  const setData = Data && Data.setData;
  if (setData) {
    Data.setData = function (type, value) {
      const words = String(value);
      if (/^text(\/plain)?$/i.test(String(type)) && risky(words)) {
        warn(words, later(words));
        return;
      }
      return setData.call(this, type, value);
    };
  }

  // The older way: select hidden text, then ask the browser to copy it.
  const exec = Document.prototype.execCommand;
  Document.prototype.execCommand = function (command, ...rest) {
    if (/^(copy|cut)$/i.test(String(command))) {
      const field = this.activeElement;
      let words = '';
      if (field && typeof field.value === 'string' && typeof field.selectionStart === 'number') {
        words = field.value.slice(field.selectionStart, field.selectionEnd);
      }
      if (!words) words = String(this.getSelection ? this.getSelection() : '');
      if (risky(words)) {
        warn(words, later(words));
        return true;
      }
    }
    return exec.call(this, command, ...rest);
  };
})();
