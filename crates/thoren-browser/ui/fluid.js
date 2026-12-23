/* Fluid highlights, shared by the new tab page and Settings: a soft light that follows the pointer
   over cards and rows, a pill that glides to the chosen tab, and sliders whose filled part follows
   the thumb. */
(() => {
  'use strict';
  document.addEventListener('pointermove', (e) => {
    const t = e.target.closest && e.target.closest('.lit');
    if (!t) return;
    const r = t.getBoundingClientRect();
    t.style.setProperty('--mx', (e.clientX - r.left) + 'px');
    t.style.setProperty('--my', (e.clientY - r.top) + 'px');
  }, { passive: true });

  // Where each pill was last, so a redrawn row of tabs still glides from there.
  const last = new Map();
  // Tabs are often drawn while their panel is still closed, when nothing has a size yet. Each row
  // is watched, so its pill is put in place as soon as it can be, and again when the row resizes.
  const watched = new WeakMap();
  const watch = (box, key, line) => {
    if (watched.has(box)) return;
    watched.set(box, 0);
    new ResizeObserver(() => { if (box.offsetWidth && box.offsetWidth !== watched.get(box)) glide(box, key, line); }).observe(box);
  };
  window.ThorenGlide = (box, key, line) => {
    if (!box) return;
    watch(box, key, line);
    glide(box, key, line);
  };
  const glide = (box, key, line) => {
    const on = box.querySelector(':scope > .on');
    if (!on) return;
    let pill = box.querySelector(':scope > .glide');
    if (!pill) {
      pill = document.createElement('span');
      pill.className = 'glide' + (line ? ' line' : '');
      pill.setAttribute('aria-hidden', 'true');
      box.prepend(pill);
    }
    const to = { x: on.offsetLeft, y: on.offsetTop, w: on.offsetWidth, h: on.offsetHeight };
    if (!to.w) return; // not on screen yet (the watcher places it)
    watched.set(box, box.offsetWidth);
    const place = (p) => {
      pill.style.width = p.w + 'px';
      if (!line) pill.style.height = p.h + 'px';
      pill.style.transform = 'translate(' + p.x + 'px,' + (line ? 0 : p.y) + 'px)';
    };
    // A new pill starts where the last one was, or right on the chosen tab: never sliding in
    // from the corner.
    pill.style.transition = 'none';
    place(last.get(key) || to);
    pill.getBoundingClientRect();
    pill.style.transition = '';
    place(to);
    last.set(key, to);
  };

  const fill = (input) => {
    const min = +input.min || 0, max = +input.max || 100;
    input.style.setProperty('--fill', ((input.value - min) / (max - min) * 100) + '%');
  };
  window.ThorenFill = (root) => { for (const i of (root || document).querySelectorAll('input.fx')) fill(i); };
  document.addEventListener('input', (e) => { if (e.target.matches && e.target.matches('input.fx')) fill(e.target); }, true);

  // A slider being dragged sends its value once a frame at most, and says when it is let go.
  let waiting = null;
  window.ThorenLive = (post, key, value) => {
    const first = !waiting;
    waiting = [key, value];
    if (first) requestAnimationFrame(() => { const [k, v] = waiting; waiting = null; post({ cmd: 'glass-live', key: k, value: v }); });
  };
})();
