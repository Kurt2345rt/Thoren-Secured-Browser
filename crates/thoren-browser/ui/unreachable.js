// Drawn into the blank page the engine leaves when a site cannot be loaded (unreachable.rs).
(() => {
  // Only ever into that blank page: a site's own "not found" page stays as the site made it.
  if (location.protocol !== 'chrome-error:' || window.__thorenError) return;
  window.__thorenError = true;
  const D = __DATA__;
  const root = document.documentElement;
  root.innerHTML = '<head><meta charset="utf-8"><style>' +
    ':root{color-scheme:light dark;--bg:#fff;--text:#1f2229;--sub:#4a4f5c;--muted:#737989;--line:#d5d8e0;--hover:#f1f2f5}' +
    '@media (prefers-color-scheme:dark){:root{--bg:#17181c;--text:#e8eaf0;--sub:#b9bdc9;--muted:#8a8f9e;--line:#3a3d46;--hover:#24262c}}' +
    'body{margin:0;background:var(--bg);color:var(--sub);font:14px/1.6 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}' +
    'main{max-width:600px;margin:0 auto;padding:max(48px,14vh) 24px 48px}' +
    'svg{width:48px;height:48px;fill:none;stroke:var(--muted);stroke-width:1.4;stroke-linecap:round;stroke-linejoin:round;margin-bottom:22px}' +
    'h1{margin:0 0 14px;color:var(--text);font-size:24px;font-weight:600}p{margin:0 0 12px}b{color:var(--text);font-weight:600;overflow-wrap:anywhere}' +
    'ul{margin:0 0 12px;padding-left:20px}' +
    '.code{margin-top:18px;color:var(--muted);font-size:12px}' +
    '.actions{display:flex;gap:10px;margin-top:28px}' +
    'button{height:36px;padding:0 18px;border-radius:4px;border:1px solid var(--line);background:transparent;color:var(--text);font:600 13px "Segoe UI",system-ui,sans-serif;cursor:pointer}' +
    'button:hover{background:var(--hover)}button.main{background:#3d7bff;border-color:#3d7bff;color:#fff}button.main:hover{filter:brightness(1.1)}' +
    '</style></head><body><main>' +
    '<svg viewBox="0 0 24 24"><path d="M5 3h9l5 5v13H5z"/><path d="M14 3v5h5M9.500 17c.7-1.300 4.300-1.300 5 0M9.500 12.500v.01M14.500 12.500v.01"/></svg>' +
    '<h1></h1><p class="why"></p><p class="try">Try:</p><ul></ul><p class="code"></p><div class="actions"></div></main></body>';
  const q = (s) => root.querySelector(s);
  document.title = D.host || D.title;
  q('h1').textContent = D.title;
  // The sentence names the site, in bold, wherever it says {host}.
  D.why.split('{host}').forEach((part, i) => {
    if (i) { const b = document.createElement('b'); b.textContent = D.host; q('.why').append(b); }
    q('.why').append(part);
  });
  for (const tip of D.tips) { const li = document.createElement('li'); li.textContent = tip; q('ul').append(li); }
  if (!D.tips.length) { q('.try').remove(); q('ul').remove(); }
  q('.code').textContent = D.code;
  const button = (text, main, act) => {
    const b = document.createElement('button');
    b.textContent = text;
    if (main) b.className = 'main';
    b.onclick = act;
    q('.actions').append(b);
  };
  button('Reload', true, () => location.reload());
  if (history.length > 1) button('Go back', false, () => history.back());
})();
