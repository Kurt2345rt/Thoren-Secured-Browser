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
