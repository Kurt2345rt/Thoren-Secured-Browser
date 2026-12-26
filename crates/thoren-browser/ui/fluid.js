/* Fluid highlights, shared by Thoren's screens: a soft light that follows the pointer over cards and
   rows, pills that glide to the chosen tab or choice, and sliders that move smoothly to their stop. */
(() => {
  'use strict';
  document.addEventListener('pointermove', (e) => {
    const t = e.target.closest && e.target.closest('.lit, .btn, .nbtn, .btns button, .wide');
    if (!t) return;
    const r = t.getBoundingClientRect();
    t.style.setProperty('--mx', (e.clientX - r.left) + 'px');
    t.style.setProperty('--my', (e.clientY - r.top) + 'px');
  }, { passive: true });

  // Each pill's latest move: from where, to where, and when. A screen often draws itself again
  // while a pill is still moving, so the new pill carries on from the same point in time.
  const moves = new Map();
  const MOVE = 220;
  const CURVE = 'cubic-bezier(.2, .8, .2, 1)';
  const same = (a, b) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;
  // Tabs are often drawn while their panel is still closed, when nothing has a size yet, and a change
  // of font resizes their words without resizing the row. So the row and each button are watched.
  const watched = new WeakMap();
  const rows = new Set();
  const sizes = typeof ResizeObserver === 'function' ? new ResizeObserver((entries) => {
    for (const e of entries) {
      const box = e.target.classList.contains('glide-row') ? e.target : e.target.parentElement;
      const w = box && watched.get(box);
      if (w && box.offsetWidth) glide(box, w.key, w.line);
    }
  }) : null;
  const watch = (box, key, line) => {
    watched.set(box, { key, line });
    box.classList.add('glide-row');
    rows.add(box);
    if (!sizes) return;
    sizes.observe(box);
    for (const c of box.children) if (!c.classList.contains('glide')) sizes.observe(c);
  };
  const again = () => {
    for (const box of rows) {
      if (!box.isConnected) { rows.delete(box); continue; }
      const w = watched.get(box);
      if (w && box.offsetWidth) glide(box, w.key, w.line);
    }
  };
  if (document.fonts) document.fonts.addEventListener('loadingdone', again);
  window.ThorenGlide = (box, key, line) => {
    if (!box) return;
    watch(box, key, line);
    glide(box, key, line);
  };
  const glide = (box, key, line) => {
    const on = box.querySelector(':scope > .on');
    let pill = box.querySelector(':scope > .glide');
    if (!on) { if (pill) pill.style.width = '0px'; return; }
    if (!pill) {
      pill = document.createElement('span');
      pill.className = 'glide' + (line ? ' line' : '') + (box.hasAttribute('data-glide') || line ? '' : ' auto');
      pill.setAttribute('aria-hidden', 'true');
      box.prepend(pill);
    }
    const to = { x: on.offsetLeft, y: on.offsetTop, w: on.offsetWidth, h: on.offsetHeight };
    if (!to.w) return; // not on screen yet (the watcher places it)
    const at = to.x + ',' + to.y + ',' + to.w + ',' + to.h;
    if (pill.dataset.at === at) return;
    pill.dataset.at = at;
    const frame = (p) => {
      const f = { width: p.w + 'px', transform: 'translate(' + p.x + 'px,' + (line ? 0 : p.y) + 'px)' };
      if (!line) f.height = p.h + 'px';
      return f;
    };
    const now = performance.now();
    let m = moves.get(key);
    if (!m || !same(m.to, to)) {
      // The first place a pill has is simply where it is: it never slides in from the corner.
      m = { from: m ? m.to : to, to, t0: m ? now : -1e9 };
      moves.set(key, m);
    }
    for (const a of pill.getAnimations()) a.cancel();
    Object.assign(pill.style, frame(to));
    const gone = now - m.t0;
    if (gone >= MOVE || same(m.from, to) || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    pill.animate([frame(m.from), frame(to)], { duration: MOVE, easing: CURVE, delay: -gone });
    // The word under an arriving accent pill darkens as it arrives, not before.
    const other = pill.classList.contains('auto') && box.querySelector(':scope > button:not(.on)');
    if (other) on.animate([{ color: getComputedStyle(other).color }, { color: getComputedStyle(on).color }], { duration: MOVE, delay: -gone });
  };
  // Every row of choices (.seg, .seg3) gets a gliding pill, however its screen draws it.
  const keyOf = (box) => {
    const b = box.querySelector(':scope > button');
    return 'seg-' + (box.id || (b && (b.dataset.seg || b.dataset.k || b.dataset.s || b.dataset.sound || b.textContent)) || '');
  };
  const pickers = (root) => {
    const found = root.matches && root.matches('.seg, .seg3') ? [root] : [];
    if (root.querySelectorAll) found.push(...root.querySelectorAll('.seg, .seg3'));
    for (const box of found) if (!box.hasAttribute('data-glide') && !watched.has(box)) window.ThorenGlide(box, keyOf(box), false);
  };

  const fill = (input) => {
    const min = +input.min || 0, max = +input.max || 100;
    input.style.setProperty('--fill', ((input.value - min) / (max - min) * 100) + '%');
  };
  window.ThorenFill = (root) => { for (const i of (root || document).querySelectorAll('input.fx')) fill(i); };
  document.addEventListener('input', (e) => { if (e.target.matches && e.target.matches('input.fx')) fill(e.target); }, true);

  // A slider with named stops glides from one to the next, and carries on if the screen redraws it.
  // The screen's own code always reads a whole stop: the step goes back to 1 before it hears of a
  // change.
  const STOPS = 'input[type=range][data-sn], input[type=range][data-fps]';
  const stopKey = (i) => i.dataset.sn || 'fps';
  const travel = new Map();
  const moving = new WeakMap();
  const SLIDE = 200;
  const run = (input) => {
    const key = stopKey(input);
    cancelAnimationFrame(moving.get(input));
    const step = () => {
      const m = travel.get(key), p = Math.min(1, (performance.now() - m.t0) / SLIDE);
      input.step = p < 1 ? 'any' : '1';
      input.value = p < 1 ? m.from + (m.to - m.from) * (1 - Math.pow(1 - p, 3)) : m.to;
      fill(input);
      if (p < 1 && input.isConnected) moving.set(input, requestAnimationFrame(step));
    };
    step();
  };
  // Notes where the slider now stands. True while it still has some way to travel.
  const heading = (key, to) => {
    const m = travel.get(key);
    if (!m) { travel.set(key, { from: to, to, t0: -1e9 }); return false; }
    if (m.to !== to) { travel.set(key, { from: m.to, to, t0: performance.now() }); return true; }
    return performance.now() - m.t0 < SLIDE;
  };
  for (const kind of ['input', 'change']) {
    document.addEventListener(kind, (e) => {
      const i = e.target;
      if (!i.matches || !i.matches(STOPS)) return;
      cancelAnimationFrame(moving.get(i));
      // Letting go in the middle of a glide must not save the stop it is passing.
      const m = travel.get(stopKey(i));
      i.step = '1';
      if (kind === 'change' && m) i.value = m.to;
      if (heading(stopKey(i), +i.value) && !matchMedia('(prefers-reduced-motion: reduce)').matches) requestAnimationFrame(() => run(i));
    }, true);
  }
  const stops = (root) => {
    const found = root.matches && root.matches(STOPS) ? [root] : [];
    if (root.querySelectorAll) found.push(...root.querySelectorAll(STOPS));
    for (const i of found) if (heading(stopKey(i), +i.value)) run(i);
  };

  // Dragging a slider with stops: the knob stays under the pointer and settles on the nearest stop
  // when it is let go. The screen's own code hears of a whole stop, once.
  let held = null;
  const under = (input, x) => {
    const r = input.getBoundingClientRect(), knob = 18;
    const p = Math.min(1, Math.max(0, (x - r.left - knob / 2) / (r.width - knob)));
    return +input.min + p * (+input.max - +input.min);
  };
  const follow = (input, value) => {
    input.step = 'any';
    input.value = value;
    fill(input);
    const near = Math.round(value);
    input.parentNode.querySelectorAll('.ticks span').forEach((s, j) => s.classList.toggle('on', j === near));
  };
  const rest = (input, target, from) => {
    const start = +input.value, t0 = performance.now();
    const step = () => {
      const p = Math.min(1, (performance.now() - t0) / 130);
      if (p < 1 && input.isConnected) {
        follow(input, start + (target - start) * (1 - Math.pow(1 - p, 3)));
        moving.set(input, requestAnimationFrame(step));
        return;
      }
      input.step = '1';
      input.value = target;
      fill(input);
      travel.set(stopKey(input), { from: target, to: target, t0: -1e9 });
      if (target !== from) for (const kind of ['input', 'change']) input.dispatchEvent(new Event(kind, { bubbles: true }));
    };
    step();
  };
  document.addEventListener('pointerdown', (e) => {
    const i = e.target.closest && e.target.closest(STOPS);
    if (!i || e.button !== 0 || i.disabled) return;
    e.preventDefault(); // the engine's own drag would jump from stop to stop
    i.focus({ preventScroll: true });
    try { i.setPointerCapture(e.pointerId); } catch (x) {}
    cancelAnimationFrame(moving.get(i));
    const m = travel.get(stopKey(i));
    held = { i, id: e.pointerId, x: e.clientX, from: m ? m.to : Math.round(+i.value), dragged: false };
  }, true);
  document.addEventListener('pointermove', (e) => {
    if (!held || e.pointerId !== held.id) return;
    if (!held.dragged && Math.abs(e.clientX - held.x) < 3) return;
    held.dragged = true;
    follow(held.i, under(held.i, e.clientX));
  }, true);
  const release = (e) => {
    if (!held || e.pointerId !== held.id) return;
    const { from, dragged } = held;
    // A screen that drew itself again mid-drag has a new slider of the same name.
    const i = held.i.isConnected ? held.i : document.querySelector(held.i.dataset.sn ? 'input[data-sn="' + held.i.dataset.sn + '"]' : 'input[data-fps]') || held.i;
    const where = +held.i.value;
    held = null;
    // A press without a drag glides to the stop nearest the press.
    rest(i, Math.round(dragged ? where : under(i, e.clientX)), from);
  };
  document.addEventListener('pointerup', release, true);
  document.addEventListener('pointercancel', release, true);
  if (typeof MutationObserver === 'function') {
    const watchPage = () => new MutationObserver((changes) => {
      for (const c of changes) {
        if (c.type === 'attributes') {
          const box = c.target.parentElement;
          const w = box && watched.get(box);
          if (w) glide(box, w.key, w.line);
          continue;
        }
        for (const n of c.addedNodes) if (n.nodeType === 1 && !n.classList.contains('glide')) { pickers(n); stops(n); }
      }
    }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
    const start = () => { watchPage(); pickers(document.body); stops(document.body); };
    if (document.body) start(); else addEventListener('DOMContentLoaded', start);
  }

  // A slider being dragged sends its value once a frame at most, and says when it is let go.
  let waiting = null;
  window.ThorenLive = (post, key, value) => {
    const first = !waiting;
    waiting = [key, value];
    if (first) requestAnimationFrame(() => { const [k, v] = waiting; waiting = null; post({ cmd: 'glass-live', key: k, value: v }); });
  };
})();
