/* The Privacy Policy and the Terms of use, shown on a sheet over the page that asks for them.
   The words are PRIVACY.md and TERMS.md: the same files people read on GitHub. */
(() => {
  const esc = (t) => t.replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c]));
  const readable = (text) => {
    let out = '', list = false;
    for (const line of text.split(/\r?\n/)) {
      const item = line.startsWith('- ');
      if (list && !item) out += '</ul>';
      if (!list && item) out += '<ul>';
      list = item;
      if (item) out += '<li>' + esc(line.slice(2)) + '</li>';
      else if (line.startsWith('## ')) out += '<h3>' + esc(line.slice(3)) + '</h3>';
      else if (line.startsWith('# ')) out += '<h2>' + esc(line.slice(2)) + '</h2>';
      else if (line.trim()) out += '<p>' + esc(line) + '</p>';
    }
    return out + (list ? '</ul>' : '');
  };
  const style = document.createElement('style');
  style.textContent = '#legal { position: fixed; inset: 0; z-index: 50; display: flex; align-items: center; justify-content: center; background: #000a; }' +
    '#legal > div { width: min(640px, calc(100% - 40px)); height: min(78vh, 700px); display: flex; flex-direction: column; background: var(--panel); border: 1px solid var(--line); border-radius: 10px; text-align: left; }' +
    '#legal article { flex: 1; min-height: 0; overflow: auto; padding: 8px 24px 16px; font-size: 13px; line-height: 1.6; color: var(--sub); user-select: text; }' +
    '#legal h2 { color: var(--text); font-size: 19px; margin: 14px 0 6px; } #legal h3 { color: var(--text); font-size: 14px; margin: 18px 0 6px; } #legal ul { padding-left: 18px; }' +
    '#legal footer { display: flex; justify-content: flex-end; padding: 10px 16px; border-top: 1px solid var(--line); min-height: 0; }' +
    '#legal footer button { height: 34px; padding: 0 18px; min-width: 90px; border-radius: 8px; border: 1px solid var(--line); background: var(--raised); color: var(--text); font-weight: 600; }';
  document.head.appendChild(style);
  const close = () => { const e = document.getElementById('legal'); if (e) e.remove(); };
  window.showLegal = async (which) => {
    close();
    const sheet = document.createElement('div');
    sheet.id = 'legal';
    sheet.innerHTML = '<div role="dialog" aria-modal="true"><article></article><footer><button>Close</button></footer></div>';
    sheet.addEventListener('click', (e) => { e.stopPropagation(); if (e.target === sheet || e.target.closest('button')) close(); });
    document.body.appendChild(sheet);
    const words = await fetch(which === 'terms' ? 'terms.md' : 'privacy.md').then((r) => r.text()).catch(() => 'It could not be loaded.');
    sheet.querySelector('article').innerHTML = readable(words);
  };
  addEventListener('keydown', (e) => { if (e.key === 'Escape') close(); });
})();
