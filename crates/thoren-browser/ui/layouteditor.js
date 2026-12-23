/* The layout editor in Settings: a small browser you arrange by dragging. Tabs, address bar,
   bookmarks, sidebar and side panel snap to an edge, edges pull to a size and catch on the standard
   ones, and the toolbar's buttons are arranged in a row of their own. It is a drawing: Thoren
   changes only when Apply is pressed, and leaving with changes asks first. */
window.ThorenLayoutEditor = (() => {
  'use strict';
  const VW = 1100, VH = 640, TITLE_H = 32; // the pretend window, in pixels
  const SIDE = { icons: 48, labels: 76, names: 212, grid: 212, float: 62 };
  const SIDE_NAME = { off: 'Off', icons: 'Icons', labels: 'Labels', names: 'Names', grid: 'Tiles', float: 'Floating' };
  const DENSITY = { compact: [36, 38], comfortable: [40, 44], spacious: [44, 50] };
  const NAV = ['back', 'fwd', 'reload', 'home'];
  const REST = ['shields', 'gx', 'bmk', 'dl', 'cast', 'ext', 'who'];
  const NAMES = { back: 'Back', fwd: 'Forward', reload: 'Reload', home: 'Home', shields: 'Shields', gx: 'Gaming', bmk: 'Bookmarks', dl: 'Downloads', cast: 'Cast', ext: 'Extensions', who: 'Profile' };
  const FLAG = { back: 'show_back_btn', fwd: 'show_fwd_btn', reload: 'show_reload_btn', home: 'show_home', shields: 'show_shields_btn', gx: 'show_gaming_btn', bmk: 'show_bookmarks_btn',
    dl: 'show_downloads_btn', cast: 'show_cast_btn', ext: 'show_extensions_btn', who: 'show_profile_btn' };
  // What each handle and slider sets: smallest, largest, step, how near a stop catches, the stops.
  const SIZES = {
    tabsH: { name: 'Tab strip', min: 30, max: 56, step: 2, near: 1.4, stops: { 36: 'Compact', 40: 'Standard', 44: 'Spacious' } },
    barH: { name: 'Address bar', min: 36, max: 60, step: 2, near: 1.4, stops: { 38: 'Compact', 44: 'Standard', 50: 'Spacious' } },
    marksH: { name: 'Bookmarks bar', min: 26, max: 44, step: 2, near: 1.4, stops: { 32: 'Standard' } },
    tabW: { name: 'Tab width', min: 120, max: 320, step: 4, near: 7, stops: { 160: 'Small', 232: 'Standard', 300: 'Large' } },
    colW: { name: 'Tab column', min: 160, max: 320, step: 4, near: 7, stops: { 180: 'Narrow', 220: 'Standard', 280: 'Wide' } },
    drawerW: { name: 'Side panel', min: 300, max: 640, step: 4, near: 9, stops: { 372: 'Standard', 480: 'Wide' } },
    gap: { name: 'Page margin', min: 0, max: 16, step: 1, near: 1.2, stops: { 0: 'None', 8: 'Floating', 12: 'Roomy' } },
    radius: { name: 'Page corners', min: 0, max: 18, step: 1, near: 1.2, stops: { 0: 'Square', 10: 'Soft', 14: 'Round' } },
  };
  // Where each piece can be dropped while you drag it: left, top, width and height, and its name.
  const ZONES = {
    tabs: [['full', 0, 0, 170, 104, 'Full-height sidebar'], ['top', 176, 0, 924, 104, 'Tabs on top'], ['bottom', 0, 536, 1100, 104, 'Tabs at the bottom'],
      ['left', 0, 110, 240, 420, 'Tabs on the left'], ['right', 860, 110, 240, 420, 'Tabs on the right']],
    bar: [['top', 0, 0, 1100, 150, 'Address bar on top'], ['bottom', 0, 490, 1100, 150, 'Address bar at the bottom']],
    marks: [['top', 0, 0, 1100, 120, 'Bookmarks at the top'], ['with', 250, 250, 600, 140, 'With the address bar'], ['bottom', 0, 520, 1100, 120, 'Bookmarks at the bottom']],
    side: [['left', 0, 0, 340, 640, 'Sidebar on the left'], ['right', 760, 0, 340, 640, 'Sidebar on the right']],
    panel: [['left', 0, 0, 420, 640, 'Panel on the left'], ['right', 680, 0, 420, 640, 'Panel on the right']],
  };
  const STANDARD = { density: 'comfortable', show_bookmarks_bar: true, show_home: true, tab_width: 232, vertical_width: 220, drawer_width: 372, side_on: false, side_style: 'icons',
    home_layout: 'center', toolbar_left: 'back,fwd,reload,home', toolbar_order: '', marks_place: 'with', newtab_clock: true, newtab_stats: true, newtab_sites: 'shortcuts', newtab_widgets: false, newtab_companion: true };
  const ICON = {
    back: 'M14 6l-6 6 6 6', fwd: 'M10 6l6 6-6 6', reload: 'M19 12a7 7 0 1 1-2.1-5M19 4v4h-4', home: 'M4 11l8-7 8 7M6.5 9.5V20h11V9.5',
    shields: 'M12 3l7 3v5.5c0 4.6-3 7.9-7 9.5-4-1.6-7-4.9-7-9.5V6z', gx: 'M8 8h8a5 5 0 0 1 4.6 7c-.8 2.2-3 2.6-4.3.9L15 14H9l-1.300 1.900c-1.300 1.700-3.500 1.300-4.300-.9A5 5 0 0 1 8 8zM8 10v3M6.500 11.500h3',
    bmk: 'M7 4h10v16l-5-3.600L7 20z', dl: 'M12 4v11M7.500 11l4.500 4.500 4.500-4.500M5 20h14', cast: 'M3 8V5h18v14h-7M3 12a7 7 0 0 1 7 7M3 16a3 3 0 0 1 3 3M3 19.500h.01',
    ext: 'M10 4a2 2 0 0 1 4 0v2h4v4h-1.500a2.500 2.500 0 0 0 0 5H18v5H6v-5H4.500a2.500 2.500 0 0 1 0-5H6V6h4z', who: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM5 20c.8-3.500 3.600-5 7-5s6.200 1.500 7 5',
    panel: 'M4 5h16v14H4zM15 5v14', menu: 'M5 7h14M5 12h14M5 17h14', lock: 'M7.5 11V8a4.5 4.5 0 0 1 9 0v3M6 11h12v9H6z', plus: 'M12 6v12M6 12h12', x: 'M7 7l10 10M17 7L7 17',
  };
  const svg = (name) => '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="' + ICON[name] + '"/></svg>';
  const esc = (t) => String(t).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const copy = (o) => JSON.parse(JSON.stringify(o));
  const isVertical = (d) => d.tabs === 'left' || d.tabs === 'right' || d.tabs === 'full';

  let root = null, state = null, send = null, reload = null;
  let draft = null, base = null, undo = null, drag = null, showPanel = false, styled = false, told = false;
  // Linux shows the same designer with the parts it has: no column of tabs, sidebar styles, page
  // margins and corners, casting, extensions or profiles.
  let windows = true;
  const WIN_ONLY = ['cast', 'ext', 'who'], WIN_SIZES = ['colW', 'sideW', 'gap', 'radius'];
  const zonesOf = (what) => ZONES[what].filter(([z]) => windows || what !== 'tabs' || z === 'top' || z === 'bottom');

  /* ---- settings to the drawing and back */
  function sides(left, right) {
    const seen = new Set(), all = [...NAV, ...REST];
    const take = (text) => String(text || '').split(',').filter((b) => all.includes(b) && !seen.has(b) && seen.add(b));
    const before = take(left), after = take(right);
    for (const b of NAV) if (!seen.has(b) && seen.add(b)) before.push(b);
    for (const b of REST) {
      if (seen.has(b)) continue;
      seen.add(b);
      const who = after.indexOf('who');
      if ((b === 'cast' || b === 'ext') && who >= 0) after.splice(who, 0, b); else after.push(b);
    }
    return [before, after];
  }
  function read(s) {
    const [strip, bar] = DENSITY[s.density] || DENSITY.comfortable;
    const [before, after] = sides(s.toolbar_left === undefined ? 'back,fwd,reload,home' : s.toolbar_left, s.toolbar_order);
    const has = (b) => windows || !WIN_ONLY.includes(b);
    const off = [...before, ...after].filter((b) => has(b) && s[FLAG[b]] === false);
    const shown = (list) => list.filter((b) => has(b) && !off.includes(b));
    return {
      tabs: !s.vertical_tabs ? (s.tabs_bottom ? 'bottom' : 'top') : s.vertical_right ? 'right' : s.vertical_full ? 'full' : 'left',
      small: !!s.vertical_small, colW: s.vertical_width || 220, tabW: s.tab_width || 232,
      tabsH: s.tabs_height >= 30 ? s.tabs_height : strip, barH: s.bar_height >= 36 ? s.bar_height : bar, marksH: s.marks_height >= 26 ? s.marks_height : 32,
      barAt: s.bar_bottom ? 'bottom' : 'top', edge: s.bar_edge ? 'bar' : 'tabs', marks: !s.show_bookmarks_bar ? 'off' : s.marks_place || 'with',
      buttons: s.wc_left ? 'left' : 'right', url: s.url_center ? 'center' : 'full',
      side: s.side_on ? s.side_style || 'icons' : 'off', style: s.side_style || 'icons', sideAt: s.side_right ? 'right' : 'left', panelAt: s.drawer_left ? 'left' : 'right',
      gap: s.page_gap || 0, radius: s.rounded_content ? s.corner_radius || 10 : 0, corner: s.corner_radius || 10, drawerW: s.drawer_width || 372,
      left: shown(before), right: shown(after), off, layout: s.home_layout || 'center',
      clock: s.newtab_clock !== false, stats: s.newtab_stats !== false, sites: s.newtab_sites !== 'off', siteKind: s.newtab_sites && s.newtab_sites !== 'off' ? s.newtab_sites : 'shortcuts',
      widgets: !!s.newtab_widgets, cub: s.newtab_companion !== false,
    };
  }
  function write(d) {
    const dense = Object.keys(DENSITY).find((k) => DENSITY[k][0] === d.tabsH && DENSITY[k][1] === d.barH);
    const out = {
      vertical_tabs: isVertical(d), vertical_full: d.tabs === 'full', vertical_right: d.tabs === 'right', vertical_small: isVertical(d) && d.small, vertical_width: d.colW, tab_width: d.tabW,
      tabs_bottom: d.tabs === 'bottom', bar_bottom: d.barAt === 'bottom', bar_edge: d.edge === 'bar', show_bookmarks_bar: d.marks !== 'off', marks_place: d.marks === 'off' ? 'with' : d.marks,
      wc_left: d.buttons === 'left', url_center: d.url === 'center', side_on: d.side !== 'off', side_right: d.sideAt === 'right', drawer_left: d.panelAt === 'left',
      tabs_height: dense ? 0 : d.tabsH, bar_height: dense ? 0 : d.barH, marks_height: d.marksH === 32 ? 0 : d.marksH, page_gap: d.gap,
      rounded_content: d.radius > 0, corner_radius: d.radius > 0 ? Math.max(4, d.radius) : d.corner, drawer_width: d.drawerW,
      toolbar_left: d.left.join(','), toolbar_order: d.right.join(','), home_layout: d.layout,
      newtab_clock: d.clock, newtab_stats: d.stats, newtab_sites: d.sites ? d.siteKind : 'off', newtab_widgets: d.widgets, newtab_companion: d.cub,
    };
    if (dense) out.density = dense;
    if (d.side !== 'off') out.side_style = d.side;
    for (const b of [...NAV, ...REST]) out[FLAG[b]] = !d.off.includes(b);
    return out;
  }
  // Only what differs from what Thoren has now.
  function changes() {
    const now = write(base), want = write(draft), out = {};
    for (const k of Object.keys(want)) if (String(now[k]) !== String(want[k])) out[k] = want[k];
    return out;
  }
  const pending = () => !!(draft && base && Object.keys(changes()).length);
  function notify() {
    const dirty = pending();
    if (dirty !== told && send) { told = dirty; send({ cmd: 'layout-dirty', on: dirty }); }
  }

  function snap(key, value, free) {
    const s = SIZES[key];
    let v = Math.max(s.min, Math.min(s.max, value));
    if (!free) {
      const stop = Object.keys(s.stops).map(Number).find((m) => Math.abs(v - m) <= s.near);
      if (stop !== undefined) v = stop;
      else v = s.min + Math.round((v - s.min) / s.step) * s.step;
    } else v = Math.round(v);
    if (key === 'radius' && v > 0 && v < 4) v = v < 2 ? 0 : 4;
    return { v, name: s.stops[v] || '' };
  }
  const said = (s) => s.v + ' px' + (s.name ? ' \u00b7 ' + s.name : '');

  /* ---- where everything is in the pretend window, laid out as Thoren lays out the real one */
  function rows(d) {
    const vertical = isVertical(d), lowTabs = d.tabs === 'bottom', lowBar = d.barAt === 'bottom';
    const top = [], bottom = [];
    if (!vertical && !lowTabs) top.push(['tabs', d.tabsH]);
    if (!lowBar) top.push(['bar', d.barH]);
    if (lowBar) bottom.push(['bar', d.barH]);
    if (!vertical && lowTabs) bottom.push(['tabs', d.tabsH]);
    if (d.edge === 'bar') { if (top.length === 2) top.reverse(); if (bottom.length === 2) bottom.reverse(); }
    const bar = (list, or) => { const i = list.findIndex((r) => r[0] === 'bar'); return i < 0 ? or : i; };
    if (d.marks === 'with' && !lowBar) top.splice(Math.min(bar(top, top.length) + 1, top.length), 0, ['marks', d.marksH]);
    else if (d.marks === 'with') bottom.splice(bar(bottom, 0), 0, ['marks', d.marksH]);
    else if (d.marks === 'top') top.push(['marks', d.marksH]);
    else if (d.marks === 'bottom') bottom.unshift(['marks', d.marksH]);
    if (!top.some((r) => r[0] === 'tabs' || r[0] === 'bar')) top.unshift(['title', TITLE_H]);
    return { top, bottom };
  }
  function geometry(d) {
    const vertical = isVertical(d), full = d.tabs === 'full', rightCol = d.tabs === 'right';
    const col = vertical ? (d.small ? 52 : d.colW) : 0;
    const kind = d.side !== 'off' ? d.side : state && state.gaming ? d.style : '';
    const side = kind ? SIDE[kind] : 0, sideL = d.sideAt === 'left' ? side : 0, sideR = side - sideL;
    const panel = showPanel ? d.drawerW : 0, panelL = d.panelAt === 'left' ? panel : 0, panelR = panel - panelL;
    const r = rows(d), sum = (list) => list.reduce((a, x) => a + x[1], 0), topH = sum(r.top), botH = sum(r.bottom);
    const room = full ? col : 0, placed = {};
    let y = 0;
    for (const [n, h] of r.top) { placed[n] = { x: room, y, w: VW - room, h, low: false }; y += h; }
    y = VH - botH;
    for (const [n, h] of r.bottom) { placed[n] = { x: room, y, w: VW - room, h, low: true }; y += h; }
    const colX = !vertical ? 0 : rightCol ? VW - sideR - panelR - col : full ? 0 : sideL;
    const left = sideL + (vertical && !rightCol ? col : 0) + panelL, after = sideR + (rightCol ? col : 0) + panelR;
    const middle = VH - topH - botH;
    return {
      vertical, full, rightCol, col, kind, side, panel, room, topH, botH, rows: placed, host: r.top[0][0],
      flip: r.bottom.length > 0 && r.bottom[r.bottom.length - 1][0] === 'tabs',
      tabW: Math.min(d.tabW, Math.floor((VW - room - 210) / 3)),
      page: { x: left + d.gap, y: topH + d.gap, w: Math.max(40, VW - left - after - 2 * d.gap), h: Math.max(40, middle - 2 * d.gap) },
      colBox: { x: colX, y: full ? 0 : topH, w: col, h: full ? VH : middle },
      sideBox: { x: d.sideAt === 'right' ? VW - side : room, y: topH, w: side, h: middle },
      panelBox: { x: d.panelAt === 'left' ? sideL + (vertical && !rightCol ? col : 0) : VW - sideR - panel, y: topH, w: panel, h: middle },
    };
  }
  const box = (cls, r, inner, attrs, style) => '<div class="' + cls + '" style="left:' + r.x + 'px;top:' + r.y + 'px;width:' + r.w + 'px;height:' + r.h + 'px;' + (style || '') + '"' + (attrs || '') + '>' + (inner || '') + '</div>';
  const lines = (n) => Array.from({ length: n }, (_, i) => '<div class="le-row' + (i === 0 ? ' on' : '') + '"><i></i><s></s></div>').join('');
  const windowButtons = '<span class="le-wc"><i></i><i></i><i></i></span>';
  const icon = (id) => '<span class="le-btn" title="' + NAMES[id] + '">' + svg(id) + '</span>';

  function toolbar(d, g) {
    const wc = g.host === 'bar' ? windowButtons : '';
    return (d.buttons === 'left' ? wc : '') + d.left.map(icon).join('') + '<span class="le-urlbox"><span class="le-url' + (d.url === 'center' ? ' mid' : '') + '">Search or enter an address</span></span>' +
      d.right.map(icon).join('') + '<span class="le-btn" title="Menu">' + svg('menu') + '</span>' + (d.buttons === 'right' ? wc : '');
  }
  function sidebar(g) {
    const k = g.kind, item = (named) => '<div class="le-item' + (named ? ' named' : '') + '"><i></i>' + (named ? '<s></s>' : '') + '</div>';
    if (k === 'labels') return Array.from({ length: 6 }, () => '<div class="le-lab"><i></i><s></s></div>').join('');
    if (k === 'names') return '<u>Chats</u>' + item(1) + item(1) + item(1) + '<u>Tools</u>' + item(1) + item(1) + item(1);
    if (k === 'grid') return '<u>Chats</u><div class="le-tiles">' + '<b></b>'.repeat(6) + '</div><u>Tools</u>' + item(1) + item(1);
    if (k === 'float') return '<div class="le-card">' + Array.from({ length: 6 }, () => item()).join('') + '</div>';
    return Array.from({ length: 7 }, () => item()).join('');
  }
  function tabStrip(d, g, r) {
    const start = d.buttons === 'left' && g.host === 'tabs' ? 84 : 8;
    let out = '';
    for (let i = 0; i < 3; i++) out += '<div class="le-tab' + (i === 0 ? ' on' : '') + '" style="left:' + (start + i * (g.tabW + 2)) + 'px;width:' + g.tabW + 'px;height:' + (r.h - 6) + 'px"><i></i><s></s></div>';
    out += '<span class="le-plus" style="left:' + (start + 8 + 3 * (g.tabW + 2)) + 'px;top:' + (r.h - 17) / 2 + 'px">' + svg('plus') + '</span>';
    return out + (g.host === 'tabs' ? windowButtons.replace('le-wc', 'le-wc ' + d.buttons) : '');
  }

  function stage(d) {
    const g = geometry(d);
    let out = box('le-page lay', g.page, window.ThorenLayouts.thumb('home-' + d.layout), '', 'border-radius:' + (d.radius ? Math.max(4, d.radius) : 0) + 'px');
    if (g.side) out += box('le-side le-' + g.kind + (d.sideAt === 'right' ? ' flipped' : ''), g.sideBox, sidebar(g) + (d.side !== 'off' ? '<span class="le-x" data-le-x="side" title="Turn the sidebar off">' + svg('x') + '</span>' : ''), ' data-le-move="side"');
    if (g.panel) out += box('le-drawer', g.panelBox, '<u>Side panel</u>' + lines(6), ' data-le-move="panel"');
    if (g.vertical) {
      const brand = g.full ? '<div class="le-brand"><i></i>' + (d.small ? '' : '<s></s>') + '</div>' : '';
      out += box('le-col' + (d.small ? ' small' : '') + (g.rightCol ? ' flipped' : ''), g.colBox, brand + lines(6) + '<div class="le-row">' + svg('plus') + '</div>', ' data-le-move="tabs" title="Drag to move the tabs"');
    }
    const at = g.rows;
    if (at.title) out += box('le-title', at.title, (d.buttons === 'left' ? windowButtons : '') + '<span>Thoren Browser</span>' + (d.buttons === 'right' ? windowButtons : ''));
    if (at.tabs) out += box('le-strip' + (g.flip ? ' flip' : ''), at.tabs, tabStrip(d, g, at.tabs), ' data-le-move="tabs" title="Drag to move the tabs"');
    if (at.bar) out += box('le-bar' + (at.bar.low ? ' low' : ''), at.bar, toolbar(d, g), ' data-le-move="bar" title="Drag to move the address bar"');
    if (at.marks) out += box('le-marks' + (at.marks.low ? ' low' : ''), at.marks,
      ['News', 'Videos', 'School', 'Games', 'Mail'].map((n) => '<span class="le-bm"><i></i>' + n + '</span>').join('') + '<span class="le-x" data-le-x="marks" title="Hide the bookmarks bar">' + svg('x') + '</span>', ' data-le-move="marks" title="Drag to move the bookmarks"');

    const handle = (key, r, axis, now, dir) => box('le-h le-a' + axis + (drag && drag.kind === 'size' && drag.key === key && drag.caught ? ' hit' : ''), r, '',
      ' data-le-h="' + key + '" data-dir="' + (dir || 1) + '" tabindex="0" role="slider" aria-label="' + (SIZES[key] ? SIZES[key].name : 'Sidebar width') + '" aria-valuenow="' + now + '"');
    // A row is resized by its edge on the page's side, growing away from the window's edge.
    for (const [key, name, now] of [['tabsH', 'tabs', d.tabsH], ['barH', 'bar', d.barH], ['marksH', 'marks', d.marksH]]) {
      const r = at[name];
      if (r) out += handle(key, { x: r.x, y: (r.low ? r.y : r.y + r.h) - 5, w: r.w, h: 10 }, 'y', now, r.low ? -1 : 1);
    }
    if (at.tabs) {
      const start = d.buttons === 'left' && g.host === 'tabs' ? 84 : 8;
      out += handle('tabW', { x: at.tabs.x + start + g.tabW - 5, y: at.tabs.y + 6, w: 10, h: at.tabs.h - 12 }, 'x', d.tabW);
    }
    if (g.vertical) out += handle('colW', { x: (g.rightCol ? g.colBox.x : g.colBox.x + g.col) - 5, y: g.colBox.y, w: 10, h: g.colBox.h }, 'x', g.col, g.rightCol ? -1 : 1);
    if (g.side) out += handle('sideW', { x: (d.sideAt === 'right' ? g.sideBox.x : g.sideBox.x + g.side) - 5, y: g.sideBox.y, w: 10, h: g.sideBox.h }, 'x', g.side, d.sideAt === 'right' ? -1 : 1);
    if (g.panel) out += handle('drawerW', { x: (d.panelAt === 'right' ? g.panelBox.x : g.panelBox.x + g.panel) - 5, y: g.panelBox.y, w: 10, h: g.panelBox.h }, 'x', d.drawerW, d.panelAt === 'right' ? -1 : 1);
    if (windows) out += handle('gap', { x: g.page.x - 2, y: g.page.y - 2, w: 18, h: 18 }, 'c', d.gap);
    if (drag && drag.kind === 'move' && drag.moved) {
      for (const [z, x, y, w, h, name] of zonesOf(drag.what)) out += box('le-zone' + (drag.zone === z ? ' on' : ''), { x, y, w, h }, '<span>' + name + '</span>');
    }
    return out;
  }

  /* ---- the toolbar's buttons, drawn as the address bar row itself. In the row they are signs, as on
     the real one; on the shelf and under the pointer they carry their names too. */
  const chip = (id) => '<button type="button" class="le-chip" data-le-chip="' + id + '" title="' + NAMES[id] + '" aria-label="' + NAMES[id] + '">' + svg(id) + '<span>' + NAMES[id] + '</span></button>';
  function arrange(d) {
    return '<div class="le-arrange"><div class="le-list" data-le-list="left">' + d.left.map(chip).join('') + '</div><span class="le-addr">' + svg('lock') + 'Search or enter an address</span>' +
      '<div class="le-list" data-le-list="right">' + d.right.map(chip).join('') + '</div><span class="le-chip fixed" title="The menu stays at the end, so it can never get lost">' + svg('menu') + '<span>Menu</span></span></div>' +
      '<div class="le-list le-off" data-le-list="off"><b>Off the toolbar</b>' + d.off.map(chip).join('') + (d.off.length ? '' : '<em>Drag a button here to take it off</em>') + '</div>';
  }

  /* ---- the panel around the drawing */
  const seg = (name, items) => '<div class="le-seg" data-le-seg="' + name + '">' + items.map(([v, t]) => '<button type="button" data-v="' + v + '">' + t + '</button>').join('') + '</div>';
  const line = (label, body, key) => '<div class="le-line"' + (key ? ' data-le-row="' + key + '"' : '') + '><b>' + label + '</b>' + body + '</div>';
  const flip = (name, label) => '<span class="le-switch" data-le-row="' + name + '"><span class="sw" role="switch" tabindex="0" data-le-sw="' + name + '" aria-label="' + label + '"></span>' + label + '</span>';
  const range = (key) => '<label class="le-range" data-le-row="' + key + '"><span>' + SIZES[key].name + '</span><input type="range" class="fx" data-le-range="' + key + '" min="' + SIZES[key].min + '" max="' + SIZES[key].max + '" step="' + SIZES[key].step + '"><output></output></label>';
  function frame() {
    const homes = window.ThorenLayouts.HOMES.map(([id, name]) => '<option value="' + id + '">' + esc(name) + '</option>').join('');
    return '<h2>Design your own layout</h2><p class="lead sm">Drag the tabs, address bar, bookmarks' + (windows ? ', sidebar' : '') + ' or side panel to another edge, and pull edges to resize. Sizes catch on the standard ones; hold Alt to size freely. Thoren changes only when you press Apply.</p>' +
      '<div class="card flat le u" data-kw="layout editor custom design drag snap resize height width toolbar tabs address bar bottom sidebar right panel bookmarks window buttons margin corners preview simulate reset">' +
      '<div class="le-holder"><div class="le-stage"><div class="le-win"></div><div class="le-tip" hidden></div></div></div>' +
      '<h3>Toolbar</h3><p class="le-hint">This is your address bar row. Drag a button to move it, or drop it on the shelf underneath to take it off.</p><div class="le-bars"></div>' +
      '<h3>Positions</h3>' +
      line('Tabs', seg('tabs', [['top', 'Top'], ['bottom', 'Bottom']].concat(windows ? [['left', 'Left'], ['right', 'Right'], ['full', 'Full sidebar']] : [])) + (windows ? flip('small', 'Icons only') : '')) +
      line('Address bar', seg('barAt', [['top', 'Top'], ['bottom', 'Bottom']]) + seg('url', [['full', 'Full width'], ['center', 'Centred']])) +
      line('At the edge', seg('edge', [['tabs', 'Tabs'], ['bar', 'Address bar']]), 'edge') +
      line('Bookmarks', seg('marks', [['with', 'With address bar'], ['top', 'Top'], ['bottom', 'Bottom'], ['off', 'Off']])) +
      line('Window buttons', seg('buttons', [['left', 'Left'], ['right', 'Right']])) +
      line('Side panel', seg('panelAt', [['left', 'Left'], ['right', 'Right']]) + flip('panel', 'Show it in the drawing')) +
      (windows ? line('Sidebar', seg('side', Object.entries(SIDE_NAME)) + seg('sideAt', [['left', 'Left'], ['right', 'Right']]) + '<span class="le-note" data-le-gaming hidden>Gaming mode keeps it on</span>') : '') +
      '<h3>Home page</h3>' +
      line('Arrangement', '<select class="le-select" data-le-select="layout" aria-label="Home page layout">' + homes + '</select>') +
      line('Show', flip('clock', 'Clock') + (windows ? flip('stats', 'Counts') : '') + flip('sites', 'Sites') + (windows ? flip('widgets', 'Widgets') : '') + flip('cub', 'Companion')) +
      '<h3>Sizes</h3>' + line('Preset', seg('size', [['compact', 'Compact'], ['comfortable', 'Standard'], ['spacious', 'Spacious']])) +
      '<div class="le-ranges">' + Object.keys(SIZES).filter((k) => windows || !WIN_SIZES.includes(k)).map(range).join('') + '</div>' +
      '<div class="le-actions"><button type="button" class="btn primary" data-le-act="apply">Apply layout</button><button type="button" class="btn" data-le-act="discard">Discard changes</button>' +
      '<button type="button" class="btn" data-le-act="undo" hidden>Undo last apply</button><button type="button" class="btn" data-le-act="reset">Reset layout</button>' +
      '<span class="le-fill"></span><input class="le-name" maxlength="28" placeholder="Name this layout" aria-label="Name for this layout"><button type="button" class="btn" data-le-act="save">Save</button></div>' +
      '<div class="le-mine"></div></div>';
  }
  const shown = () => root && root.isConnected;
  const scaleNow = () => root.querySelector('.le-win').getBoundingClientRect().width / VW || 1;
  function draw() {
    const holder = root.querySelector('.le-holder'), win = root.querySelector('.le-win'), st = root.querySelector('.le-stage');
    const s = Math.min(1, (holder.clientWidth || 760) / VW);
    st.style.width = VW * s + 'px';
    st.style.height = VH * s + 'px';
    win.style.transform = 'scale(' + s + ')';
    const held = document.activeElement && document.activeElement.dataset && document.activeElement.dataset.leH;
    win.innerHTML = stage(draft);
    if (held) { const h = win.querySelector('[data-le-h="' + held + '"]'); if (h) h.focus({ preventScroll: true }); }
  }
  function sync() {
    const d = draft, g = geometry(d), changed = pending();
    const chosen = { ...d, size: Object.keys(DENSITY).find((k) => DENSITY[k][0] === d.tabsH && DENSITY[k][1] === d.barH) };
    for (const s of root.querySelectorAll('[data-le-seg]')) for (const b of s.children) b.classList.toggle('on', b.dataset.v === chosen[s.dataset.leSeg]);
    const on = { small: d.small, panel: showPanel, clock: d.clock, stats: d.stats, sites: d.sites, widgets: d.widgets, cub: d.cub };
    for (const sw of root.querySelectorAll('[data-le-sw]')) { sw.classList.toggle('on', !!on[sw.dataset.leSw]); sw.setAttribute('aria-checked', !!on[sw.dataset.leSw]); }
    const same = !isVertical(d) && (d.tabs === 'bottom') === (d.barAt === 'bottom');
    const show = { small: g.vertical, edge: same, tabsH: !g.vertical, tabW: !g.vertical, colW: g.vertical, marksH: d.marks !== 'off', drawerW: true, barH: true, gap: true, radius: true };
    for (const row of root.querySelectorAll('[data-le-row]')) if (row.dataset.leRow in show) row.hidden = !show[row.dataset.leRow];
    for (const input of root.querySelectorAll('[data-le-range]')) {
      const key = input.dataset.leRange, v = key === 'colW' && d.small ? SIZES.colW.min : d[key];
      input.value = v;
      input.nextElementSibling.textContent = key === 'colW' && d.small ? 'Icons only' : said({ v, name: SIZES[key].stops[v] || '' });
    }
    root.querySelector('[data-le-select]').value = d.layout;
    const note = root.querySelector('[data-le-gaming]');
    if (note) note.hidden = !(state.gaming && d.side === 'off');
    root.querySelector('[data-le-act="apply"]').disabled = !changed;
    root.querySelector('[data-le-act="discard"]').disabled = !changed;
    root.querySelector('[data-le-act="undo"]').hidden = !undo;
    root.querySelector('.le-mine').innerHTML = saved().map((l, i) => '<span class="le-saved"><button type="button" data-le-load="' + i + '" title="Show this layout in the drawing">' + esc(l.name) + '</button><button type="button" data-le-forget="' + i + '" aria-label="Delete ' + esc(l.name) + '" title="Delete">' + svg('x') + '</button></span>').join('');
    window.ThorenFill && window.ThorenFill(root);
    notify();
  }
  function redraw() {
    if (!shown()) return notify();
    draw();
    root.querySelector('.le-bars').innerHTML = arrange(draft);
    sync();
  }

  function saved() {
    try { const list = JSON.parse(state.settings.my_layouts || '[]'); return Array.isArray(list) ? list.filter((l) => l && typeof l.name === 'string' && l.values) : []; } catch (e) { return []; }
  }
  function keep(list) {
    let text = JSON.stringify(list);
    while (text.length > 8000 && list.length) { list.shift(); text = JSON.stringify(list); }
    state.settings.my_layouts = text;
    send({ cmd: 'set', key: 'my_layouts', value: text });
  }

  /* ---- applying, leaving, asking */
  function apply() {
    const want = changes();
    if (!Object.keys(want).length) return;
    const was = write(base);
    undo = {};
    for (const k of Object.keys(want)) if (was[k] !== undefined) undo[k] = was[k];
    send({ cmd: 'layout-set', values: want });
    base = copy(draft);
    if (shown()) sync(); else notify();
    setTimeout(reload, 450);
  }
  function discard() {
    draft = copy(base);
    redraw();
  }
  function ask(title, text, choices) {
    const old = document.querySelector('.le-ask');
    if (old) old.remove();
    const el = document.createElement('div');
    el.className = 'le-ask';
    el.innerHTML = '<div class="box" role="alertdialog" aria-modal="true" aria-label="' + esc(title) + '"><h3>' + esc(title) + '</h3><p>' + esc(text) + '</p><div class="btns">' +
      choices.map(([label, cls], i) => '<button type="button" class="btn ' + cls + '" data-i="' + i + '">' + esc(label) + '</button>').join('') + '</div></div>';
    const close = (i) => { el.remove(); removeEventListener('keydown', escape, true); if (choices[i]) choices[i][2](); };
    const escape = (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(-1); } };
    el.addEventListener('click', (e) => { const b = e.target.closest('[data-i]'); if (b) close(+b.dataset.i); else if (e.target === el) close(-1); });
    addEventListener('keydown', escape, true);
    document.body.appendChild(el);
    el.querySelector('.btn').focus();
  }
  // Before the page moves away from the editor: what to do with changes not applied.
  function guard(go) {
    if (!pending()) return go();
    ask('Apply your layout changes?', 'You changed the layout but have not applied it yet.', [
      ['Apply', 'primary', () => { apply(); go(); }], ['Discard', '', () => { discard(); go(); }], ['Keep editing', '', () => {}]]);
  }
  // The same question, asked by the browser when you left the Settings tab itself.
  function answer(what) {
    if (what === 'discard') discard();
    else { apply(); if (what === 'apply-close') send({ cmd: 'layout-closed' }); }
    notify();
  }

  function act(what) {
    if (what === 'apply') apply();
    else if (what === 'discard') discard();
    else if (what === 'reset') {
      ask('Reset the layout?', 'Tabs, address bar, sidebar, buttons, home page and sizes go back to how Thoren starts. Your theme and colours stay, and you can undo it.', [
        ['Reset layout', 'primary', () => { draft = read(STANDARD); apply(); redraw(); }], ['Cancel', '', () => {}]]);
    } else if (what === 'undo' && undo) {
      send({ cmd: 'layout-set', values: undo });
      // The drawing goes back at once, so there is never a moment with nothing to click on.
      draft = read({ ...state.settings, ...undo });
      base = copy(draft);
      undo = null;
      redraw();
      setTimeout(reload, 450);
    } else if (what === 'save') {
      const input = root.querySelector('.le-name'), list = saved();
      const name = input.value.replace(/[\u0000-\u001f]/g, '').trim() || 'My layout ' + (list.length + 1);
      keep([...list.filter((l) => l.name !== name), { name, values: write(draft) }].slice(-12));
      input.value = '';
      sync();
    }
  }

  /* ---- dragging */
  const point = (e) => { const r = root.querySelector('.le-win').getBoundingClientRect(), s = scaleNow(); return { x: (e.clientX - r.left) / s, y: (e.clientY - r.top) / s }; };
  function resize(dx, dy, free) {
    const key = drag.key, from = drag.from, dir = drag.dir, hit = (s) => { drag.caught = !free && !!s.name; return said(s); };
    if (key === 'tabsH' || key === 'barH' || key === 'marksH') { const s = snap(key, from + dy * dir, free); draft[key] = s.v; return hit(s); }
    if (key === 'tabW') { const s = snap(key, from + dx, free); draft.tabW = s.v; return hit(s); }
    if (key === 'drawerW') { const s = snap(key, from + dx * dir, free); draft.drawerW = s.v; return hit(s); }
    if (key === 'gap') { const s = snap(key, from + (dx + dy) / 2, free); draft.gap = s.v; return hit(s); }
    if (key === 'colW') {
      const raw = from + dx * dir;
      if (raw < 120) { draft.small = true; drag.caught = true; return 'Icons only'; }
      draft.small = false;
      const s = snap(key, raw, free);
      draft.colW = s.v;
      return hit(s);
    }
    // The sidebar catches on its own widths.
    const raw = from + dx * dir;
    draft.side = raw < 24 ? 'off' : raw < 62 ? 'icons' : raw < 144 ? 'labels' : drag.style === 'grid' ? 'grid' : 'names';
    if (draft.side !== 'off') draft.style = draft.side;
    drag.caught = true;
    return draft.side === 'off' ? 'Sidebar off' : SIDE_NAME[draft.side] + ' \u00b7 ' + SIDE[draft.side] + ' px';
  }
  const tip = (e, text) => {
    const t = root.querySelector('.le-tip'), r = root.querySelector('.le-stage').getBoundingClientRect();
    t.hidden = !text;
    if (!text) return;
    t.textContent = text;
    t.style.left = Math.min(r.width - t.offsetWidth - 4, Math.max(4, e.clientX - r.left + 14)) + 'px';
    t.style.top = Math.max(4, e.clientY - r.top - 34) + 'px';
  };
  // A button being dragged: a copy of its chip stays centred under the pointer, and the space it
  // will land in opens up in the row.
  function ghost(e) {
    let g = document.querySelector('.le-ghost');
    if (!e) { if (g) g.remove(); return; }
    if (!g) {
      g = document.createElement('div');
      g.className = 'le-ghost le-chip';
      g.innerHTML = svg(drag.id) + '<span>' + NAMES[drag.id] + '</span>';
      document.body.appendChild(g);
    }
    g.style.left = e.clientX - g.offsetWidth / 2 + 'px';
    g.style.top = e.clientY - g.offsetHeight / 2 + 'px';
  }
  // The others slide to where they are going.
  function glide(change) {
    const chips = [...root.querySelectorAll('.le-bars .le-chip[data-le-chip], .le-bars .le-addr, .le-bars .le-chip.fixed')];
    const before = new Map(chips.map((c) => [c, c.getBoundingClientRect()]));
    change();
    if (state.settings.animations === false) return;
    for (const c of chips) {
      const a = before.get(c), b = c.getBoundingClientRect(), x = a.left - b.left, y = a.top - b.top;
      if (x || y) c.animate([{ transform: 'translate(' + x + 'px,' + y + 'px)' }, { transform: 'none' }], { duration: 160, easing: 'cubic-bezier(.2,.8,.2,1)' });
    }
  }
  function carry(e) {
    const lists = [...root.querySelectorAll('[data-le-list]')];
    const near = lists.map((l) => { const r = l.getBoundingClientRect(); const dx = Math.max(r.left - e.clientX, 0, e.clientX - r.right), dy = Math.max(r.top - e.clientY, 0, e.clientY - r.bottom); return [Math.hypot(dx, dy * 2), l]; })
      .sort((a, b) => a[0] - b[0])[0];
    if (!near || near[0] > 90) return;
    const list = near[1], self = drag.el;
    const next = [...list.querySelectorAll('[data-le-chip]')].filter((c) => c !== self).find((c) => {
      const r = c.getBoundingClientRect();
      return e.clientY < r.bottom && (e.clientY < r.top || e.clientX < r.left + r.width / 2);
    });
    const before = next || list.querySelector('em');
    if (self.parentNode === list && self.nextElementSibling === before) return;
    glide(() => list.insertBefore(self, before));
    for (const l of lists) l.classList.toggle('over', l === list);
  }
  // The lists on the page are the buttons' new places.
  function gather() {
    const ids = (name) => [...root.querySelectorAll('[data-le-list="' + name + '"] [data-le-chip]')].map((c) => c.dataset.leChip);
    draft.left = ids('left');
    draft.right = ids('right');
    draft.off = ids('off');
  }
  function nudge(id, to) {
    // Arrow keys walk a button along the toolbar, across the address bar; down takes it off.
    const where = draft.left.includes(id) ? 'left' : draft.right.includes(id) ? 'right' : 'off';
    const list = draft[where], at = list.indexOf(id);
    list.splice(at, 1);
    if (to === 'off') draft.off.push(id);
    else if (to === 'on') draft.right.push(id);
    else if (where === 'left') { if (at + to > list.length) draft.right.unshift(id); else list.splice(Math.max(0, at + to), 0, id); }
    else if (where === 'right') { if (at + to < 0) draft.left.push(id); else list.splice(Math.min(list.length, at + to), 0, id); }
    else list.splice(Math.max(0, Math.min(list.length, at + to)), 0, id);
    redraw();
    const chipEl = root.querySelector('[data-le-chip="' + id + '"]');
    if (chipEl) chipEl.focus({ preventScroll: true });
  }
  const mine = (e) => shown() && e.target && root.contains(e.target);

  document.addEventListener('pointerdown', (e) => {
    if (!mine(e) || e.button !== 0 || e.target.closest('[data-le-x]')) return;
    const h = e.target.closest('[data-le-h]'), c = e.target.closest('[data-le-chip]'), m = e.target.closest('[data-le-move]');
    const at = { x: e.clientX, y: e.clientY, before: copy(draft), moved: false };
    if (h) {
      const key = h.dataset.leH, g = geometry(draft);
      const from = key === 'sideW' ? g.side : key === 'colW' ? g.col : draft[key];
      drag = { ...at, kind: 'size', key, from, dir: +h.dataset.dir, style: draft.style };
      h.focus({ preventScroll: true });
    } else if (c) drag = { ...at, kind: 'chip', id: c.dataset.leChip, el: c };
    else if (m) drag = { ...at, kind: 'move', what: m.dataset.leMove, zone: null };
    else return;
    e.preventDefault();
  });
  document.addEventListener('pointermove', (e) => {
    if (!drag) return;
    if (!shown()) { drag = null; ghost(null); return; }
    if (!drag.moved && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 4) return;
    drag.moved = true;
    const s = scaleNow();
    if (drag.kind === 'size') {
      const text = resize((e.clientX - drag.x) / s, (e.clientY - drag.y) / s, e.altKey);
      draw();
      sync();
      tip(e, text);
    } else if (drag.kind === 'move') {
      const p = point(e);
      const zone = zonesOf(drag.what).find(([, x, y, w, h]) => p.x >= x && p.x < x + w && p.y >= y && p.y < y + h);
      drag.zone = zone ? zone[0] : null;
      draw();
    } else {
      drag.el.classList.add('lifted');
      ghost(e);
      carry(e);
    }
  });
  const end = (cancel) => {
    if (!drag) return;
    const d = drag;
    drag = null;
    ghost(null);
    if (!shown()) return;
    if (cancel) draft = d.before;
    else if (d.moved && d.kind === 'move' && d.zone) {
      draft[{ tabs: 'tabs', bar: 'barAt', marks: 'marks', side: 'sideAt', panel: 'panelAt' }[d.what]] = d.zone;
    } else if (d.moved && d.kind === 'chip') gather();
    tip(null, '');
    redraw();
  };
  document.addEventListener('pointerup', () => end(false));
  document.addEventListener('pointercancel', () => end(true));
  document.addEventListener('keydown', (e) => {
    if (drag && e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); end(true); return; }
    if (!mine(e)) return;
    if (e.key === 'Enter' && e.target.classList.contains('le-name')) { e.preventDefault(); act('save'); return; }
    const c = e.target.closest('[data-le-chip]');
    if (c) {
      const to = { ArrowLeft: -1, ArrowRight: 1, ArrowDown: 'off', ArrowUp: 'on', Delete: 'off' }[e.key];
      if (to !== undefined) { e.preventDefault(); e.stopPropagation(); nudge(c.dataset.leChip, to); }
      return;
    }
    const h = e.target.closest('[data-le-h]'), step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (h && step) {
      e.preventDefault();
      e.stopPropagation();
      const key = h.dataset.leH, by = step * (+h.dataset.dir || 1);
      if (key === 'sideW') { const order = ['off', 'icons', 'labels', draft.style === 'grid' ? 'grid' : 'names']; const at = Math.max(0, order.indexOf(draft.side)); draft.side = order[Math.max(0, Math.min(3, at + by))]; }
      else if (key === 'colW') { draft.small = false; draft.colW = snap(key, draft.colW + by * SIZES.colW.step, true).v; }
      else draft[key] = snap(key, draft[key] + by * SIZES[key].step, true).v;
      redraw();
    }
    const sw = e.target.closest('[data-le-sw]');
    if (sw && (e.key === ' ' || e.key === 'Enter')) { e.preventDefault(); sw.click(); }
  }, true);
  document.addEventListener('click', (e) => {
    if (!mine(e)) return;
    const q = (s) => e.target.closest(s);
    let el;
    if ((el = q('[data-le-x]'))) { if (el.dataset.leX === 'marks') draft.marks = 'off'; else draft.side = 'off'; redraw(); }
    else if ((el = q('[data-le-act]'))) act(el.dataset.leAct);
    else if ((el = q('[data-le-seg] button'))) {
      const what = el.parentElement.dataset.leSeg, v = el.dataset.v;
      if (what === 'size') [draft.tabsH, draft.barH] = DENSITY[v];
      else draft[what] = v;
      if (what === 'side' && v !== 'off') draft.style = v;
      redraw();
    } else if ((el = q('[data-le-sw]'))) {
      const what = el.dataset.leSw;
      if (what === 'panel') showPanel = !showPanel; else draft[what] = !draft[what];
      redraw();
    } else if ((el = q('[data-le-load]'))) {
      const l = saved()[+el.dataset.leLoad];
      if (l) { draft = read({ ...state.settings, ...l.values }); redraw(); }
    } else if ((el = q('[data-le-forget]'))) {
      const list = saved();
      list.splice(+el.dataset.leForget, 1);
      keep(list);
      sync();
    }
  });
  const typed = (e) => {
    if (!mine(e)) return;
    const range = e.target.dataset.leRange, pick = e.target.dataset.leSelect;
    if (range) {
      let v = +e.target.value;
      // Corners are square or at least 4: from either side of that gap it goes on to the other.
      if (range === 'radius' && v > 0 && v < 4) v = v > draft.radius ? 4 : 0;
      if (range === 'colW') draft.small = false;
      draft[range] = v;
      draw();
      sync();
    } else if (pick) { draft.layout = e.target.value; redraw(); }
  };
  document.addEventListener('input', typed);
  document.addEventListener('change', typed);
  addEventListener('resize', () => { if (shown() && draft) draw(); });

  const STYLE = `
.le { padding: 14px 16px 14px; }
.le h3 { margin: 16px 0 2px; padding-top: 12px; border-top: 1px solid var(--line-soft); font-size: 11.5px; font-weight: 700; letter-spacing: .8px; text-transform: uppercase; color: var(--muted); }
.le-holder { width: 100%; }
.le-stage { position: relative; margin: 0 auto; }
.le-win { position: absolute; left: 0; top: 0; width: ${VW}px; height: ${VH}px; transform-origin: 0 0; overflow: hidden; border-radius: 14px; background: var(--solid-bg); color: var(--solid-text); box-shadow: 0 0 0 1px var(--line), 0 16px 40px #0004; user-select: none; touch-action: none; }
.le-win div, .le-win span, .le-win i, .le-win s, .le-win u, .le-win b { box-sizing: border-box; text-decoration: none; }
.le-win svg, .le-chip svg, .le-saved svg { width: 18px; height: 18px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.le-win > div { position: absolute; }
.le-title, .le-strip, .le-bar, .le-marks { display: flex; align-items: center; overflow: hidden; }
.le-title { gap: 14px; padding: 0 14px; background: color-mix(in srgb, var(--solid-text) 5%, var(--solid-bg)); }
.le-title span:not(.le-wc) { flex: 1; font: 12px "Segoe UI", sans-serif; color: color-mix(in srgb, var(--solid-text) 55%, transparent); }
.le-strip { background: color-mix(in srgb, var(--solid-text) 5%, var(--solid-bg)); cursor: grab; }
.le-tab { position: absolute; bottom: 0; display: flex; align-items: center; gap: 9px; padding: 0 12px; border-radius: 10px 10px 0 0; }
.le-strip.flip .le-tab { bottom: auto; top: 0; border-radius: 0 0 10px 10px; }
.le-tab.on { background: color-mix(in srgb, var(--solid-text) 11%, var(--solid-bg)); }
.le-tab i, .le-row i, .le-brand i, .le-item i, .le-lab i, .le-bm i { flex: none; width: 14px; height: 14px; border-radius: 4px; background: color-mix(in srgb, var(--solid-text) 40%, transparent); }
.le-tab.on i, .le-row.on i, .le-brand i { background: var(--accent); }
.le-tab s, .le-row s, .le-brand s, .le-item s, .le-lab s { display: block; flex: 1; max-width: 130px; height: 7px; border-radius: 4px; background: color-mix(in srgb, var(--solid-text) 30%, transparent); }
.le-plus { position: absolute; color: color-mix(in srgb, var(--solid-text) 70%, transparent); }
.le-wc { flex: none; display: flex; gap: 18px; padding: 0 8px; }
.le-strip .le-wc { position: absolute; right: 8px; top: 50%; margin-top: -6px; }
.le-strip .le-wc.left { left: 8px; right: auto; }
.le-wc i { width: 12px; height: 12px; border-radius: 50%; background: color-mix(in srgb, var(--solid-text) 30%, transparent); }
.le-bar, .le-marks { gap: 4px; padding: 0 10px; background: color-mix(in srgb, var(--solid-text) 11%, var(--solid-bg)); cursor: grab; }
.le-marks { gap: 14px; border-bottom: 1px solid color-mix(in srgb, var(--solid-text) 12%, transparent); }
.le-marks.low { border-bottom: 0; border-top: 1px solid color-mix(in srgb, var(--solid-text) 12%, transparent); }
.le-bm { display: flex; align-items: center; gap: 6px; font: 13px "Segoe UI", sans-serif; color: color-mix(in srgb, var(--solid-text) 70%, transparent); }
.le-bm i { width: 12px; height: 12px; }
.le-btn { flex: none; display: grid; place-items: center; width: 30px; height: 30px; border-radius: 8px; color: color-mix(in srgb, var(--solid-text) 78%, transparent); }
.le-urlbox { flex: 1; min-width: 40px; display: flex; justify-content: center; margin: 0 6px; }
.le-url { flex: 1; height: 30px; padding: 0 16px; border-radius: 15px; background: var(--solid-bg); font: 13.5px/30px "Segoe UI", sans-serif; color: color-mix(in srgb, var(--solid-text) 50%, transparent); white-space: nowrap; overflow: hidden; }
.le-url.mid { flex: 0 1 430px; }
.le-col, .le-side, .le-drawer { overflow: hidden; display: flex; flex-direction: column; gap: 5px; padding: 10px 8px; background: color-mix(in srgb, var(--solid-text) 8%, var(--solid-bg)); box-shadow: inset -1px 0 0 color-mix(in srgb, var(--solid-text) 12%, transparent); cursor: grab; }
.le-col.flipped, .le-side.flipped, .le-drawer { box-shadow: inset 1px 0 0 color-mix(in srgb, var(--solid-text) 12%, transparent); }
.le-row, .le-brand { display: flex; align-items: center; gap: 10px; flex: none; height: 32px; padding: 0 9px; border-radius: 8px; }
.le-row.on { background: color-mix(in srgb, var(--solid-text) 12%, transparent); }
.le-col.small .le-row, .le-col.small .le-brand { justify-content: center; padding: 0; }
.le-col.small s { display: none; }
.le-win u { font: 600 11px "Segoe UI", sans-serif; letter-spacing: .6px; text-transform: uppercase; color: color-mix(in srgb, var(--solid-text) 55%, transparent); padding: 4px 6px 0; }
.le-item { display: flex; align-items: center; justify-content: center; gap: 10px; flex: none; height: 28px; }
.le-item.named { justify-content: flex-start; padding: 0 8px; }
.le-lab { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 5px; flex: none; height: 46px; }
.le-lab s { flex: none; width: 34px; height: 6px; }
.le-tiles { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
.le-tiles b { height: 56px; border-radius: 12px; background: color-mix(in srgb, var(--solid-text) 8%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--solid-text) 10%, transparent); }
.le-side.le-float { padding: 8px; background: transparent; box-shadow: none; }
.le-side .le-card { flex: 1; display: flex; flex-direction: column; gap: 6px; padding: 10px 0; border-radius: 16px; background: color-mix(in srgb, var(--solid-text) 9%, var(--solid-bg)); box-shadow: 0 8px 22px #0005; }
.le-page.lay { background: color-mix(in srgb, var(--solid-text) 2%, var(--solid-bg)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--solid-text) 9%, transparent); }
.le-page.lay i { border-radius: 9px; }
.le-page.lay i.d-round { border-radius: 999px; }
.le-page.lay i.d-logo { width: 68px !important; height: 68px !important; margin-left: calc(6% - 34px); border-radius: 50%; }
.le-page.lay i.d-chip { height: auto !important; aspect-ratio: 1.25; opacity: .7; }
.le-x { position: absolute; z-index: 4; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--solid-bg); box-shadow: 0 0 0 1px var(--line), 0 3px 10px #0006; color: var(--solid-text); cursor: pointer; opacity: 0; transition: opacity .15s; }
.le-marks .le-x { right: 10px; top: 50%; margin-top: -12px; }
.le-side .le-x { right: 6px; bottom: 10px; }
.le-marks:hover .le-x, .le-side:hover .le-x { opacity: 1; }
.le-h { z-index: 3; outline: 0; }
.le-ay { cursor: ns-resize; }
.le-ax { cursor: ew-resize; }
.le-ac { cursor: nwse-resize; }
.le-h::after { content: ""; position: absolute; border-radius: 3px; background: var(--accent); opacity: 0; transition: opacity .15s; }
.le-ay::after { left: 0; right: 0; top: 3.5px; height: 3px; }
.le-ax::after { top: 0; bottom: 0; left: 3.5px; width: 3px; }
.le-ac::after { left: 3px; top: 3px; width: 11px; height: 11px; border-radius: 50%; }
.le-stage:hover .le-ac::after { opacity: .6; }
.le-h:hover::after, .le-h:focus-visible::after, .le-h.hit::after, .le-stage:hover .le-ac:hover::after { opacity: 1; }
.le-zone { z-index: 5; display: grid; place-items: center; border: 3px dashed color-mix(in srgb, var(--accent) 75%, transparent); border-radius: 14px; background: color-mix(in srgb, var(--accent) 12%, color-mix(in srgb, var(--solid-bg) 55%, transparent)); font: 600 17px "Segoe UI", sans-serif; text-align: center; pointer-events: none; }
.le-zone.on { border-style: solid; background: color-mix(in srgb, var(--accent) 38%, color-mix(in srgb, var(--solid-bg) 55%, transparent)); }
.le-tip { position: absolute; z-index: 6; padding: 4px 10px; border-radius: 7px; background: var(--solid-bg); color: var(--solid-text); box-shadow: 0 0 0 1px var(--line), 0 6px 18px #0006; font: 600 12px "Segoe UI", sans-serif; white-space: nowrap; pointer-events: none; }
.le-hint { margin: 2px 0 10px; font-size: 12.5px; color: var(--muted); }
.le-arrange { display: flex; align-items: center; gap: 3px; height: 48px; padding: 0 8px; border: 1px solid var(--line); border-radius: 12px; background: var(--panel); overflow-x: auto; scrollbar-width: none; }
.le-list { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-height: 36px; min-width: 24px; border-radius: 10px; outline: 1px dashed transparent; outline-offset: 2px; }
.le-arrange .le-list { flex: none; flex-wrap: nowrap; gap: 3px; min-width: 14px; min-height: 34px; outline-offset: 0; }
.le-arrange .le-chip { flex: none; justify-content: center; width: 34px; padding: 0; border-color: transparent; background: color-mix(in srgb, var(--text) 4%, transparent); color: var(--sub); }
.le-arrange .le-chip:hover { border-color: var(--line); background: var(--hover); color: var(--text); }
.le-arrange .le-chip span { display: none; }
.le-arrange .le-chip.fixed { background: transparent; }
.le-arrange .le-chip.fixed:hover { border-color: transparent; background: transparent; color: var(--sub); }
.le-list.over { outline-color: var(--accent); }
.le-chip { display: inline-flex; align-items: center; gap: 7px; height: 34px; padding: 0 11px 0 9px; border-radius: 9px; border: 1px solid var(--line-soft); background: var(--hover); color: var(--text); font: 600 12.5px "Segoe UI", sans-serif; white-space: nowrap; cursor: grab; touch-action: none; user-select: none; }
.le-chip:hover { border-color: var(--accent); }
.le-chip:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
.le-chip.fixed { opacity: .55; cursor: default; }
.le-chip.fixed:hover { border-color: var(--line-soft); }
.le-chip.lifted { opacity: 0; }
.le-addr { flex: 1 1 140px; display: flex; align-items: center; gap: 8px; min-width: 120px; height: 34px; margin: 0 4px; padding: 0 13px; overflow: hidden; border-radius: 17px; background: var(--deep); color: var(--muted); font: 12.5px "Segoe UI", sans-serif; white-space: nowrap; }
.le-addr svg { width: 14px; height: 14px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.le-off { margin-top: 8px; min-height: 46px; padding: 5px 8px; border: 1px dashed var(--line); border-radius: 12px; }
.le-off b { margin-right: 4px; font-size: 12.5px; color: var(--sub); }
.le-off em { font-style: normal; font-size: 12.5px; color: var(--muted); }
.le-ghost { position: fixed; z-index: 100; pointer-events: none; border-color: var(--accent); background: var(--raised); box-shadow: 0 10px 26px #0006; }
.le-line { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; padding: 8px 0; }
.le-line[hidden] { display: none; }
.le-line > b { flex: 0 0 104px; font-size: 13px; font-weight: 600; }
.le-seg { display: flex; flex-wrap: wrap; gap: 2px; padding: 3px; border-radius: 10px; background: var(--field); }
.le-seg button { height: 28px; padding: 0 12px; border: 0; border-radius: 7px; background: transparent; color: var(--sub); font: 600 12px "Segoe UI", sans-serif; cursor: pointer; transition: background var(--dur), color var(--dur); }
.le-seg button:hover { color: var(--text); }
.le-seg button.on { background: color-mix(in srgb, var(--accent) 22%, transparent); color: var(--text); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent); }
.le-switch { display: inline-flex; align-items: center; gap: 8px; margin-right: 12px; font-size: 12.5px; color: var(--sub); }
.le-switch[hidden], .le-range[hidden] { display: none; }
.le-note { font-size: 12px; color: var(--muted); }
.le-select { height: 32px; min-width: 200px; padding: 0 10px; border-radius: 9px; border: 1px solid var(--line); background: var(--field); color: var(--text); font: inherit; font-size: 13px; }
.le-select option { background: var(--solid-bg); color: var(--solid-text); }
.le-ranges { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); column-gap: 28px; row-gap: 2px; padding: 4px 0 8px; }
.le-range { display: grid; grid-template-columns: 88px minmax(0, 1fr) 96px; align-items: center; gap: 10px; min-height: 34px; font-size: 12.5px; color: var(--sub); }
.le-range input[type=range] { width: 100%; max-width: none; min-width: 0; height: 4px; }
.le-range output { font-size: 12px; color: var(--muted); text-align: right; white-space: nowrap; }
.le-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding-top: 12px; border-top: 1px solid var(--line-soft); }
.le-actions .btn:disabled { opacity: .45; cursor: default; filter: none; transform: none; }
.le-actions .le-fill { flex: 1; }
.le-name { width: 170px; height: 34px; padding: 0 11px; border-radius: 9px; border: 1px solid var(--line); background: var(--field); color: var(--text); font: inherit; font-size: 13px; outline: 0; user-select: text; }
.le-name:focus { border-color: var(--accent); }
.le-mine { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
.le-mine:empty { display: none; }
.le-saved { display: inline-flex; align-items: center; height: 30px; overflow: hidden; border-radius: 8px; background: var(--hover); }
.le-saved button { height: 30px; padding: 0 11px; border: 0; background: none; color: var(--text); font: 600 12px "Segoe UI", sans-serif; cursor: pointer; }
.le-saved button + button { display: grid; place-items: center; padding: 0 7px; color: var(--muted); }
.le-saved button + button:hover { color: var(--text); }
.le-saved svg { width: 13px; height: 13px; }
.le-ask { position: fixed; inset: 0; z-index: 200; display: grid; place-items: center; padding: 16px; background: #0008; }
.le-ask .box { width: min(430px, 100%); padding: 20px 22px; border-radius: 16px; background: var(--solid-bg); color: var(--solid-text); box-shadow: 0 24px 60px #000a, 0 0 0 1px var(--line); }
.le-ask h3 { margin: 0 0 6px; font-size: 16px; }
.le-ask p { margin: 0 0 18px; color: color-mix(in srgb, var(--solid-text) 65%, transparent); font-size: 13px; line-height: 1.5; }
.le-ask .btns { display: flex; justify-content: flex-end; flex-wrap: wrap; gap: 8px; }
@media (max-width: 1100px) { .le-ranges { grid-template-columns: minmax(0, 1fr); } }
`;

  // Puts the editor into `el`. Changes not yet applied stay while the page around it is redrawn.
  function mount(el, s, io) {
    if (!el || !s) return;
    if (!styled) { const st = document.createElement('style'); st.textContent = STYLE; document.head.appendChild(st); styled = true; }
    const unapplied = pending();
    root = el;
    state = s;
    windows = !!s.win;
    send = io.post;
    reload = io.reload;
    base = read(s.settings);
    if (!unapplied) draft = copy(base);
    drag = null;
    ghost(null);
    root.innerHTML = frame();
    redraw();
  }

  return { mount, read, write, snap, rows, guard, answer, pending };
})();
