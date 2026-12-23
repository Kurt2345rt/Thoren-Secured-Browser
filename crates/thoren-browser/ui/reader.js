// Reader view and read aloud. Shows the article of the page alone, and reads it with a voice
// installed on this PC. Run again to close. Text from the page is only ever set as text.
(() => {
  if (window.__thorenReader) { window.__thorenReader(); return; }

  const SKIP = 'nav,aside,footer,form,button,dialog,[aria-hidden="true"],[role="navigation"],[role="complementary"]';
  const BLOCKS = 'h1,h2,h3,h4,p,li,blockquote,pre,figcaption,img';
  const clean = (t) => (t || '').replace(/\s+/g, ' ').trim();

  // The article is the element whose own paragraphs hold the most words that are not links.
  const scores = new Map();
  for (const p of document.querySelectorAll('p')) {
    const length = clean(p.innerText).length;
    if (length < 40 || p.closest(SKIP)) continue;
    const links = [...p.querySelectorAll('a')].reduce((n, a) => n + clean(a.innerText).length, 0);
    const worth = Math.max(0, length - links * 2);
    let node = p.parentElement;
    for (const share of [1, 0.6, 0.3]) {
      if (!node) break;
      scores.set(node, (scores.get(node) || 0) + worth * share);
      node = node.parentElement;
    }
  }
  const root = [...scores].sort((a, b) => b[1] - a[1]).map((s) => s[0])[0] || document.querySelector('article, main');

  const found = [], seen = new Set();
  if (root) {
    for (const el of root.querySelectorAll(BLOCKS)) {
      const skipped = el.closest(SKIP);
      if ((skipped && root.contains(skipped)) || !el.getClientRects().length) continue;
      if (el.tagName === 'IMG') {
        if (el.naturalWidth >= 300 && el.naturalHeight >= 150 && /^https?:/.test(el.currentSrc || el.src)) found.push({ tag: 'img', src: el.currentSrc || el.src, alt: el.alt });
        continue;
      }
      // A list item or quote holding paragraphs is read through them, not twice.
      if (el.querySelector('p,li')) continue;
      const text = clean(el.innerText);
      if (!text || seen.has(text) || (el.tagName === 'LI' && text.length < 25)) continue;
      seen.add(text);
      found.push({ tag: el.tagName.toLowerCase(), text });
    }
  }
  const heading = clean((document.querySelector('h1') || {}).innerText) || document.title;
  const words = found.reduce((n, b) => n + (b.text ? b.text.split(' ').length : 0), 0);

  const host = document.createElement('div');
  host.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;display:block';
  const shadow = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(
    '.page{position:fixed;inset:0;overflow:auto;overscroll-behavior:contain;background:var(--bg);color:var(--fg);font:19px/1.7 Georgia,"Segoe UI",serif;--bg:#14161c;--fg:#e6e8ee;--sub:#9aa1b2;--bar:#1d2029;--hi:#3d7bff33}' +
    '.page.light{--bg:#fbfbfd;--fg:#1c1e24;--sub:#5d6475;--bar:#fff;--hi:#3d7bff26}' +
    '.page.sepia{--bg:#f4ecd8;--fg:#433422;--sub:#7a6a52;--bar:#efe4cb;--hi:#c98a2b40}' +
    '.bar{position:sticky;top:0;display:flex;flex-wrap:wrap;gap:8px;justify-content:center;padding:10px;background:var(--bar);box-shadow:0 2px 12px #0003;font:13px "Segoe UI",sans-serif}' +
    'button,select{font:600 13px "Segoe UI",sans-serif;color:var(--fg);background:var(--bg);border:1px solid #8884;border-radius:9px;padding:7px 12px;cursor:pointer}' +
    'button:hover{border-color:#3d7bff}button.go{background:#3d7bff;border-color:#3d7bff;color:#fff}select{max-width:220px}' +
    'main{max-width:700px;margin:0 auto;padding:36px 22px 120px}' +
    'h1{font-size:1.75em;line-height:1.25;margin:0 0 6px}h2{font-size:1.35em}h3,h4{font-size:1.15em}small{display:block;color:var(--sub);font:13px "Segoe UI",sans-serif;margin-bottom:26px}' +
    '.b{border-radius:6px;padding:2px 6px;margin:0 -6px 14px;white-space:pre-wrap;overflow-wrap:anywhere}.b.now{background:var(--hi)}' +
    '.li::before{content:"• ";color:var(--sub)}.blockquote{border-left:3px solid #8886;padding-left:14px;color:var(--sub)}.pre{font:14px/1.5 Consolas,monospace}.figcaption{color:var(--sub);font-size:.85em}' +
    'img{max-width:100%;height:auto;border-radius:10px;display:block;margin:0 auto 18px}'
  );
  shadow.adoptedStyleSheets = [sheet];

  const make = (tag, text, cls, parent) => {
    const el = document.createElement(tag);
    if (text) el.textContent = text;
    if (cls) el.className = cls;
    if (parent) parent.appendChild(el);
    return el;
  };
  const read = (key, fallback) => { try { return localStorage.getItem('thoren-reader-' + key) || fallback; } catch (e) { return fallback; } };
  const keep = (key, value) => { try { localStorage.setItem('thoren-reader-' + key, value); } catch (e) {} };

  const themes = ['', 'light', 'sepia'];
  let theme = read('theme', ''), size = +read('size', '19') || 19;
  const page = make('div', '', 'page ' + theme, shadow);
  page.style.fontSize = size + 'px';
  const bar = make('div', '', 'bar', page);
  const main = make('main', '', '', page);
  make('h1', heading, '', main);
  make('small', location.hostname.replace(/^www\./, '') + (words ? ' · ' + Math.max(1, Math.round(words / 220)) + ' min read' : ''), '', main);

  // No article (a list, a video page, a shop): the words you can see are read instead.
  let blocks = found;
  if (words < 40) {
    const also = new Set();
    blocks = [...document.querySelectorAll('h1,h2,h3,p,li,figcaption,[role="heading"],yt-formatted-string')]
      .filter((el) => el.getClientRects().length && !el.closest(SKIP) && !el.querySelector('p,li,h1,h2,h3'))
      .map((el) => ({ tag: /^H[1-3]$/.test(el.tagName) ? 'h3' : 'p', text: clean(el.innerText) }))
      .filter((b) => b.text.length > 1 && b.text.length < 2000 && !also.has(b.text) && also.add(b.text))
      .slice(0, 300);
  }

  const spoken = [];
  if (!blocks.length) {
    make('div', 'Thoren found no words to read on this page.', 'b', main);
  } else {
    for (const block of blocks) {
      if (block.tag === 'img') { const img = make('img', '', '', main); img.src = block.src; img.alt = block.alt; continue; }
      if (block.tag === 'h1' && block.text === heading) continue;
      const tag = /^h/.test(block.tag) ? (block.tag === 'h1' ? 'h2' : block.tag) : 'div';
      spoken.push(make(tag, block.text, 'b ' + block.tag, main));
    }
  }

  // Reading aloud. Only voices that run on this PC, so no words are sent anywhere.
  const synth = window.speechSynthesis;
  let at = 0, turn = 0, playing = false, paused = false;
  const play = make('button', '▶ Read aloud', 'go', bar);
  const stop = make('button', '■ Stop', '', bar);
  const speed = make('select', '', '', bar);
  for (const rate of ['0.8', '1', '1.25', '1.5', '1.75']) make('option', rate + '× speed', '', speed).value = rate;
  speed.value = read('rate', '1');
  const voice = make('select', '', '', bar);
  voice.title = 'Voice';
  const local = () => (synth ? synth.getVoices().filter((v) => v.localService) : []);
  let waiting = false;
  const listVoices = () => {
    const all = local(), wanted = read('voice', '');
    // Pressed before Windows had handed over its voices: start now that they are here.
    if (waiting && all.length) { waiting = false; setTimeout(() => say(at), 0); }
    voice.textContent = '';
    for (const v of all) make('option', v.name.replace(/^Microsoft /, ''), '', voice).value = v.name;
    const lang = (document.documentElement.lang || navigator.language || 'en').slice(0, 2).toLowerCase();
    const best = all.find((v) => v.name === wanted) || all.find((v) => v.lang.toLowerCase().startsWith(lang)) || all[0];
    if (best) voice.value = best.name;
  };
  listVoices();
  if (synth) synth.addEventListener('voiceschanged', listVoices);

  const mark = (i) => spoken.forEach((el, n) => el.classList.toggle('now', n === i));
  const label = () => { play.textContent = !playing ? '▶ Read aloud' : paused ? '▶ Resume' : '❚❚ Pause'; };
  const halt = () => { turn++; playing = paused = false; if (synth) synth.cancel(); mark(-1); label(); };
  const say = (i) => {
    const mine = ++turn;
    synth.cancel();
    if (i >= spoken.length) { at = 0; halt(); return; }
    at = i; playing = true; paused = false; label(); mark(i);
    spoken[i].scrollIntoView({ block: 'center', behavior: 'smooth' });
    const u = new SpeechSynthesisUtterance(spoken[i].textContent);
    const v = local().find((x) => x.name === voice.value);
    if (!v) { halt(); waiting = !local().length; play.textContent = waiting ? 'Getting the voiceâ€¦' : 'No voice on this PC'; return; }
    u.voice = v; u.lang = v.lang; u.rate = +speed.value;
    u.onend = u.onerror = () => { if (mine === turn) say(i + 1); };
    synth.speak(u);
  };
  play.onclick = () => {
    if (!synth) { play.textContent = 'This page has no voices'; return; }
    if (!spoken.length) { play.textContent = 'Nothing to read here'; return; }
    if (!playing) say(at);
    else if (paused) { paused = false; synth.resume(); label(); }
    else { paused = true; synth.pause(); label(); }
  };
  stop.onclick = () => { at = 0; halt(); };
  speed.onchange = () => { keep('rate', speed.value); if (playing) say(at); };
  voice.onchange = () => { keep('voice', voice.value); if (playing) say(at); };
  main.addEventListener('click', (e) => { const i = spoken.indexOf(e.target); if (i >= 0 && synth && String(shadow.getSelection ? shadow.getSelection() : '') === '') say(i); });

  const resize = (by) => { size = Math.min(30, Math.max(14, size + by)); page.style.fontSize = size + 'px'; keep('size', size); };
  make('button', 'A−', '', bar).onclick = () => resize(-2);
  make('button', 'A+', '', bar).onclick = () => resize(2);
  make('button', 'Theme', '', bar).onclick = () => { theme = themes[(themes.indexOf(theme) + 1) % themes.length]; page.className = 'page ' + theme; keep('theme', theme); };

  const onKey = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
  const close = () => {
    halt();
    removeEventListener('keydown', onKey, true);
    removeEventListener('pagehide', halt);
    if (synth) synth.removeEventListener('voiceschanged', listVoices);
    host.remove();
    delete window.__thorenReader;
    delete window.__thorenRead;
  };
  make('button', '✕ Close', '', bar).onclick = close;
  addEventListener('keydown', onKey, true);
  addEventListener('pagehide', halt);
  window.__thorenReader = close;
  // "Read aloud" asked of Thoren AI: start, or go on, without pressing the button.
  window.__thorenRead = () => { if (!playing || paused) play.onclick(); };
  document.documentElement.appendChild(host);
})();
