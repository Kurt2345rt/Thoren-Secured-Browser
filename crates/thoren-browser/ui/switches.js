/* Thoren's switches: press one, or hold it and slide the knob, and it lands on the side it is let go.
   And a double-click on a button or a row never highlights the words around it. Shared by every page. */
(() => {
  'use strict';
  const CONTROLS = 'button, a, summary, label, [role=button], [role=switch], [role=tab], .sw, .swc, .th, .tg, .lpick, .tpick, .bgc, .swatch, .chip, .opt, .row';
  // The second click of a double-click is what selects words.
  document.addEventListener('mousedown', (e) => {
    const t = e.target.closest ? e.target : e.target.parentElement;
    if (e.detail > 1 && t && t.closest(CONTROLS) && !t.closest('input, textarea, select, .secret, .selectable')) e.preventDefault();
  }, true);

  const isOn = (sw) => {
    const box = sw.querySelector('input[type=checkbox]');
    return box ? box.checked : sw.classList.contains('on');
  };
  // Which switches slide on this page. Colour swatches in the companion share a class name, so a page
  // says which of its elements are switches.
  window.ThorenSwitches = (selector) => {
    let drag = null, swallow = false;
    // A screen often draws itself again when a switch is pressed, sometimes twice while the knob is
    // still moving. Each switch's side and latest move are remembered, so a redrawn one carries the
    // move on from the same point in time instead of jumping or starting over.
    const sides = new Map();
    const moves = new Map();
    const SLIDE = 200;
    const keyOf = (sw) => {
      const box = sw.querySelector('input[type=checkbox]');
      const row = sw.closest('[data-tg], [data-widget]');
      return sw.dataset.sw || sw.dataset.set || sw.dataset.k || (box && (box.dataset.k || box.id)) || sw.id || (row && (row.dataset.tg || row.dataset.widget)) || '';
    };
    const turn = (sw, on) => {
      const box = sw.querySelector('input[type=checkbox]');
      if (box) box.checked = on; else sw.classList.toggle('on', on);
    };
    // Plays the knob (the switch's ::after, or its <i>'s) and the track from where they were.
    const slideFrom = (sw, old, now, gone) => {
      if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
      const track = sw.querySelector('input[type=checkbox] + i') || sw;
      const look = () => ({ knob: getComputedStyle(track, '::after').transform, back: getComputedStyle(track).backgroundColor });
      // The two ends are read with CSS transitions held still, or each reads as its own start.
      sw.classList.add('thoren-still');
      turn(sw, old);
      const from = look();
      turn(sw, now);
      const to = look();
      sw.classList.remove('thoren-still');
      const how = { duration: SLIDE, easing: 'cubic-bezier(.2, .8, .2, 1)', delay: -gone };
      track.animate([{ transform: from.knob }, { transform: to.knob }], { ...how, pseudoElement: '::after' });
      track.animate([{ backgroundColor: from.back }, { backgroundColor: to.back }], how);
    };
    const still = document.createElement('style');
    still.textContent = '.thoren-still, .thoren-still::after, .thoren-still i, .thoren-still i::after { transition: none !important; }';
    document.head.appendChild(still);
    // Notes which side a switch is on, and when it changed.
    const changed = (sw) => {
      const k = keyOf(sw);
      if (!k) return;
      const on = isOn(sw);
      if (sides.has(k) && sides.get(k) !== on) moves.set(k, { on, t0: performance.now() });
      sides.set(k, on);
    };
    const redrawn = (root) => {
      const found = root.matches && root.matches(selector) ? [root] : [];
      if (root.querySelectorAll) found.push(...root.querySelectorAll(selector));
      for (const sw of found) {
        changed(sw);
        const m = moves.get(keyOf(sw));
        if (!m || m.on !== isOn(sw)) continue;
        const gone = performance.now() - m.t0;
        if (gone < SLIDE) slideFrom(sw, !m.on, m.on, gone);
      }
    };
    const start = () => {
      for (const sw of document.querySelectorAll(selector)) changed(sw);
      new MutationObserver((changes) => {
        for (const c of changes) {
          if (c.type === 'attributes') { if (c.target.matches(selector)) changed(c.target); }
          else for (const n of c.addedNodes) if (n.nodeType === 1) redrawn(n);
        }
      }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
      document.addEventListener('change', (e) => { const sw = e.target.closest && e.target.closest(selector); if (sw) changed(sw); }, true);
    };
    if (document.body) start(); else addEventListener('DOMContentLoaded', start);
    const off = () => {
      drag.sw.classList.remove('drag');
      drag.sw.style.removeProperty('--p');
      drag.sw.style.removeProperty('--travel');
    };
    document.addEventListener('pointerdown', (e) => {
      const sw = e.target.closest && e.target.closest(selector);
      if (!sw || e.button !== 0 || !e.isTrusted || sw.getAttribute('aria-disabled') === 'true' || sw.querySelector('input:disabled')) return;
      drag = { sw, r: sw.getBoundingClientRect(), x0: e.clientX, id: e.pointerId, moved: false };
    }, true);
    document.addEventListener('pointermove', (e) => {
      if (!drag || e.pointerId !== drag.id) return;
      if (!drag.moved) {
        if (Math.abs(e.clientX - drag.x0) < 4) return;
        drag.moved = true;
        // The click that ends a slide still lands on the switch, even if the pointer has left it.
        try { drag.sw.setPointerCapture(drag.id); } catch (x) {}
      }
      const { r, sw } = drag, p = Math.min(1, Math.max(0, (e.clientX - r.left - r.height / 2) / (r.width - r.height)));
      sw.style.setProperty('--travel', (r.width - r.height) + 'px');
      sw.style.setProperty('--p', p.toFixed(3));
      sw.classList.add('drag');
      e.preventDefault();
    }, true);
    document.addEventListener('pointerup', (e) => {
      if (!drag || e.pointerId !== drag.id) return;
      const { sw, r, moved } = drag;
      off();
      drag = null;
      // A slide that ends where it began does nothing: the click that follows it is stopped.
      if (moved && ((e.clientX - r.left) / r.width > 0.5) === isOn(sw)) {
        swallow = true;
        setTimeout(() => { swallow = false; }, 0);
      }
    }, true);
    document.addEventListener('pointercancel', () => { if (drag) { off(); drag = null; } }, true);
    document.addEventListener('click', (e) => {
      if (swallow && e.target.closest && e.target.closest(selector)) {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
    }, true);
  };
})();
