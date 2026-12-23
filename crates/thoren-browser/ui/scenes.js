/* Thoren's moving scenes, painted on a canvas. The new tab page and the theme cards in Settings use
   this same code, so a card shows exactly what you get. Every scene is drawn in a world 900 units
   tall and as wide as the canvas asks; a small canvas shows the same picture, smaller. */
(() => {
  'use strict';
  const TAU = Math.PI * 2;
  const seeded = (seed) => () => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646;
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const canvasOf = (w, h) => {
    const c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(w));
    c.height = Math.max(1, Math.round(h));
    return c;
  };
  // A soft round light of one colour ("r,g,b"), painted once and stamped as often as needed.
  const lights = new Map();
  const light = (rgb) => {
    let c = lights.get(rgb);
    if (!c) {
      c = canvasOf(96, 96);
      const g = c.getContext('2d'), r = g.createRadialGradient(48, 48, 0, 48, 48, 48);
      r.addColorStop(0, 'rgba(' + rgb + ',1)');
      r.addColorStop(0.25, 'rgba(' + rgb + ',.55)');
      r.addColorStop(1, 'rgba(' + rgb + ',0)');
      g.fillStyle = r;
      g.fillRect(0, 0, 96, 96);
      lights.set(rgb, c);
    }
    return c;
  };
  const stamp = (g, rgb, x, y, r, a) => {
    g.globalAlpha = a;
    g.drawImage(light(rgb), x - r, y - r, r * 2, r * 2);
    g.globalAlpha = 1;
  };
  const sky = (g, W, stops, y0, y1) => {
    const grad = g.createLinearGradient(0, y0 || 0, 0, y1 || 900);
    stops.forEach((c, i) => grad.addColorStop(i / (stops.length - 1), c));
    g.fillStyle = grad;
    g.fillRect(0, y0 || 0, W, (y1 || 900) - (y0 || 0));
  };
  const disc = (g, x, y, r, fill) => { g.fillStyle = fill; g.beginPath(); g.arc(x, y, r, 0, TAU); g.fill(); };
  const starsOn = (g, W, rnd, n, maxY, k) => {
    for (let i = 0; i < n; i++) {
      g.globalAlpha = 0.25 + rnd() * 0.7;
      disc(g, rnd() * W, rnd() * maxY, (rnd() < 0.06 ? 2.2 : 1) * Math.max(1, k * 0.6), '#fff');
    }
    g.globalAlpha = 1;
  };
  // A range of hills or mountains filled down to the bottom.
  const ridge = (g, W, rnd, base, rough, step, fill) => {
    g.fillStyle = fill;
    g.beginPath();
    g.moveTo(0, 900);
    let y = base;
    for (let x = 0; x <= W + step; x += step) {
      y = clamp(y + (rnd() - 0.5) * rough, base - rough, base + rough * 0.7);
      g.lineTo(x, y);
    }
    g.lineTo(W + step, 900);
    g.fill();
  };
  const pine = (g, x, foot, h, fill) => {
    g.fillStyle = fill;
    g.beginPath();
    const w = h * 0.34;
    for (let i = 0; i < 4; i++) {
      const top = foot - h + i * h * 0.2, half = w * (0.42 + i * 0.2);
      g.moveTo(x, top);
      g.lineTo(x + half, top + h * 0.36);
      g.lineTo(x - half, top + h * 0.36);
      g.closePath();
    }
    g.rect(x - h * 0.025, foot - h * 0.12, h * 0.05, h * 0.14);
    g.fill();
  };
  const wood = (g, W, rnd, foot, size, gap, fill) => {
    for (let x = -20; x < W + 40; x += gap * (0.6 + rnd() * 0.9)) pine(g, x, foot + 6 + rnd() * 10, size * (0.65 + rnd() * 0.7), fill);
    g.fillStyle = fill;
    g.fillRect(0, foot, W, 900 - foot);
  };
  // Things that drift: each has a place (0..1), a size, a speed and its own start.
  const swarm = (n, rnd) => Array.from({ length: Math.max(6, Math.round(n)) }, () => ({ x: rnd(), y: rnd(), r: rnd(), v: 0.4 + rnd() * 0.9, p: rnd() * TAU }));
  const wrap = (v) => v - Math.floor(v);

  const SCENES = {
    forest: {
      back(g, W, rnd, k) {
        sky(g, W, ['#020a14', '#0a2430', '#1b4a3c']);
        starsOn(g, W, rnd, 120, 420, k);
        stamp(g, '214,238,220', W * 0.74, 200, 260, 0.35);
        disc(g, W * 0.74, 200, 54, '#eef8ea');
        [[-18, -12, 13], [16, 6, 9], [-4, 22, 7], [22, -20, 6]].forEach(([x, y, r]) => disc(g, W * 0.74 + x, 200 + y, r, 'rgba(150,185,160,.34)'));
        wood(g, W, rnd, 640, 230, 74, '#12392f');
        wood(g, W, rnd, 730, 290, 104, '#0b271f');
      },
      init: (W, rnd, n) => ({ flies: swarm(90 * n * (W / 1600), rnd), near: swarm(14 * n, rnd) }),
      frame(g, W, t, s, k) {
        for (let i = 0; i < 4; i++) {
          const x = wrap(t * 0.008 * (i % 2 ? 1 : -1) + i * 0.27) * (W + 900) - 450;
          g.save(); g.translate(x, 690 + i * 42); g.scale(5, 1); stamp(g, '160,205,190', 0, 0, 90, 0.11); g.restore();
        }
        g.globalCompositeOperation = 'lighter';
        for (const f of s.flies) {
          const x = wrap(f.x + Math.sin(t * 0.11 * f.v + f.p) * 0.03 + t * 0.002 * (f.r - 0.5)) * W;
          const y = 470 + f.y * 360 + Math.sin(t * 0.7 * f.v + f.p * 2) * 26;
          const beat = Math.max(0, Math.sin(t * 1.6 * f.v + f.p * 3));
          stamp(g, '200,255,120', x, y, (9 + f.r * 14) * k, 0.12 + beat * 0.75);
          disc(g, x, y, (1.4 + f.r * 1.6) * k, 'rgba(240,255,190,' + (0.25 + beat * 0.75) + ')');
        }
        g.globalCompositeOperation = 'source-over';
      },
      front(g, W, rnd) { wood(g, W, rnd, 860, 250, 150, '#04120e'); },
      over(g, W, t, s, k) {
        g.globalCompositeOperation = 'lighter';
        for (const f of s.near) stamp(g, '214,255,140', wrap(f.x + t * 0.006 * (f.r - 0.5)) * W, 620 + f.y * 250 + Math.sin(t * 0.5 + f.p) * 40, (22 + f.r * 26) * Math.sqrt(k), 0.25 + 0.25 * Math.sin(t * f.v + f.p));
        g.globalCompositeOperation = 'source-over';
      },
    },
    ocean: {
      back(g, W, rnd, k) {
        sky(g, W, ['#040a22', '#173368', '#4f7fb0'], 0, 540);
        starsOn(g, W, rnd, 160, 340, k);
        stamp(g, '190,214,255', W * 0.68, 220, 330, 0.4);
        disc(g, W * 0.68, 220, 62, '#f3f7ff');
      },
      init: (W, rnd, n) => ({ glints: swarm(130 * n, rnd) }),
      frame(g, W, t, s, k) {
        sky(g, W, ['#2b5a86', '#0d3355', '#020d1c'], 520, 900);
        const mx = W * 0.68;
        for (let i = 0; i < 26; i++) {
          const y = 530 + i * i * 0.56;
          if (y > 900) break;
          const w = (26 + i * 9) * (0.55 + 0.45 * Math.sin(t * 1.7 + i * 1.9));
          g.fillStyle = 'rgba(222,236,255,' + (0.5 - i * 0.016) + ')';
          g.fillRect(mx - w / 2 + Math.sin(t * 0.9 + i) * 9, y, w, Math.max(3, 2 + i * 0.3) * Math.sqrt(k));
        }
        for (let layer = 0; layer < 5; layer++) {
          const base = 562 + layer * layer * 17, amp = 6 + layer * 7, len = 150 + layer * 90, speed = (layer % 2 ? -1 : 1) * (0.55 + layer * 0.16);
          const at = (x) => base + Math.sin(x / len * TAU * 0.5 + t * speed) * amp + Math.sin(x / (len * 0.43) + t * speed * 1.7 + layer) * amp * 0.4;
          g.beginPath();
          g.moveTo(0, 900);
          for (let x = 0; x <= W + 24; x += 24) g.lineTo(x, at(x));
          g.lineTo(W + 24, 900);
          g.fillStyle = 'rgba(' + (16 - layer * 2) + ',' + (62 - layer * 9) + ',' + (104 - layer * 13) + ',.72)';
          g.fill();
          g.beginPath();
          for (let x = 0; x <= W + 24; x += 24) g[x ? 'lineTo' : 'moveTo'](x, at(x));
          g.strokeStyle = 'rgba(160,206,255,' + (0.34 - layer * 0.045) + ')';
          g.lineWidth = 2 * k;
          g.stroke();
        }
        for (const p of s.glints) {
          const on = Math.sin(t * 2.2 * p.v + p.p);
          if (on > 0.55) stamp(g, '200,228,255', p.x * W + (mx - p.x * W) * 0.35, 545 + p.y * p.y * 330, (4 + p.r * 7) * k, (on - 0.55) * 1.8);
        }
      },
    },
    embers: {
      back(g, W) { sky(g, W, ['#060304', '#160806', '#46160a']); },
      init: (W, rnd, n) => ({ sparks: swarm(200 * n * (W / 1600), rnd), smoke: swarm(9, rnd) }),
      frame(g, W, t, s, k) {
        for (const p of s.smoke) stamp(g, '60,36,32', wrap(p.x + t * 0.006 * (p.r - 0.5)) * W, 900 - wrap(p.y + t * 0.018 * p.v) * 900, 190 + p.r * 160, 0.34);
        g.globalCompositeOperation = 'lighter';
        const flicker = 0.5 + 0.09 * Math.sin(t * 7.3) + 0.07 * Math.sin(t * 13.1) + 0.05 * Math.sin(t * 2.9);
        for (let i = 0; i < 6; i++) { g.save(); g.translate(W * (i + 0.5) / 6, 930); g.scale(2.2, 1); stamp(g, i % 2 ? '255,96,20' : '255,140,36', 0, 0, 230 + 40 * Math.sin(t * 3 + i * 2), flicker); g.restore(); }
        for (const p of s.sparks) {
          const life = wrap(p.y + t * 0.075 * p.v), y = 930 - life * (560 + p.r * 420);
          const x = p.x * W + Math.sin(t * 1.4 * p.v + p.p + life * 6) * (14 + life * 52);
          const fade = (1 - life) * clamp(life * 9, 0, 1), size = (1.5 + p.r * 2.6) * k;
          stamp(g, p.r > 0.7 ? '255,206,120' : '255,112,30', x, y, size * 5, fade * 0.7);
          g.strokeStyle = 'rgba(255,214,150,' + fade + ')';
          g.lineWidth = size;
          g.lineCap = 'round';
          g.beginPath();
          g.moveTo(x, y);
          g.lineTo(x - Math.cos(t * 1.4 * p.v + p.p + life * 6) * 7, y + 10 + p.v * 9);
          g.stroke();
        }
        g.globalCompositeOperation = 'source-over';
      },
      front(g, W, rnd) { ridge(g, W, rnd, 862, 56, 46, '#0d0504'); },
    },
    aurora: {
      back(g, W, rnd, k) {
        sky(g, W, ['#01030b', '#06182c', '#0c2a35']);
        starsOn(g, W, rnd, 260 * (W / 1600), 640, k);
      },
      init(W, rnd, n) {
        const curtain = (rgb) => {
          const c = canvasOf(8, 256), g = c.getContext('2d'), v = g.createLinearGradient(0, 0, 0, 256);
          v.addColorStop(0, 'rgba(' + rgb + ',0)');
          v.addColorStop(0.62, 'rgba(' + rgb + ',.34)');
          v.addColorStop(0.9, 'rgba(' + rgb + ',.95)');
          v.addColorStop(1, 'rgba(' + rgb + ',0)');
          g.fillStyle = v;
          g.fillRect(0, 0, 8, 256);
          return c;
        };
        return { curtains: [curtain('70,255,190'), curtain('64,190,255'), curtain('176,108,255')], twinkle: swarm(40 * n, rnd) };
      },
      frame(g, W, t, s, k) {
        g.globalCompositeOperation = 'lighter';
        s.curtains.forEach((c, i) => {
          for (let x = -40; x < W + 40; x += 11) {
            const u = x / 260 + i * 2.1;
            const foot = 420 + i * 62 + Math.sin(u * 1.1 + t * 0.21) * 74 + Math.sin(u * 2.7 - t * 0.33 + i) * 34;
            const tall = 250 + Math.sin(u * 3.9 + t * 0.55) * 80 + Math.sin(u * 9 - t * 0.9) * 34;
            g.globalAlpha = clamp(0.3 + 0.24 * Math.sin(u * 5.3 + t * 0.7) + 0.16 * Math.sin(u * 17 - t * 1.3), 0.03, 0.8);
            g.drawImage(c, x, foot - tall, 14, tall);
          }
        });
        g.globalAlpha = 1;
        for (const p of s.twinkle) stamp(g, '220,238,255', p.x * W, p.y * 520, (7 + p.r * 9) * k, Math.max(0, Math.sin(t * 1.5 * p.v + p.p)) * 0.8);
        g.globalCompositeOperation = 'source-over';
      },
      front(g, W, rnd) {
        ridge(g, W, rnd, 690, 120, 70, '#0a1b28');
        ridge(g, W, rnd, 790, 70, 44, '#050e16');
        const v = g.createLinearGradient(0, 830, 0, 900);
        v.addColorStop(0, 'rgba(40,150,140,.34)');
        v.addColorStop(1, 'rgba(2,8,14,1)');
        g.fillStyle = v;
        g.fillRect(0, 830, W, 70);
      },
    },
    space: {
      back(g, W) { sky(g, W, ['#04030d', '#0b0722', '#120a2c']); },
      init(W, rnd, n) {
        const planet = canvasOf(360, 360), g = planet.getContext('2d');
        const body = g.createRadialGradient(140, 130, 10, 180, 180, 110);
        body.addColorStop(0, '#d9c2ff');
        body.addColorStop(0.45, '#7c55d9');
        body.addColorStop(1, '#1a0e3d');
        const ring = (from, to) => {
          g.save(); g.translate(180, 180); g.rotate(-0.34); g.scale(1, 0.3);
          [[164, 9, '.55'], [146, 16, '.34'], [128, 6, '.6']].forEach(([r, w, a]) => { g.strokeStyle = 'rgba(214,196,255,' + a + ')'; g.lineWidth = w; g.beginPath(); g.arc(0, 0, r, from, to); g.stroke(); });
          g.restore();
        };
        ring(Math.PI, TAU);
        disc(g, 180, 180, 96, body);
        ring(0, Math.PI);
        return { planet, far: swarm(220 * n * (W / 1600), rnd), mid: swarm(90 * n * (W / 1600), rnd), near: swarm(26 * n, rnd) };
      },
      frame(g, W, t, s, k) {
        g.globalCompositeOperation = 'lighter';
        [['110,60,220', 0.22, 0.3, 430], ['40,110,220', 0.62, 0.66, 380], ['200,60,160', 0.82, 0.24, 300], ['60,40,160', 0.48, 0.42, 520]].forEach(([c, x, y, r], i) => {
          stamp(g, c, W * x + Math.sin(t * 0.045 + i * 2) * 70, 900 * y + Math.cos(t * 0.037 + i) * 50, r, 0.3 + 0.07 * Math.sin(t * 0.2 + i));
        });
        [[s.far, 0.0025, 1.1, 0.55], [s.mid, 0.006, 1.8, 0.75], [s.near, 0.014, 2.6, 1]].forEach(([list, speed, size, alpha]) => {
          for (const p of list) {
            const x = wrap(p.x - t * speed) * W, y = p.y * 900, a = alpha * (0.65 + 0.35 * Math.sin(t * p.v * 2 + p.p));
            disc(g, x, y, size * (0.5 + p.r) * Math.max(1, k * 0.55), 'rgba(236,232,255,' + a + ')');
            if (size > 2 && p.r > 0.6) stamp(g, '180,160,255', x, y, 17 * k, a * 0.6);
          }
        });
        const shot = wrap(t / 4.6), run = Math.floor(t / 4.6);
        if (shot < 0.2) {
          const u = shot / 0.2, x = W * (0.12 + wrap(run * 0.618) * 0.7) + u * 420, y = 90 + wrap(run * 0.377) * 260 + u * 190;
          const tail = g.createLinearGradient(x, y, x - 180, y - 82);
          tail.addColorStop(0, 'rgba(255,255,255,' + (1 - u) + ')');
          tail.addColorStop(1, 'rgba(255,255,255,0)');
          g.strokeStyle = tail;
          g.lineWidth = 3 * k;
          g.beginPath(); g.moveTo(x, y); g.lineTo(x - 180, y - 82); g.stroke();
        }
        g.globalCompositeOperation = 'source-over';
        g.drawImage(s.planet, W * 0.76 - 180, 170 - 180 + Math.sin(t * 0.25) * 12, 360, 360);
      },
    },
    sky: {
      back(g, W) {
        sky(g, W, ['#3d8fe0', '#8fc8f4', '#e4f5ff']);
        stamp(g, '255,244,190', W * 0.82, 160, 280, 0.75);
        disc(g, W * 0.82, 160, 66, '#fff7cf');
      },
      init(W, rnd, n) {
        const puff = () => {
          const c = canvasOf(420, 200), g = c.getContext('2d');
          for (let i = 0; i < 15; i++) {
            const x = 80 + rnd() * 260, r = 34 + rnd() * 44, y = 128 - rnd() * 40 - (1 - Math.abs(x - 210) / 180) * 26;
            const s = g.createRadialGradient(x, y - r * 0.2, r * 0.2, x, y, r);
            s.addColorStop(0, 'rgba(255,255,255,.96)');
            s.addColorStop(0.72, 'rgba(250,253,255,.82)');
            s.addColorStop(1, 'rgba(235,246,255,0)');
            disc(g, x, y, r, s);
          }
          return c;
        };
        return { puffs: [puff(), puff(), puff()], clouds: swarm(9 * (W / 1600) + 2, rnd), birds: swarm(7 * n, rnd) };
      },
      frame(g, W, t, s, k) {
        g.save();
        g.translate(W * 0.82, 160);
        g.rotate(t * 0.02);
        g.fillStyle = 'rgba(255,248,205,.09)';
        for (let i = 0; i < 12; i++) { g.rotate(TAU / 12); g.beginPath(); g.moveTo(0, 0); g.lineTo(-52, 560); g.lineTo(52, 560); g.fill(); }
        g.restore();
        s.clouds.forEach((c, i) => {
          const w = 240 + c.r * 330, x = wrap(c.x + t * 0.0042 * c.v) * (W + w) - w;
          g.globalAlpha = 0.72 + c.r * 0.28;
          g.drawImage(s.puffs[i % 3], x, 60 + c.y * 400, w, w * 0.47);
        });
        g.globalAlpha = 1;
        g.strokeStyle = 'rgba(40,70,110,.6)';
        g.lineWidth = 2.6 * k;
        for (const b of s.birds) {
          const x = wrap(b.x * 0.18 + t * 0.016) * (W + 200) - 100 - b.y * 120, y = 280 + b.y * 150 + Math.sin(t * 0.6 + b.p) * 14, flap = Math.sin(t * 6 * b.v + b.p) * 9, w = 13 + b.r * 7;
          g.beginPath(); g.moveTo(x - w, y - flap); g.quadraticCurveTo(x - w * 0.4, y - 6, x, y); g.quadraticCurveTo(x + w * 0.4, y - 6, x + w, y - flap); g.stroke();
        }
      },
      front(g, W, rnd) {
        ridge(g, W, rnd, 730, 60, 130, '#9ed08f');
        ridge(g, W, rnd, 800, 50, 110, '#6fb46b');
        ridge(g, W, rnd, 866, 34, 90, '#4a9455');
      },
    },
    mint: {
      back(g, W) { sky(g, W, ['#f2fbf6', '#d6f1e4', '#b8e4d0']); },
      init: (W, rnd, n) => ({ bokeh: swarm(22 * n + 6, rnd), leaves: swarm(34 * n * (W / 1600), rnd) }),
      frame(g, W, t, s, k) {
        for (const b of s.bokeh) stamp(g, b.r > 0.5 ? '255,255,255' : '130,214,176', wrap(b.x + t * 0.003 * (b.r - 0.5)) * W, b.y * 900 + Math.sin(t * 0.2 * b.v + b.p) * 30, 70 + b.r * 150, 0.55);
        for (const l of s.leaves) {
          const x = wrap(l.x + t * 0.011 * l.v + Math.sin(t * 0.4 + l.p) * 0.015) * (W + 80) - 40, y = wrap(l.y + t * 0.022 * l.v) * 980 - 40;
          const size = (9 + l.r * 14) * Math.sqrt(k);
          g.save();
          g.translate(x, y);
          g.rotate(Math.sin(t * l.v + l.p) * 0.9 + l.p);
          g.scale(1, 0.55 + 0.45 * Math.abs(Math.sin(t * 0.9 * l.v + l.p)));
          g.fillStyle = l.r > 0.5 ? 'rgba(22,150,100,.72)' : 'rgba(90,190,140,.66)';
          g.beginPath(); g.moveTo(-size, 0); g.quadraticCurveTo(0, -size * 0.85, size, 0); g.quadraticCurveTo(0, size * 0.85, -size, 0); g.fill();
          g.restore();
        }
      },
    },
    synthwave: {
      back(g, W, rnd, k) {
        sky(g, W, ['#0d0124', '#3a0760', '#c2247f', '#ff6a5c'], 0, 590);
        starsOn(g, W, rnd, 130, 300, k);
        const cx = W / 2, cy = 420, r = 210;
        stamp(g, '255,110,150', cx, cy, 420, 0.5);
        const face = g.createLinearGradient(0, cy - r, 0, cy + r);
        face.addColorStop(0, '#ffe66d');
        face.addColorStop(0.5, '#ff8a4c');
        face.addColorStop(1, '#ff2e88');
        g.save();
        g.beginPath();
        let y = cy - r;
        g.rect(cx - r, y, r * 2, r);
        for (let i = 0, top = cy; i < 9; i++) { const h = 24 - i * 1.9; g.rect(cx - r, top, r * 2, h); top += h + 3 + i * 2.2; }
        g.clip();
        disc(g, cx, cy, r, face);
        g.restore();
        ridge(g, W, rnd, 540, 110, 90, '#23063f');
        ridge(g, W, rnd, 575, 40, 60, '#150330');
      },
      init: () => ({}),
      frame(g, W, t, s, k) {
        sky(g, W, ['#1a0334', '#05010f'], 590, 900);
        g.strokeStyle = 'rgba(255,62,165,.75)';
        g.lineWidth = 2 * Math.max(1, k * 0.7);
        g.beginPath();
        for (let i = 0; i < 18; i++) {
          const u = (i + wrap(t * 0.7)) / 18, y = 590 + u * u * 320;
          g.moveTo(0, y); g.lineTo(W, y);
        }
        for (let i = -16; i <= 16; i++) { g.moveTo(W / 2 + i * 26, 590); g.lineTo(W / 2 + i * 210, 900); }
        g.stroke();
        g.strokeStyle = '#57e9ff';
        g.lineWidth = 2.5 * k;
        g.beginPath(); g.moveTo(0, 590); g.lineTo(W, 590); g.stroke();
      },
    },
    rain: {
      back(g, W, rnd, k) {
        sky(g, W, ['#050914', '#0f1c38', '#2a2450']);
        for (let i = 0; i < 16; i++) stamp(g, ['56,189,248', '236,72,153', '250,204,21', '129,140,248'][i % 4], rnd() * W, 520 + rnd() * 300, 80 + rnd() * 120, 0.34);
        for (const [foot, tall, fill, lit] of [[760, 300, '#101a33', 0.14], [860, 360, '#080d1c', 0.24]]) {
          for (let x = -30; x < W; ) {
            const w = 60 + rnd() * 110, h = 110 + rnd() * tall, top = foot - h;
            g.fillStyle = fill;
            g.fillRect(x, top, w, 900 - top);
            for (let wy = top + 14; wy < foot - 10; wy += 22) {
              for (let wx = x + 10; wx < x + w - 12; wx += 20) {
                if (rnd() < lit) { g.fillStyle = rnd() < 0.7 ? 'rgba(255,214,130,.8)' : 'rgba(120,210,255,.8)'; g.fillRect(wx, wy, 7, 10); }
              }
            }
            x += w + 6 + rnd() * 20;
          }
        }
      },
      init: (W, rnd, n) => ({ drops: swarm(330 * n * (W / 1600), rnd), glows: swarm(14, rnd), rings: swarm(26 * n, rnd) }),
      frame(g, W, t, s, k) {
        g.globalCompositeOperation = 'lighter';
        for (const p of s.glows) stamp(g, p.r > 0.5 ? '56,189,248' : '236,72,153', p.x * W, 700 + p.y * 170, 30 + p.r * 40, 0.3 + 0.3 * Math.sin(t * p.v + p.p));
        const bolt = wrap(t / 9.5);
        if (bolt < 0.035) { g.fillStyle = 'rgba(180,200,255,' + (0.34 * (1 - bolt / 0.035) * (Math.sin(bolt * 900) > -0.3 ? 1 : 0.2)) + ')'; g.fillRect(0, 0, W, 900); }
        g.globalCompositeOperation = 'source-over';
        g.lineCap = 'round';
        g.lineWidth = 1.5 * k;
        for (const d of s.drops) {
          const y = wrap(d.y + t * (0.85 + d.v * 0.5)) * 960 - 30, x = wrap(d.x + y * 0.00016) * (W + 120) - 60, len = 16 + d.r * 34;
          g.strokeStyle = 'rgba(170,205,255,' + (0.18 + d.r * 0.34) + ')';
          g.beginPath(); g.moveTo(x, y); g.lineTo(x - len * 0.17, y - len); g.stroke();
        }
        for (const r of s.rings) {
          const u = wrap(r.y + t * 0.9 * r.v);
          g.strokeStyle = 'rgba(170,205,255,' + (0.42 * (1 - u)) + ')';
          g.beginPath(); g.ellipse(r.x * W, 862 + r.r * 34, 4 + u * 26, 1 + u * 6, 0, 0, TAU); g.stroke();
        }
      },
    },
    sakura: {
      back(g, W, rnd, k) {
        sky(g, W, ['#1b1030', '#4a2a55', '#a85a7e', '#f2b3b8']);
        starsOn(g, W, rnd, 60, 260, k);
        stamp(g, '255,224,230', W * 0.72, 250, 340, 0.45);
        disc(g, W * 0.72, 250, 96, '#ffeef0');
        ridge(g, W, rnd, 740, 90, 100, '#5b2f55');
        ridge(g, W, rnd, 830, 56, 70, '#33183a');
        const bloom = (x, y, r) => {
          for (let i = 0; i < 24; i++) disc(g, x + (rnd() - 0.5) * r * 2.4, y + (rnd() - 0.5) * r * 1.5, 7 + rnd() * 12, ['#ffc4d6', '#ff9fbd', '#ffdbe6', '#f58aae'][i % 4]);
        };
        const bough = (x, y, x2, y2, w) => {
          g.strokeStyle = '#1d0c20';
          g.lineCap = 'round';
          g.lineWidth = w;
          g.beginPath(); g.moveTo(x, y); g.quadraticCurveTo((x + x2) / 2 + 40, (y + y2) / 2 - 60, x2, y2); g.stroke();
        };
        bough(-40, 90, 330, 190, 34);
        bough(130, 120, 230, 330, 15);
        bough(250, 150, 470, 110, 14);
        bough(330, 190, 430, 300, 9);
        [[330, 190, 54], [230, 330, 44], [470, 110, 50], [430, 300, 36], [130, 80, 48], [380, 150, 40]].forEach(([x, y, r]) => bloom(x, y, r));
      },
      init: (W, rnd, n) => ({ petals: swarm(90 * n * (W / 1600), rnd) }),
      frame(g, W, t, s, k) {
        for (const p of s.petals) {
          const y = wrap(p.y + t * 0.035 * p.v) * 960 - 30, x = wrap(p.x + t * 0.014 * p.v + Math.sin(t * 0.7 * p.v + p.p) * 0.022) * (W + 60) - 30;
          const size = (7 + p.r * 10) * Math.sqrt(k);
          g.save();
          g.translate(x, y);
          g.rotate(t * (p.r - 0.5) * 2.4 + p.p);
          g.scale(1, 0.3 + 0.7 * Math.abs(Math.sin(t * 1.3 * p.v + p.p)));
          g.fillStyle = p.r > 0.6 ? '#ffd3e0' : '#ff9dbc';
          g.beginPath(); g.moveTo(0, -size); g.bezierCurveTo(size, -size * 0.6, size * 0.7, size * 0.8, 0, size); g.bezierCurveTo(-size * 0.7, size * 0.8, -size, -size * 0.6, 0, -size); g.fill();
          g.restore();
        }
      },
    },
    snow: {
      back(g, W, rnd, k) {
        sky(g, W, ['#0a1430', '#28406e', '#8aa3c8']);
        starsOn(g, W, rnd, 90, 320, k);
        stamp(g, '220,232,255', W * 0.22, 190, 230, 0.4);
        disc(g, W * 0.22, 190, 46, '#eef4ff');
        ridge(g, W, rnd, 560, 170, 120, '#4c648f');
        ridge(g, W, rnd, 680, 110, 90, '#7f97bd');
        wood(g, W, rnd, 760, 170, 66, '#1f3354');
        ridge(g, W, rnd, 830, 30, 120, '#dbe6f5');
      },
      init: (W, rnd, n) => ({ far: swarm(190 * n * (W / 1600), rnd), mid: swarm(100 * n * (W / 1600), rnd), near: swarm(30 * n, rnd) }),
      frame(g, W, t, s, k) {
        [[s.far, 0.028, 1.6, 0.6], [s.mid, 0.05, 2.8, 0.82], [s.near, 0.085, 6, 0.9]].forEach(([list, speed, size, alpha]) => {
          for (const p of list) {
            const y = wrap(p.y + t * speed * p.v) * 930 - 15, x = wrap(p.x + Math.sin(t * 0.5 * p.v + p.p) * 0.012 + t * 0.006) * W;
            if (size > 4) stamp(g, '255,255,255', x, y, size * (1 + p.r) * 1.6 * Math.sqrt(k), alpha * 0.7);
            else disc(g, x, y, size * (0.6 + p.r) * Math.max(1, k * 0.6), 'rgba(255,255,255,' + alpha + ')');
          }
        });
      },
    },
  };

  // ---- Running them ----
  const live = new Set();
  let timer = 0;
  const seen = 'IntersectionObserver' in window ? new IntersectionObserver((list) => {
    for (const e of list) if (e.target.__scene) e.target.__scene.visible = e.isIntersecting;
    wake();
  }) : null;

  function build(s) {
    const c = s.canvas, box = c.getBoundingClientRect(), ratio = s.full ? Math.min(devicePixelRatio || 1, 1.25) : Math.min(devicePixelRatio || 1, 2);
    const w = Math.round((box.width || c.clientWidth) * ratio), h = Math.round((box.height || c.clientHeight) * ratio);
    if (w < 8 || h < 8) return false;
    c.width = w;
    c.height = h;
    const scene = s.scene, unit = h / 900;
    s.unit = unit;
    s.W = w / unit;
    // Small pictures get bigger specks, or nothing would be seen in them.
    s.k = clamp(0.42 / unit, 1, 4.5);
    const density = clamp((w * h) / (1100 * 600), 0.22, 1);
    const rnd = seeded(s.seed);
    const layer = (paint) => {
      if (!paint) return null;
      const l = canvasOf(w, h), g = l.getContext('2d');
      g.setTransform(unit, 0, 0, unit, 0, 0);
      paint(g, s.W, rnd, s.k);
      return l;
    };
    s.back = layer(scene.back);
    s.front = layer(scene.front);
    s.state = scene.init(s.W, rnd, density);
    s.g = c.getContext('2d');
    s.size = c.clientWidth + 'x' + c.clientHeight;
    return true;
  }

  function paint(s, t) {
    const g = s.g;
    g.setTransform(1, 0, 0, 1, 0, 0);
    // A see-through scene must not pile up on itself.
    g.clearRect(0, 0, s.canvas.width, s.canvas.height);
    g.drawImage(s.back, 0, 0);
    g.setTransform(s.unit, 0, 0, s.unit, 0, 0);
    s.scene.frame(g, s.W, t, s.state, s.k);
    if (s.front) {
      g.setTransform(1, 0, 0, 1, 0, 0);
      g.drawImage(s.front, 0, 0);
      if (s.scene.over) {
        g.setTransform(s.unit, 0, 0, s.unit, 0, 0);
        s.scene.over(g, s.W, t, s.state, s.k);
      }
    }
  }

  let held = false;
  function tick(now) {
    timer = 0;
    let running = false;
    for (const s of live) {
      if (!s.canvas.isConnected) { live.delete(s); if (seen) seen.unobserve(s.canvas); continue; }
      if (!s.visible) continue;
      const sized = s.canvas.clientWidth + 'x' + s.canvas.clientHeight;
      if (sized !== s.size && !build(s)) continue;
      const still = held || s.still;
      if (!still) running = true;
      if (still && s.drawn === s.size) continue;
      if (!still && now - s.last < 1000 / s.fps - 4) continue;
      s.t += still ? 0 : Math.min(0.1, (now - s.last) / 1000);
      s.last = now;
      s.drawn = s.size;
      paint(s, s.t);
    }
    if (running && !document.hidden) wake();
  }
  function wake() { if (!timer) timer = requestAnimationFrame(tick); }
  document.addEventListener('visibilitychange', () => { if (!document.hidden) wake(); });
  addEventListener('resize', wake);

  window.ThorenScenes = {
    names: Object.keys(SCENES),
    // Starts a scene on a canvas. `full` is a page background, else it is a small picture.
    mount(canvas, name, o) {
      const scene = SCENES[name];
      if (!scene) return null;
      const s = { canvas, scene, full: !!(o && o.full), still: !!(o && o.still), fps: (o && o.fps) || 30, seed: 1234 + Object.keys(SCENES).indexOf(name) * 97, t: 7, last: 0, visible: true, size: '', drawn: '' };
      canvas.__scene = s;
      if (!build(s)) s.size = '';
      else paint(s, s.t);
      live.add(s);
      if (seen) seen.observe(canvas);
      wake();
      return {
        set fps(v) { s.fps = v || 30; },
        stop() { live.delete(s); if (seen) seen.unobserve(canvas); },
      };
    },
    // Freezes every scene where it is (another window in front, or animations turned off).
    hold(on) { held = !!on; wake(); },
  };
})();
