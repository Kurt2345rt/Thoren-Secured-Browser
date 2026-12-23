/* Thoren companions: the pets that live in the corner of the new tab page.
   Every 100 ads and trackers Thoren blocks, a crate of food is found. Up to five companions (the first is free),
   slow growth over about a year, real food traits, a kitchen, care, games, tricks, quests, illness and medicine.
   Everything is drawn here (no emoji, no picture files) and kept on this PC in companion.json; nothing is sent anywhere. */
(() => {
  'use strict';
  const DAY = 864e5, EVERY = 100, ITEM_CAP = 99, VERSION = 3, REVIVES = 5, PENALTY = 30;
  const send = (m) => window.ipc.postMessage(JSON.stringify(m));
  const esc = (t) => String(t).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  const clamp = (n, a, b) => Math.max(a, Math.min(b, n));
  const fmt = (n) => Math.round(n).toLocaleString();
  let nowFn = () => Date.now();

  /* ================================================================ icons: all drawn, 32 x 32 */
  const svgw = (body, cls, vb) => `<svg class="${cls || 'ci'}" viewBox="${vb || '0 0 32 32'}" aria-hidden="true">${body}</svg>`;
  const P = {
    bone: (c) => `<g transform="rotate(-30 16 16)" fill="${c || '#efe6d2'}"><rect x="8" y="13" width="16" height="6" rx="3"/><circle cx="7.5" cy="12.5" r="3.6"/><circle cx="7.5" cy="19.5" r="3.6"/><circle cx="24.5" cy="12.5" r="3.6"/><circle cx="24.5" cy="19.5" r="3.6"/></g>`,
    flame: () => `<path d="M16 2c1 6 8 9 8 16a8 8 0 0 1-16 0c0-4 2-7 4-9 0 3 1 5 3 6-1-4 0-9 1-13z" fill="#ff7a2f"/><path d="M16 15c2.5 2 3.5 4.5 3.5 6.5a3.5 3.5 0 0 1-7 0c0-2 1-4.5 3.5-6.5z" fill="#ffd34d"/>`,
    snow: (c) => `<g stroke="${c || '#8fd3ff'}" stroke-width="2.4" stroke-linecap="round" fill="none"><path d="M16 4v24M5.6 10l20.8 12M5.6 22l20.8-12"/><path d="M12.5 6.5L16 9l3.5-2.5M12.5 25.5L16 23l3.5 2.5"/></g>`,
    revive: (c) => `<path d="M25 11.5A10 10 0 1 0 26 19" stroke="${c || '#6fd6b0'}" stroke-width="3.2" fill="none" stroke-linecap="round"/><path d="M27.5 4.5v8.5H19z" fill="${c || '#6fd6b0'}"/>`,
    cake: () => `<rect x="6" y="15" width="20" height="12" rx="2.5" fill="#fff3e6"/><path d="M6 18c3 2.5 5-1 7 1s5-1 7 1 4.5-1 6 0v-3.5c0-1.5-1-2.5-2.5-2.5h-15C7 14 6 15 6 16.5z" fill="#e86fa0"/><rect x="15" y="8" width="2" height="6" fill="#4fa8e8"/><path d="M16 3c2.2 2 1.6 4.2 0 4.2S13.8 5 16 3z" fill="#f2b632"/>`,
    heart: (c) => `<path d="M16 27C6.5 20.5 3 15.5 3 11c0-3.6 2.8-6.5 6.4-6.5 2.7 0 4.7 1.6 6.6 4.1 1.9-2.5 3.9-4.1 6.6-4.1C26.2 4.5 29 7.4 29 11c0 4.5-3.5 9.5-13 16z" fill="${c || '#ff5c8a'}"/>`,
    star: (c) => `<path d="M16 2.5l4 8.3 9 1.2-6.6 6.3 1.7 9L16 22.9l-8.1 4.4 1.7-9L3 12l9-1.2z" fill="${c || '#ffd34d'}"/>`,
    sparkle: (c) => `<path d="M16 2l3 11 11 3-11 3-3 11-3-11-11-3 11-3z" fill="${c || '#fff3a8'}"/>`,
    drop: (c) => `<path d="M16 3c5 7 9 12 9 17a9 9 0 0 1-18 0c0-5 4-10 9-17z" fill="${c || '#59c3ff'}"/><ellipse cx="12.5" cy="19" rx="2" ry="3.2" fill="#fff" opacity=".45"/>`,
    note: (c) => `<g fill="${c || '#9fb4ff'}"><path d="M11 6.5L26 3v17h-2.6V8.3L13.6 10.4V23H11z"/><ellipse cx="8.5" cy="23.5" rx="4.5" ry="3.6"/><ellipse cx="21.5" cy="20.5" rx="4.5" ry="3.6"/></g>`,
    steam: (c) => `<g stroke="${c || '#dfe6f2'}" stroke-width="2.6" fill="none" stroke-linecap="round"><path d="M9 28c-3-4 3-6 0-10s3-6 0-10"/><path d="M16 28c-3-4 3-6 0-10s3-6 0-10"/><path d="M23 28c-3-4 3-6 0-10s3-6 0-10"/></g>`,
    zzz: (c) => `<path d="M5 8h11L5 22h11M18 14h8l-8 9h8" stroke="${c || '#9fb4ff'}" stroke-width="2.8" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`,
    bubble: (c) => `<circle cx="16" cy="16" r="11" fill="${c || '#bfe3ff'}" opacity=".3"/><circle cx="16" cy="16" r="11" fill="none" stroke="${c || '#bfe3ff'}" stroke-width="2"/><ellipse cx="12" cy="11.5" rx="3.2" ry="2" fill="#fff" opacity=".8"/>`,
    leaf: (c) => `<path d="M5 27C5 13 13 6 27 5c-1 14-8 22-22 22z" fill="${c || '#6cc26a'}"/><path d="M6 26L20 12" stroke="#fff" stroke-width="1.5" opacity=".5"/>`,
    puff: (c) => `<g fill="${c || '#e6ebf3'}"><circle cx="10" cy="18" r="6"/><circle cx="17" cy="13" r="7"/><circle cx="23" cy="19" r="5.5"/><rect x="9" y="18" width="15" height="6" rx="3"/></g>`,
    bolt: (c) => `<path d="M18.5 2L6.5 18h8L12 30 25.5 13H17z" fill="${c || '#ffd34d'}"/>`,
    swirl: (c) => `<path d="M16 16m-2 0a2 2 0 1 1 4 0 4 4 0 1 1-8 0 6 6 0 1 1 12 0 8 8 0 1 1-16 0 10 10 0 1 1 20 0" stroke="${c || '#ffd34d'}" stroke-width="2.4" fill="none" stroke-linecap="round"/>`,
    cross: (c) => `<path d="M8 8l16 16M24 8L8 24" stroke="${c || '#8fdc7a'}" stroke-width="4.5" stroke-linecap="round"/>`,
    ball: (c) => `<circle cx="16" cy="16" r="12" fill="${c || '#ff7a59'}"/><path d="M5 12c7 3 15 3 22 0M5 20c7-3 15-3 22 0" stroke="#fff" stroke-width="2" fill="none" opacity=".85"/>`,
    confetti: () => `<rect x="5" y="6" width="6" height="3" rx="1" transform="rotate(25 8 7.5)" fill="#ff6fa5"/><rect x="18" y="4" width="6" height="3" rx="1" transform="rotate(-20 21 5.5)" fill="#ffd34d"/><rect x="12" y="14" width="6" height="3" rx="1" transform="rotate(40 15 15.5)" fill="#5b9cff"/><rect x="22" y="17" width="6" height="3" rx="1" transform="rotate(-35 25 18.5)" fill="#6fd6b0"/><rect x="6" y="22" width="6" height="3" rx="1" transform="rotate(15 9 23.5)" fill="#c06bff"/>`,
    paw: (c) => `<g fill="${c || '#f0d6c0'}"><ellipse cx="16" cy="21" rx="7" ry="6"/><ellipse cx="7.5" cy="13.5" rx="2.8" ry="3.4"/><ellipse cx="12.5" cy="8.5" rx="2.8" ry="3.4"/><ellipse cx="19.5" cy="8.5" rx="2.8" ry="3.4"/><ellipse cx="24.5" cy="13.5" rx="2.8" ry="3.4"/></g>`,
    moon: (c) => `<path d="M20 3.5A12.5 12.5 0 1 0 28.5 22 10 10 0 0 1 20 3.5z" fill="${c || '#ffe58a'}"/>`,
    tub: () => `<circle cx="10" cy="11" r="3.4" fill="#bfe3ff"/><circle cx="16" cy="8.5" r="4" fill="#d6eeff"/><circle cx="22" cy="11" r="3" fill="#bfe3ff"/><rect x="3" y="13" width="26" height="10" rx="5" fill="#e9eef7"/><rect x="3" y="13" width="26" height="3.5" rx="1.7" fill="#cfd8e8"/><path d="M7 23l-1.5 4M25 23l1.5 4" stroke="#aab4c6" stroke-width="2.2" stroke-linecap="round"/>`,
    target: () => `<circle cx="16" cy="16" r="12.5" fill="#e0453d"/><circle cx="16" cy="16" r="9" fill="#fff"/><circle cx="16" cy="16" r="5.5" fill="#e0453d"/><circle cx="16" cy="16" r="2.2" fill="#fff"/>`,
    cards: () => `<rect x="4" y="7" width="13" height="18" rx="2.5" transform="rotate(-12 10.5 16)" fill="#5b9cff"/><rect x="15" y="7" width="13" height="18" rx="2.5" transform="rotate(10 21.5 16)" fill="#e9eef7"/><path d="M21.5 12.5l1.3 2.6 2.8.4-2 2 .5 2.8-2.6-1.3-2.5 1.3.5-2.8-2-2 2.7-.4z" fill="#ffb03a"/>`,
    shovel: () => `<path d="M14 4h4v13h-4z" fill="#b07a3a"/><rect x="12" y="2" width="8" height="3.5" rx="1.5" fill="#8a5a2a"/><path d="M9 17h14v4c0 5-3.5 8-7 9-3.5-1-7-4-7-9z" fill="#aab4c6"/><path d="M12 19v4" stroke="#fff" stroke-width="1.6" opacity=".5"/>`,
    gradcap: (c) => `<g fill="${c || '#9fb4ff'}"><path d="M2 12.5L16 6l14 6.5L16 19z"/><path d="M8 16v6c4.5 3.5 11.5 3.5 16 0v-6l-8 3.7z" opacity=".85"/></g><path d="M27 13.5v8" stroke="#ffd34d" stroke-width="1.8"/><circle cx="27" cy="22.5" r="1.8" fill="#ffd34d"/>`,
    clipboard: () => `<rect x="6" y="5" width="20" height="24" rx="3" fill="#e9eef7"/><rect x="11.5" y="3" width="9" height="5" rx="1.8" fill="#8d97a8"/><path d="M10.5 14h11M10.5 19h11M10.5 24h7" stroke="#8d97a8" stroke-width="2.2" stroke-linecap="round"/>`,
    chest: () => `<path d="M4 14c0-5 4-8 12-8s12 3 12 8z" fill="#c4823a"/><rect x="4" y="14" width="24" height="13" rx="2" fill="#a8672a"/><rect x="4" y="13" width="24" height="3" fill="#f2c94c"/><rect x="14" y="14" width="4" height="6" rx="1" fill="#f2c94c"/><circle cx="9" cy="10" r="2" fill="#ffe58a"/><circle cx="21" cy="9" r="1.6" fill="#ffe58a"/>`,
    worm: () => `<path d="M5 23c3-6 6 0 9-5s6 0 9-6" stroke="#e88aa0" stroke-width="4.5" fill="none" stroke-linecap="round"/><circle cx="23.5" cy="11" r="1" fill="#1b2233"/>`,
    sock: () => `<path d="M11 3h9v13l5 5c2.5 2.5 1 6.5-3 6.5-1.7 0-3-.8-4-1.8l-7-7c-.7-.7-1-1.6-1-2.6V3z" fill="#d8dde8"/><rect x="11" y="3" width="9" height="4.5" fill="#e0453d"/><circle cx="19" cy="24" r="1.4" fill="#aab4c6"/>`,
    hole: () => `<ellipse cx="16" cy="19" rx="12" ry="6" fill="#5a3a22"/><ellipse cx="16" cy="19.5" rx="9" ry="4" fill="#1f140c"/>`,
    mound: () => `<path d="M3 26c2-9 7-14 13-14s11 5 13 14z" fill="#8a5a3a"/><path d="M8 21c2-3 5-4 8-4" stroke="#a8764e" stroke-width="2" fill="none" stroke-linecap="round"/><circle cx="20" cy="20" r="1.4" fill="#6b4a2f"/><path d="M14 12c0-3 1-5 3-6M17 12c1-2 3-3 5-3" stroke="#6cc26a" stroke-width="1.8" fill="none" stroke-linecap="round"/>`,
    rock: () => `<path d="M4 25l3-10 7-6 9 2 5 9-3 6H8z" fill="#8a8f9c"/><path d="M14 9l-2 8 8 2" stroke="#6b707c" stroke-width="1.6" fill="none"/>`,
    bomb: () => `<circle cx="14" cy="19" r="9" fill="#2b2f3a"/><circle cx="11" cy="16" r="2.4" fill="#fff" opacity=".25"/><path d="M19.5 12l3-3" stroke="#8a8f9c" stroke-width="3"/><path d="M22.5 9c1.5-2 4-2.5 5 0" stroke="#d9a05a" stroke-width="1.6" fill="none"/><circle cx="27.5" cy="8" r="2.2" fill="#ffb03a"/>`,
    back: () => `<path d="M19 7l-9 9 9 9" stroke="currentColor" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`,
    check: (c) => `<path d="M6 17l6.5 6.5L26 9" stroke="${c || '#4cc38a'}" stroke-width="3.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`,
    gift: () => `<rect x="4" y="12" width="24" height="16" rx="2.5" fill="#e0453d"/><rect x="3" y="9" width="26" height="6" rx="2" fill="#ff6a5c"/><rect x="14" y="9" width="4" height="19" fill="#ffd34d"/><path d="M16 9c-4-6-10-5-8-1 1 2 5 1 8 1zm0 0c4-6 10-5 8-1-1 2-5 1-8 1z" fill="#ffd34d"/>`,
    bowl: (c) => `<g fill="${c || '#c98a4a'}"><circle cx="10" cy="15" r="2.8"/><circle cx="15.5" cy="13.5" r="2.8"/><circle cx="21" cy="14.5" r="2.8"/></g><path d="M3 16h26c-1 6.5-6 10.5-13 10.5S4 22.5 3 16z" fill="#4c9bff"/><path d="M3 16h26" stroke="#3a7fd6" stroke-width="2"/>`,
    sick: () => `<rect x="13" y="3" width="6" height="19" rx="3" fill="#e9eef7"/><rect x="14.8" y="9" width="2.4" height="13" fill="#e0453d"/><circle cx="16" cy="24" r="5" fill="#e0453d"/>`,
    help: () => `<circle cx="16" cy="16" r="12" fill="none" stroke="currentColor" stroke-width="2.4"/><path d="M12.5 12.5a3.5 3.5 0 1 1 5 3.2c-1 .5-1.5 1.3-1.5 2.3v1" stroke="currentColor" stroke-width="2.4" fill="none" stroke-linecap="round"/><circle cx="16" cy="23" r="1.6" fill="currentColor"/>`,
    close: () => `<path d="M8 8l16 16M24 8L8 24" stroke="currentColor" stroke-width="2.6" stroke-linecap="round"/>`,
    plus: () => `<path d="M16 7v18M7 16h18" stroke="currentColor" stroke-width="3" stroke-linecap="round"/>`,
  };
  const ico = (k, c, cls) => svgw(P[k](c), cls || 'ci');
  const bonesTag = (n) => `<span class="cbn">${ico('bone', null, 'ci cbi')}${fmt(n)}</span>`;

  /* ================================================================ food pictures */
  const SH = {
    drum: (a) => `<g transform="rotate(-40 16 16)"><ellipse cx="16" cy="11" rx="8" ry="9" fill="${a}"/><ellipse cx="13" cy="8" rx="3" ry="2.4" fill="#fff" opacity=".28"/><rect x="14.5" y="18" width="3" height="8" fill="#f3ead8"/><circle cx="14" cy="27" r="2.3" fill="#f3ead8"/><circle cx="18" cy="27" r="2.3" fill="#f3ead8"/></g>`,
    ham: (a, b) => `<rect x="1.5" y="20" width="7" height="3.4" rx="1.7" transform="rotate(-35 5 21.7)" fill="#f3ead8"/><path d="M5 19c0-8 6-13 13-13 5 0 9 3 9 8 0 7-7 12-14 12-5 0-8-3-8-7z" fill="${a}"/><path d="M10 19c0-5 4-8 8-8 3 0 5 2 5 4" stroke="${b}" stroke-width="2.4" fill="none" stroke-linecap="round"/>`,
    bacon: (a, b) => [0, 9].map((y) => `<g transform="translate(0 ${y})"><path d="M3 7c4.3-4 8.7 4 13 0s8.7-4 13 0v6c-4.3-4-8.7 4-13 0s-8.7-4-13 0z" fill="${a}"/><path d="M3 10c4.3-4 8.7 4 13 0s8.7-4 13 0" stroke="${b}" stroke-width="1.6" fill="none"/></g>`).join(''),
    fish: (a, b) => `<path d="M3 16c4-7 13-9 19-4l7-5v18l-7-5c-6 5-15 3-19-4z" fill="${a}"/><path d="M14 11c1.5 3 1.5 7 0 10" stroke="${b}" stroke-width="1.6" fill="none"/><circle cx="9" cy="15" r="1.7" fill="#1b2233"/>`,
    steak: (a, b) => `<path d="M5 15c0-6 6-10 12-9 6 1 11 5 10 11-1 6-7 9-13 8-6-1-9-4-9-10z" fill="${a}" stroke="${b}" stroke-width="2"/><path d="M10 14c2-3 6-4 10-3" stroke="#fff" stroke-width="1.8" opacity=".55" fill="none" stroke-linecap="round"/>`,
    shrimp: (a, b) => `<path d="M23 6C13 3 5 9 6 17c1 6 6 9 11 8l1-4c-4 1-7-1-7-4-1-5 5-9 11-7z" fill="${a}"/><path d="M17 25l-2 4 5-1z" fill="${a}"/><path d="M11 10l3 3M9 15h4M10 20l3-1" stroke="${b}" stroke-width="1.4" stroke-linecap="round"/><circle cx="21" cy="8" r="1" fill="#1b2233"/><path d="M23 6c2-1 5-1 6 1" stroke="${a}" stroke-width="1.2" fill="none"/>`,
    ribs: (a) => `<path d="M9 5v22M16 4v24M23 5v22" stroke="#f3ead8" stroke-width="2.8" stroke-linecap="round"/><rect x="5" y="9" width="22" height="14" rx="5" fill="${a}"/><path d="M9 9v14M16 9v14M23 9v14" stroke="#6e2a18" stroke-width="1.6" opacity=".55"/><path d="M8 13c4 2 12 2 16 0" stroke="#e8743a" stroke-width="1.6" fill="none" opacity=".8"/>`,
    crab: (a) => `<path d="M8 13l3 4M24 13l-3 4M8 22l-4 3M24 22l4 3M10 24l-2 4M22 24l2 4" stroke="${a}" stroke-width="2" stroke-linecap="round"/><circle cx="6" cy="10" r="3.6" fill="${a}"/><circle cx="26" cy="10" r="3.6" fill="${a}"/><ellipse cx="16" cy="19" rx="9" ry="6.5" fill="${a}"/><circle cx="13" cy="15" r="1.3" fill="#1b2233"/><circle cx="19" cy="15" r="1.3" fill="#1b2233"/><path d="M12 21c2 1.5 6 1.5 8 0" stroke="#fff" stroke-width="1.3" opacity=".5" fill="none"/>`,
    squid: (a) => `<path d="M11 18c0 5-2 8-3 10M14 18c0 5-1 8-1 10M18 18c0 5 1 8 1 10M21 18c0 5 2 8 3 10" stroke="${a}" stroke-width="2.2" fill="none" stroke-linecap="round"/><path d="M16 3c5 4 7 9 6 15H10c-1-6 1-11 6-15z" fill="${a}"/><circle cx="13.5" cy="13" r="1.3" fill="#1b2233"/><circle cx="18.5" cy="13" r="1.3" fill="#1b2233"/>`,
    lobster: (a) => `<path d="M11 14l-3-2M21 14l3-2M11 18l-4 1M21 18l4 1" stroke="${a}" stroke-width="2" stroke-linecap="round"/><circle cx="7" cy="8.5" r="4" fill="${a}"/><circle cx="25" cy="8.5" r="4" fill="${a}"/><path d="M16 5c3 0 5 4 5 9v7l-5 6-5-6v-7c0-5 2-9 5-9z" fill="${a}"/><path d="M12 19h8M12.5 22h7" stroke="#fff" stroke-width="1.1" opacity=".45"/><circle cx="14" cy="9" r="1.2" fill="#1b2233"/><circle cx="18" cy="9" r="1.2" fill="#1b2233"/>`,
    sushi: (a) => `<rect x="6" y="15" width="20" height="10" rx="4" fill="#f5f3ee"/><path d="M5 16c3-6 19-6 22 0-4 2-18 2-22 0z" fill="${a}"/><path d="M8 14c2-2 4-2 6 0M15 13c2-2 4-2 6 0" stroke="#fff" stroke-width="1.2" opacity=".6" fill="none"/><rect x="14" y="13" width="4" height="12" fill="#1f3b2a"/>`,
    bowl: (a, b, st) => `${st ? '<path d="M12 9c-2-2 2-3 0-6M17 9c-2-2 2-3 0-6" stroke="#cfd8e8" stroke-width="1.6" fill="none" opacity=".8"/>' : ''}<ellipse cx="16" cy="15" rx="12.5" ry="3.6" fill="${a}"/><circle cx="12" cy="14.5" r="2.4" fill="${b}"/><circle cx="19.5" cy="15" r="2" fill="${b}"/><circle cx="16" cy="13.6" r="1.6" fill="#fff" opacity=".7"/><path d="M3.5 15h25c0 7-5.5 12-12.5 12S3.5 22 3.5 15z" fill="#e9eef7"/><path d="M5 18.5h22" stroke="#4fa8e8" stroke-width="1.6"/>`,
    plate: (a, b) => `<ellipse cx="16" cy="21" rx="13.5" ry="6" fill="#e9eef7"/><ellipse cx="16" cy="20" rx="9" ry="4.5" fill="${a}"/><path d="M10 19c2-2 4 2 6 0s4 2 6 0" stroke="#fff" stroke-width="1.2" opacity=".55" fill="none"/><circle cx="14" cy="18" r="2" fill="${b}"/><circle cx="19" cy="20" r="1.8" fill="${b}"/>`,
    onigiri: () => `<path d="M16 4c3 0 12 15 12 18.5S25 27 16 27 4 26 4 22.5 13 4 16 4z" fill="#f7f5ef"/><rect x="10.5" y="19" width="11" height="8" rx="1" fill="#1f3b2a"/>`,
    taco: (a) => `<path d="M4 25c0-9 5.5-15 12-15s12 6 12 15z" fill="#e8b64a"/><path d="M7 22c0-6 4-10 9-10s9 4 9 10z" fill="${a}"/><path d="M7 21c2-2 3 1 5-1s3 1 5-1 3 1 5-1 2 1 3 2" stroke="#6cc26a" stroke-width="2.2" fill="none" stroke-linecap="round"/><circle cx="12" cy="17" r="1.3" fill="#e0453d"/><circle cx="19" cy="16" r="1.3" fill="#e0453d"/><path d="M4 25c3 0 5-6 12-6s9 6 12 6z" fill="#f2c94c"/>`,
    wrap: (a) => `<g transform="rotate(-30 16 16)"><rect x="4" y="10" width="23" height="12" rx="6" fill="#ead09a"/><path d="M8 10.5c3 3 3 8 0 11M13 10c3 3 3 9 0 12" stroke="#d6b77a" stroke-width="1.2" fill="none"/><ellipse cx="25" cy="16" rx="3.5" ry="6" fill="${a}"/><circle cx="25" cy="14" r="1.4" fill="#6cc26a"/><circle cx="25.5" cy="18" r="1.3" fill="#e0453d"/></g>`,
    pizza: () => `<path d="M16 29L4 8c7.5-3.5 16.5-3.5 24 0z" fill="#f6d36a"/><path d="M4 8c7.5-3.5 16.5-3.5 24 0l-1.6 3.2c-6.6-3-14.2-3-20.8 0z" fill="#d89a4a"/><circle cx="12.5" cy="13.5" r="2.2" fill="#d9363e"/><circle cx="19.5" cy="14.5" r="2.2" fill="#d9363e"/><circle cx="16" cy="21" r="1.8" fill="#d9363e"/><circle cx="15" cy="16.5" r=".9" fill="#3f9a4a"/>`,
    burger: () => `<path d="M5 14c0-6 5-9.5 11-9.5S27 8 27 14z" fill="#e3a24a"/><g fill="#fff6dc"><ellipse cx="11" cy="9" rx=".9" ry=".6"/><ellipse cx="16" cy="7.5" rx=".9" ry=".6"/><ellipse cx="21" cy="9" rx=".9" ry=".6"/></g><path d="M4 14.5h24l-2 2.5-2-1.5-2 1.5-2-1.5-2 1.5-2-1.5-2 1.5-2-1.5-2 1.5-2-1.5z" fill="#6cc26a"/><rect x="4" y="16.5" width="24" height="2.6" fill="#f2c94c"/><rect x="5" y="18.5" width="22" height="4.5" rx="2.2" fill="#7a3f22"/><path d="M5 23h22c0 2.8-2 4.5-5 4.5H10c-3 0-5-1.7-5-4.5z" fill="#e3a24a"/>`,
    fries: () => `<path d="M10 4v12M13 3v13M16 5v11M19 3v13M22 5v11" stroke="#f2c94c" stroke-width="2.6" stroke-linecap="round"/><path d="M8 13h16l-2 15H10z" fill="#e0453d"/><path d="M8 13c3 2 13 2 16 0" stroke="#b92f2a" stroke-width="1.4" fill="none"/>`,
    hotdog: () => `<g transform="rotate(-20 16 16)"><rect x="4" y="14" width="24" height="9" rx="4.5" fill="#e3a24a"/><rect x="2.5" y="12.5" width="27" height="5" rx="2.5" fill="#c4553a"/><path d="M6 15c2-1.5 3 1.5 5 0s3 1.5 5 0 3 1.5 5 0 3 1.5 5 0" stroke="#f2c94c" stroke-width="1.4" fill="none"/></g>`,
    dumpling: () => `<ellipse cx="16" cy="25" rx="12" ry="2.5" fill="#000" opacity=".15"/><path d="M4 23c0-7 5-12.5 12-12.5S28 16 28 23z" fill="#f4efe4"/><path d="M8 16l1.5 3M12 13l1 3M16 12v3M20 13l-1 3M24 16l-1.5 3" stroke="#d8cdb6" stroke-width="1.5" stroke-linecap="round"/>`,
    sandwich: () => `<path d="M3 25L16 5l13 20z" fill="#e8c27a"/><path d="M5.5 23.5L16 7.5l10.5 16z" fill="#f8ecd0"/><path d="M5 21.5h22" stroke="#6cc26a" stroke-width="2.6"/><path d="M4.5 24h23" stroke="#e0453d" stroke-width="2"/>`,
    pancakes: () => `<ellipse cx="16" cy="24" rx="12" ry="3.5" fill="#c9883a"/><ellipse cx="16" cy="22" rx="12" ry="3.5" fill="#e3a24a"/><ellipse cx="16" cy="18" rx="12" ry="3.5" fill="#c9883a"/><ellipse cx="16" cy="16" rx="12" ry="3.5" fill="#e3a24a"/><ellipse cx="16" cy="12" rx="12" ry="3.5" fill="#c9883a"/><ellipse cx="16" cy="10" rx="12" ry="3.5" fill="#e8b25a"/><path d="M8 10c3 2 13 2 16 0 0 3-2 6-3 8 0-3-1-4-2-4-1 3-4 3-4 1-2 0-5 0-7-5z" fill="#8a4a1a"/><rect x="13.5" y="6" width="5" height="3" rx="1" fill="#fff3b0"/>`,
    bento: () => `<rect x="4" y="7" width="24" height="18" rx="3" fill="#1f2a44"/><rect x="6" y="9" width="11" height="14" rx="1.5" fill="#f7f5ef"/><rect x="19" y="9" width="7" height="6" rx="1.5" fill="#e0453d"/><rect x="19" y="17" width="7" height="6" rx="1.5" fill="#6cc26a"/><circle cx="11.5" cy="16" r="2" fill="#e0453d"/>`,
    popcorn: () => `<circle cx="10" cy="9" r="3.6" fill="#fff6dc"/><circle cx="16" cy="7" r="4" fill="#fff6dc"/><circle cx="22" cy="9" r="3.6" fill="#fff6dc"/><circle cx="13" cy="11" r="3.4" fill="#fff"/><circle cx="19" cy="11" r="3.4" fill="#fff"/><path d="M7 12h18l-2 16H9z" fill="#fff"/><path d="M11 12l1 16M16 12v16M21 12l-1 16" stroke="#e0453d" stroke-width="2.4"/>`,
    cheese: () => `<path d="M3 23l19-14 7 5v9z" fill="#f7da6a"/><path d="M3 23h26v4H3z" fill="#f2c94c"/><circle cx="12" cy="20" r="1.6" fill="#e0b43a"/><circle cx="20" cy="16" r="2" fill="#e0b43a"/><circle cx="24" cy="21" r="1.4" fill="#e0b43a"/>`,
    egg: () => `<path d="M7 16c-3-5 2-11 8-10 5-3 12 1 11 7 3 5-2 11-8 10-5 3-12 0-11-7z" fill="#fff"/><circle cx="16" cy="15" r="5" fill="#f2b632"/><circle cx="14.5" cy="13.5" r="1.4" fill="#fff" opacity=".6"/>`,
    chili: (a) => `<path d="M11 8c-5 6-4 16 6 20 3 1 6-1 4-3-6-3-8-10-5-16z" fill="${a}"/><path d="M11 8c-1-3 1-5 3-5" stroke="#3f9a4a" stroke-width="2" fill="none" stroke-linecap="round"/><path d="M9.5 9c2-2 4-2 6 0" stroke="#3f9a4a" stroke-width="2.4" fill="none" stroke-linecap="round"/><path d="M12 12c-1 4 0 9 4 12" stroke="#fff" stroke-width="1.2" opacity=".45" fill="none"/>`,
    cookie: () => `<circle cx="16" cy="16" r="11" fill="#d39a52"/><g fill="#5a3420"><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="11" r="1.5"/><circle cx="20" cy="18" r="1.8"/><circle cx="12" cy="20" r="1.5"/><circle cx="16" cy="16" r="1.2"/></g>`,
    donut: (a) => `<circle cx="16" cy="16" r="8" fill="none" stroke="#d9a05a" stroke-width="8"/><circle cx="16" cy="15.4" r="7.6" fill="none" stroke="${a}" stroke-width="6"/><path d="M11 10l1.5 1M20 10l-1 1.5M23 16l-1.5.5M9 17l1.5.6M17 21l1 1.2" stroke="#fff" stroke-width="1.6" stroke-linecap="round"/>`,
    bar: () => `<rect x="8" y="3" width="16" height="26" rx="2" fill="#6b3a22"/><path d="M8 10h16M8 17h16M16 3v14" stroke="#4a2615" stroke-width="1.4"/><path d="M8 17l16-3v15H8z" fill="#c43b63"/><path d="M8 22h16" stroke="#e86f93" stroke-width="1.2"/>`,
    candy: (a) => `<path d="M9 16L3 10.5v11zM23 16l6-5.5v11z" fill="${a}" opacity=".85"/><ellipse cx="16" cy="16" rx="7.5" ry="6.5" fill="${a}"/><path d="M12.5 11.5c2 3 2 6 0 9M16 10c2 3.5 2 8.5 0 12M19.5 11.5c2 3 2 6 0 9" stroke="#fff" stroke-width="1.4" opacity=".75" fill="none"/>`,
    lolly: (a) => `<rect x="15" y="17" width="2" height="12" rx="1" fill="#e9eef7"/><circle cx="16" cy="12" r="9" fill="${a}"/><path d="M16 12m-1.5 0a1.5 1.5 0 1 1 3 0 3.5 3.5 0 1 1-7 0 5.5 5.5 0 1 1 11 0" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round"/>`,
    cupcake: (a) => `<path d="M8 17h16l-2.5 11h-11z" fill="#4fa8e8"/><path d="M11 17l1 11M16 17v11M21 17l-1 11" stroke="#3a86c4" stroke-width="1.2"/><path d="M6.5 17.5c-1-4 2-6 4.5-5.5 0-4 3-6.5 5-6.5s5 2.5 5 6.5c2.5-.5 5.5 1.5 4.5 5.5z" fill="${a}"/><circle cx="16" cy="5" r="2.3" fill="#e0453d"/>`,
    slice: (a) => `<path d="M3 14l20-8 6 4v15H3z" fill="#fff3e6"/><path d="M3 14l20-8 6 4L9 17z" fill="${a}"/><path d="M3 20h26v2.6H3z" fill="${a}"/><circle cx="19" cy="9" r="2.6" fill="#e0453d"/>`,
    cone: (a) => `<path d="M10 16l6 13 6-13z" fill="#d9a05a"/><path d="M11 19h10M12.5 22h7" stroke="#b07a3a" stroke-width="1"/><circle cx="12" cy="14.5" r="3.6" fill="${a}"/><circle cx="20" cy="14.5" r="3.6" fill="${a}"/><circle cx="16" cy="10.5" r="6.5" fill="${a}"/><circle cx="16" cy="4.5" r="1.8" fill="#e0453d"/><ellipse cx="13.5" cy="9" rx="2" ry="1.4" fill="#fff" opacity=".5"/>`,
    pie: (a) => `<path d="M3 22L24 9c3 3 4 8 3 13z" fill="#e3a24a"/><path d="M6 21L23 11c2 2 3 6 2 10z" fill="${a}"/><path d="M3 22h24v4H3z" fill="#c9883a"/><path d="M10 18l2 2M16 15l2 2M21 13l2 2" stroke="#f2c08a" stroke-width="1.4"/>`,
    waffle: () => `<rect x="4" y="4" width="24" height="24" rx="6" fill="#e3a24a"/><path d="M10 4v24M16 4v24M22 4v24M4 10h24M4 16h24M4 22h24" stroke="#c8873a" stroke-width="1.7"/><rect x="13" y="12" width="6" height="5" rx="1.2" fill="#fff3b0"/>`,
    pudding: () => `<ellipse cx="16" cy="26" rx="13" ry="2.8" fill="#e9eef7"/><path d="M8 11h16l3 14H5z" fill="#f2c94c"/><path d="M8 11h16l-.8 4c-3.4 2-11 2-14.4 0z" fill="#8a4a1a"/><ellipse cx="16" cy="11" rx="8" ry="1.6" fill="#a05a22"/>`,
    shaved: (a) => `<path d="M8 17h16l-3 11H11z" fill="#4fa8e8"/><path d="M6.5 17.5c0-6.5 4.2-10 9.5-10s9.5 3.5 9.5 10z" fill="#f4f8ff"/><path d="M9 14c3-4.5 10-5.5 14 0" stroke="${a}" stroke-width="3.2" fill="none" stroke-linecap="round"/><path d="M11 17v-2M16 17v-3M21 17v-2" stroke="${a}" stroke-width="2" stroke-linecap="round"/>`,
    honey: () => `<rect x="9" y="4" width="14" height="4.5" rx="1.6" fill="#8a5a2a"/><path d="M8 8.5h16c2.2 4.5 2.2 14 0 18.5H8c-2.2-4.5-2.2-14 0-18.5z" fill="#f2b632"/><path d="M8 12c3 2.5 5-1 8 1.2s5-1 8 1" stroke="#d8901a" stroke-width="1.8" fill="none"/><rect x="11" y="16" width="10" height="6" rx="1.5" fill="#fff3c8" opacity=".85"/>`,
    dango: () => `<path d="M4 29L27 5" stroke="#c9a46a" stroke-width="2.2" stroke-linecap="round"/><circle cx="10" cy="22.5" r="4.6" fill="#8fd08a"/><circle cx="16" cy="16.5" r="4.6" fill="#fff6f0"/><circle cx="22" cy="10.5" r="4.6" fill="#ff9fbd"/>`,
    mooncake: () => `<circle cx="16" cy="16" r="12" fill="#b8722e"/><circle cx="16" cy="16" r="8.5" fill="#d99a4a"/><path d="M16 9.5v13M9.5 16h13M11.4 11.4l9.2 9.2M20.6 11.4l-9.2 9.2" stroke="#b8722e" stroke-width="1.4"/><circle cx="16" cy="16" r="2.5" fill="#b8722e"/>`,
    bday: () => `<rect x="5" y="15" width="22" height="12" rx="2.5" fill="#fff3e6"/><path d="M5 18c3 2.5 5-1 7.3 1s5-1 7.3 1 5-1 7.4 0v-3.5c0-1.4-1.1-2.5-2.5-2.5h-17C6.1 14 5 15.1 5 16.5z" fill="#e86fa0"/><rect x="11" y="8" width="2" height="6" fill="#4fa8e8"/><rect x="19" y="8" width="2" height="6" fill="#6fd6b0"/><path d="M12 3c2 2 1.5 4 0 4s-2-2 0-4zM20 3c2 2 1.5 4 0 4s-2-2 0-4z" fill="#f2b632"/>`,
    apple: (a) => `<path d="M16 9.5c-3-3-10-2-10 6 0 7 5 12.5 10 11 5 1.5 10-4 10-11 0-8-7-9-10-6z" fill="${a}"/><path d="M16 9.5c0-3 1-5 3-6.5" stroke="#6b4a2f" stroke-width="1.8" fill="none" stroke-linecap="round"/><path d="M17.5 6c2-3 6-3.4 7.5-1.4-2 2.2-5.2 2.4-7.5 1.4z" fill="#3f9a4a"/><ellipse cx="11" cy="15" rx="2" ry="3.2" fill="#fff" opacity=".3"/>`,
    banana: () => `<path d="M5 7c1 11 9 19 21 17 1.5-.3 1.5-2.3 0-2.6C16 20 9 14 8 6z" fill="#f2d34d"/><path d="M8 6c1 7 5 12 11 15" stroke="#e0b43a" stroke-width="1.4" fill="none"/><path d="M5 7V4l3 2z" fill="#6b4a2f"/>`,
    melon: () => `<path d="M3 12h26c0 9-6 15.5-13 15.5S3 21 3 12z" fill="#3f9a4a"/><path d="M5.5 12h21c0 7.5-4.8 13-10.5 13S5.5 19.5 5.5 12z" fill="#e0453d"/><path d="M3 12h26" stroke="#bfe8a8" stroke-width="1.6"/><g fill="#1b2233"><ellipse cx="11" cy="16" rx=".8" ry="1.2"/><ellipse cx="16" cy="18" rx=".8" ry="1.2"/><ellipse cx="21" cy="16" rx=".8" ry="1.2"/><ellipse cx="13.5" cy="21" rx=".8" ry="1.2"/><ellipse cx="18.5" cy="21" rx=".8" ry="1.2"/></g>`,
    berry: () => `<path d="M16 28C9 24 5 19 5 14c0-3 3-5 6-4.5h10c3-.5 6 1.5 6 4.5 0 5-4 10-11 14z" fill="#e0453d"/><path d="M9 9l7-4 7 4-7 3z" fill="#3f9a4a"/><g fill="#ffe08a"><circle cx="11" cy="15" r=".9"/><circle cx="16" cy="14" r=".9"/><circle cx="21" cy="15" r=".9"/><circle cx="13" cy="20" r=".9"/><circle cx="19" cy="20" r=".9"/><circle cx="16" cy="24" r=".9"/></g>`,
    grapes: (a) => `<path d="M15 7c0-3 2-4 4-4" stroke="#6b4a2f" stroke-width="1.6" fill="none"/><path d="M17 5c3-2 7-1 8 1-3 2-6 2-8-1z" fill="#3f9a4a"/><g fill="${a}"><circle cx="11" cy="11" r="3.6"/><circle cx="18" cy="11" r="3.6"/><circle cx="8" cy="16.5" r="3.6"/><circle cx="14.5" cy="16.5" r="3.6"/><circle cx="21" cy="16.5" r="3.6"/><circle cx="11" cy="22" r="3.6"/><circle cx="18" cy="22" r="3.6"/><circle cx="14.5" cy="27" r="3"/></g>`,
    lemon: (a) => `<path d="M25 9l3-2-1 3zM7 23l-3 2 1-3z" fill="${a}"/><ellipse cx="16" cy="16" rx="11" ry="8.5" transform="rotate(-25 16 16)" fill="${a}"/><ellipse cx="12" cy="13" rx="3" ry="1.6" transform="rotate(-25 12 13)" fill="#fff" opacity=".4"/>`,
    carrot: () => `<path d="M21.5 11.5c-.5-4 1-7 3-8.5M22.5 12.5c3-2 6.5-2 8-.5M22 12c1.5-3.5 4.5-5 7-4.5" stroke="#3f9a4a" stroke-width="2.2" fill="none" stroke-linecap="round"/><path d="M19 9l5 5L7.5 28.5c-1 .8-2.8-.8-2-2z" fill="#f08a2a"/><path d="M11 21l2.5 1.5M14.5 17.5l2.5 1.5M18 14l2.5 1.5" stroke="#c96a1a" stroke-width="1.3" stroke-linecap="round"/>`,
    corn: () => `<ellipse cx="16" cy="15" rx="6" ry="11" fill="#f2d34d"/><path d="M12 8h8M11 12h10M11 16h10M11 20h10M12 24h8M14 5v20M18 5v20" stroke="#e0b43a" stroke-width="1"/><path d="M10 14c-3 6-2 12 6 15-4-5-5-10-6-15zM22 14c3 6 2 12-6 15 4-5 5-10 6-15z" fill="#6cc26a"/>`,
    mango: () => `<path d="M8 20c-2-9 5-16 13-14 6 2 8 9 5 15-3 6-15 8-18-1z" fill="#f6a93a"/><path d="M20 7c-3 5-10 7-12 13" stroke="#e0453d" stroke-width="5" opacity=".3" fill="none"/><path d="M19 6c2-3 5-3 7-2-2 2-4 3-7 2z" fill="#3f9a4a"/>`,
    pineapple: () => `<path d="M16 3l2 6 4-4-2 6 5-1-5 4h-8l-5-4 5 1-2-6 4 4z" fill="#3f9a4a"/><ellipse cx="16" cy="20" rx="8" ry="9.5" fill="#f2b632"/><path d="M10 14l12 12M8.5 19l9 9M14 12l10 10M22 14L10 26M23.5 19l-9 9M18 12L8 22" stroke="#c98a1a" stroke-width="1.1"/>`,
    cherries: () => `<path d="M10 22C12 14 15 8 22 4M22 22c0-8-1-14 0-18" stroke="#3f9a4a" stroke-width="1.6" fill="none"/><circle cx="10" cy="23" r="5" fill="#c0233a"/><circle cx="22" cy="23" r="5" fill="#d9363e"/><circle cx="8.5" cy="21.5" r="1.3" fill="#fff" opacity=".6"/><circle cx="20.5" cy="21.5" r="1.3" fill="#fff" opacity=".6"/>`,
    kiwi: () => `<circle cx="16" cy="16" r="12" fill="#8a6a3a"/><circle cx="16" cy="16" r="10" fill="#7bc043"/><circle cx="16" cy="16" r="4" fill="#eaf5c8"/><g fill="#1b2233"><circle cx="16" cy="9.5" r=".8"/><circle cx="22.5" cy="16" r=".8"/><circle cx="16" cy="22.5" r=".8"/><circle cx="9.5" cy="16" r=".8"/><circle cx="20.5" cy="11.5" r=".8"/><circle cx="11.5" cy="20.5" r=".8"/><circle cx="20.5" cy="20.5" r=".8"/><circle cx="11.5" cy="11.5" r=".8"/></g>`,
    avocado: () => `<path d="M16 3c-5 0-6 7-8 11-3 5-2 15 8 15s11-10 8-15c-2-4-3-11-8-11z" fill="#3f7a2e"/><path d="M16 6c-3 0-4 6-6 9-2 4-1 11 6 11s8-7 6-11c-2-3-3-9-6-9z" fill="#c9e28a"/><circle cx="16" cy="19" r="4.5" fill="#8a5a3a"/>`,
    coconut: () => `<path d="M3 15h26c0 8-6 13-13 13S3 23 3 15z" fill="#6b4a2f"/><path d="M5.5 15h21c0 6-5 10.5-10.5 10.5S5.5 21 5.5 15z" fill="#fff"/><ellipse cx="16" cy="15" rx="13" ry="2.4" fill="#f4efe4"/>`,
    glass: (a) => `<path d="M8 5h16l-2.2 22H10.2z" fill="#dfe8f5" opacity=".3"/><path d="M8.9 12h14.2l-1.4 15H10.3z" fill="${a}"/><path d="M8 5h16l-2.2 22H10.2z" fill="none" stroke="#e9eef7" stroke-width="1.4"/><path d="M11 8l1 16" stroke="#fff" stroke-width="1.2" opacity=".6"/>`,
    juicebox: (a) => `<rect x="8" y="8" width="16" height="20" rx="2" fill="${a}"/><path d="M8 8l3-3h10l3 3z" fill="${a}" opacity=".75"/><path d="M19 6l2-4.5h2.5" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round"/><rect x="11" y="13" width="10" height="8" rx="2" fill="#fff" opacity=".9"/><circle cx="16" cy="17" r="2.4" fill="#e0453d"/>`,
    soda: (a) => `<path d="M9 9h14l-2 19H11z" fill="${a}"/><rect x="8" y="7" width="16" height="3" rx="1.5" fill="#e9eef7"/><path d="M17 8l3-6h3" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round"/><path d="M11 15h10" stroke="#fff" stroke-width="2.4" opacity=".8"/>`,
    cup: (a) => `<path d="M11 8c-2-2 2-3 0-5M16 8c-2-2 2-3 0-5" stroke="#cfd8e8" stroke-width="1.5" fill="none"/><path d="M23 14c4 0 4.5 7 0 7" stroke="#e9eef7" stroke-width="2.2" fill="none"/><path d="M5 12h18v6c0 6-4 9-9 9s-9-3-9-9z" fill="#e9eef7"/><ellipse cx="14" cy="12" rx="9" ry="2.4" fill="${a}"/>`,
    boba: (a) => `<path d="M8 10h16l-2 18H10z" fill="${a}"/><rect x="7" y="8" width="18" height="3" rx="1.5" fill="#e9eef7"/><path d="M18 9l2-7h3" stroke="#e86fa0" stroke-width="2.6" fill="none" stroke-linecap="round"/><g fill="#3a2a22"><circle cx="12" cy="25" r="1.6"/><circle cx="16" cy="25.5" r="1.6"/><circle cx="20" cy="25" r="1.6"/><circle cx="14" cy="22" r="1.6"/><circle cx="18" cy="22" r="1.6"/></g>`,
    smoothie: (a) => `<path d="M7 7h18l-4 21H11z" fill="${a}"/><path d="M7 7h18l-.9 4.5H7.9z" fill="#fff" opacity=".35"/><path d="M19 8l4-6" stroke="#fff" stroke-width="2" stroke-linecap="round"/><circle cx="8" cy="8" r="4" fill="#f2d34d"/><path d="M8 4v8M4 8h8" stroke="#fff3a8" stroke-width="1"/>`,
    iced: (a) => `<path d="M8 5h16l-2.2 22H10.2z" fill="#dfe8f5" opacity=".3"/><path d="M8.7 11h14.6l-1.5 16H10.2z" fill="${a}" opacity=".8"/><rect x="11" y="13" width="5.5" height="5.5" rx="1.2" transform="rotate(14 13.7 15.7)" fill="#fff" opacity=".9"/><rect x="16" y="17" width="5.5" height="5.5" rx="1.2" transform="rotate(-10 18.7 19.7)" fill="#fff" opacity=".85"/><path d="M8 5h16l-2.2 22H10.2z" fill="none" stroke="#e9eef7" stroke-width="1.4"/>`,
    nectar: (a) => `<rect x="12.5" y="2" width="7" height="3" rx="1" fill="#e9eef7"/><path d="M13 4h6v4l5 4v14a3 3 0 0 1-3 3H11a3 3 0 0 1-3-3V12l5-4z" fill="#c9b8ff" opacity=".45"/><path d="M8.5 16h15v10a2.5 2.5 0 0 1-2.5 2.5H11A2.5 2.5 0 0 1 8.5 26z" fill="${a}"/><path d="M16 17.5l1.4 2.8 3 .4-2.2 2.1.6 3-2.8-1.5-2.8 1.5.6-3-2.2-2.1 3-.4z" fill="#fff"/>`,
    can: (a, b) => `<rect x="9" y="4" width="14" height="25" rx="3.5" fill="${a}"/><rect x="10.5" y="3" width="11" height="2.6" rx="1.3" fill="#dfe6f2"/><rect x="10.5" y="27.5" width="11" height="2" rx="1" fill="#aab4c6"/><path d="M18 9l-6 9h4l-2 7 7-10h-4z" fill="${b}"/><path d="M11.5 7v18" stroke="#fff" stroke-width="1.4" opacity=".35"/>`,
    kibble: (a) => P.bowl(a),
  };

  /* ================================================================ food */
  const CATS = [['meat', 'Meat'], ['meal', 'Meals'], ['sweet', 'Sweets'], ['fruit', 'Fresh'], ['drink', 'Drinks']];
  const RARITY = ['Common', 'Uncommon', 'Rare', 'Epic'];
  const PRICE = [30, 95, 250, 700], XPR = [5, 10, 18, 32], FILL = { meat: 24, meal: 26, sweet: 14, fruit: 12, drink: 10 };
  // id, name, group, rarity, tastes, picture
  const LIST = [
    ['chicken', 'Fried chicken', 'meat', 0, 'crunchy juicy salty', ['drum', '#d98a3a']], ['pork', 'Roast pork', 'meat', 0, 'juicy meaty', ['ham', '#e08a6a', '#f6c7a8']],
    ['bacon', 'Crispy bacon', 'meat', 0, 'crunchy salty meaty', ['bacon', '#d9534f', '#f6c7b0']], ['fish', 'Fresh fish', 'meat', 0, 'salty', ['fish', '#7fb6e6', '#4f86c0']],
    ['steak', 'Juicy steak', 'meat', 1, 'juicy meaty', ['steak', '#b8433a', '#f3d8c8']], ['shrimp', 'Fried shrimp', 'meat', 1, 'crunchy salty', ['shrimp', '#ff8a65', '#ffd0bc']],
    ['ribs', 'BBQ ribs', 'meat', 1, 'juicy meaty hot', ['ribs', '#9a3e26']], ['crab', 'Steamed crab', 'meat', 2, 'juicy fancy', ['crab', '#e0533a']],
    ['squid', 'Grilled squid', 'meat', 2, 'salty fancy', ['squid', '#f2a6b8']], ['lobster', 'Lobster', 'meat', 3, 'fancy juicy', ['lobster', '#d6402c']],
    ['sushi', 'Salmon sushi', 'meal', 1, 'fancy salty', ['sushi', '#ff8a5c']], ['ramen', 'Ramen', 'meal', 1, 'hot salty', ['bowl', '#e8a24a', '#f2d34d', 1]],
    ['rice', 'Rice ball', 'meal', 0, 'salty', ['onigiri']], ['curry', 'Spicy curry', 'meal', 1, 'spicy hot', ['bowl', '#c9772a', '#f7f5ef', 1]],
    ['taco', 'Taco', 'meal', 0, 'spicy crunchy', ['taco', '#8a4a2a']], ['burrito', 'Burrito', 'meal', 1, 'spicy meaty', ['wrap', '#8a4a2a']],
    ['pizza', 'Pizza', 'meal', 0, 'creamy salty hot', ['pizza']], ['burger', 'Burger', 'meal', 0, 'juicy meaty', ['burger']],
    ['fries', 'French fries', 'meal', 0, 'crunchy salty', ['fries']], ['hotdog', 'Hot dog', 'meal', 0, 'meaty salty', ['hotdog']],
    ['spaghetti', 'Spaghetti', 'meal', 1, 'hot salty', ['plate', '#f2c94c', '#d9363e']], ['dumpling', 'Dumplings', 'meal', 1, 'juicy hot', ['dumpling']],
    ['sandwich', 'Sandwich', 'meal', 0, 'crunchy', ['sandwich']], ['salad', 'Salad', 'meal', 0, 'crunchy', ['bowl', '#6cc26a', '#e0453d']],
    ['stew', 'Hearty stew', 'meal', 1, 'hot meaty', ['bowl', '#8a4a2a', '#f08a2a', 1]], ['pancakes', 'Pancakes', 'meal', 1, 'sweet creamy', ['pancakes']],
    ['paella', 'Paella', 'meal', 2, 'fancy hot', ['plate', '#f2b632', '#e0453d']], ['bento', 'Bento box', 'meal', 2, 'fancy salty', ['bento']],
    ['popcorn', 'Popcorn', 'meal', 0, 'crunchy salty', ['popcorn']], ['cheese', 'Cheese', 'meal', 0, 'creamy salty', ['cheese']],
    ['egg', 'Fried egg', 'meal', 0, 'creamy hot', ['egg']], ['pepper', 'Hot pepper', 'meal', 1, 'spicy', ['chili', '#e0453d']],
    ['cookie', 'Cookie', 'sweet', 0, 'sweet crunchy', ['cookie']], ['donut', 'Donut', 'sweet', 0, 'sweet', ['donut', '#f48fb1']],
    ['chocolate', 'Chocolate', 'sweet', 0, 'sweet bitter', ['bar']], ['candy', 'Candy', 'sweet', 0, 'sweet', ['candy', '#e86fa0']],
    ['lollipop', 'Lollipop', 'sweet', 0, 'sweet', ['lolly', '#c06bff']], ['cupcake', 'Cupcake', 'sweet', 1, 'sweet creamy', ['cupcake', '#f48fb1']],
    ['cake', 'Strawberry cake', 'sweet', 1, 'sweet creamy fancy', ['slice', '#f48fb1']], ['icecream', 'Ice cream', 'sweet', 1, 'cold sweet creamy', ['cone', '#ffd6e4']],
    ['pie', 'Apple pie', 'sweet', 1, 'sweet hot', ['pie', '#c0392b']], ['waffle', 'Waffle', 'sweet', 1, 'sweet crunchy', ['waffle']],
    ['pudding', 'Pudding', 'sweet', 1, 'creamy sweet', ['pudding']], ['shavedice', 'Shaved ice', 'sweet', 1, 'cold sweet', ['shaved', '#e0453d']],
    ['honey', 'Honey', 'sweet', 1, 'sweet', ['honey']], ['dango', 'Dango', 'sweet', 2, 'sweet fancy', ['dango']],
    ['mooncake', 'Mooncake', 'sweet', 3, 'sweet fancy', ['mooncake']], ['bdaycake', 'Birthday cake', 'sweet', 3, 'sweet creamy fancy', ['bday']],
    ['apple', 'Apple', 'fruit', 0, 'crunchy juicy', ['apple', '#e0453d']], ['banana', 'Banana', 'fruit', 0, 'sweet', ['banana']],
    ['watermelon', 'Watermelon', 'fruit', 0, 'juicy sweet', ['melon']], ['strawberry', 'Strawberry', 'fruit', 0, 'sweet juicy', ['berry']],
    ['grapes', 'Grapes', 'fruit', 0, 'juicy sweet', ['grapes', '#8e5bd0']], ['lemon', 'Lemon', 'fruit', 0, 'sour', ['lemon', '#f2d34d']],
    ['carrot', 'Carrot', 'fruit', 0, 'crunchy', ['carrot']], ['corn', 'Corn', 'fruit', 0, 'sweet crunchy', ['corn']],
    ['peach', 'Peach', 'fruit', 1, 'juicy sweet', ['apple', '#ffad8a']], ['mango', 'Mango', 'fruit', 1, 'juicy sweet', ['mango']],
    ['pineapple', 'Pineapple', 'fruit', 1, 'sour juicy', ['pineapple']], ['cherries', 'Cherries', 'fruit', 1, 'sweet sour', ['cherries']],
    ['kiwi', 'Kiwi', 'fruit', 1, 'sour juicy', ['kiwi']], ['avocado', 'Avocado', 'fruit', 1, 'creamy', ['avocado']],
    ['coconut', 'Coconut', 'fruit', 2, 'sweet creamy fancy', ['coconut']],
    ['water', 'Cold water', 'drink', 0, 'cold', ['glass', '#7fc4ff']], ['milk', 'Milk', 'drink', 0, 'creamy cold', ['glass', '#f7f7f2']],
    ['juice', 'Juice box', 'drink', 0, 'sweet', ['juicebox', '#f2a23c']], ['soda', 'Fizzy soda', 'drink', 0, 'fizzy sweet', ['soda', '#e0453d']],
    ['tea', 'Green tea', 'drink', 0, 'hot bitter', ['cup', '#9bc46a']], ['coffee', 'Coffee', 'drink', 1, 'hot bitter', ['cup', '#6b3f22']],
    ['boba', 'Boba tea', 'drink', 1, 'sweet creamy', ['boba', '#d9b48a']], ['smoothie', 'Tropical smoothie', 'drink', 1, 'cold sweet', ['smoothie', '#ff8a65']],
    ['iced', 'Iced drink', 'drink', 1, 'cold', ['iced', '#9fd8ff']], ['nectar', 'Star nectar', 'drink', 3, 'fancy sweet', ['nectar', '#ffd34d']],
    ['sports', 'Sports drink', 'drink', 0, 'cold salty', ['can', '#ff8a3d', '#ffffff']], ['energy', 'Energy drink', 'drink', 1, 'fizzy sweet', ['can', '#2fae55', '#ffd34d']],
    ['bolt', 'Lightning rush', 'drink', 2, 'fizzy sour', ['can', '#4a5be0', '#ffe14d']], ['cocoa', 'Hot cocoa', 'drink', 1, 'hot sweet creamy', ['cup', '#8a5a3a']],
    ['kibble', 'Pet kibble', 'meal', 0, 'crunchy', ['kibble', '#c98a4a']],
  ];
  /* Traits, as in real life: p protein, c carbs, s sugar, f fat, v vitamins, w water, h heat (spice), e energy (0 to 3). */
  const TRAIT_DEF = { meat: 'p3 f2 w1', meal: 'c3 p1 f1', sweet: 's3 c2 f1', fruit: 'v3 w2 s1', drink: 'w3' };
  const TRAIT_OF = {
    chicken: 'p3 f2', pork: 'p3 f3', bacon: 'p2 f3', fish: 'p3 f1 v1', steak: 'p3 f2 v1', shrimp: 'p3 f1', ribs: 'p3 f3', crab: 'p3 v1 w1', squid: 'p3 w1', lobster: 'p3 v1 f1',
    sushi: 'p2 c2 v1', ramen: 'c3 p1 w2', rice: 'c3', curry: 'c2 p1 v1 h3', taco: 'c2 p1 h2', burrito: 'c3 p2 h2', pizza: 'c3 f2 p1', burger: 'c2 p2 f3', fries: 'c3 f3', hotdog: 'p2 f3',
    spaghetti: 'c3 p1', dumpling: 'c2 p1 w1', sandwich: 'c2 p1 v1', salad: 'v3 w2', stew: 'p2 c2 w2 v1', pancakes: 'c3 s2', paella: 'c3 p2 v1', bento: 'c2 p2 v2', popcorn: 'c3 f1',
    cheese: 'p2 f3', egg: 'p3 f1 v1', pepper: 'v2 h3', honey: 's3 v1', icecream: 's3 f2', cake: 's3 c2 f2', chocolate: 's3 f2 e1', candy: 's3', pudding: 's2 f1 p1', shavedice: 's3 w2',
    mooncake: 's3 c2 f2', bdaycake: 's3 c2 f2 v1', dango: 's2 c3', pie: 's3 c2 f1 v1', cookie: 's2 c2 f1', donut: 's3 c2 f2',
    apple: 'v2 w2 s1', banana: 'v2 c2 s1 e1', watermelon: 'w3 v1 s1', strawberry: 'v3 w2 s1', grapes: 'v2 w2 s2', lemon: 'v3 w1', carrot: 'v3 w1', corn: 'c2 v1 s1', peach: 'v2 w2 s1', mango: 'v3 w2 s2',
    pineapple: 'v3 w2 s2', cherries: 'v2 s2 w1', kiwi: 'v3 w2', avocado: 'f3 v2', coconut: 'w2 f2 v1',
    water: 'w3', milk: 'w3 p1 f1', juice: 'w2 s2 v1', soda: 'w2 s3', tea: 'w3 v1', coffee: 'w1 e3', boba: 'w2 s3 f1', smoothie: 'w3 s2 v2', iced: 'w3', nectar: 'w3 s2 v2 e1',
    kibble: 'p2 c2 v1', sports: 'w3 v1 e1', energy: 'w2 s2 e3', bolt: 'w2 s2 e3 v1', cocoa: 'w2 s2 f1 e1',
  };
  /* Extra lift to the mood, on top of the joy any food gives. */
  const BOOST = { energy: 18, bolt: 28, sports: 8, cocoa: 14, smoothie: 10, boba: 10, nectar: 30, coffee: 6, soda: 6, icecream: 8, chocolate: 8 };
  const TRAITS = { p: ['Protein', 'builds strength', '#c9663a'], c: ['Carbs', 'gives energy', '#d8a84a'], s: ['Sugar', 'a treat; too much makes it ill', '#e86fa0'], f: ['Fat', 'filling, heavy in big amounts', '#e8c76a'],
    v: ['Vitamins', 'keeps it healthy', '#6cc26a'], w: ['Water', 'keeps it hydrated', '#4fa8e8'], h: ['Heat', 'spicy, makes it thirsty', '#e0453d'], e: ['Energy', 'wakes it up', '#a98bff'] };
  const parseTraits = (s) => { const t = {}; for (const part of String(s).split(' ')) if (part) t[part[0]] = +part.slice(1) || 0; return t; };
  const FOOD = {};
  for (const [id, name, cat, rar, tastes, icon] of LIST) {
    const staple = id === 'kibble';
    FOOD[id] = { id, name, cat, rar, icon, staple, boost: BOOST[id] || 0, tastes: tastes.split(' '), t: parseTraits(TRAIT_OF[id] || TRAIT_DEF[cat]),
      price: staple ? 8 : PRICE[rar] + (cat === 'meat' ? 10 : cat === 'drink' ? -8 : 0), fill: staple ? 30 : FILL[cat] + rar * 2, xp: staple ? 3 : XPR[rar] };
  }
  const BY_RARITY = [0, 1, 2, 3].map((r) => LIST.filter((f) => f[3] === r && f[0] !== 'kibble').map((f) => f[0]));
  const dropFood = (min = 0) => { const roll = Math.random() * 100; return pick(BY_RARITY[Math.max(min, roll < 58 ? 0 : roll < 86 ? 1 : roll < 97 ? 2 : 3)]); };
  let G = null; // the whole save; fusions live in G.fx
  const food = (id) => FOOD[id] || (G && G.fx && G.fx[id]) || null;

  /* Food fusion: two foods become a new one with both of their traits. Named recipes give a bonus. */
  const RECIPES = {};
  const fuseKey = (a, b) => [a, b].sort().join('+');
  [['chicken', 'rice', 'Chicken rice bowl'], ['chicken', 'fries', 'Fried chicken combo'], ['chicken', 'salad', 'Chicken salad'], ['chicken', 'cheese', 'Cheesy chicken bake'], ['chicken', 'pepper', 'Fire wings'], ['chicken', 'pizza', 'Chicken pizza'],
    ['chicken', 'sandwich', 'Chicken club'], ['chicken', 'ramen', 'Chicken ramen'], ['chicken', 'curry', 'Chicken curry'], ['chicken', 'taco', 'Chicken taco'], ['chicken', 'burrito', 'Chicken burrito'], ['chicken', 'egg', 'Chicken and egg'],
    ['chicken', 'lemon', 'Lemon chicken'], ['chicken', 'honey', 'Honey glazed chicken'], ['chicken', 'corn', 'Chicken and corn'], ['chicken', 'waffle', 'Chicken and waffles'],
    ['pork', 'rice', 'Pork rice bowl'], ['pork', 'dumpling', 'Pork dumplings'], ['pork', 'ramen', 'Tonkotsu ramen'], ['pork', 'apple', 'Apple pork roast'], ['pork', 'stew', 'Pork hock stew'],
    ['bacon', 'egg', 'Bacon and eggs'], ['bacon', 'sandwich', 'BLT sandwich'], ['bacon', 'burger', 'Bacon burger'], ['bacon', 'pancakes', 'Bacon pancake stack'], ['bacon', 'cheese', 'Bacon cheese melt'], ['bacon', 'avocado', 'Bacon avocado toast'],
    ['bacon', 'fries', 'Loaded fries'], ['bacon', 'pizza', 'Bacon pizza'], ['bacon', 'ramen', 'Bacon ramen'],
    ['fish', 'rice', 'Poke bowl'], ['fish', 'fries', 'Fish and chips'], ['fish', 'lemon', 'Lemon fish'], ['fish', 'salad', 'Fish salad'], ['fish', 'taco', 'Fish taco'], ['fish', 'avocado', 'Fish and avocado'], ['fish', 'sushi', 'Sashimi platter'],
    ['steak', 'salad', 'Steak and greens'], ['steak', 'fries', 'Steak frites'], ['steak', 'egg', 'Steak and egg'], ['steak', 'pepper', 'Peppered steak'], ['steak', 'cheese', 'Cheesesteak'], ['steak', 'rice', 'Steak rice bowl'], ['steak', 'burger', 'Steakhouse burger'],
    ['shrimp', 'sushi', 'Shrimp sushi roll'], ['shrimp', 'rice', 'Shrimp fried rice'], ['shrimp', 'spaghetti', 'Shrimp pasta'], ['shrimp', 'taco', 'Shrimp taco'], ['shrimp', 'pepper', 'Spicy shrimp'], ['shrimp', 'lemon', 'Lemon shrimp'],
    ['ribs', 'fries', 'Ribs and fries'], ['ribs', 'corn', 'BBQ ribs and corn'], ['ribs', 'rice', 'Rib rice bowl'], ['crab', 'lobster', 'Seafood feast'], ['crab', 'squid', 'Seafood platter'], ['lobster', 'spaghetti', 'Lobster pasta'], ['crab', 'rice', 'Crab fried rice'],
    ['sushi', 'avocado', 'Avocado roll'], ['sushi', 'egg', 'Tamago sushi'], ['sushi', 'rice', 'Sushi rice roll'], ['ramen', 'egg', 'Egg ramen'], ['ramen', 'pepper', 'Spicy ramen'], ['ramen', 'dumpling', 'Dumpling soup'],
    ['curry', 'rice', 'Curry rice'], ['curry', 'egg', 'Curry egg bowl'], ['curry', 'pepper', 'Volcano curry'], ['burger', 'cheese', 'Cheeseburger deluxe'], ['burger', 'fries', 'Burger combo'], ['burger', 'egg', 'Breakfast burger'], ['burger', 'avocado', 'Avocado burger'],
    ['pizza', 'cheese', 'Four-cheese pizza'], ['pizza', 'pepper', 'Hot pepper pizza'], ['pizza', 'pineapple', 'Hawaiian pizza'], ['spaghetti', 'cheese', 'Baked pasta'], ['spaghetti', 'egg', 'Carbonara'], ['spaghetti', 'pepper', 'Arrabbiata'],
    ['taco', 'pepper', 'Inferno taco'], ['taco', 'avocado', 'Guacamole taco'], ['taco', 'cheese', 'Cheese taco'], ['burrito', 'rice', 'Burrito bowl'], ['burrito', 'cheese', 'Cheesy burrito'], ['burrito', 'avocado', 'Avocado burrito'],
    ['salad', 'egg', 'Egg salad'], ['salad', 'avocado', 'Green goddess salad'], ['salad', 'cheese', 'Cheese salad'], ['salad', 'apple', 'Apple salad'], ['sandwich', 'cheese', 'Grilled cheese'], ['sandwich', 'egg', 'Egg sandwich'], ['sandwich', 'avocado', 'Avocado sandwich'],
    ['dumpling', 'pepper', 'Spicy dumplings'], ['stew', 'carrot', 'Garden stew'], ['stew', 'rice', 'Stew and rice'], ['cheese', 'egg', 'Cheese omelette'], ['egg', 'rice', 'Egg fried rice'], ['egg', 'avocado', 'Avocado toast plate'],
    ['popcorn', 'cheese', 'Cheesy popcorn'], ['popcorn', 'chocolate', 'Choco popcorn'], ['fries', 'cheese', 'Cheese fries'],
    ['pancakes', 'honey', 'Honey stack'], ['pancakes', 'banana', 'Banana pancakes'], ['pancakes', 'strawberry', 'Strawberry pancakes'], ['pancakes', 'icecream', 'Pancake sundae'], ['pancakes', 'chocolate', 'Choco pancakes'],
    ['waffle', 'icecream', 'Waffle sundae'], ['waffle', 'strawberry', 'Strawberry waffle'], ['waffle', 'honey', 'Honey waffle'],
    ['cookie', 'icecream', 'Cookie ice-cream sandwich'], ['cookie', 'milk', 'Milk and cookies'], ['cookie', 'chocolate', 'Double chocolate cookie'], ['cookie', 'coffee', 'Coffee cookie'],
    ['cake', 'icecream', 'Sundae cake'], ['cake', 'strawberry', 'Strawberry shortcake'], ['cake', 'chocolate', 'Chocolate cake'], ['cake', 'cherries', 'Cherry cake'],
    ['icecream', 'mango', 'Mango sundae'], ['icecream', 'chocolate', 'Choco sundae'], ['boba', 'icecream', 'Boba float'], ['banana', 'icecream', 'Banana split'], ['icecream', 'strawberry', 'Strawberry sundae'], ['coffee', 'icecream', 'Affogato'],
    ['icecream', 'soda', 'Soda float'], ['cherries', 'icecream', 'Cherry sundae'], ['coffee', 'donut', 'Coffee break'], ['chocolate', 'donut', 'Choco donut'], ['donut', 'strawberry', 'Berry donut'], ['donut', 'icecream', 'Donut sundae'],
    ['icecream', 'pie', 'Pie a la mode'], ['honey', 'pie', 'Honey pie'], ['cupcake', 'strawberry', 'Berry cupcake'], ['chocolate', 'cupcake', 'Choco cupcake'],
    ['pudding', 'strawberry', 'Berry pudding'], ['banana', 'pudding', 'Banana pudding'], ['chocolate', 'pudding', 'Choco pudding'],
    ['chocolate', 'strawberry', 'Chocolate strawberries'], ['banana', 'chocolate', 'Choco banana'], ['chocolate', 'coconut', 'Coconut chocolate'], ['chocolate', 'milk', 'Hot chocolate'],
    ['banana', 'milk', 'Banana milk'], ['banana', 'honey', 'Honey banana'], ['apple', 'honey', 'Honey apple'], ['apple', 'carrot', 'Carrot apple mix'], ['lemon', 'watermelon', 'Watermelon lemonade'], ['mango', 'pineapple', 'Tropical mix'],
    ['coconut', 'pineapple', 'Pina colada fizz'], ['kiwi', 'strawberry', 'Kiwi berry cup'], ['grapes', 'peach', 'Peach grape cup'], ['coconut', 'mango', 'Mango coconut'], ['honey', 'peach', 'Honey peach'], ['strawberry', 'watermelon', 'Berry melon'],
    ['carrot', 'corn', 'Veggie medley'], ['cherries', 'lemon', 'Cherry lemon'], ['honey', 'tea', 'Honey tea'], ['lemon', 'tea', 'Lemon tea'], ['milk', 'tea', 'Milk tea'], ['boba', 'tea', 'Bubble tea'], ['coffee', 'milk', 'Latte'],
    ['chocolate', 'coffee', 'Mocha'], ['juice', 'soda', 'Fizzy punch'], ['juice', 'smoothie', 'Juice blend'], ['lemon', 'water', 'Lemon water'], ['water', 'watermelon', 'Melon water'], ['iced', 'lemon', 'Iced lemonade'], ['iced', 'tea', 'Iced tea'],
    ['banana', 'smoothie', 'Banana smoothie'], ['smoothie', 'strawberry', 'Berry smoothie'], ['honey', 'milk', 'Honey milk'], ['milk', 'strawberry', 'Strawberry milk'], ['coconut', 'water', 'Coconut water'],
    ['energy', 'strawberry', 'Berry rush'], ['lemon', 'sports', 'Lemon sports drink'], ['cocoa', 'milk', 'Creamy cocoa'], ['cocoa', 'cookie', 'Cocoa and cookies'], ['bolt', 'mango', 'Mango lightning'],
    ['mooncake', 'tea', 'Mooncake and tea'], ['dango', 'tea', 'Dango and tea'], ['dango', 'honey', 'Honey dango'], ['nectar', 'honey', 'Star honey'],
    ['kibble', 'chicken', 'Chicken kibble'], ['kibble', 'fish', 'Fish kibble'], ['kibble', 'carrot', 'Garden kibble'], ['kibble', 'milk', 'Kibble porridge']].forEach(([a, b, n]) => { RECIPES[fuseKey(a, b)] = n; });
  const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1);
  const shortName = (n) => n.split(' ').slice(-1)[0];
  const domCol = (f) => (TRAITS[Object.keys(f.t).sort((x, y) => f.t[y] - f.t[x])[0]] || [0, 0, '#d8a84a'])[2];
  function fusionOf(a, b) {
    const A = food(a), B = food(b), key = fuseKey(a, b), rec = RECIPES[key], t = {};
    for (const k of Object.keys(TRAITS)) { const v = Math.max(A.t[k] || 0, B.t[k] || 0); if (v) t[k] = Math.min(3, v); }
    const rar = Math.min(3, Math.max(A.rar, B.rar) + 1);
    return { id: 'fx_' + key.replace(/[^a-z0-9+_]/gi, ''), name: rec || (a === b ? 'Double ' + A.name.toLowerCase() : cap(shortName(A.name)) + ' and ' + shortName(B.name).toLowerCase() + ' surprise'), cat: 'mix', rar,
      tastes: [...new Set([...A.tastes, ...B.tastes, 'fancy'])], t, boost: Math.max(A.boost || 0, B.boost || 0), fill: Math.round((A.fill + B.fill) / 2) + 6, xp: Math.round((A.xp + B.xp) * 0.8) + (rec ? 10 : 4), price: 0, mix: true, named: !!rec, made: [a, b], cols: [domCol(A), domCol(B)] };
  }
  /* A drawn dish for fused food: a bowl or a cup in the colours of what went into it. */
  function dishSVG(f) {
    const [c1, c2] = f.cols || ['#d8a84a', '#6cc26a'], h = [...f.name].reduce((s, ch) => s + ch.charCodeAt(0), 0), cup = (f.t.w || 0) >= 3 && !f.t.p;
    const base = cup
      ? `<path d="M10 12H30L27 33Q20 36 13 33Z" fill="#dfe8f5" opacity=".9"/><path d="M11.5 19H28.5L27 33Q20 36 13 33Z" fill="${c1}"/><rect x="18.5" y="3" width="3" height="16" rx="1.5" fill="${c2}" transform="rotate(14 20 11)"/>`
      : `<ellipse cx="20" cy="31" rx="16" ry="5" fill="#e9eef7"/><path d="M6 24Q20 40 34 24Z" fill="#cfd8e8"/><circle cx="${14 + h % 3}" cy="21" r="7" fill="${c1}"/><circle cx="${25 - h % 3}" cy="20" r="7.5" fill="${c2}"/><circle cx="20" cy="15" r="4.5" fill="${c1}" opacity=".9"/><circle cx="${18 + h % 5}" cy="13" r="1.6" fill="#fff" opacity=".8"/>`;
    return svgw(base + (f.rar >= 3 ? '<path d="M33 3l1.5 3.5 3.5 1.5-3.5 1.5-1.5 3.5-1.5-3.5-3.5-1.5 3.5-1.5z" fill="#ffd34d"/>' : ''), 'ci cfi cdish', '0 0 40 40');
  }
  const foodIcon = (f) => (!f ? '' : f.mix ? dishSVG(f) : svgw(SH[f.icon[0]](f.icon[1], f.icon[2], f.icon[3]), 'ci cfi'));
  const isDrink = (f) => f.cat === 'drink' || (!!f.mix && (f.t.w || 0) >= 3 && !f.t.p && !f.t.c);
  /* What eating does, from the traits. */
  function effectsOf(f) {
    const t = f.t, g = (k) => t[k] || 0, messy = f.tastes.some((x) => ['juicy', 'creamy', 'sweet', 'spicy'].includes(x));
    return { full: f.fill, joy: f.boost || 0, water: g('w') * 9 - g('h') * 4, energy: g('e') * 12 + g('c') * 3, health: g('v') * 3 + g('p') * 1.5 - g('s') * 2.5 - Math.max(0, g('f') - 1) * 2, sugar: g('s') * 10, clean: -(messy ? 5 : 2) - g('f') };
  }
  const tipOf = (f) => {
    const t = f.t;
    if (f.staple) return 'Everyday pet food: cheap, filling and balanced.';
    if ((f.boost || 0) >= 14) return 'A big lift for its mood. Sugary, so not too often.';
    if ((t.s || 0) >= 3) return 'Very sugary: nice now and then, but sugar every day for 10 days makes it ill.';
    if ((t.p || 0) >= 3) return 'Rich in protein: good for strength.';
    if ((t.v || 0) >= 3) return 'Packed with vitamins: good for health.';
    if ((t.h || 0) >= 2) return 'Spicy: it will want water after.';
    if ((t.f || 0) >= 3) return 'Fatty: filling, a bit heavy.';
    if ((t.w || 0) >= 3) return 'Great for thirst.';
    if ((t.e || 0) >= 3) return 'Wakes it up (not before a nap).';
    return 'A balanced bite.';
  };
  const traitChips = (f) => Object.keys(TRAITS).filter((k) => f.t[k]).map((k) => `<span class="tr" title="${TRAITS[k][0]}: ${TRAITS[k][1]}"><span class="tdot" style="background:${TRAITS[k][2]}"></span>${TRAITS[k][0]}<span class="pips">${[1, 2, 3].map((n) => `<span class="${f.t[k] >= n ? 'on' : ''}"></span>`).join('')}</span></span>`).join('');

  /* ================================================================ the five companions */
  const SPECIES = [
    { id: 'wolf', noun: 'Wolf', young: 'Cub', price: 0, blurb: 'Loyal and brave. Your first friend.', voice: 'awoo' },
    { id: 'fox', noun: 'Fox', young: 'Kit', price: 300, blurb: 'Clever and quick, with a bushy tail.', voice: 'yip' },
    { id: 'panda', noun: 'Panda', young: 'Cub', price: 600, blurb: 'Calm and cuddly. Loves a snack.', voice: 'hum' },
    { id: 'bunny', noun: 'Rabbit', young: 'Bunny', price: 1000, blurb: 'Gentle, bouncy, soft as a cloud.', voice: 'squeak' },
    { id: 'dragon', noun: 'Dragon', young: 'Hatchling', price: 1600, blurb: 'Rare and proud. Breathes tiny sparks.', voice: 'rawr' },
  ];
  const SPEC = Object.fromEntries(SPECIES.map((s) => [s.id, s]));
  const TINT = { wolf: '#5b9cff', fox: '#ff8a3d', panda: '#8f9bb3', bunny: '#ff9fbd', dragon: '#34e3a1' };
  /* 32 forms, slow on purpose: about a year of daily care. */
  const TITLES = ['Moonlit', 'Newborn', 'Tiny', 'Playful', 'Curious', 'Scout', 'Young', 'Trail', 'Pathfinder', 'Night', 'Shield', 'Silver', 'Frost', 'Ember', 'Storm', 'Shadow', 'Guardian', 'Pack', 'Alpha',
    'Moon', 'Dire', 'Star', 'Aurora', 'Crystal', 'Thunder', 'Phoenix', 'Void', 'Celestial', 'Cosmic', 'Eternal', 'Legendary', 'Mythic'];
  const stageName = (sp, s) => (s === 0 ? 'Moonlit Egg' : s <= 5 ? TITLES[s] + ' ' + SPEC[sp].young : s === 18 ? 'Pack Leader' : s === 17 ? 'Pack ' + SPEC[sp].noun : s === 19 ? 'Moon ' + SPEC[sp].noun : TITLES[s] + ' ' + SPEC[sp].noun);
  const MAXSTAGE = 31, FULL_XP = 20000;
  const CUM = Array.from({ length: 32 }, (_, n) => (n === 0 ? 0 : n === 1 ? 20 : Math.round(FULL_XP * Math.pow(n / 31, 1.8))));
  const stageOf = (xp) => { let s = 0; while (s < MAXSTAGE && xp >= CUM[s + 1]) s++; return s; };
  const PALS = [
    ['#8d97a8', '#e8ecf3', '#f2a7b5', '#5b9cff', '#8bb8ff'], ['#b9c2d0', '#f5f7fb', '#f6b5c0', '#41c7e8', '#9fe0f3'], ['#c99a5b', '#f6e3c4', '#f0a79a', '#ef8a3b', '#ffc98a'],
    ['#c2593f', '#f7d7c4', '#f4a08c', '#ff5a36', '#ff9a7a'], ['#4f78c9', '#dbe6fb', '#f0a7c0', '#37d5ff', '#8ae6ff'], ['#6a4fa3', '#e5dbf7', '#f1a5d0', '#c06bff', '#d9a8ff'],
    ['#2f9a74', '#d8f5e8', '#f4b5a8', '#34e3a1', '#8ff0c8'], ['#e1b94a', '#fff4cf', '#f7b4a0', '#ffd34d', '#ffe58a'], ['#3a3f78', '#c9d2ff', '#ff9fd0', '#ff6ad5', '#a98bff'],
  ];
  const tierOf = (s) => (s >= 30 ? 8 : Math.floor((s - 1) / 4));

  /* ================================================================ looks you can change */
  const FUR = [['auto', 'Natural', null, null, 0], ['snow', 'Snow', '#e8edf5', '#ffffff', 0], ['ash', 'Ash', '#8a93a3', '#d9dde5', 0], ['cocoa', 'Cocoa', '#8a5a3a', '#e8cfb0', 0], ['cream', 'Cream', '#e5cfa3', '#fff6e0', 0],
    ['rose', 'Rose', '#e58aa5', '#ffe3ea', 60], ['sky', 'Sky', '#6fb4ff', '#e1f1ff', 60], ['mint', 'Mint', '#6fd6b0', '#e0fff3', 60], ['lilac', 'Lilac', '#a98bff', '#efe8ff', 60], ['sun', 'Sunset', '#ff8a4c', '#fff0dc', 60],
    ['gold', 'Golden', '#f2c94c', '#fff6d0', 140], ['night', 'Midnight', '#2d3a7a', '#aeb8f0', 140], ['ruby', 'Ruby', '#c0334d', '#ffd9df', 140]];
  const EYES = [['dark', 'Dark', '#1b2233', 0], ['brown', 'Brown', '#6b3f22', 0], ['blue', 'Blue', '#2a6fdb', 0], ['green', 'Green', '#1f9e63', 20], ['amber', 'Amber', '#d98a12', 20], ['violet', 'Violet', '#8a3fe0', 40], ['pink', 'Pink', '#e0457f', 40]];
  const HEAD = [['', 'None', 0], ['bow', 'Bow', 40], ['flower', 'Flower', 40], ['cap', 'Cap', 70], ['phones', 'Headphones', 120], ['wizard', 'Wizard hat', 200], ['halo', 'Halo', 300]];
  const NECK = [['', 'None', 0], ['bandana', 'Bandana', 30], ['bell', 'Bell collar', 50], ['scarf', 'Scarf', 80], ['tie', 'Bow tie', 60]];
  const GLASS = [['', 'None', 0], ['round', 'Round glasses', 80], ['shades', 'Sunglasses', 150], ['star', 'Star shades', 220]];
  const AURA = [['', 'None', 0], ['hearts', 'Hearts', 300], ['stars', 'Stars', 300], ['flames', 'Embers', 300], ['notes', 'Music', 300]];
  const AURA_P = { hearts: ['heart', '#ff6fa5'], stars: ['star', '#ffd34d'], flames: ['flame'], notes: ['note', '#9fb4ff'] };
  const OPTS = { fur: FUR, eye: EYES, head: HEAD, neck: NECK, eyes: GLASS, aura: AURA };
  const priceOf = (kind, id) => { const o = OPTS[kind].find((x) => x[0] === id); return !o ? 0 : kind === 'fur' ? o[4] : kind === 'eye' ? o[3] : o[2]; };

  /* ================================================================ drawing the companion */
  let uid = 0;
  const star = (x, y, r, fill) => `<path d="M${x} ${y - r}L${x + r * .3} ${y - r * .3}L${x + r} ${y}L${x + r * .3} ${y + r * .3}L${x} ${y + r}L${x - r * .3} ${y + r * .3}L${x - r} ${y}L${x - r * .3} ${y - r * .3}Z" fill="${fill}"/>`;
  const eye = (kind, x, y, right, col) => {
    const ink = '#1b2233', iris = col || ink;
    switch (kind) {
      case 'dizzy': return `<path d="M${x} ${y}a1.5 1.5 0 1 1 3 0 3.5 3.5 0 1 1-7 0 5.5 5.5 0 1 1 11 0" stroke="${ink}" stroke-width="2.2" fill="none" stroke-linecap="round"/>`;
      case 'happy': return `<path d="M${x - 6} ${y + 3}Q${x} ${y - 6} ${x + 6} ${y + 3}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round"/>`;
      case 'closed': return `<path d="M${x - 6} ${y}Q${x} ${y + 5} ${x + 6} ${y}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round"/>`;
      case 'sparkle': return `<ellipse cx="${x}" cy="${y}" rx="5.6" ry="6.6" fill="${iris}"/>${star(x, y - 1, 5.5, '#fff')}`;
      case 'hearts': return `<path d="M${x} ${y + 6}C${x - 10} ${y - 1} ${x - 4} ${y - 8} ${x} ${y - 2}C${x + 4} ${y - 8} ${x + 10} ${y - 1} ${x} ${y + 6}Z" fill="#ff4d79"/>`;
      case 'squint': return right
        ? `<path d="M${x + 5} ${y - 4}L${x - 4} ${y}L${x + 5} ${y + 4}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`
        : `<path d="M${x - 5} ${y - 4}L${x + 4} ${y}L${x - 5} ${y + 4}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`;
      case 'tears': return `<ellipse cx="${x}" cy="${y}" rx="5" ry="6" fill="${iris}"/><circle cx="${x + 1.8}" cy="${y - 2.2}" r="2.2" fill="#fff"/><path d="M${x - 5} ${y + 7}Q${x - 9} ${y + 15} ${x - 5} ${y + 18}Q${x - 1} ${y + 15} ${x - 5} ${y + 7}Z" fill="#59c3ff" opacity=".9"/>`;
      default: return `<ellipse cx="${x}" cy="${y}" rx="5.2" ry="6.4" fill="${iris}"/><ellipse cx="${x}" cy="${y + .4}" rx="2.7" ry="4.2" fill="${ink}"/><circle cx="${x + 1.8}" cy="${y - 2.2}" r="2" fill="#fff"/><circle cx="${x - 1.6}" cy="${y + 2}" r="1" fill="#fff" opacity=".8"/>`;
    }
  };
  const mouth = (kind, sp) => {
    const ink = '#1b2233', deep = '#3a1a24', tongue = '#ff7a93', teeth = sp === 'bunny' ? '<rect x="77" y="86" width="6" height="7" rx="1.5" fill="#fff" stroke="#00000033"/>' : '';
    switch (kind) {
      case 'open': return `<path d="M72 82Q80 101 88 82Z" fill="${deep}"/><path d="M76 92Q80 87 84 92Q80 97 76 92Z" fill="${tongue}"/>`;
      case 'tongue': return `<path d="M71 83Q75.5 88 80 82Q84.5 88 89 83" stroke="${ink}" stroke-width="2" fill="none" stroke-linecap="round"/><path d="M76 85Q80 99 84 85Z" fill="${tongue}"/>`;
      case 'wavy': return `<path d="M68 87q3-5 6 0t6 0t6 0t6 0" stroke="${ink}" stroke-width="2.4" fill="none" stroke-linecap="round"/>`;
      case 'o': return `<ellipse cx="80" cy="87" rx="4" ry="5" fill="${deep}"/>`;
      case 'flat': return `<path d="M74 86H86" stroke="${ink}" stroke-width="2.2" stroke-linecap="round"/>`;
      case 'sad': return `<path d="M72 89Q80 82 88 89" stroke="${ink}" stroke-width="2" fill="none" stroke-linecap="round"/>`;
      default: return `<path d="M71 83Q75.5 88 80 82Q84.5 88 89 83" stroke="${ink}" stroke-width="2" fill="none" stroke-linecap="round"/>${teeth}`;
    }
  };
  const egg = (o) => {
    const id = 'e' + ++uid, tint = o.sp === 'fox' ? ['#ffd9b8', '#ff8a3d'] : o.sp === 'panda' ? ['#f2f2f2', '#3b3f4a'] : o.sp === 'bunny' ? ['#ffe1ea', '#f48fb1'] : o.sp === 'dragon' ? ['#c9f2dc', '#2fa56e'] : ['#c9d2e6', '#5b9cff'];
    return `<svg class="cpet" viewBox="${o.view || '0 0 160 150'}" role="img" aria-label="Egg"><defs><radialGradient id="${id}" cx="40%" cy="30%"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="${tint[0]}"/></radialGradient></defs>
      ${o.flat ? '' : '<ellipse cx="80" cy="140" rx="34" ry="6" fill="#000" opacity=".25"/>'}<g class="eggbody"><ellipse cx="80" cy="92" rx="34" ry="43" fill="url(#${id})"/>
      <circle cx="66" cy="76" r="6" fill="${tint[1]}" opacity=".7"/><circle cx="92" cy="98" r="8" fill="${tint[1]}" opacity=".55"/><circle cx="72" cy="112" r="4" fill="${tint[1]}" opacity=".6"/><circle cx="94" cy="70" r="3.5" fill="#ffd34d" opacity=".8"/>
      <path d="M62 62L70 70L66 78L76 84" stroke="#8d97a8" stroke-width="1.6" fill="none" opacity=".6" stroke-linejoin="round"/></g></svg>`;
  };
  const earsOf = (sp, body, ear, dark, ti, acc, glow) => {
    if (sp === 'fox') {
      const tufts = ti >= 2 ? `<path d="M35 9L29 2M125 9L131 2" stroke="${dark}" stroke-width="3" stroke-linecap="round"/>` : '';
      return `<path d="M45 58L34 6Q62 14 76 40Z" fill="${body}"/><path d="M115 58L126 6Q98 14 84 40Z" fill="${body}"/><path d="M34 6L39 26L53 16Z" fill="${dark}"/><path d="M126 6L121 26L107 16Z" fill="${dark}"/><path d="M49 50L44 24Q56 28 66 42Z" fill="#fff1de" opacity=".9"/><path d="M111 50L116 24Q104 28 94 42Z" fill="#fff1de" opacity=".9"/>${tufts}`;
    }
    if (sp === 'panda') return `<circle cx="47" cy="39" r="14" fill="${dark}"/><circle cx="113" cy="39" r="14" fill="${dark}"/>${ti >= 4 ? `<circle cx="47" cy="39" r="6" fill="${acc}"/><circle cx="113" cy="39" r="6" fill="${acc}"/>` : ''}`;
    if (sp === 'bunny') {
      const up = (cx, turn, side, long) => `<g class="ear${side}"><ellipse cx="${cx}" cy="${14 - long}" rx="10" ry="${30 + long}" transform="rotate(${turn} ${cx} 44)" fill="${body}"/><ellipse cx="${cx}" cy="${16 - long}" rx="5.2" ry="${22 + long}" transform="rotate(${turn} ${cx} 44)" fill="${ear}"/></g>`;
      const lop = (cx, turn) => `<ellipse cx="${cx}" cy="72" rx="11" ry="30" transform="rotate(${turn} ${cx} 48)" fill="${body}"/><ellipse cx="${cx}" cy="76" rx="5.5" ry="21" transform="rotate(${turn} ${cx} 48)" fill="${ear}"/>`;
      if (ti === 1) return up(57, -8, 'l', 0) + up(103, 62, 'r', 0);
      if (ti === 5) return up(57, -62, 'l', 0) + up(103, 8, 'r', 0);
      if (ti === 2 || ti === 6) return lop(46, 24) + lop(114, -24);
      if (ti === 7) return up(57, -12, 'l', 5) + up(103, 12, 'r', 5) + `<path d="M50 -20L54 -12M110 -20L106 -12" stroke="${glow}" stroke-width="3" stroke-linecap="round"/>`;
      return up(57, ti === 4 ? -18 : -8, 'l', 0) + up(103, ti === 4 ? 18 : 8, 'r', 0);
    }
    if (sp === 'dragon') {
      const both = (half) => half + `<g transform="translate(160 0) scale(-1 1)">${half}</g>`;
      const stroke = (d, col, w) => `<path d="${d}" stroke="${col}" stroke-width="${w}" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`;
      const horns = [
        `<circle cx="56" cy="39" r="7" fill="${dark}"/>`,
        `<path d="M52 44Q40 22 50 4Q64 22 68 42Z" fill="${dark}" stroke="#00000022"/>`,
        `<path d="M54 46C34 40 30 10 56 8C44 16 44 30 68 36Z" fill="${dark}"/>`,
        `<path d="M52 44Q40 22 50 6Q64 22 68 42Z" fill="${dark}"/><path d="M44 54Q26 42 28 26Q44 34 54 46Z" fill="${acc}"/>`,
        stroke('M60 42L46 10M51 22L36 16M55 31L40 34', dark, 5.5),
        `<path d="M50 46L40 14L52 22L58 6L70 40Z" fill="${glow}" stroke="${dark}" stroke-width="2"/>`,
        `<path d="M60 44C42 36 22 40 12 16C34 22 52 24 70 36Z" fill="${dark}"/><path d="M24 26L18 14L30 24Z" fill="${acc}"/>`,
        `<path d="M54 8C56 18 66 22 64 34A10 10 0 0 1 44 34C44 26 52 20 54 8Z" fill="${acc}"/><path d="M55 22C56 27 60 29 59 34A5 5 0 0 1 49 34C49 30 54 27 55 22Z" fill="#ffd34d"/>`,
      ][ti];
      return both(horns + `<path d="M44 62L26 56L40 72Z" fill="${ear}"/>`);
    }
    const tips = ti >= 4 ? `<path d="M40 12L44 28L54 18Z" fill="${dark}"/><path d="M120 12L116 28L106 18Z" fill="${dark}"/>` : '';
    return `<path d="M47 58L40 12Q60 16 74 40Z" fill="${body}"/><path d="M113 58L120 12Q100 16 86 40Z" fill="${body}"/><path d="M50 50L46 26Q58 30 67 42Z" fill="${ear}"/><path d="M110 50L114 26Q102 30 93 42Z" fill="${ear}"/>${tips}`;
  };  const tailOf = (sp, body, belly, dark) => {
    if (sp === 'fox') return `<path d="M106 116C142 126 160 96 144 58C140 88 126 104 104 102Z" fill="${body}"/><path d="M144 58C142 72 138 84 131 91C141 87 150 76 144 58Z" fill="${belly}"/>`;
    if (sp === 'panda' || sp === 'bunny') return `<circle cx="116" cy="124" r="10" fill="${belly}" stroke="#00000018"/>`;
    if (sp === 'dragon') return `<path d="M106 118C132 128 152 114 152 92L160 92L152 78L144 92C142 106 124 110 104 104Z" fill="${body}"/><path d="M152 78L160 92L144 92Z" fill="${dark}"/>`;
    return `<path d="M106 114C132 118 150 98 140 70C136 90 124 102 104 102Z" fill="${body}"/><path d="M140 70C137 82 133 90 128 95C134 92 142 84 140 70Z" fill="${belly}"/>`;
  };
  /* Colours of each companion through its eight ages (the wolf uses PALS): fur, belly, inner ear, accent, glow, dark. */
  const FORM_COLOURS = {
    fox: [['#e8742a', '#fff1de', '#2b2220', '#5b9cff', '#ffb36b', '#2b2220'], ['#cf4527', '#ffe9d8', '#301a14', '#ffb02e', '#ff7a45', '#301a14'], ['#a9602f', '#f6dfc2', '#2a1a10', '#3fbf7f', '#e9a86a', '#3a2415'], ['#e7edf7', '#ffffff', '#9db2d6', '#38bdf8', '#bfe6ff', '#6c83ab'],
      ['#8e98ab', '#eef1f6', '#3b4152', '#f472b6', '#cfd8ea', '#3b4152'], ['#8e2b45', '#ffd9e0', '#2a0d16', '#ffd166', '#ff5c8a', '#2a0d16'], ['#e9b23a', '#fff3cf', '#7a5210', '#ff6a3d', '#ffd65c', '#7a5210'], ['#7752cf', '#e9ddff', '#2b1a55', '#4ef2d0', '#b58cff', '#2b1a55']],
    panda: [['#f6f6f8', '#ffffff', '#23262e', '#4caf50', '#bfe8c0', '#23262e'], ['#f1e3cf', '#fbf3e4', '#6b4a34', '#e07b39', '#f5c99a', '#6b4a34'], ['#d9693c', '#fbe6d4', '#4a2418', '#2fb5a0', '#ff9f6b', '#4a2418'], ['#e2ebfb', '#f6f9ff', '#2f4584', '#ffd34d', '#9fc2ff', '#2f4584'],
      ['#e3f3e8', '#f7fff9', '#1f5a45', '#ff7aa8', '#8ff0c0', '#1f5a45'], ['#fce9f1', '#fff7fa', '#7a2f52', '#8b5cf6', '#ffb3d1', '#7a2f52'], ['#fff0c4', '#fffbe9', '#7a5a12', '#e0453d', '#ffe07a', '#7a5a12'], ['#4a5170', '#c9d2f2', '#141827', '#5ff0ff', '#8aa0ff', '#141827']],
    bunny: [['#e9d9cf', '#fff7f2', '#f4a9b8', '#ff6fa5', '#ffc2d6', '#8a6a5a'], ['#f4f6fb', '#ffffff', '#a9c8f0', '#5b9cff', '#cfe0ff', '#7a8aa8'], ['#b58463', '#f6e2cf', '#e79b8a', '#45c08a', '#e8b990', '#5c3b28'], ['#f3b6c8', '#fff0f4', '#e4648e', '#8b5cf6', '#ff9fbd', '#8e4560'],
      ['#b9d6f6', '#f0f7ff', '#f29ac0', '#ff8a3d', '#8fd0ff', '#4b6c98'], ['#cdbaf2', '#f6f0ff', '#f48fb1', '#2fd4c0', '#c9a8ff', '#5f4a8a'], ['#f2d08a', '#fff6dd', '#ee8a6a', '#3b82f6', '#ffd97a', '#8a6420'], ['#5a6296', '#cfd6ff', '#ff9fd0', '#ffd34d', '#a9b4ff', '#252a4d']],
    dragon: [['#4fb286', '#f3e6a8', '#2f7f5f', '#ff8a3d', '#8ff0c8', '#2f7f5f'], ['#2f9fb0', '#d8f3ef', '#1d6774', '#ffd34d', '#7fe3f0', '#1d6774'], ['#3d6fd1', '#cfe0ff', '#27488c', '#4ef2d0', '#7ea8ff', '#27488c'], ['#d4553a', '#ffd9a0', '#8a2f1e', '#ffd34d', '#ff8a5c', '#8a2f1e'],
      ['#8455c9', '#e7d4ff', '#4d2f7d', '#ff6fa5', '#c39bff', '#4d2f7d'], ['#3a3f52', '#b7bfd6', '#171a27', '#ff4d4d', '#7c86a8', '#171a27'], ['#d9a62e', '#fff0bd', '#8a6210', '#e0453d', '#ffd65c', '#8a6210'], ['#9fe4f2', '#f4feff', '#4fa9c2', '#b58cff', '#bff6ff', '#2f7d96']],
  };
  /* Which age (0 to 7) and which of the four steps in it a form is. The last form has everything. */
  function formLook(sp, s) {
    const ti = Math.min(7, Math.floor((s - 1) / 4)), sub = s === 31 ? 3 : (s - 1) % 4;
    if (sp === 'wolf') { const c = PALS[tierOf(s)]; return { ti, sub, body: c[0], belly: c[1], ear: c[2], acc: c[3], glow: c[4], dark: '#3a3f4f' }; }
    const [body, belly, ear, acc, glow, dark] = (FORM_COLOURS[sp] || FORM_COLOURS.fox)[ti];
    return { ti, sub, body, belly, ear, acc, glow, dark };
  }
  /* What only this companion at this form wears: behind it, on its chest, on its face and on its head.
     Each age has its own mark; the steps inside an age add a charm, then a thing behind, then things around it. */
  function signature(sp, F) {
    const { ti, sub, body, belly, acc, glow, dark } = F;
    let back = '', chest = '', face = '', top = '';
    const fill = (d, col, more) => `<path d="${d}" fill="${col}"${more || ''}/>`;
    const line = (d, col, w) => `<path d="${d}" stroke="${col}" stroke-width="${w || 2.4}" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`;
    const dot = (x, y, r, col) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${col}"/>`;
    const flame = (x, y, k, col) => fill(`M${x} ${y - 10 * k}C${x + 2 * k} ${y - 4 * k} ${x + 7 * k} ${y - 2 * k} ${x + 6 * k} ${y + 4 * k}A${6 * k} ${6 * k} 0 0 1 ${x - 6 * k} ${y + 4 * k}C${x - 6 * k} ${y} ${x - 2 * k} ${y - 2 * k} ${x} ${y - 10 * k}Z`, col);
    const leaf = (x, y, k) => fill(`M${x} ${y}Q${x + 3 * k} ${y - 13 * k} ${x + 17 * k} ${y - 12 * k}Q${x + 14 * k} ${y + k} ${x} ${y}Z`, '#5bbf5a') + line(`M${x} ${y}L${x + 11 * k} ${y - 8 * k}`, '#2f7f3a', 1.4);
    const flower = (x, y, r, petal) => [0, 72, 144, 216, 288].map((a) => `<ellipse cx="${x}" cy="${y - r}" rx="${r * .65}" ry="${r}" transform="rotate(${a} ${x} ${y})" fill="${petal}"/>`).join('') + dot(x, y, r * .55, '#ffd34d');
    const bow = (x, y, k, col) => fill(`M${x} ${y}L${x - 12 * k} ${y - 8 * k}V${y + 8 * k}ZM${x} ${y}L${x + 12 * k} ${y - 8 * k}V${y + 8 * k}Z`, col) + dot(x, y, 3.5 * k, col);
    const heart = (x, y, col) => fill(`M${x} ${y + 6}C${x - 9} ${y} ${x - 6} ${y - 8} ${x} ${y - 2}C${x + 6} ${y - 8} ${x + 9} ${y} ${x} ${y + 6}Z`, col);
    const moon = (x, y, col) => fill(`M${x + 4} ${y - 8}A9 9 0 1 0 ${x + 4} ${y + 8}A7 7 0 1 1 ${x + 4} ${y - 8}Z`, col);
    const snow = (x, y, col) => line(`M${x} ${y - 7}V${y + 7}M${x - 6} ${y - 3.5}L${x + 6} ${y + 3.5}M${x - 6} ${y + 3.5}L${x + 6} ${y - 3.5}`, col, 2.2);
    let charm, behind, around;
    if (sp === 'wolf') {
      face += [ '', fill('M80 38L85 46L80 54L75 46Z', acc), moon(80, 46, acc), star(80, 46, 9, acc), flame(80, 46, .95, acc), fill('M83 36L72 49H80L76 58L90 43H82Z', acc), snow(80, 46, acc), dot(80, 46, 4.5, acc) + line('M80 36V39M80 53V56M70 46H73M87 46H90M73 39L75 41M87 53L85 51M87 39L85 41M73 53L75 51', acc, 2.2) ][ti];
      if (ti >= 2) face += line('M43 74L54 76M44 82L54 81M117 74L106 76M116 82L106 81', acc, 2.6);
      if (ti >= 3) chest += fill('M58 95L63 108L70 99L75 113L80 101L85 113L90 99L97 108L102 95Q80 89 58 95Z', belly);
      if (ti >= 4) chest += `<ellipse cx="66" cy="138" rx="8" ry="4" fill="${acc}"/><ellipse cx="94" cy="138" rx="8" ry="4" fill="${acc}"/>`;
      if (ti >= 5) {
        const spikes = Array.from({ length: 24 }, (_, i) => { const a = (i / 24) * Math.PI * 2, r = i % 2 ? 40 : 52; return `${i ? 'L' : 'M'}${(80 + r * 1.06 * Math.cos(a)).toFixed(1)} ${(70 + r * .92 * Math.sin(a)).toFixed(1)}`; }).join('');
        back += fill(spikes + 'Z', ti === 5 ? '#3a3f4f' : ti === 6 ? acc : glow);
      }
      charm = line('M66 99Q80 111 94 99', dark, 2) + fill('M74 108Q80 105 86 108L80 125Z', '#f7f3ea');
      behind = fill('M54 98L29 86L45 106L27 111L50 119ZM106 98L131 86L115 106L133 111L110 119Z', body, ' stroke="#00000033"');
      around = (x, y, i) => (i % 2 ? star(x, y, 6, glow) : snow(x, y, glow));
    } else if (sp === 'fox') {
      const whiskers = line('M41 76H56M43 85L56 81M119 76H104M117 85L104 81', dark, 2);
      if (ti === 1) top += leaf(92, 38, 1.1);
      if (ti === 2 || ti === 4) face += whiskers;
      if (ti === 3) face += flame(80, 46, .95, '#ffd34d') + flame(80, 49, .5, '#ff6a3d');
      if (ti === 4) face += moon(80, 46, acc);
      if (ti === 5) face += fill('M45 62Q60 45 75 60Q66 76 45 62ZM115 62Q100 45 85 60Q94 76 115 62Z', acc, ' opacity=".9"') + flame(80, 46, .7, acc);
      if (ti === 6) top += flame(66, 34, 1.1, '#ffb02e') + flame(94, 34, 1.1, '#ffb02e') + flame(80, 28, 1.6, '#ff6a3d');
      if (ti === 7) top += `<ellipse cx="80" cy="46" rx="4" ry="6.5" fill="${acc}"/>` + dot(81, 44, 1.6, '#fff') + flame(64, 30, .9, glow) + flame(96, 30, .9, glow) + flame(80, 24, 1.2, acc);
      charm = line('M64 99Q80 110 96 99', acc, 3) + dot(80, 112, 7.5, '#ffd34d') + line('M73 112H87M80 112V119', '#8a6210', 1.6);
      behind = flame(29, 108, 1.7, acc) + flame(29, 111, .8, '#fff3c4') + flame(135, 104, 1.7, acc) + flame(135, 107, .8, '#fff3c4');
      around = (x, y) => flame(x, y, .75, glow);
    } else if (sp === 'panda') {
      if (ti === 0) top += leaf(83, 36, 1.2);
      if (ti === 1) top += flower(111, 42, 7, '#ff9fbd');
      if (ti === 2 || ti === 6) top += fill('M41 52Q80 34 119 52L119 61Q80 43 41 61Z', acc) + fill('M117 53L137 46L130 58L139 68L117 61Z', acc);
      if (ti === 3) chest += dot(80, 117, 12, '#fff') + fill('M80 105A12 12 0 0 1 80 129A6 6 0 0 1 80 117A6 6 0 0 0 80 105Z', dark) + dot(80, 111, 2.2, dark) + dot(80, 123, 2.2, '#fff');
      if (ti === 4) top += fill('M30 45Q80 -6 130 45Q80 32 30 45Z', '#d8b26a') + line('M44 39Q80 28 116 39M62 26Q80 21 98 26', '#a8823f', 1.6);
      if (ti === 5) chest += fill('M52 111Q80 124 108 111L108 122Q80 135 52 122Z', acc) + fill('M64 122L58 138L68 134L72 124Z', acc);
      if (ti === 6) back += `<g transform="rotate(-20 80 96)"><rect x="22" y="89" width="116" height="15" rx="7" fill="#f3e6c4"/><rect x="22" y="89" width="9" height="15" rx="4" fill="${acc}"/><rect x="129" y="89" width="9" height="15" rx="4" fill="${acc}"/></g>`;
      if (ti === 7) top += fill('M80 14Q90 26 80 40Q70 26 80 14ZM62 24Q76 28 78 40Q62 40 62 24ZM98 24Q84 28 82 40Q98 40 98 24Z', acc) + fill('M58 40Q80 32 102 40Q80 48 58 40Z', '#ffd34d');
      charm = `<g transform="rotate(24 80 115)"><rect x="72" y="103" width="7" height="24" rx="3" fill="#7ccf6a"/><rect x="81" y="105" width="7" height="22" rx="3" fill="#5bbf5a"/></g>` + line('M72 111L77 113M70 118L76 121M79 114L85 117', '#2f7f3a', 1.8) + leaf(84, 104, .6);
      behind = line('M26 134L136 62', '#5bbf5a', 8) + line('M48 119.5L52 117M106 81.6L110 79', '#2f7f3a', 10);
      around = (x, y) => leaf(x - 8, y + 5, .95);
    } else if (sp === 'bunny') {
      if (ti === 1) top += flower(96, 39, 7, '#ffffff');
      if (ti === 2) top += bow(80, 34, 1.1, acc);
      if (ti === 3) top += bow(57, 30, .8, acc) + bow(103, 30, .8, acc);
      if (ti === 4) top += star(52, 18, 9, acc) + star(108, 18, 9, acc);
      if (ti === 5) face += moon(80, 46, acc);
      if (ti === 6) top += flower(58, 42, 6, '#ff9fbd') + flower(70, 34, 6.5, '#ffffff') + flower(83, 32, 7, acc) + flower(96, 34, 6.5, '#ffffff') + flower(107, 42, 6, '#ff9fbd');
      if (ti === 7) top += fill('M60 40L64 22L72 34L80 14L88 34L96 22L100 40Q80 33 60 40Z', glow, ' stroke="#ffffff" stroke-width="1.5"') + dot(80, 31, 3, acc);
      charm = fill('M73 108H87L80 128Z', '#f08a2a') + fill('M80 108L72 100L79 103L80 96L82 103L89 100Z', '#4caf50') + line('M76 113H83M77 119H81', '#c96a1a', 1.2);
      const wing = `<ellipse cx="40" cy="98" rx="19" ry="13" transform="rotate(32 40 98)" fill="${acc}"/><ellipse cx="45" cy="121" rx="13" ry="9" transform="rotate(-28 45 121)" fill="${acc}" opacity=".85"/>` + dot(33, 94, 3.5, '#fff') + dot(42, 123, 2.2, '#fff');
      behind = wing + `<g transform="translate(160 0) scale(-1 1)">${wing}</g>`;
      around = (x, y) => heart(x, y, glow);
    } else {
      if (ti >= 1) { const k = .8 + ti * .08; back += [0, 1, 2].map((i) => { const y = 98 + i * 13, x = 54 - (i % 2) * 4; return fill(`M${x} ${y - 7 * k}L${x - 18 * k} ${y - 2}L${x} ${y + 5 * k}Z`, acc) + fill(`M${160 - x} ${y - 7 * k}L${160 - x + 18 * k} ${y - 2}L${160 - x} ${y + 5 * k}Z`, acc); }).join(''); }
      if (ti >= 2) face += line('M68 46q4 4 8 0M84 46q4 4 8 0M76 52q4 4 8 0', belly, 2);
      if (ti >= 4) face += fill('M75 71L80 59L85 71Z', '#fff0bd');
      if (ti === 3) top += fill('M72 36L76 22L80 34L84 22L88 36Z', acc);
      if (ti === 5) face += fill('M80 34L87 43L80 52L73 43Z', acc, ' stroke="#ffffff" stroke-width="1.2"');
      if (ti === 6) top += fill('M62 37L66 20L73 31L80 14L87 31L94 20L98 37Z', '#f2c94c', ' stroke="#8a6210" stroke-width="1.5"') + dot(80, 29, 3, acc);
      if (ti === 7) top += star(80, 40, 10, '#fff') + star(80, 40, 5, acc);
      charm = dot(80, 114, 9, glow) + `<circle cx="80" cy="114" r="9" fill="none" stroke="#fff" stroke-width="1.5"/>` + dot(77, 111, 2.6, '#fff');
      behind = fill('M20 142L28 110L38 142ZM32 142L42 124L48 142ZM122 142L132 114L142 142ZM114 142L120 126L130 142Z', glow, ' stroke="#ffffff66"');
      around = (x, y) => dot(x, y, 5.5, glow) + dot(x - 1.6, y - 1.8, 1.7, '#fff');
    }
    if (sub >= 1) chest += charm;
    if (sub >= 2) back += behind;
    if (sub >= 3) back += [[30, 56], [134, 64], [26, 92], [140, 100]].map(([x, y], i) => around(x, y, i)).join('');
    return { back, chest, face, top };
  }
  const kOf = (s) => 0.72 + s * 0.009;
  /* A view box that keeps the companion centred at every size: 'face' for small round pictures, else the whole body. */
  function viewFor(sp, s, mode) {
    if (!s) return '28 40 104 110';
    const k = kOf(s), r = (n) => n.toFixed(1);
    if (mode === 'face') { const tall = sp === 'bunny', h = (tall ? 62 : 50) * k, cy = 140 - (tall ? 92 : 76) * k; return [80 - h, cy - h, 2 * h, 2 * h].map(r).join(' '); }
    const top = 140 - (sp === 'bunny' ? 156 : 132) * k - (s >= 28 ? 10 : 0), bottom = 147, S = Math.max(bottom - top, 140 * k) + 6, cy = (top + bottom) / 2, cx = 80 + 6 * k;
    return [cx - S / 2, cy - S / 2, S, S].map(r).join(' ');
  }
  /* o: sp, stage, eyes, mouth, hat, grey, glasses, look {fur,eye,head,neck,eyes,aura}, dirty 0-1, clean 0-1, sleeping, sick, view */
  function pet(o) {
    const s = o.stage | 0, sp = o.sp || 'wolf', L = o.look || {};
    if (s === 0) return egg(o);
    const F = formLook(sp, s), furC = FUR.find((f) => f[0] === L.fur);
    let { body, belly, ear } = F;
    const { acc, glow, dark } = F;
    if (furC && furC[2]) { body = furC[2]; belly = furC[3]; if (sp === 'wolf') ear = furC[3]; }
    const irisC = (EYES.find((e) => e[0] === L.eye) || EYES[0])[2], ink = '#1b2233', id = 'g' + ++uid, k = kOf(s);
    const metal = s < 15 ? '#aab4c6' : s < 25 ? '#e6c15a' : acc;
    const tails = sp === 'wolf' || sp === 'fox' ? (s >= 30 ? 5 : s >= 24 ? 3 : s >= 16 ? 2 : 1) : (s >= 24 ? 2 : 1);
    const angles = { 1: [0], 2: [-16, 14], 3: [-32, 0, 30], 5: [-52, -26, 0, 26, 52] }[tails];
    const sig = signature(sp, Object.assign({}, F, { body, belly }));
    let back = '';
    if (s >= 12 && !o.flat) back += `<circle cx="80" cy="84" r="${54 + Math.min(s, 31)}" fill="url(#${id})"/>`;
    if (s >= 25 || sp === 'dragon') { const sc = sp === 'dragon' && s < 25 ? 0.6 + s * 0.012 : 1; back += `<g class="wings" transform="translate(80 90) scale(${sc.toFixed(2)}) translate(-80 -90)"><path d="M100 94C124 80 144 62 154 34C142 42 134 44 126 46C134 50 136 56 130 62C120 58 112 60 104 70Z" fill="${sp === 'dragon' ? ear : acc}" opacity=".85"/><path d="M60 94C36 80 16 62 6 34C18 42 26 44 34 46C26 50 24 56 30 62C40 58 48 60 56 70Z" fill="${sp === 'dragon' ? ear : acc}" opacity=".85"/></g>`; }
    if (s >= 15) back += `<path d="M58 92L46 142Q80 152 114 142L102 92Z" fill="${acc}" opacity=".9"/><path d="M58 92L46 142Q80 152 114 142L102 92Z" fill="#000" opacity=".16"/>`;
    back += `<g class="tails">${angles.map((a) => `<g transform="rotate(${a} 108 112)">${tailOf(sp, body, belly, dark)}</g>`).join('')}</g>`;
    back += sig.back;
    const limb = sp === 'panda' || sp === 'fox' ? dark : body;
    let front = `<ellipse cx="80" cy="112" rx="29" ry="26" fill="${body}"/><ellipse cx="80" cy="118" rx="16" ry="17" fill="${belly}"/><ellipse cx="66" cy="136" rx="9" ry="6" fill="${limb}"/><ellipse cx="94" cy="136" rx="9" ry="6" fill="${limb}"/>`;
    if (sp === 'panda') front += `<ellipse cx="53" cy="104" rx="10" ry="14" transform="rotate(-22 53 104)" fill="${dark}"/><ellipse cx="107" cy="104" rx="10" ry="14" transform="rotate(22 107 104)" fill="${dark}"/>`;
    if (sp === 'dragon') front += `<path d="M70 108H90M70 116H90M72 124H88" stroke="#d9c777" stroke-width="2.6" stroke-linecap="round" opacity=".9"/>`;
    if (s >= 10) front += `<ellipse cx="53" cy="100" rx="10" ry="6" transform="rotate(-28 53 100)" fill="${metal}" stroke="#00000033"/><ellipse cx="107" cy="100" rx="10" ry="6" transform="rotate(28 107 100)" fill="${metal}" stroke="#00000033"/>`;
    if (s >= 3 && s < 6) front += `<path d="M60 95Q80 105 100 95" stroke="${acc}" stroke-width="4.5" fill="none" stroke-linecap="round"/><circle cx="80" cy="102" r="3.2" fill="#f2c94c"/>`;
    if (s >= 6 && s < 15) front += `<path d="M56 94Q80 107 104 94L104 101Q80 114 56 101Z" fill="${acc}"/><path d="M98 104L107 124L97 120Z" fill="${acc}"/>`;
    if (s >= 15) front += `<path d="M58 94Q80 106 102 94" stroke="${metal}" stroke-width="4" fill="none"/><circle cx="80" cy="101" r="4.5" fill="${acc}" stroke="#fff" stroke-opacity=".6"/>`;
    front += sig.chest;
    const N = L.neck;
    if (N === 'bandana') front += `<path d="M52 92Q80 108 108 92L80 124Z" fill="#e0453d"/><path d="M62 98L98 98" stroke="#fff" stroke-width="1.6" stroke-dasharray="3 3"/>`;
    if (N === 'bell') front += `<path d="M54 94Q80 108 106 94" stroke="#d9363e" stroke-width="5" fill="none" stroke-linecap="round"/><circle cx="80" cy="106" r="6" fill="#f2c94c" stroke="#b8902a"/><path d="M77 108H83" stroke="#8a6a1a" stroke-width="1.4"/>`;
    if (N === 'scarf') front += `<path d="M52 93Q80 110 108 93L108 101Q80 118 52 101Z" fill="#3b82f6"/><path d="M96 103L106 128L94 124Z" fill="#3b82f6"/><path d="M62 100L66 106M74 104L78 110M88 104L92 110" stroke="#fff" stroke-width="2" opacity=".7"/>`;
    if (N === 'tie') front += `<path d="M68 100L80 106L68 112ZM92 100L80 106L92 112Z" fill="#c43b63"/><circle cx="80" cy="106" r="3.6" fill="#9c2a4b"/>`;
    const dirty = o.dirty || 0;
    if (dirty > 0.3) front += `<g opacity="${(0.25 + dirty * 0.5).toFixed(2)}" fill="#6b4a2f"><circle cx="70" cy="116" r="4"/><circle cx="92" cy="124" r="3.2"/><circle cx="84" cy="106" r="2.6"/>${dirty > 0.6 ? '<circle cx="62" cy="128" r="3"/><circle cx="98" cy="110" r="2.8"/>' : ''}</g>`;
    let cheeks = ['hearts', 'happy', 'sparkle'].includes(o.eyes) ? `<ellipse cx="50" cy="78" rx="6" ry="3.6" fill="#ff7a93" opacity=".38"/><ellipse cx="110" cy="78" rx="6" ry="3.6" fill="#ff7a93" opacity=".38"/>` : '';
    if (o.sick) cheeks += `<ellipse cx="50" cy="78" rx="7" ry="4" fill="#8fdc7a" opacity=".6"/><ellipse cx="110" cy="78" rx="7" ry="4" fill="#8fdc7a" opacity=".6"/><path d="M124 52Q128 60 124 64Q120 60 124 52Z" fill="#7fd0ff"/>`;
    let head = `<g class="head">${earsOf(sp, body, ear, dark, F.ti, acc, glow)}<ellipse cx="80" cy="68" rx="${sp === 'bunny' ? 38 : 40}" ry="${sp === 'bunny' ? 33 : 34}" fill="${body}"/>`;
    if (sp === 'wolf' || sp === 'fox') head += `<path d="M40 74L29 85L46 85Z" fill="${sp === 'fox' ? '#fff1de' : body}"/><path d="M120 74L131 85L114 85Z" fill="${sp === 'fox' ? '#fff1de' : body}"/>`;
    if (sp === 'panda') head += `<ellipse cx="60" cy="66" rx="9" ry="11" transform="rotate(24 60 66)" fill="${dark}"/><ellipse cx="100" cy="66" rx="9" ry="11" transform="rotate(-24 100 66)" fill="${dark}"/>`;
    if (sp === 'dragon') head += `<path d="M62 40L66 32L72 40M88 40L94 32L98 40" fill="${ear}"/>`;
    head += `<ellipse cx="80" cy="82" rx="20" ry="16" fill="${belly}"/>`;
    if (o.grey) head += `<ellipse cx="80" cy="84" rx="15" ry="9" fill="#c9ced8" opacity=".55"/><ellipse cx="63" cy="52" rx="7" ry="2.6" fill="#e9ecf2" opacity=".9"/><ellipse cx="97" cy="52" rx="7" ry="2.6" fill="#e9ecf2" opacity=".9"/>`;
    head += sig.face;
    head += `<path d="M74 72Q80 68 86 72Q84 79 80 79Q76 79 74 72Z" fill="${sp === 'bunny' ? '#e0788c' : ink}"/><path d="M80 79V82" stroke="${ink}" stroke-width="1.6"/>${mouth(o.sleeping ? 'smile' : o.mouth, sp)}${cheeks}<g class="eyes">${eye(o.sleeping ? 'closed' : o.eyes, 62, 64, false, irisC)}${eye(o.sleeping ? 'closed' : o.eyes, 98, 64, true, irisC)}</g>`;
    head += sig.top;
    if (o.glasses || L.eyes === 'round') head += `<circle cx="62" cy="64" r="9" fill="#ffffff22" stroke="#3a3f4f" stroke-width="2"/><circle cx="98" cy="64" r="9" fill="#ffffff22" stroke="#3a3f4f" stroke-width="2"/><path d="M71 64H89" stroke="#3a3f4f" stroke-width="2"/>`;
    if (L.eyes === 'shades') head += `<path d="M50 58H74Q74 74 62 74Q50 74 50 58ZM86 58H110Q110 74 98 74Q86 74 86 58Z" fill="#14161c"/><path d="M74 60H86" stroke="#14161c" stroke-width="3"/><path d="M54 61L60 61M90 61L96 61" stroke="#fff" stroke-width="1.6" opacity=".55"/>`;
    if (L.eyes === 'star') head += `<g stroke="#b8902a" stroke-width="1.2">${star(62, 64, 11, '#ffd34d')}${star(98, 64, 11, '#ffd34d')}</g><path d="M73 64H87" stroke="#b8902a" stroke-width="2"/>`;
    if (s >= 28) head += `<ellipse cx="80" cy="8" rx="21" ry="5" fill="none" stroke="#ffe58a" stroke-width="3" opacity=".95"/>`;
    const H = L.head;
    if (H === 'bow') head += `<g transform="translate(108 36)"><path d="M0 0L-14 -9L-14 9ZM0 0L14 -9L14 9Z" fill="#ff6fa5"/><circle r="4" fill="#d83b7d"/></g>`;
    if (H === 'flower') head += `<g transform="translate(106 38)">${[0, 72, 144, 216, 288].map((a) => `<ellipse cx="0" cy="-7" rx="4.6" ry="6.4" transform="rotate(${a})" fill="#ffb3d1"/>`).join('')}<circle r="4" fill="#ffd34d"/></g>`;
    if (H === 'cap') head += `<path d="M50 40Q80 8 110 40Z" fill="#3b82f6"/><path d="M104 38Q128 36 134 42Q116 46 104 44Z" fill="#2a62c4"/><circle cx="80" cy="14" r="3" fill="#fff"/>`;
    if (H === 'phones') head += `<path d="M42 64Q42 22 80 22Q118 22 118 64" stroke="#2b2f3a" stroke-width="5" fill="none"/><rect x="34" y="56" width="11" height="22" rx="5" fill="#e0453d"/><rect x="115" y="56" width="11" height="22" rx="5" fill="#e0453d"/>`;
    if (H === 'wizard') head += `<path d="M56 38L84 -18L108 38Z" fill="#5b3fc4"/><ellipse cx="82" cy="38" rx="32" ry="6" fill="#4630a0"/>${star(80, 12, 5, '#ffd34d')}${star(92, 26, 3.6, '#ffe58a')}`;
    if (H === 'halo') head += `<ellipse cx="80" cy="14" rx="23" ry="6" fill="none" stroke="#ffe58a" stroke-width="4"/>`;
    if (o.hat) head += `<g transform="rotate(-9 80 34)"><path d="M66 36L80 4L94 36Z" fill="${acc}"/><path d="M71 26L89 26M68 32L92 32" stroke="#fff" stroke-width="3" opacity=".75"/><circle cx="80" cy="4" r="4" fill="#fff"/></g>`;
    head += '</g>';
    // Seeing stars: three of them, a step further round in each frame (o.dizzy is the frame).
    const stars = o.dizzy == null ? '' : [0, 1, 2].map((i) => { const a = (i * 2.094) + o.dizzy * 0.524; return star(Math.round(80 + 46 * Math.cos(a)), Math.round(34 + 12 * Math.sin(a)), 7, '#ffd34d'); }).join('');
    let sparkles = '';
    if (s >= 18 && !o.flat) sparkles = [[28, 40], [134, 52], [22, 100], [140, 104], [120, 20]].slice(0, Math.min(5, 1 + Math.floor((s - 18) / 3))).map(([x, y], i) => `<g class="twk" style="animation-delay:${i * .5}s">${star(x, y, 4 + (i % 2), glow)}</g>`).join('');
    const ap = o.flat ? null : AURA_P[L.aura];
    const aura = ap ? `<g class="aurafx">${[[22, 50], [138, 60], [30, 100], [134, 106]].map(([x, y], i) => `<g transform="translate(${x - 8} ${y - 8}) scale(.5)"><g class="af" style="animation-delay:${i * .6}s">${P[ap[0]](ap[1])}</g></g>`).join('')}</g>` : '';
    const clean = (o.clean || 0) > 0.9 && !o.flat ? `<g class="twk">${star(52, 46, 4, '#fff')}${star(112, 100, 3.4, '#fff')}</g>` : '';
    const zz = o.sleeping && !o.flat ? `<g class="zzz"><g transform="translate(112 26) scale(.6)"><g class="af">${P.zzz('#9fb4ff')}</g></g></g>` : '';
    const defs = s >= 12 ? `<defs><radialGradient id="${id}"><stop offset="0" stop-color="${glow}" stop-opacity="${Math.min(.55, .12 + s * .014)}"/><stop offset="1" stop-color="${glow}" stop-opacity="0"/></radialGradient></defs>` : '';
    return `<svg class="cpet" viewBox="${o.view || '0 0 160 150'}" role="img" aria-label="${esc(stageName(sp, s))}">${defs}${o.flat ? '' : `<ellipse cx="80" cy="141" rx="${30 + s * .4}" ry="6" fill="#000" opacity=".25"/>`}
      <g class="pbody" transform="translate(80 140) rotate(${o.tilt || 0}) scale(${k.toFixed(3)}) translate(-80 -140)">${back}${front}${head}${stars}${sparkles}${clean}${aura}${zz}</g></svg>`;
  }
  /* The place it lives: sky by the time of day, hills, a tree and a cushion. */
  function sceneSVG(hour, asleep) {
    const night = hour >= 20 || hour < 6, eve = hour >= 17 && hour < 20, morn = hour >= 6 && hour < 9, id = 'sk' + ++uid;
    const sky = night ? ['#0a1130', '#1d2b5c'] : eve ? ['#2c2a5c', '#e07a5f'] : morn ? ['#6aa6e8', '#f8d9b0'] : ['#4a8fe0', '#b9dcff'];
    const far = night ? '#16223f' : eve ? '#4a3556' : '#5b8f8a', mid = night ? '#1c2e4c' : eve ? '#5e4160' : '#5f9e6b', near = night ? '#223a52' : eve ? '#6d4d5e' : '#79b56f';
    let extra = '';
    if (night) {
      extra += [[30, 22], [70, 40], [110, 16], [160, 34], [230, 20], [280, 44], [330, 18], [370, 36], [200, 52], [55, 64], [310, 70]].map(([x, y], i) => `<circle class="tw" cx="${x}" cy="${y}" r="${i % 3 ? 1 : 1.6}" fill="#fff" style="animation-delay:${(i % 5) * .7}s"/>`).join('');
      extra += '<circle cx="330" cy="46" r="16" fill="#f4f1dc"/><circle cx="338" cy="40" r="14" fill="#1d2b5c" opacity=".55"/>';
      extra += [[90, 150], [300, 140], [250, 166]].map(([x, y], i) => `<circle class="cfly" cx="${x}" cy="${y}" r="1.8" fill="#fff3a8" style="animation-delay:${i * 1.3}s"/>`).join('');
    } else {
      extra += eve ? '<circle cx="320" cy="112" r="22" fill="#ffb36b" opacity=".9"/>' : '<circle cx="330" cy="40" r="18" fill="#fff2b0"/><circle cx="330" cy="40" r="28" fill="#fff2b0" opacity=".25"/>';
      extra += `<g class="cloud" fill="#fff" opacity="${eve ? .35 : .8}"><ellipse cx="70" cy="40" rx="26" ry="9"/><ellipse cx="86" cy="34" rx="15" ry="9"/><ellipse cx="200" cy="26" rx="20" ry="6"/><ellipse cx="212" cy="22" rx="11" ry="6"/></g>`;
    }
    const tree = `<rect x="352" y="112" width="6" height="34" fill="#5a3f2a"/><circle cx="355" cy="104" r="20" fill="${night ? '#1f4a3a' : eve ? '#4f5a3a' : '#4f9a5a'}"/><circle cx="343" cy="114" r="12" fill="${night ? '#1a4033' : eve ? '#465033' : '#468d50'}"/>`;
    const grass = [[40, 168], [120, 176], [270, 172], [330, 178], [180, 182]].map(([x, y]) => `<path d="M${x} ${y}l-3-8M${x} ${y}l0-10M${x} ${y}l3-8" stroke="${night ? '#2f5a5a' : '#5fa860'}" stroke-width="2" stroke-linecap="round"/>`).join('');
    const flowers = night ? '' : [[60, 172, '#ff9fbd'], [300, 176, '#fff3a8'], [150, 184, '#c9b8ff']].map(([x, y, c]) => `<circle cx="${x}" cy="${y}" r="2.6" fill="${c}"/>`).join('');
    return `<svg class="cscene" viewBox="0 0 392 200" preserveAspectRatio="xMidYMax slice" aria-hidden="true"><defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${sky[0]}"/><stop offset="1" stop-color="${sky[1]}"/></linearGradient></defs>
      <rect width="392" height="200" fill="url(#${id})"/>${extra}<path d="M0 132Q60 100 130 122T260 112T392 124V200H0Z" fill="${far}"/><path d="M0 156Q90 128 190 146T392 142V200H0Z" fill="${mid}"/>${tree}<path d="M0 176Q120 156 196 166T392 170V200H0Z" fill="${near}"/>${grass}${flowers}
      <ellipse cx="196" cy="188" rx="70" ry="9" fill="#000" opacity=".12"/>${asleep ? '<ellipse cx="196" cy="186" rx="62" ry="10" fill="#8a6ad0" opacity=".55"/><rect width="392" height="200" fill="#000818" opacity=".35"/>' : ''}</svg>`;
  }

  /* ================================================================ sounds
     Tiny synthesised sounds (no files), quiet, only as an answer to a click in the panel. Turn off with "Sound". */
  let ac = null;
  const tone = (f, at, len, type, vol, slide) => {
    const o = ac.createOscillator(), g = ac.createGain(), t = ac.currentTime + at;
    o.type = type || 'sine'; o.frequency.setValueAtTime(f, t);
    if (slide) o.frequency.exponentialRampToValueAtTime(Math.max(30, slide), t + len);
    g.gain.setValueAtTime(0.0001, t); g.gain.exponentialRampToValueAtTime(vol || 0.05, t + 0.012); g.gain.exponentialRampToValueAtTime(0.0001, t + len);
    o.connect(g).connect(ac.destination); o.start(t); o.stop(t + len + 0.03);
  };
  const crunch = (at, vol, freq) => {
    const n = Math.floor(ac.sampleRate * 0.05), b = ac.createBuffer(1, n, ac.sampleRate), d = b.getChannelData(0);
    for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / n);
    const s = ac.createBufferSource(), g = ac.createGain(), fl = ac.createBiquadFilter();
    fl.type = 'bandpass'; fl.frequency.value = freq || 1800; g.gain.value = vol || 0.07; s.buffer = b;
    s.connect(fl).connect(g).connect(ac.destination); s.start(ac.currentTime + at);
  };
  const SONGS = {
    yum: () => { crunch(0); crunch(0.1); tone(520, 0.2, 0.12, 'triangle'); tone(660, 0.3, 0.16, 'triangle'); },
    delicious: () => { tone(523, 0, 0.1, 'triangle'); tone(659, 0.09, 0.1, 'triangle'); tone(784, 0.18, 0.22, 'triangle'); },
    spicy: () => { crunch(0); tone(300, 0.1, 0.5, 'sawtooth', 0.03, 900); tone(900, 0.45, 0.25, 'square', 0.025, 400); },
    sweet: () => { tone(988, 0, 0.12, 'sine'); tone(1319, 0.1, 0.3, 'sine'); },
    sour: () => { tone(700, 0, 0.25, 'square', 0.03, 300); },
    cold: () => { tone(1500, 0, 0.1, 'sine'); tone(1100, 0.08, 0.1, 'sine'); tone(800, 0.16, 0.2, 'sine'); },
    crunch: () => { crunch(0); crunch(0.09); crunch(0.18); },
    burp: () => { tone(120, 0, 0.35, 'sawtooth', 0.05, 70); },
    hiccup: () => { tone(500, 0, 0.07, 'square', 0.03); tone(700, 0.15, 0.07, 'square', 0.03); },
    yuck: () => { tone(260, 0, 0.35, 'sawtooth', 0.04, 110); },
    full: () => { tone(220, 0, 0.12, 'triangle'); tone(180, 0.12, 0.18, 'triangle'); },
    pet: () => { tone(660, 0, 0.1, 'sine', 0.05, 880); },
    buy: () => { tone(1175, 0, 0.08, 'square', 0.03); tone(1568, 0.08, 0.25, 'square', 0.03); },
    hatch: () => { crunch(0, 0.12); crunch(0.12, 0.1); [523, 659, 784, 1046].forEach((f, i) => tone(f, 0.3 + i * 0.1, 0.3, 'triangle')); },
    evolve: () => { [392, 523, 659, 784, 1046, 1319].forEach((f, i) => tone(f, i * 0.09, 0.35, 'triangle', 0.05)); },
    birthday: () => { [523, 523, 587, 523, 698, 659].forEach((f, i) => tone(f, i * 0.2, 0.18, 'triangle')); },
    dance: () => { [440, 554, 659, 554].forEach((f, i) => tone(f, i * 0.1, 0.12, 'square', 0.025)); },
    wow: () => { tone(500, 0, 0.3, 'sine', 0.05, 1200); },
    adopt: () => { [392, 494, 587, 784, 988].forEach((f, i) => tone(f, i * 0.12, 0.4, 'triangle', 0.05)); tone(1568, 0.6, 0.5, 'sine', 0.03); },
    splash: () => { crunch(0, 0.06, 900); crunch(0.08, 0.05, 1400); crunch(0.16, 0.05, 2200); tone(1200, 0.2, 0.08, 'sine', 0.03, 1800); },
    boing: () => { tone(220, 0, 0.3, 'sine', 0.06, 660); tone(660, 0.3, 0.25, 'sine', 0.04, 330); },
    step: () => { [0, 0.22, 0.44, 0.66].forEach((a) => crunch(a, 0.04, 700)); },
    lullaby: () => { [523, 440, 392, 330].forEach((f, i) => tone(f, i * 0.3, 0.45, 'sine', 0.035)); },
    fuse: () => { tone(300, 0, 0.5, 'sawtooth', 0.025, 1200); [784, 988, 1319, 1568].forEach((f, i) => tone(f, 0.4 + i * 0.08, 0.3, 'triangle', 0.045)); },
    revive: () => { [262, 330, 392, 523, 659, 784].forEach((f, i) => tone(f, i * 0.07, 0.28, 'sine', 0.05)); },
    gift: () => { [659, 784, 988, 1319].forEach((f, i) => tone(f, i * 0.08, 0.3, 'triangle', 0.045)); crunch(0.35, 0.05, 3000); },
    equip: () => { tone(880, 0, 0.06, 'square', 0.025); tone(1320, 0.06, 0.1, 'square', 0.025); },
    awoo: () => { tone(330, 0, 0.55, 'sine', 0.06, 620); tone(620, 0.55, 0.4, 'sine', 0.05, 380); },
    yip: () => { tone(700, 0, 0.08, 'square', 0.035, 1000); tone(800, 0.12, 0.1, 'square', 0.035, 1200); },
    hum: () => { tone(180, 0, 0.5, 'sine', 0.06, 220); tone(270, 0, 0.5, 'sine', 0.03, 300); },
    squeak: () => { tone(1400, 0, 0.09, 'sine', 0.04, 1900); tone(1700, 0.1, 0.08, 'sine', 0.03, 2100); },
    rawr: () => { tone(140, 0, 0.45, 'sawtooth', 0.05, 80); crunch(0, 0.05, 400); },
  };
  const SOUND_OF = { yum: 'yum', delicious: 'delicious', spicy: 'spicy', cough: 'spicy', sweat: 'spicy', sweet: 'sweet', love: 'sweet', dance: 'dance', sour: 'sour', shiver: 'sour', brainfreeze: 'cold',
    hot: 'yum', crunch: 'crunch', juicy: 'yum', wow: 'wow', sparkle: 'wow', flex: 'wow', zoomies: 'dance', burp: 'burp', hiccup: 'hiccup', sneeze: 'hiccup', yuck: 'yuck', sleepy: 'full', full: 'full',
    birthday: 'birthday', evolve: 'evolve', hatch: 'hatch', bone: 'buy', bath: 'splash', play: 'boing', walk: 'step', nap: 'lullaby', nonap: 'boing', heal: 'revive', fuse: 'fuse', sick: 'yuck', thirst: 'full',
    t_sit: 'equip', t_shake: 'equip', t_roll: 'boing', t_spin: 'dance', t_dead: 'full', t_flip: 'boing', t_moon: 'dance' };
  function sound(name) {
    try {
      if (!G || G.mute || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
      ac = ac || new (window.AudioContext || window.webkitAudioContext)();
      if (ac.state === 'suspended') ac.resume();
      (SONGS[name] || SONGS[SOUND_OF[name]] || (() => {}))();
    } catch (e) {}
  }
  const voice = () => sound(SPEC[(cur() || {}).sp || 'wolf'].voice);
  /* Talking: a few soft blips, one for every few letters, in the companion's own pitch. */
  const PITCH = { wolf: 330, fox: 440, panda: 262, bunny: 560, dragon: 220 };
  let babbling = 0;
  function babble(text, sp) {
    try {
      if (G && G.mute) return;
      ac = ac || new (window.AudioContext || window.webkitAudioContext)();
      if (ac.state === 'suspended') ac.resume();
      const now = Date.now(); if (now < babbling) return;
      const letters = String(text).toLowerCase().replace(/[^a-z0-9]/g, '');
      const n = Math.min(14, Math.max(2, Math.ceil(letters.length / 3))), base = PITCH[sp] || 400;
      for (let i = 0; i < n; i++) { const c = letters.charCodeAt((i * 3) % Math.max(1, letters.length)) || 97; tone(base * (1 + ((c % 7) - 3) * 0.06), i * 0.075, 0.055, 'triangle', 0.045); }
      babbling = now + n * 75 + 120;
    } catch (e) {}
  }

  /* ================================================================ reactions
     eyes: open happy closed sparkle hearts squint tears; mouth: smile open tongue o flat sad; fx: [drawn particle, colour] */
  const REACT = {
    yum: { say: ['Yum!', 'So good!', 'Mmm, tasty!'], eyes: 'happy', mouth: 'open', fx: ['sparkle', '#ffe58a'], cls: 'hop' },
    delicious: { say: ['Delicious!', "Chef's kiss!"], eyes: 'sparkle', mouth: 'smile', fx: ['star'], cls: 'hop' },
    spicy: { say: ['Spicy! Spicy!', 'Hot hot hot!', 'My tongue is on fire!'], eyes: 'tears', mouth: 'open', fx: ['flame'], cls: 'shake' },
    cough: { say: ['*cough* So spicy!', 'Water, please!'], eyes: 'squint', mouth: 'flat', fx: ['puff'], cls: 'shake' },
    sweat: { say: ['Phew, that kicks!', 'Whoa, warm!'], eyes: 'tears', mouth: 'smile', fx: ['drop'], cls: 'shake' },
    sweet: { say: ['So sweet!', 'Sugar rush!'], eyes: 'hearts', mouth: 'smile', fx: ['heart', '#ff9fd0'], cls: 'hop' },
    love: { say: ['I love this!', 'My favourite!', 'Best day ever!'], eyes: 'hearts', mouth: 'open', fx: ['heart'], cls: 'dance' },
    dance: { say: ['Time to dance!', 'Happy dance!'], eyes: 'happy', mouth: 'open', fx: ['note'], cls: 'dance' },
    sour: { say: ['Sour!', "Ooh, that's tangy!"], eyes: 'squint', mouth: 'o', fx: ['swirl', '#f2d34d'], cls: 'shiver' },
    shiver: { say: ['Brrr, tangy!', 'My whiskers curled!'], eyes: 'squint', mouth: 'o', fx: ['swirl', '#c9b8ff'], cls: 'shiver' },
    brainfreeze: { say: ['Brain freeze!', 'So cold!'], eyes: 'squint', mouth: 'o', fx: ['snow'], cls: 'shiver' },
    hot: { say: ['Hot! Blow on it...', 'Warm and cosy.'], eyes: 'closed', mouth: 'o', fx: ['steam'], cls: 'hop' },
    crunch: { say: ['Crunchy!', 'Crunch crunch!'], eyes: 'happy', mouth: 'open', fx: ['bolt', '#ffb03a'], cls: 'chew' },
    juicy: { say: ['So juicy!', 'Juice everywhere!'], eyes: 'sparkle', mouth: 'open', fx: ['drop'], cls: 'chew' },
    wow: { say: ['Wow!', 'Where has this been all my life?'], eyes: 'sparkle', mouth: 'o', fx: ['star'], cls: 'hop' },
    sparkle: { say: ['Fancy!', 'I feel posh.'], eyes: 'sparkle', mouth: 'smile', fx: ['sparkle'], cls: 'hop' },
    flex: { say: ['Feeling strong!', 'Look at me!'], eyes: 'happy', mouth: 'smile', fx: ['bolt'], cls: 'hop' },
    zoomies: { say: ['ZOOMIES!', "Can't sit still!"], eyes: 'sparkle', mouth: 'tongue', fx: ['puff'], cls: 'spin' },
    burp: { say: ['*burp* Excuse me!', 'Bubbly!'], eyes: 'closed', mouth: 'o', fx: ['bubble'], cls: 'hop' },
    hiccup: { say: ['*hic!*', '*hic* Oops!'], eyes: 'squint', mouth: 'o', fx: ['bubble', '#c9b8ff'], cls: 'hic' },
    sneeze: { say: ['Ah... ah... CHOO!'], eyes: 'squint', mouth: 'o', fx: ['puff'], cls: 'hic' },
    yuck: { say: ['Bleh... not my favourite.', 'Hmm. Not for me.'], eyes: 'squint', mouth: 'sad', fx: ['cross'], cls: 'shake' },
    sleepy: { say: ['So full... sleepy...', 'Food coma. Zzz.'], eyes: 'closed', mouth: 'smile', fx: ['zzz'], cls: 'doze' },
    full: { say: ["I'm too full to eat! Let's play instead?", 'Maybe later... want to play a game?'], eyes: 'closed', mouth: 'flat', fx: ['bubble'], cls: 'shake' },
    pet: { say: ['Aww!', 'More scratches, please.', 'That feels nice.'], eyes: 'happy', mouth: 'smile', fx: ['heart'], cls: 'hop' },
    birthday: { say: ['Happy birthday to me!'], eyes: 'sparkle', mouth: 'open', fx: ['confetti'], cls: 'dance' },
    evolve: { say: ['I feel different!', 'I am growing!'], eyes: 'sparkle', mouth: 'open', fx: ['star'], cls: 'grow' },
    hatch: { say: ['*crack* Hello, world!', 'I hatched!'], eyes: 'sparkle', mouth: 'open', fx: ['sparkle'], cls: 'grow' },
    nonap: { say: ["I'm not sleepy yet. Let's play instead!", 'Nap? Now? I have zoomies to do.', 'My eyes are wide open. Throw the ball!', 'Sleep is for tired pets. I am not one of those.', 'Not yet! One more game?', 'Look at my tail. Does that look sleepy to you?', 'I could run to the moon right now. Walk first?', 'No nap. Teach me a trick instead!', 'Too much energy in these paws!', 'Bed can wait. The grass cannot.', 'If I sleep now I will be up at 3 am. Nobody wants that.', 'That was a fake yawn. Play with me!', 'Maybe later. First: catch!', 'I am practising being very awake.', 'Nope! Chase me around the garden instead.', 'You go nap. I will keep watch.'], eyes: 'sparkle', mouth: 'tongue', fx: ['ball'], cls: 'bounce' },
    bath: { say: ['Splish splash!', 'Squeaky clean!', 'Bubbles!'], eyes: 'happy', mouth: 'open', fx: ['bubble'], cls: 'shake' },
    play: { say: ['Catch!', 'Again, again!', 'I got it!'], eyes: 'sparkle', mouth: 'tongue', fx: ['ball'], cls: 'bounce' },
    walk: { say: ['Sniff sniff... new smells!', 'What a lovely walk.', 'Look, a leaf!'], eyes: 'happy', mouth: 'open', fx: ['leaf'], cls: 'walk' },
    nap: { say: ['Zzz...', 'Sweet dreams.'], eyes: 'closed', mouth: 'smile', fx: ['zzz'], cls: 'doze' },
    fuse: { say: ['It smells amazing!', 'You made that?!', 'A new dish!'], eyes: 'sparkle', mouth: 'open', fx: ['sparkle'], cls: 'hop' },
    sick: { say: ['Oof, my tummy...', 'I do not feel well.'], eyes: 'squint', mouth: 'sad', fx: ['cross'], cls: 'shake' },
    thirst: { say: ['So thirsty now...'], eyes: 'squint', mouth: 'flat', fx: ['drop'], cls: 'shake' },
    adopt: { say: ['Hello! I am so happy to meet you.'], eyes: 'hearts', mouth: 'open', fx: ['heart'], cls: 'hop' },
    heal: { say: ['I feel so much better!', 'Thank you, doctor!'], eyes: 'happy', mouth: 'smile', fx: ['heart', '#6fd6b0'], cls: 'hop' },
    gift: { say: ['Presents!', 'Thank you!'], eyes: 'sparkle', mouth: 'open', fx: ['confetti'], cls: 'hop' },
    t_sit: { say: ['Sitting nicely!'], eyes: 'happy', mouth: 'smile', fx: ['star'], cls: 'sit', t: 1 },
    t_shake: { say: ['Nice to meet you!'], eyes: 'happy', mouth: 'open', fx: ['paw'], cls: 'shakehand', t: 1 },
    t_roll: { say: ['Wheee!', 'Rolling!'], eyes: 'sparkle', mouth: 'tongue', fx: ['swirl'], cls: 'roll', t: 1 },
    t_spin: { say: ['Look at me spin!'], eyes: 'sparkle', mouth: 'open', fx: ['swirl', '#9fb4ff'], cls: 'spin', t: 1 },
    t_dead: { say: ['*plays dead*', 'Oh no... I am gone. Boop me!'], eyes: 'closed', mouth: 'o', fx: ['zzz'], cls: 'dead', t: 1 },
    t_flip: { say: ['Backflip!', 'Ta-da!'], eyes: 'sparkle', mouth: 'open', fx: ['star'], cls: 'flip', t: 1 },
    t_moon: { say: ['Smooth moves.', 'Moonwalking!'], eyes: 'happy', mouth: 'smile', fx: ['note'], cls: 'moon', t: 1 },
    t_howl: { say: ['Awoooo!', 'Hear me roar!'], eyes: 'closed', mouth: 'open', fx: ['moon'], cls: 'howl', t: 1 },
  };
  const BY_TASTE = {
    spicy: ['spicy', 'cough', 'sweat'], sweet: ['sweet', 'love', 'dance'], sour: ['sour', 'shiver'], cold: ['brainfreeze', 'yum', 'wow'],
    hot: ['hot', 'yum'], crunchy: ['crunch', 'yum'], juicy: ['juicy', 'yum', 'wow'], salty: ['yum', 'delicious'], fizzy: ['burp', 'hiccup', 'wow'],
    creamy: ['love', 'yum', 'delicious'], fancy: ['wow', 'sparkle', 'flex'], bitter: ['wow', 'sleepy'], meaty: ['yum', 'flex', 'zoomies'],
  };
  const REACT_NAMES = Object.keys(REACT).filter((r) => !['pet', 'full', 'birthday', 'evolve', 'hatch', 'adopt', 'sick', 'thirst', 'heal', 'gift', 'bath', 'play', 'walk', 'nap', 'nonap', 'fuse'].includes(r) && !REACT[r].t);
  const reactFor = (f, who) => {
    if (f.id === who.fav) return 'love';
    if (f.id === who.dis) return 'yuck';
    if (Math.random() < 0.1) return pick(['burp', 'hiccup', 'zoomies', 'dance', 'flex']);
    const pool = f.tastes.flatMap((t) => BY_TASTE[t] || []);
    return pick(pool.length ? pool : ['yum', 'delicious']);
  };

  /* ================================================================ state */
  let loaded = false, saveT = 0, dirty = false, allTime = 0, enabled = true, onSites = false;
  const dayNum = (t) => { const d = new Date(t); return Math.round(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / DAY); };
  const monthKey = (t) => { const d = new Date(t); return d.getFullYear() + '-' + (d.getMonth() + 1); };
  const cur = () => (G && G.pets[G.active]) || null;
  const earned = () => (G ? Math.max(0, allTime - G.base) : 0);
  const bones = () => (G ? earned() + G.extra - G.spent : 0);
  const stageOfPet = (p) => stageOf(p.xp);
  const ageDaysOf = (p) => Math.max(0, Math.floor((nowFn() - p.born) / DAY));
  const isSleeping = (p) => p.sleepUntil > nowFn();
  const illList = (p) => Object.keys((p && p.ill) || {});
  const illCount = (p) => illList(p).length;

  /* Needs drift with real time and never hurt: they only change mood and how fast it grows. */
  /* A nap is 20 minutes and gives 50 energy. */
  const NAP_MIN = 20, NAP_GAIN = 50 / NAP_MIN, NOT_SLEEPY_AT = 75;
  function tick(p, rest) {
    const now = nowFn(), dt = Math.max(0, (now - p.t) / 60000), f = rest ? 0.25 : 1;
    if (!dt) return;
    const asleep = p.sleepUntil > now;
    // The part of this stretch it was asleep, even if the nap ended while nobody was looking.
    const slept = p.sleepUntil ? clamp((Math.min(now, p.sleepUntil) - p.t) / 60000, 0, dt) : 0, awake = dt - slept;
    p.t = now;
    p.full = clamp(p.full - ((awake + slept * 0.4) / 6.5) * f, 0, 100);
    p.water = clamp(p.water - ((awake + slept * 0.4) / 4.8) * f, 0, 100);
    p.energy = clamp(p.energy + slept * NAP_GAIN - (awake / 9) * f, 0, 100);
    p.clean = clamp(p.clean - (dt / 12) * f, 0, 100);
    p.joy = clamp(p.joy - (dt / 12) * f, 0, 100);
    p.sugar = clamp(p.sugar - dt / 3, 0, 100);
    p.health = clamp(p.health + (p.health > 65 ? -dt / 40 : dt / 50) * f, 0, 100);
    const dc = Math.min(dt, 30) * f;
    p.dirtyMin = p.clean < 20 ? (p.dirtyMin || 0) + dc : Math.max(0, (p.dirtyMin || 0) - dc);
    p.thirstMin = p.water <= 1 ? (p.thirstMin || 0) + dc : 0;
    p.lowMin = p.health < 25 ? (p.lowMin || 0) + dc : Math.max(0, (p.lowMin || 0) - dc);
    if (p.dirtyMin >= 60) getSick(p, 'fleas'); if (p.thirstMin >= 45) getSick(p, 'dehyd'); if (p.lowMin >= 30) getSick(p, 'flu');
    if (p.ill && p.ill.tummy && now - p.ill.tummy.since > 60 * 60000) delete p.ill.tummy;
    if (illCount(p)) p.health = clamp(p.health - dc / 60, 0, 100);
    if (!asleep && p.sleepUntil) p.sleepUntil = 0;
  }
  const tickAll = () => { if (G) G.pets.forEach((p, i) => tick(p, i !== G.active)); };
  const mood = (p) => Math.max(0, Math.round(0.35 * p.joy + 0.2 * p.full + 0.15 * p.water + 0.1 * p.energy + 0.1 * p.clean + 0.1 * p.health) - Math.min(40, illCount(p) * 15));
  const careWord = (p) => { if (illCount(p)) return 'Not feeling well'; const m = mood(p); return m >= 75 ? 'Thriving' : m >= 50 ? 'Doing well' : m >= 30 ? 'Needs some care' : 'Needs you'; };
  /* What it needs right now, in plain words. */
  const needsOf = (p) => {
    const n = [];
    if (illCount(p)) n.push('medicine');
    if (p.full < 30) n.push('food'); if (p.water < 30) n.push('a drink'); if (p.clean < 30) n.push('a bath'); if (p.energy < 20) n.push('a nap'); if (p.joy < 25) n.push('play time');
    return n;
  };

  function newPet(sp, name) {
    const ids = Object.keys(FOOD).filter((i) => FOOD[i].rar < 3 && !FOOD[i].staple), a = pick(ids);
    let b = pick(ids); while (b === a) b = pick(ids);
    const now = nowFn(), S = SPEC[sp] || SPEC.wolf;
    return { id: Math.random().toString(36).slice(2, 8), sp: S.id, name: ((name || '').trim() || S.young).slice(0, 16), born: now, xp: 0, full: 70, water: 70, energy: 80, clean: 90, joy: 60, health: 70, sugar: 0, t: now,
      fav: a, dis: b, favSeen: false, disSeen: false, fed: 0, petted: 0, years: 0, months: 0, sleepUntil: 0, tricks: {}, ill: {}, sugarDay: { d: 0, n: 0 }, sugarDays: 0, sweet: 0, dirtyMin: 0, thirstMin: 0, lowMin: 0, sickN: 0,
      cd: { bath: 0, play: 0, walk: 0 }, dxp: { d: 0, n: 0 }, look: { fur: 'auto', eye: 'dark', head: '', neck: '', eyes: '', aura: '' } };
  }
  function fresh(name) {
    return { v: VERSION, active: 0, pets: [newPet('wolf', name || 'Cub')], base: allTime, drops: 0, spent: 0, extra: 30, inv: { kibble: 3, apple: 1, chicken: 1, water: 2 }, fx: {}, recipes: [], tried: {}, seen: [],
      own: { fur: [], eye: [], head: [], neck: [], eyes: [], aura: [] }, med: {}, cured: 0, crates: 0, gd: { d: 0, n: 0 }, digAt: 0, q: null, gift: 0, help: false,
      streak: 0, best: 0, last: 0, freezes: 0, rev: { m: monthKey(nowFn()), left: REVIVES }, lost: null, unseen: 0, recent: [], news: [], mute: false, fedTotal: 0 };
  }
  function migrate(j) {
    if (j && j.pets) {
      const g = Object.assign(fresh(), j, { v: VERSION }); g.own = Object.assign(fresh().own, j.own || {}); g.med = j.med || {};
      g.pets = j.pets.map((p) => Object.assign(newPet(p.sp, p.name), p, { look: Object.assign({ fur: 'auto', eye: 'dark', head: '', neck: '', eyes: '', aura: '' }, p.look || {}) }));
      for (const k of Object.keys(g.fx || {})) if (!g.fx[k].cols) g.fx[k].cols = ['#d8a84a', '#6cc26a'];
      return g;
    }
    // version 1: one wolf cub, growth points carried over to the same form
    const g = fresh(j.name), p = g.pets[0], now = nowFn();
    Object.assign(p, { name: j.name || 'Cub', born: j.born || now, xp: (() => { let s = 0; while (s < 31 && 6 * Math.pow(s + 1, 1.8) <= (j.xp || 0)) s++; return CUM[s]; })(),
      fav: j.fav || p.fav, dis: j.dis || p.dis, favSeen: !!j.favSeen, disSeen: !!j.disSeen, fed: j.fed || 0, petted: j.petted || 0, years: j.years || 0, months: j.months || 0, t: now });
    Object.assign(g, { base: j.base || 0, drops: j.drops || 0, spent: j.spent || 0, extra: j.extra == null ? 30 : j.extra, inv: j.inv || g.inv, tried: j.tried || {}, seen: j.seen || [], streak: j.streak || 0, best: j.best || 0, last: j.last || 0,
      freezes: j.freezes || 0, unseen: j.unseen || 0, recent: j.recent || [], news: j.news || [], mute: !!j.mute, fedTotal: j.fed || 0 });
    for (const k of Object.keys(g.inv)) if (!FOOD[k]) delete g.inv[k];
    return g;
  }
  const save = () => {
    dirty = true; clearTimeout(saveT);
    saveT = setTimeout(flush, 350);
  };
  function flush() {
    clearTimeout(saveT); dirty = false;
    if (!G) return;
    for (const k of Object.keys(G.fx)) if (!(G.inv[k] > 0)) delete G.fx[k]; // only the fusions you still hold
    send({ cmd: 'companion-save', data: JSON.stringify(G) });
  }
  async function loadState() {
    try { const j = await (await fetch('/api/companion', { cache: 'no-store' })).json(); G = j && (j.born || j.pets) ? migrate(j) : null; } catch (e) {}
    loaded = true;
    if (G) tickAll();
  }
  function addFood(id, n) {
    if ((G.inv[id] || 0) + n > ITEM_CAP) { G.extra += 3 * n; return; }
    G.inv[id] = (G.inv[id] || 0) + n;
  }
  /* Food from blocking: a crate of 1 to 3 foods for every 100 blocks. Every 5th crate holds something uncommon or better, every 15th rare or better. */
  function earn() {
    if (!G) return false;
    if (allTime < G.base) G.base = allTime;
    const want = Math.floor((allTime - G.base) / EVERY);
    let n = 0, changed = false;
    while (G.drops < want && n < 40) {
      G.crates = (G.crates || 0) + 1; G.drops++; n++; changed = true;
      const size = 1 + (Math.random() < 0.55 ? 1 : 0) + (Math.random() < 0.2 ? 1 : 0), pity = G.crates % 15 === 0 ? 2 : G.crates % 5 === 0 ? 1 : 0;
      for (let k = 0; k < size; k++) { const id = dropFood(k === 0 ? pity : 0); addFood(id, 1); G.unseen++; G.recent.unshift(id); }
      G.recent.length = Math.min(G.recent.length, 12);
    }
    return changed;
  }
  /* Streak: a day with any care counts. A missed day ends it unless a freeze covers it, and then every
     companion loses 30 growth points (never below the form it already reached). A revive brings it back. */
  const MILESTONES = { 3: 30, 7: 100, 14: 200, 30: 500, 60: 1000, 100: 2000, 200: 4000, 365: 8000 };
  function ensureRevives() { const m = monthKey(nowFn()); if (G.rev.m !== m) G.rev = { m, left: REVIVES }; }
  function touchStreak() {
    const today = dayNum(nowFn());
    ensureRevives();
    if (G.last === today) return;
    if (!G.last) G.streak = 1;
    else {
      const gap = today - G.last;
      if (gap === 1) G.streak++;
      else if (gap > 1 && G.freezes >= gap - 1) { G.freezes -= gap - 1; G.streak++; G.news.push('A streak freeze kept your ' + G.streak + ' day streak alive.'); }
      else {
        const was = G.streak, pens = [];
        for (const p of G.pets) { const floor = CUM[stageOf(p.xp)], loss = Math.max(0, Math.min(PENALTY, p.xp - floor)); p.xp -= loss; pens.push([p.id, loss]); }
        G.lost = was > 1 ? { n: was, pens, until: nowFn() + 3 * DAY } : null;
        G.streak = 1;
        if (was > 1) G.news.push('Your ' + was + ' day streak ended (-' + PENALTY + ' growth points). ' + (G.rev.left ? 'You can revive it: ' + G.rev.left + ' revives left this month.' : 'No revives left this month.'));
      }
    }
    G.last = today; G.best = Math.max(G.best, G.streak);
    if (MILESTONES[G.streak]) { G.extra += MILESTONES[G.streak]; G.news.push(G.streak + ' day streak! +' + MILESTONES[G.streak] + ' bones.'); }
    if (G.streak % 7 === 0 && G.freezes < 3) { G.freezes++; G.news.push('You earned a streak freeze.'); }
  }
  function revive() {
    ensureRevives();
    if (!G.lost || G.lost.until < nowFn() || G.rev.left < 1) return false;
    for (const [id, amt] of G.lost.pens) { const p = G.pets.find((x) => x.id === id); if (p) p.xp += amt; }
    G.streak = G.lost.n + 1; G.best = Math.max(G.best, G.streak); G.rev.left--; G.lost = null;
    G.news.push('Streak revived: ' + G.streak + ' days, and the growth points are back.');
    return true;
  }
  /* Birthdays and monthly celebrations, for every companion. */
  const isBirthdayOf = (p) => { const n = new Date(nowFn()), b = new Date(p.born); return n.getMonth() === b.getMonth() && n.getDate() === b.getDate() && n.getFullYear() > b.getFullYear(); };
  function celebrate() {
    const now = new Date(nowFn());
    for (const p of G.pets) {
      dayCheck(p);
      const months = Math.floor(ageDaysOf(p) / 30);
      if (months > p.months) { p.months = months; G.extra += 40; addFood(dropFood(), 1); G.unseen++; G.news.push(p.name + ' is ' + ageText(p).replace(' old', '') + ' old! A gift is in the bag.'); }
      if (isBirthdayOf(p) && p.years !== now.getFullYear()) {
        p.years = now.getFullYear();
        const age = now.getFullYear() - new Date(p.born).getFullYear();
        G.extra += 150; addFood('bdaycake', 1); addFood(pick(BY_RARITY[2]), 1); addFood(pick(BY_RARITY[1]), 1); G.unseen += 3;
        G.news.push('Happy ' + age + (age === 1 ? 'st' : age === 2 ? 'nd' : age === 3 ? 'rd' : 'th') + ' birthday, ' + p.name + '! Cake, treats and 150 bones added.');
      }
    }
  }
  function ageText(p) {
    const d = ageDaysOf(p), hours = Math.floor((nowFn() - p.born) / 36e5), many = (n, word) => n + ' ' + word + (n === 1 ? '' : 's');
    if (d < 1) return hours < 1 ? 'Just born' : many(hours, 'hour') + ' old';
    if (d < 14) return many(d, 'day') + ' old';
    if (d < 60) return many(Math.floor(d / 7), 'week') + (d % 7 ? ', ' + many(d % 7, 'day') : '') + ' old';
    if (d < 365) return many(Math.floor(d / 30), 'month') + (d % 30 ? ', ' + many(d % 30, 'day') : '') + ' old';
    const y = Math.floor(d / 365), m = Math.floor((d % 365) / 30);
    return many(y, 'year') + (m ? ', ' + many(m, 'month') : '') + ' old';
  }
  const nextBirthday = (p) => {
    const n = new Date(nowFn()), b = new Date(p.born), today = new Date(n.getFullYear(), n.getMonth(), n.getDate());
    let y = n.getFullYear(), c = new Date(y, b.getMonth(), b.getDate());
    if (c < today || (y === b.getFullYear() && c <= today)) c = new Date(++y, b.getMonth(), b.getDate());
    return Math.round((c - today) / DAY);
  };
  const looksOf = (p, eyes, mouthK) => ({ sp: p.sp, stage: prevStage != null ? prevStage : stageOfPet(p), eyes: illCount(p) && eyes === 'open' ? 'squint' : eyes, mouth: illCount(p) && mouthK === 'smile' ? 'sad' : mouthK, sick: illCount(p) > 0,
    hat: isBirthdayOf(p), grey: ageDaysOf(p) >= 365, glasses: ageDaysOf(p) >= 1095 && !p.look.eyes, look: p.look, dirty: clamp((55 - p.clean) / 55, 0, 1), clean: p.clean / 100, sleeping: isSleeping(p) });

  /* Growth points. Slow on purpose, with a daily limit so a year of care is what it takes. */
  const dailyCap = () => 60 + Math.min(G.streak, 20);
  function addXp(p, n) {
    const today = dayNum(nowFn());
    if (p.dxp.d !== today) p.dxp = { d: today, n: 0 };
    const m = mood(p), mult = (m < 30 ? 0.7 : m > 70 ? 1.15 : 1) * (illCount(p) ? 0.5 : 1);
    const gain = Math.max(0, Math.min(Math.round(n * mult), dailyCap() - p.dxp.n));
    p.xp += gain; p.dxp.n += gain;
    return { gain, capped: gain < Math.round(n * mult) };
  }

  /* ================================================================ illness and medicine
     Nothing here is ever fatal: illness only slows growth and dims the mood until it is cured. */
  const SUGAR_DAY = 6;
  const ILL = {
    tummy: ['Tummy ache', 1, 'Too much sugar at once. It passes in an hour, or give a tonic.'], diabetes: ['Diabetes', 3, 'Sugar every day for 10 days. Needs 3 insulin shots, and eating sugar sets it back.'],
    cavities: ['Cavities', 2, 'Too many sweets. Needs 2 doses of tooth gel.'], fleas: ['Fleas', 1, 'Stayed dirty for too long. Needs flea shampoo.'], cold: ['Cold', 2, 'Went out walking while dirty. Needs 2 doses.'],
    flu: ['Flu', 2, 'Health stayed low for too long. Needs 2 doses.'], dehyd: ['Dehydration', 1, 'No water for too long.'], poison: ['Food poisoning', 1, 'Ate meat while dirty.'],
    allergy: ['Allergy', 1, 'Reacted to very spicy food.'], sprain: ['Sprain', 1, 'Played hard while tired.'],
  };
  // id, name, price, cures ('*' = everything), picture, colour
  const MEDS = [
    ['tonic', 'Tummy tonic', 60, ['tummy', 'poison'], 'bottle', '#6cc26a'], ['charcoal', 'Charcoal tablets', 90, ['poison', 'tummy'], 'pill', '#2b2f3a'], ['insulin', 'Insulin shot', 320, ['diabetes'], 'syringe', '#4c9bff'],
    ['gel', 'Tooth gel', 100, ['cavities'], 'tube', '#4fd1c5'], ['flea', 'Flea shampoo', 90, ['fleas'], 'bottle', '#f2a23c'], ['syrup', 'Cough syrup', 120, ['cold'], 'bottle', '#c06bff'],
    ['vitc', 'Vitamin C', 70, ['cold'], 'pill', '#ff9a3c'], ['flupills', 'Flu pills', 170, ['flu'], 'pill', '#e0453d'], ['salts', 'Hydration salts', 80, ['dehyd'], 'box', '#4ca8ff'],
    ['antih', 'Antihistamine', 130, ['allergy'], 'pill', '#ff7aa8'], ['bandage', 'Soft bandage', 100, ['sprain'], 'bandage', '#e8c9a0'], ['icepack', 'Cold pack', 90, ['sprain'], 'box', '#8ad0ff'],
    ['wellness', 'Wellness tonic', 240, ['cold', 'flu', 'tummy', 'poison', 'dehyd', 'allergy', 'cavities', 'fleas'], 'bottle', '#34e3a1'], ['immune', 'Immune booster', 180, [], 'bottle', '#9fb4ff'],
    ['miracle', 'Miracle cure', 900, ['*'], 'syringe', '#ffd34d'],
  ];
  function getSick(p, id) {
    p.ill = p.ill || {}; if (p.ill[id] || !ILL[id]) return false;
    p.ill[id] = { need: ILL[id][1], got: 0, since: nowFn() }; p.sickN = (p.sickN || 0) + 1;
    const msg = 'Oh no, ' + p.name + ' caught ' + ILL[id][0].toLowerCase() + '. Open Shop, then Pharmacy.';
    if (panel) { say(msg); show('sick', msg); } else if (G) G.news.push(msg);
    return true;
  }
  /* Count a day of sugar. Ten days in a row of a lot of sugar gives diabetes. */
  function dayCheck(p) {
    const today = dayNum(nowFn()); p.sugarDay = p.sugarDay || { d: 0, n: 0 }; if (p.sugarDay.d === today) return;
    if (p.sugarDay.d === today - 1 && p.sugarDay.n >= SUGAR_DAY) p.sugarDays = (p.sugarDays || 0) + 1; else if (p.sugarDay.d) p.sugarDays = 0;
    p.sugarDay = { d: today, n: 0 }; p.sweet = Math.max(0, (p.sweet || 0) - 3);
    if ((p.sugarDays || 0) >= 10) getSick(p, 'diabetes');
  }
  function buyMed(id) {
    const M = MEDS.find((m) => m[0] === id); if (!M || bones() < M[2] || (G.med[id] || 0) >= ITEM_CAP) return;
    G.spent += M[2]; G.med[id] = (G.med[id] || 0) + 1; sound('buy'); note = 'Bought ' + M[1] + ' for ' + M[2] + ' bones.'; touchStreak(); save(); updAll();
  }
  function giveMed(id) {
    const M = MEDS.find((m) => m[0] === id), p = cur(); if (!M || !(G.med[id] > 0)) return;
    const all = M[3].includes('*'), hits = illList(p).filter((k) => all || M[3].includes(k));
    if (!hits.length && id !== 'immune') { say('No need for that right now.'); return; }
    G.med[id]--; if (!G.med[id]) delete G.med[id];
    const out = [];
    for (const k of hits) {
      const i = p.ill[k]; i.got = all ? i.need : i.got + 1;
      if (i.got >= i.need) { delete p.ill[k]; G.cured = (G.cured || 0) + 1; if (k === 'cavities') p.sweet = 0; if (k === 'diabetes') p.sugarDays = 0; out.push(ILL[k][0] + ' cured!'); }
      else out.push(ILL[k][0] + ': dose ' + i.got + ' of ' + i.need);
    }
    p.health = clamp(p.health + (id === 'immune' ? 35 : 10), 0, 100); if (id === 'immune') out.push('Health boosted');
    sound('revive'); show('heal', out.join(' · ')); save(); updAll();
  }
  const medSVG = (kind, c) => svgw({
    bottle: `<rect x="11" y="4" width="10" height="5" rx="1.5" fill="#cfd6e4"/><rect x="8" y="8" width="16" height="21" rx="4" fill="${c}"/><rect x="11" y="15" width="10" height="9" rx="1.5" fill="#fff" opacity=".92"/><path d="M16 16.5v6M13 19.5h6" stroke="${c}" stroke-width="2"/>`,
    pill: `<g transform="rotate(-35 16 16)"><rect x="4" y="10" width="24" height="12" rx="6" fill="#fff"/><path d="M16 10h6a6 6 0 0 1 0 12h-6z" fill="${c}"/></g>`,
    syringe: `<rect x="9" y="11" width="14" height="9" rx="2" fill="#e8eef9"/><rect x="11" y="13" width="8" height="5" fill="${c}"/><rect x="23" y="14.5" width="7" height="2" fill="#aab4c6"/><rect x="5" y="9" width="2" height="13" fill="#aab4c6"/><rect x="6" y="14" width="4" height="3" fill="#aab4c6"/>`,
    bandage: `<g transform="rotate(-30 16 16)"><rect x="3" y="10" width="26" height="12" rx="6" fill="${c}"/><rect x="11" y="10" width="10" height="12" fill="#f6e3c4"/><circle cx="7" cy="16" r="1" fill="#0005"/><circle cx="25" cy="16" r="1" fill="#0005"/></g>`,
    tube: `<path d="M9 8h14l-2 20H11z" fill="${c}"/><rect x="11" y="3" width="10" height="6" rx="1.5" fill="#e8eef9"/><rect x="11" y="15" width="10" height="5" fill="#fff" opacity=".85"/>`,
    box: `<rect x="4" y="9" width="24" height="19" rx="3" fill="${c}"/><rect x="11" y="5" width="10" height="5" rx="1.5" fill="#cfd6e4"/><path d="M16 14v9M11.5 18.5h9" stroke="#fff" stroke-width="3" stroke-linecap="round"/>`,
  }[kind], 'ci cmed');
  const curesText = (M) => (M[3].includes('*') ? 'Cures everything' : M[3].length ? 'Cures ' + M[3].map((k) => ILL[k][0].toLowerCase()).join(', ') : 'Boosts health');

  /* ================================================================ money that works for five companions
     Income: 1 bone per block, the daily gift (grows with each companion), games (the limit grows with each companion) and quests. */
  const gameCap = () => 60 + 40 * Math.max(0, G.pets.length - 1);
  function gameBones(n) { const today = dayNum(nowFn()); if (!G.gd || G.gd.d !== today) G.gd = { d: today, n: 0 }; const got = Math.max(0, Math.min(n, gameCap() - G.gd.n)); G.gd.n += got; G.extra += got; return got; }
  const giftReady = () => G && G.gift !== dayNum(nowFn());
  const giftBones = () => 15 + 10 * G.pets.length;
  function claimGift() {
    if (!giftReady()) return false;
    G.gift = dayNum(nowFn()); G.extra += giftBones();
    addFood('kibble', 2 * G.pets.length); addFood('water', G.pets.length);
    touchStreak(); sound('gift'); show('gift', 'Daily gift: ' + 2 * G.pets.length + ' kibble, ' + G.pets.length + ' water and ' + giftBones() + ' bones.');
    note = ''; save(); updAll(); return true;
  }
  const QT = [['feed', 'Feed {n} foods', 3, 25], ['fuse', 'Make a dish in the Kitchen', 1, 40], ['bath', 'Give a bath', 1, 15], ['brush', 'Brush your companion', 1, 15], ['walk', 'Go for a walk', 1, 30], ['play', 'Play ball {n} times', 2, 20],
    ['trick', 'Do {n} tricks', 3, 30], ['game', 'Win {n} mini-games', 2, 40], ['pet', 'Pet {n} times', 5, 10], ['nap', 'Take a nap', 1, 15], ['dig', 'Dig for treasure', 1, 25]];
  function ensureQuests() {
    const d = dayNum(nowFn()); if (G.q && G.q.d === d) return;
    let s = d * 9301 + 49297; const r = () => { s = (s * 9301 + 49297) % 233280; return s / 233280; }, pool = [...QT], list = [];
    while (list.length < 3) { const [id, , goal, rew] = pool.splice(Math.floor(r() * pool.length), 1)[0]; list.push({ id, goal, got: 0, rew, claimed: false }); }
    G.q = { d, list, bonus: false };
  }
  const rewOf = (q) => Math.round(q.rew * (1 + 0.25 * Math.max(0, G.pets.length - 1)));
  const bonusOf = () => 50 + 15 * Math.max(0, G.pets.length - 1);
  const track = (k, n = 1) => { if (!G) return; ensureQuests(); for (const q of G.q.list) if (q.id === k && q.got < q.goal) q.got = Math.min(q.goal, q.got + n); };
  const questText = (q) => QT.find((x) => x[0] === q.id)[1].replace('{n}', q.goal);
  function claim(i) {
    ensureQuests(); const q = G.q.list[i]; if (!q || q.claimed || q.got < q.goal) return;
    q.claimed = true; G.extra += rewOf(q); sound('buy'); let m = '+' + rewOf(q) + ' bones';
    if (G.q.list.every((x) => x.claimed) && !G.q.bonus) { G.q.bonus = true; G.extra += bonusOf(); m += '. All done: +' + bonusOf() + ' bonus!'; sound('revive'); }
    say(m); save(); updAll();
  }

  /* ================================================================ actions */
  let panel = null, chip = null, tab = 'feed', feedCat = 'all', shopMode = 'food', shopCat = 'all', buyN = 1, busy = 0, bubbleT = 0, idleT = 0, tick2 = 0, note = '', lately = 0, sel = '', slotA = '', slotB = '', styleKind = 'fur', helpOpen = false;
  let playView = 'hub', prevStage = null, gameStop = null, mem = null, dig = null;
  const DIG_WAIT = 30 * 60000;
  const stopGame = () => { if (gameStop) { gameStop(); gameStop = null; } mem = null; dig = null; };

  function show(react, text) {
    prevStage = null;
    if (!panel || !cur()) return;
    const p = cur(), r = REACT[react] || REACT.yum, stageEl = panel.querySelector('.cstage');
    if (!stageEl) return;
    if (react === 't_howl') voice(); else sound(react);
    const slot = stageEl.querySelector('.cslot');
    slot.innerHTML = pet(looksOf(p, stageOfPet(p) === 0 ? 'open' : r.eyes, r.mouth));
    slot.className = 'cslot p-' + r.cls;
    clearTimeout(busy);
    busy = setTimeout(() => { busy = 0; if (panel && cur()) renderStage(); }, ['evolve', 'hatch'].includes(react) ? 2600 : ['walk', 'play', 'bath', 't_moon', 't_dead'].includes(react) ? 2400 : 1900);
    const words = text || pick(r.say);
    say(words, true); setTimeout(() => babble(words, p.sp), 350);
    const layer = stageEl.querySelector('.cfx');
    for (let i = 0; i < (react === 'evolve' ? 9 : 5); i++) {
      const el = document.createElement('span');
      el.innerHTML = ico(r.fx[0], r.fx[1], 'ci cpart');
      el.style.cssText = `left:${22 + Math.random() * 56}%;animation-delay:${i * 0.09}s;--dx:${Math.round(Math.random() * 60 - 30)}px`;
      layer.appendChild(el);
      setTimeout(() => el.remove(), 1700 + i * 90);
    }
  }
  function say(text, quiet) {
    if (!panel) return;
    const b = panel.querySelector('.cbubble'); if (!b) return;
    b.textContent = text; b.classList.add('on');
    if (!quiet) babble(text, (cur() || {}).sp);
    clearTimeout(bubbleT); bubbleT = setTimeout(() => b.classList.remove('on'), 3800);
  }
  function chatter() {
    const p = cur(); if (!p) return;
    const hour = new Date(nowFn()).getHours(), pool = [];
    if (isSleeping(p)) { say('Zzz...', true); return; }
    const n = needsOf(p);
    if (n.length) pool.push('I could use ' + n[0] + '.', 'Could I have ' + n[0] + ', please?');
    if (illCount(p)) pool.push('I feel sick... the Pharmacy has medicine.');
    if (p.full > 85) pool.push('Too full to eat. Want to play a game?', 'Let me show you a trick!');
    if (giftReady()) pool.push('Your daily gift is ready in Feed!');
    if (G.unseen > 0) pool.push('You have new treats waiting!');
    if (isBirthdayOf(p)) pool.push("It's my birthday!");
    if (G.streak > 1) pool.push('Day ' + G.streak + ' together!');
    pool.push(ageText(p) === 'Just born' ? 'I was just born!' : 'I am ' + ageText(p) + ' now!');
    if (hour >= 22 || hour < 5) pool.push("It's late... shall we rest soon?"); else if (hour < 11) pool.push('Good morning!'); else if (hour >= 18) pool.push('Good evening!');
    if (earned() > 0) pool.push('Shields stopped ' + fmt(earned()) + ' things since we met.');
    pool.push('Ads cannot catch us.', 'I like it here.', 'Keep the pack safe!');
    say(pick(pool), true);
  }
  /* The best food you own for what it needs right now. */
  function bestFood(p, only) {
    let best = '', score = -1e9;
    for (const id of Object.keys(G.inv)) {
      const f = food(id); if (!f || !(G.inv[id] > 0)) continue;
      if (only && (only === 'drink') !== isDrink(f)) continue;
      if (isDrink(f) ? p.water >= 99 : p.full >= 92) continue;
      const t = f.t, g = (k) => t[k] || 0;
      let s = g('w') * (100 - p.water) / 30 + g('v') * (100 - p.health) / 40 + g('e') * (100 - p.energy) / 50 + f.fill * (100 - p.full) / 260;
      s -= g('s') * ((p.sugarDays || 0) >= 3 || p.sugar > 50 ? 2.5 : 0.6) + (p.disSeen && id === p.dis ? 4 : 0) - (p.favSeen && id === p.fav ? 1.5 : 0) + f.rar * 0.4;
      if (s > score) { score = s; best = id; }
    }
    return best;
  }
  function feedPet(p, id, quiet) {
    const f = food(id);
    if (!p || !f || !(G.inv[id] > 0)) return false;
    touchStreak(); tick(p);
    if (isSleeping(p)) { if (!quiet) say('Shh... asleep. Wake me first.'); return false; }
    const drink = isDrink(f);
    if (drink && p.water >= 99) { if (!quiet) { show('full', "I'm not thirsty any more. Water is full!"); save(); updAll(); } return false; }
    if (!drink && p.full >= 92) { if (!quiet) { show('full', "I'm too full to eat. A drink is fine, though!"); save(); updAll(); } return false; }
    G.inv[id]--; if (!G.inv[id]) delete G.inv[id];
    const first = !G.tried[id];
    G.tried[id] = (G.tried[id] || 0) + 1; p.fed++; G.fedTotal++; track('feed');
    const fx = effectsOf(f), mult = id === p.fav ? 2 : id === p.dis ? 0.5 : 1;
    p.full = clamp(p.full + fx.full, 0, 100); p.water = clamp(p.water + fx.water, 0, 100); p.energy = clamp(p.energy + fx.energy, 0, 100);
    p.health = clamp(p.health + fx.health, 0, 100); p.sugar = clamp(p.sugar + fx.sugar, 0, 100); p.clean = clamp(p.clean + fx.clean, 0, 100);
    p.joy = clamp(p.joy + (id === p.fav ? 18 : id === p.dis ? -2 : 8) + fx.joy, 0, 100);
    dayCheck(p); p.sugarDay.n += f.t.s || 0;
    if ((f.t.s || 0) >= 3) { p.sweet = (p.sweet || 0) + 1; if (p.sweet >= 12) getSick(p, 'cavities'); }
    if (p.ill && p.ill.diabetes && (f.t.s || 0) >= 2) p.ill.diabetes.got = Math.max(0, p.ill.diabetes.got - 1);
    if (f.cat === 'meat' && p.clean < 15 && Math.random() < 0.3) getSick(p, 'poison');
    if ((f.t.h || 0) >= 3 && Math.random() < 0.06) getSick(p, 'allergy');
    const before = stageOfPet(p), got = addXp(p, Math.round(f.xp * mult) + (first ? 5 : 0)), after = stageOfPet(p);
    let react = reactFor(f, p);
    if (p.sugar > 85) { react = 'sick'; getSick(p, 'tummy'); p.joy = clamp(p.joy - 8, 0, 100); p.health = clamp(p.health - 4, 0, 100); }
    else if (!drink && p.full > 96 && react !== 'love' && Math.random() < 0.35) react = 'sleepy';
    else if ((f.t.h || 0) >= 2 && p.water < 30 && Math.random() < 0.6) react = 'thirst';
    if (id === p.fav) p.favSeen = true;
    if (id === p.dis) p.disSeen = true;
    const newReact = !G.seen.includes(react) && REACT_NAMES.includes(react);
    if (newReact) G.seen.push(react);
    if (!quiet && p === cur()) {
      const text = pick(REACT[react].say) + (got.gain ? '  +' + got.gain + ' growth' : '  (enough growing for today)') + (first ? '. New food!' : '') + (newReact ? '. New reaction!' : '');
      if (after > before) show(before === 0 ? 'hatch' : 'evolve', before === 0 ? 'I hatched! Hello!' : 'I evolved into ' + stageName(p.sp, after) + '!');
      else show(react, text);
    }
    return true;
  }
  function feed(id) { const ok = feedPet(cur(), id, false); if (ok) { note = ''; sel = G.inv[id] ? id : ''; save(); updAll(); } }
  /* One tap feeds every hungry companion, with kibble first, then the best food for each. */
  function feedAll() {
    let fed = 0;
    for (const p of G.pets) {
      if (p.full >= 60 || isSleeping(p)) continue;
      const id = G.inv.kibble > 0 ? 'kibble' : bestFood(p);
      if (id && feedPet(p, id, true)) fed++;
    }
    note = fed ? 'Fed ' + fed + (fed === 1 ? ' companion.' : ' companions.') : 'Nobody is hungry right now.';
    if (fed) { sound('yum'); renderStage(); say(fed > 1 ? 'Dinner time for everyone!' : 'Yum, thank you!'); }
    save(); updAll();
  }
  function buy(id) {
    const f = FOOD[id]; if (!G || !f) return;
    const n = buyN, cost = n === 5 ? Math.round(f.price * 4.5) : f.price;
    if (bones() < cost || (G.inv[id] || 0) + n > ITEM_CAP) return;
    G.spent += cost; addFood(id, n); sound('buy');
    note = 'Bought ' + (n > 1 ? n + ' x ' : '') + f.name + ' for ' + cost + ' bones.';
    touchStreak(); save(); updAll();
  }
  /* Kitchen: how many of a food are left after what is already in the two slots. */
  const leftOf = (id) => (G.inv[id] || 0) - (slotA === id ? 1 : 0) - (slotB === id ? 1 : 0);
  function placeSlot(id) {
    if (leftOf(id) <= 0) { note = 'You have no more ' + food(id).name.toLowerCase() + ' to use.'; return; }
    if (!slotA) slotA = id; else if (!slotB) slotB = id; else { note = 'Both slots are full. Tap a slot to empty it.'; return; }
    note = ''; sound('equip');
  }
  function fuse() {
    if (!slotA || !slotB) return;
    const need = slotA === slotB ? 2 : 1;
    if ((G.inv[slotA] || 0) < need || (G.inv[slotB] || 0) < 1) { slotA = slotB = ''; updBody(); return; }
    const nf = fusionOf(slotA, slotB);
    for (const k of [slotA, slotB]) { G.inv[k]--; if (!G.inv[k]) delete G.inv[k]; }
    G.fx[nf.id] = nf; addFood(nf.id, 1);
    const key = fuseKey(slotA, slotB), first = RECIPES[key] && !G.recipes.includes(key);
    if (first) G.recipes.push(key);
    touchStreak(); track('fuse'); sound('fuse');
    note = (first ? 'New recipe! ' : 'Made ') + nf.name + '. It is in your food.';
    slotA = slotB = ''; sel = nf.id; tab = 'feed'; feedCat = 'all'; kitchenPop = nf.id;
    save(); renderTabs(); updAll(); if (panel && cur()) show('fuse');
  }
  let kitchenPop = '';
  const CARE_CD = { bath: 15, play: 5, walk: 45, brush: 10 };
  const fmtLeft = (ms) => (ms >= 60000 ? Math.ceil(ms / 60000) + ' min' : Math.max(1, Math.ceil(ms / 1000)) + ' s');
  /* How far along a care action is: 100 means it can be done again now. */
  function careLeft(p, k) {
    const now = nowFn();
    if (k === 'nap') { if (!isSleeping(p)) return { pct: 100, ready: true, txt: '' }; const left = p.sleepUntil - now; return { pct: clamp(100 - (left / (20 * 60000)) * 100, 0, 100), ready: false, txt: 'Wakes in ' + fmtLeft(left) }; }
    if (!CARE_CD[k]) return { pct: 100, ready: true, txt: '' };
    const cd = CARE_CD[k] * 60000, el = now - ((p.cd && p.cd[k]) || 0);
    return el >= cd ? { pct: 100, ready: true, txt: '' } : { pct: clamp((el / cd) * 100, 0, 100), ready: false, txt: 'Again in ' + fmtLeft(cd - el) };
  }
  const ROUTES = [
    ['park', 'Park', 'Grass to run on', 'leaf', '#6cc26a', { joy: 22, clean: -10, health: 6 }],
    ['beach', 'Beach', 'Waves and sand, messy', 'drop', '#59c3ff', { joy: 28, clean: -24, water: -8, health: 4 }],
    ['forest', 'Forest', 'Quiet trails, healthy', 'leaf', '#3f9a4a', { joy: 16, clean: -14, health: 12 }],
  ];
  let walkPick = false, scrub = null;
  function care(kind) {
    const p = cur(); if (!p || !G) return;
    touchStreak(); tick(p);
    const now = nowFn();
    if (stageOfPet(p) === 0) { show('hatch', 'Still in my egg! Feed me to hatch.'); return; }
    if (kind === 'nap') {
      if (isSleeping(p)) { p.sleepUntil = 0; note = p.name + ' woke up.'; say('Mmm... good nap!'); }
      else if (p.energy > NOT_SLEEPY_AT) { show('nonap'); return; }
      else { p.sleepUntil = now + NAP_MIN * 60000; note = p.name + ' naps for 20 minutes and gets 50 energy back.'; track('nap'); show('nap'); }
      save(); renderPanel(); return;
    }
    if (isSleeping(p)) { say('Shh... asleep. Wake me first.'); return; }
    if (CARE_CD[kind] && now - ((p.cd && p.cd[kind]) || 0) < CARE_CD[kind] * 60000) { note = 'Not yet. ' + careLeft(p, kind).txt + '.'; updBody(); return; }
    if (kind === 'bath') { if (p.clean > 92) { say('I am already clean!'); return; } if (!scrub) startScrub(); return; }
    if (kind === 'walk') { if (p.energy < 20) { say('Too tired for a walk...'); return; } walkPick = true; note = 'Pick where to go.'; updBody(); return; }
    const before = stageOfPet(p); let xp = 0, text;
    if (kind === 'play') { if (p.energy < 15) { say('Too tired to play...'); return; } p.energy = clamp(p.energy - 12, 0, 100); p.joy = clamp(p.joy + 18, 0, 100); p.full = clamp(p.full - 6, 0, 100); p.water = clamp(p.water - 6, 0, 100); p.clean = clamp(p.clean - 6, 0, 100); xp = 5; p.cd.play = now; throwBall(); }
    if (kind === 'brush') { p.clean = clamp(p.clean + 25, 0, 100); p.joy = clamp(p.joy + 8, 0, 100); xp = 3; p.cd.brush = now; text = pick(['So fluffy now!', 'Brush, brush... lovely.', 'My fur feels so soft!']); }
    if (kind === 'pet') { p.joy = clamp(p.joy + 3, 0, 100); p.petted++; xp = 1; }
    addXp(p, xp); const after = stageOfPet(p); track(kind);
    if (kind === 'play' && p.energy < 20 && Math.random() < 0.35) getSick(p, 'sprain');
    note = '';
    if (after > before) show('evolve', 'I evolved into ' + stageName(p.sp, after) + '!');
    else { show(kind === 'brush' ? 'bath' : kind, text); if (kind === 'pet') voice(); }
    save(); updAll();
  }
  /* Play ball: the ball flies over the hill and comes back. */
  function throwBall() {
    const layer = panel && panel.querySelector('.cstage .cfx'); if (!layer) return;
    const b = document.createElement('span'); b.className = 'cballfly'; b.innerHTML = ico('ball', null, 'ci cpart');
    layer.appendChild(b); setTimeout(() => b.remove(), 1700);
  }
  /* Bath: rub the companion with the mouse until the bar is full. */
  function startScrub() {
    const st = panel && panel.querySelector('.cstage'), slot = st && st.querySelector('.cslot'); if (!slot) return;
    scrub = { got: 0, el: slot };
    st.classList.add('scrubbing');
    st.insertAdjacentHTML('beforeend', '<div class="cscrub"><span>Rub to wash</span><div class="ctrack"><div class="cfill"></div></div></div>');
    panel.querySelector('.cwrap').scrollTop = 0;
    say('Bath time! Move the mouse back and forth over me.'); sound('splash');
    let lx = null, ly = null, n = 0;
    const mv = (e) => {
      if (!scrub) return;
      if (lx != null) scrub.got = Math.min(100, scrub.got + Math.hypot(e.clientX - lx, e.clientY - ly) / 9);
      lx = e.clientX; ly = e.clientY;
      const f = st.querySelector('.cscrub .cfill'); if (f) f.style.width = scrub.got + '%';
      if (++n % 6 === 0) { const r = slot.getBoundingClientRect(), s = st.getBoundingClientRect(), bub = document.createElement('span'); bub.className = 'csuds'; bub.innerHTML = ico('bubble', null, 'ci'); bub.style.left = (e.clientX - s.left - 9) + 'px'; bub.style.top = (e.clientY - s.top - 9) + 'px'; st.appendChild(bub); setTimeout(() => bub.remove(), 900); if (n % 24 === 0) sound('splash'); void r; }
      if (scrub.got >= 100) finishBath(1);
    };
    slot.addEventListener('pointermove', mv);
    scrub.off = () => slot.removeEventListener('pointermove', mv);
    scrub.timer = setTimeout(() => finishBath(scrub ? scrub.got / 100 : 0), 30000);
  }
  function finishBath(r) {
    if (!scrub) return;
    scrub.off && scrub.off(); clearTimeout(scrub.timer); scrub = null;
    const st = panel && panel.querySelector('.cstage');
    if (st) { st.classList.remove('scrubbing'); const sb = st.querySelector('.cscrub'); if (sb) sb.remove(); }
    const p = cur(); if (!p) return;
    const before = stageOfPet(p);
    p.clean = clamp(Math.max(p.clean, 40 + 60 * r), 0, 100); p.joy = clamp(p.joy + 6 * r, 0, 100); p.cd.bath = nowFn();
    addXp(p, 1 + Math.round(3 * r)); track('bath');
    if (!grew(p, before)) show('bath', r >= 1 ? 'Squeaky clean!' : r > 0.5 ? 'Mostly clean. Thank you!' : 'A quick splash... still a bit muddy.');
    save(); updAll();
  }
  function doWalk(id) {
    const p = cur(), R = ROUTES.find((x) => x[0] === id); walkPick = false; if (!p || !R) return updBody();
    const before = stageOfPet(p), fx = R[5];
    p.energy = clamp(p.energy - 15, 0, 100); p.full = clamp(p.full - 8, 0, 100); p.water = clamp(p.water - 10 + (fx.water || 0), 0, 100);
    p.joy = clamp(p.joy + fx.joy, 0, 100); p.clean = clamp(p.clean + fx.clean, 0, 100); p.health = clamp(p.health + fx.health, 0, 100); p.cd.walk = nowFn();
    addXp(p, 8); track('walk');
    let found = '';
    if (Math.random() < 0.45) {
      if (id === 'park') { const b = 6 + Math.floor(Math.random() * 10); G.extra += b; found = ' I found ' + b + ' bones under a bench!'; }
      else if (id === 'beach') { const f = pick(['coconut', 'water', 'fish', 'shrimp']); addFood(f, 1); found = ' I found ' + FOOD[f].name.toLowerCase() + ' on the sand!'; }
      else { const f = pick(['apple', 'strawberry', 'carrot', 'grapes', 'honey']); addFood(f, 1); found = ' I found ' + FOOD[f].name.toLowerCase() + ' on the trail!'; }
    }
    if (p.clean < 30 && Math.random() < 0.3) getSick(p, 'cold');
    if (p.energy < 20 && Math.random() < 0.35) getSick(p, 'sprain');
    note = '';
    if (!grew(p, before)) show('walk', 'What a lovely walk in the ' + R[1].toLowerCase() + '.' + found);
    save(); updAll();
  }
  function updCareBars() {
    if (!panel || tab !== 'play' || playView !== 'hub' || walkPick) return;
    const p = cur(); if (!p) return;
    for (const b of panel.querySelectorAll('.ccard[data-care]')) {
      const r = careLeft(p, b.dataset.care), f = b.querySelector('.cdbar .cfill'), s = b.querySelector('.cwait');
      if (f) { f.style.width = r.pct.toFixed(1) + '%'; f.classList.toggle('ready', r.ready); }
      if (s) s.textContent = r.txt || b.dataset.desc;
      b.classList.toggle('wait', !r.ready && b.dataset.care !== 'nap');
    }
  }  function stroke() { const p = cur(); if (!p) return; if (stageOfPet(p) === 0) { touchStreak(); show('hatch', 'Something is moving inside... feed me to hatch!'); return; } care('pet'); }
  function adoptPet(sp, name) {
    const S = SPEC[sp]; if (!S || G.pets.some((p) => p.sp === sp) || G.pets.length >= 5 || bones() < S.price) return false;
    G.spent += S.price; G.pets.push(newPet(sp, name)); G.active = G.pets.length - 1; touchStreak();
    addFood('kibble', 3);
    G.news.push((name || S.young) + ' the ' + S.noun + ' joined you! Feed the egg to hatch it. 3 kibble added.');
    sound('adopt'); save(); return true;
  }
  function equip(kind, id) {
    const p = cur(); if (!p) return;
    const price = priceOf(kind, id), free = price === 0 || (G.own[kind] || []).includes(id);
    if (!free) { if (bones() < price) { note = 'You need ' + price + ' bones for that.'; updBody(); return; } G.spent += price; G.own[kind].push(id); sound('buy'); } else sound('equip');
    p.look[kind] = id; note = ''; save(); renderStage(); updAll();
  }
  function switchTo(i) { if (!G.pets[i] || i === G.active) return; stopGame(); prevStage = null; playView = 'hub'; tick(cur(), true); G.active = i; tick(cur()); sel = ''; save(); renderPanel(); updChip(); sound('equip'); }

  /* ---- games, tricks ---- */
  const TRICKS = [['sit', 'Sit', 1, 't_sit', 'paw'], ['shake', 'Shake hands', 2, 't_shake', 'paw'], ['roll', 'Roll over', 4, 't_roll', 'swirl'], ['spin', 'Spin', 6, 't_spin', 'swirl'],
    ['dead', 'Play dead', 8, 't_dead', 'zzz'], ['flip', 'Backflip', 12, 't_flip', 'star'], ['moon', 'Moonwalk', 16, 't_moon', 'note'], ['howl', 'Howl', 20, 't_howl', 'moon']];
  function grew(p, before) { const a = stageOfPet(p); if (a > before) { show('evolve', 'I evolved into ' + stageName(p.sp, a) + '!'); return true; } return false; }
  function trick(id) {
    const p = cur(), T = TRICKS.find((t) => t[0] === id); if (!T || stageOfPet(p) < T[2]) return;
    if (isSleeping(p)) { say('Shh... asleep.'); return; }
    tick(p); p.tricks = p.tricks || {}; const n = p.tricks[id] || 0, before = stageOfPet(p);
    if (p.energy < (n >= 5 ? 2 : 4)) { say('Too tired for tricks. A nap helps!'); return; }
    touchStreak(); track('trick');
    if (n < 5) {
      p.energy = clamp(p.energy - 4, 0, 100); p.tricks[id] = n + 1; addXp(p, 2);
      if (n + 1 === 5) { G.extra += 10; show(T[3], 'I learned ' + T[1] + '! +10 bones'); } else show(T[3], 'Practising ' + T[1] + '... ' + (n + 1) + ' of 5');
    } else { p.energy = clamp(p.energy - 2, 0, 100); p.joy = clamp(p.joy + 8, 0, 100); addXp(p, 1); show(T[3]); }
    grew(p, before); save(); updTop(); updBody();
  }
  function canPlay(cost) {
    const p = cur();
    if (stageOfPet(p) === 0) { say('Hatch me first! Feed me.'); return false; }
    if (isSleeping(p)) { say('Shh... asleep.'); return false; }
    tick(p); if (p.energy < cost) { say('Too tired. A nap would help!'); return false; }
    touchStreak(); return true;
  }
  function setView(v) {
    stopGame();
    if (v === 'dig') { const left = DIG_WAIT - (nowFn() - (G.digAt || 0)); if (left > 0) { note = 'The garden needs rest: back in ' + Math.ceil(left / 60000) + ' min.'; v = 'hub'; } }
    if (v === 'catch' || v === 'memory' || v === 'dig') { if (!canPlay({ catch: 6, memory: 3, dig: 5 }[v])) v = 'hub'; else note = ''; }
    if (v === 'quests') ensureQuests();
    playView = v; updBody();
    if (v === 'catch') catchGame(); else if (v === 'memory') memoryGame(); else if (v === 'dig') digGame();
  }
  /* Catch: food falls, move to catch it. */
  function catchGame() {
    const p = cur(), box = panel && panel.querySelector('.cgarena'); if (!box) return;
    p.energy = clamp(p.energy - 6, 0, 100);
    const W = box.clientWidth, H = box.clientHeight, me = box.appendChild(Object.assign(document.createElement('div'), { className: 'cgp' })), before = stageOfPet(p);
    me.innerHTML = pet(Object.assign(looksOf(p, 'happy', 'open'), { view: viewFor(p.sp, stageOfPet(p)) }));
    let px = W / 2, score = 0, left = 20, last = performance.now(), spawn = 0.3, run = true, raf = 0; const items = [], keys = {};
    const sEl = panel.querySelector('#cgs'), tEl = panel.querySelector('#cgt'), setX = () => { me.style.left = (px - 26) + 'px'; }; setX();
    const mv = (e) => { px = clamp(e.clientX - box.getBoundingClientRect().left, 26, W - 26); setX(); };
    const kd = (e) => { if (e.key === 'ArrowLeft') { keys.l = 1; e.preventDefault(); } if (e.key === 'ArrowRight') { keys.r = 1; e.preventDefault(); } };
    const ku = (e) => { if (e.key === 'ArrowLeft') keys.l = 0; if (e.key === 'ArrowRight') keys.r = 0; };
    box.addEventListener('pointermove', mv); addEventListener('keydown', kd); addEventListener('keyup', ku);
    const end = () => { run = false; cancelAnimationFrame(raf); box.removeEventListener('pointermove', mv); removeEventListener('keydown', kd); removeEventListener('keyup', ku); };
    gameStop = end;
    const finish = () => {
      end(); gameStop = null;
      const win = score >= 10, b = gameBones(Math.floor(score / 2));
      p.joy = clamp(p.joy + 14, 0, 100); const xp = addXp(p, win ? 5 : 2).gain; if (win) track('game');
      save(); updTop();
      const o = document.createElement('div'); o.className = 'cgover';
      o.innerHTML = `<b>${win ? 'Great catch!' : 'Nice try!'}</b><span>Score ${score} · ${bonesTag(b)}${xp ? ' · +' + xp + ' growth' : ''}</span><small>${win ? 'Counts as a win.' : 'Score 10 or more to win.'}</small><div><button class="cmain" data-pv="catch">Play again</button><button data-pv="hub">Back</button></div>`;
      box.appendChild(o); sound(win ? 'delicious' : 'yum'); grew(p, before);
    };
    const frame = (t) => {
      if (!run) return;
      const dt = Math.min(0.05, (t - last) / 1000); last = t; left -= dt; spawn -= dt;
      if (keys.l) px = clamp(px - 280 * dt, 26, W - 26); if (keys.r) px = clamp(px + 280 * dt, 26, W - 26); if (keys.l || keys.r) setX();
      if (spawn <= 0) {
        spawn = 0.4 + Math.random() * 0.3; const r = Math.random(), kind = r < 0.2 ? 'bad' : r < 0.3 ? 'gold' : 'food', el = document.createElement('span'), x = 14 + Math.random() * (W - 28);
        el.className = 'cgi'; el.innerHTML = kind === 'bad' ? ico(pick(['rock', 'bomb', 'sock'])) : kind === 'gold' ? ico('star') : foodIcon(FOOD[pick(BY_RARITY[0])]);
        el.style.left = (x - 12) + 'px'; box.appendChild(el);
        items.push({ el, x, y: -24, v: 120 + Math.random() * 70 + (20 - left) * 5, kind });
      }
      for (let i = items.length - 1; i >= 0; i--) {
        const it = items[i]; it.y += it.v * dt; it.el.style.transform = 'translateY(' + it.y + 'px)';
        if (it.y > H - 50 && it.y < H - 8 && Math.abs(it.x - px) < 32) { score = Math.max(0, score + (it.kind === 'bad' ? -3 : it.kind === 'gold' ? 3 : 1)); sEl.textContent = score; sound(it.kind === 'bad' ? 'yuck' : 'pet'); it.el.remove(); items.splice(i, 1); }
        else if (it.y > H) { it.el.remove(); items.splice(i, 1); }
      }
      tEl.textContent = Math.max(0, Math.ceil(left));
      if (left <= 0) return finish();
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
  }
  /* Memory: flip two cards, find the pairs. */
  function memoryGame() {
    cur().energy = clamp(cur().energy - 3, 0, 100);
    const ids = [...BY_RARITY[0], ...BY_RARITY[1]].sort(() => Math.random() - 0.5).slice(0, 6);
    mem = { cards: [...ids, ...ids].sort(() => Math.random() - 0.5), open: [], done: new Set(), moves: 0, lock: false }; memRender();
  }
  function memRender() {
    const g = panel && panel.querySelector('.cmemgrid'); if (!g || !mem) return;
    if (g.children.length !== 12 || g.querySelector('.cgdone')) g.innerHTML = mem.cards.map((id, i) => `<button class="cmem" data-m="${i}" aria-label="Card">${ico('paw', '#ffffff55')}</button>`).join('');
    [...g.children].forEach((b, i) => {
      const up = mem.open.includes(i) || mem.done.has(i);
      if (up !== b.classList.contains('up')) {
        b.classList.toggle('up', up);
        b.innerHTML = up ? foodIcon(FOOD[mem.cards[i]]) : ico('paw', '#ffffff55');
        b.setAttribute('aria-label', up ? FOOD[mem.cards[i]].name : 'Card');
        b.classList.remove('flip'); if (up) { void b.offsetWidth; b.classList.add('flip'); }
      }
      b.classList.toggle('ok', mem.done.has(i));
    });
    const mv = panel.querySelector('#cgm'); if (mv) mv.textContent = mem.moves;
  }
  function memFlip(i) {
    const m = mem; if (!m || m.lock || m.open.includes(i) || m.done.has(i)) return;
    m.open.push(i); sound('equip'); memRender();
    if (m.open.length < 2) return;
    m.moves++; const [a, b] = m.open;
    if (m.cards[a] === m.cards[b]) { m.done.add(a); m.done.add(b); m.open = []; sound('sweet'); memRender(); if (m.done.size === 12) memWin(); }
    else { m.lock = true; setTimeout(() => { if (mem !== m) return; m.open = []; m.lock = false; memRender(); }, 750); }
  }
  function memWin() {
    const p = cur(), moves = mem.moves, win = moves <= 12, b = gameBones(clamp(16 - moves, 3, 10)), before = stageOfPet(p);
    p.joy = clamp(p.joy + 12, 0, 100); addXp(p, 3); if (win) track('game'); mem = null; save(); updTop();
    const g = panel.querySelector('.cmemgrid');
    if (g) g.innerHTML = `<div class="cgdone"><b>${win ? 'All matched!' : 'Done!'}</b><span>${moves} moves · ${bonesTag(b)}</span><small>${win ? 'Counts as a win.' : '12 moves or fewer counts as a win.'}</small><div><button class="cmain" data-pv="memory">Again</button><button data-pv="hub">Back</button></div></div>`;
    sound('delicious'); grew(p, before);
  }
  /* Dig: three digs in twelve mounds, once every 30 minutes. */
  function digGame() {
    const p = cur(); p.energy = clamp(p.energy - 5, 0, 100); G.digAt = nowFn(); track('dig');
    dig = { cells: ['bone', 'bone', 'bone2', 'food', 'food', 'gem', 'worm', 'worm', 'sock', 'dirt', 'dirt', 'dirt'].sort(() => Math.random() - 0.5), open: [], icon: {}, left: 3, got: 0 }; digRender(); save();
  }
  function digRender() {
    const g = panel && panel.querySelector('.cmemgrid.dig'); if (!g || !dig) return;
    g.innerHTML = dig.cells.map((k, i) => `<button class="cmem${dig.open.includes(i) ? ' up' : ''}" data-dig="${i}">${dig.open.includes(i) ? dig.icon[i] : ico('mound')}</button>`).join('');
    const d = panel.querySelector('#cgd'); if (d) d.textContent = dig.left;
  }
  function digAt(i) {
    const d = dig, p = cur(); if (!d || d.left <= 0 || d.open.includes(i)) return;
    d.open.push(i); d.left--; p.clean = clamp(p.clean - 8, 0, 100); const k = d.cells[i]; let msg;
    if (k === 'bone') { const b = gameBones(8); d.got += b; d.icon[i] = ico('bone'); msg = 'A bone! +' + b + ' bones'; }
    else if (k === 'bone2') { const b = gameBones(18); d.got += b; d.icon[i] = ico('chest'); msg = 'Buried treasure! +' + b + ' bones'; }
    else if (k === 'food' || k === 'gem') { const id = dropFood(k === 'gem' ? 2 : 0); addFood(id, 1); d.icon[i] = foodIcon(FOOD[id]); msg = 'Found ' + FOOD[id].name.toLowerCase() + '!'; }
    else { d.icon[i] = ico(k === 'worm' ? 'worm' : k === 'sock' ? 'sock' : 'hole'); msg = k === 'worm' ? 'A wiggly worm!' : k === 'sock' ? 'Just an old sock.' : 'Only dirt.'; }
    say(msg); sound(k === 'dirt' || k === 'sock' || k === 'worm' ? 'step' : 'buy'); digRender();
    if (d.left === 0) setTimeout(() => {
      if (dig !== d) return; const before = stageOfPet(p); p.joy = clamp(p.joy + 12, 0, 100); addXp(p, 3); dig = null; save(); updTop();
      const g = panel && panel.querySelector('.cmemgrid.dig'); if (g) g.innerHTML = `<div class="cgdone"><b>Digging done!</b><span>Found ${bonesTag(d.got)}. It got a bit dirty...</span><div><button data-pv="hub">Back</button></div></div>`; grew(p, before);
    }, 900);
    save();
  }

  /* ================================================================ the panel */
  const track1 = (v, cls) => `<div class="ctrack"><div class="cfill ${cls || ''}" style="width:${clamp(v, 0, 100).toFixed(1)}%"></div></div>`;
  const bar = (label, v, cls) => `<div class="cbar"><span>${label}</span>${track1(v, cls)}<em>${Math.round(v)}</em></div>`;
  function stagePct(p) {
    const s = stageOfPet(p), next = s < MAXSTAGE ? CUM[s + 1] : 0, from = CUM[s];
    return { s, next, from, pct: next ? clamp(((p.xp - from) / (next - from)) * 100, 0, 100) : 100 };
  }
  function topHTML() {
    const p = cur(), s = stagePct(p), sp = SPEC[p.sp], left = Math.max(0, FULL_XP - p.xp), minDays = Math.ceil(left / dailyCap());
    const lost = G.lost && G.lost.until > nowFn() ? G.lost : null, revLeft = G.rev.m === monthKey(nowFn()) ? G.rev.left : REVIVES;
    return `<div class="cname"><b>${esc(p.name)}</b><span>${esc(stageName(p.sp, s.s))}</span><em class="cage-chip" title="How old">${ageText(p)}</em></div>
      <div class="cage">${sp.noun} · Born ${new Date(p.born).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })} · ${isBirthdayOf(p) ? 'Birthday today!' : 'Birthday in ' + nextBirthday(p) + ' days'}</div>
      <div class="cevo"><div class="cevot"><b>Next form</b><span>${s.s < MAXSTAGE ? esc(stageName(p.sp, s.s + 1)) : 'Fully grown'}</span><em>${Math.floor(s.pct)}%</em></div>
        ${track1(s.pct, 'big')}
        <div class="cevom"><span>${s.s < MAXSTAGE ? fmt(p.xp - s.from) + ' / ' + fmt(s.next - s.from) + ' growth points' : fmt(p.xp) + ' points'}</span><span>Form ${s.s + 1} of 32</span></div>
        <div class="cjourney" title="The whole journey takes about a year of daily care. Today's limit: ${dailyCap()} points."><span>Whole journey</span>${track1((p.xp / FULL_XP) * 100, 'thin')}<span>${s.s >= MAXSTAGE ? 'Done!' : minDays > 365 ? 'about ' + Math.round(minDays / 30) + ' months' : minDays + '+ days'}</span></div></div>
      <div class="cstats">${bar('Fullness', p.full, 'f')}${bar('Water', p.water, 'w')}${bar('Energy', p.energy, 'e')}${bar('Clean', p.clean, 'c')}${bar('Mood', mood(p), 'm')}${bar('Health', p.health, 'h')}</div>
      <div class="ccare"><span class="cdotc ${illCount(p) ? 'bad' : needsOf(p).length ? 'warn' : 'good'}"></span>${careWord(p)}${isSleeping(p) ? ' · sleeping' : ''}${needsOf(p).length ? ' · needs ' + needsOf(p).join(', ') : ''}</div>
      ${illCount(p) ? `<div class="cillbar">${ico('sick')}<span>${esc(illList(p).map((k) => ILL[k][0]).join(', '))}</span><button data-tab="shop" data-shopgo="med">Pharmacy</button></div>` : (p.sugarDays || 0) >= 4 ? `<div class="cillbar warn"><span>Sugar streak ${p.sugarDays} of 10 days. Give it less sugar.</span></div>` : ''}
      <div class="cwallet" title="1 bone for every ad or tracker blocked since you adopted the egg, plus gifts, games and quests."><span class="cleft">${ico('bone')}<b>${fmt(bones())}</b> left</span><span>Earned <b>${fmt(earned() + G.extra)}</b></span><span>Spent <b>${fmt(G.spent)}</b></span></div>
      <div class="cline"><span title="Days in a row you looked after your companions. Best: ${G.best}">${ico('flame')}<b>${G.streak}</b> day streak</span><span title="A freeze covers a missed day. You earn one every 7 days, up to 3.">${ico('snow')}<b>${G.freezes}</b> freeze${G.freezes === 1 ? '' : 's'}</span><span title="A revive brings a lost streak back with its ${PENALTY} growth points. ${REVIVES} each month.">${ico('revive')}<b>${revLeft}</b> revives</span></div>
      ${lost ? `<div class="clost"><span>You lost a ${lost.n} day streak (-${PENALTY} growth points).</span>${G.rev.left > 0 ? '<button class="cmain" data-act="revive">Revive</button>' : '<em>No revives left this month</em>'}</div>` : ''}
      <div class="ctreat"><span>Next food crate in <b>${EVERY - (earned() % EVERY)}</b> blocks</span>${track1(((earned() % EVERY) / EVERY) * 100, 'thin')}</div>`;
  }
  const rarLabel = (f) => (f.mix ? 'Dish' : RARITY[f.rar]);
  const tile = (f, label, attrs, count, extra) => `<button class="cfood rar${f.rar}${f.mix ? ' mixed' : ''}" ${attrs} title="${esc(f.name)} · ${rarLabel(f)}">${foodIcon(f)}${count != null ? '<span class="ccount">' + count + '</span>' : ''}${extra || ''}<small>${label}</small></button>`;
  function detailHTML(f, mode) {
    const fx = effectsOf(f), p = cur(), fav = p && f.id === p.fav && p.favSeen, dis = p && f.id === p.dis && p.disSeen;
    const eff = [['Mood', fx.joy], ['Full', fx.full], ['Water', fx.water], ['Energy', fx.energy], ['Health', fx.health], ['Clean', fx.clean], ['Sugar', fx.sugar]].filter((e) => Math.round(e[1]) !== 0)
      .map(([n, v]) => `<span class="${(n === 'Sugar' ? v > 20 : v < 0) ? 'dn' : 'up'}">${n} ${v > 0 ? '+' : ''}${Math.round(v)}</span>`).join('');
    const asleep = !!p && isSleeping(p);
    return `<div class="cdetail dr${f.rar}"><div class="cd1"><div class="cdi">${foodIcon(f)}</div><div><b>${esc(f.name)}</b><small>${rarLabel(f)}${f.mix ? '' : ' · ' + esc(CATS.find((c) => c[0] === f.cat)[1])} · +${f.xp} growth${fav ? ' · favourite' : ''}${dis ? ' · dislikes it' : ''}</small></div></div>
      <div class="ctr">${traitChips(f)}</div><div class="ceff">${eff}</div><p class="ctip">${esc(tipOf(f))}</p>
      ${mode === 'feed' && asleep ? `<p class="cnap">${esc(p.name)} is napping and cannot eat. ${esc(careLeft(p, 'nap').txt)}.</p>` : ''}
      ${mode === 'feed' ? `<div class="cbtns"><button class="cmain" data-do="${asleep ? 'wakefeed' : 'feed'}">${asleep ? 'Wake and feed' : 'Feed'} ${esc(p.name)}</button><button data-do="kit">Use in Kitchen</button></div>` : ''}</div>`;
  }
  const sortIds = (ids) => ids.sort((a, b) => food(b).rar - food(a).rar || food(a).name.localeCompare(food(b).name));
  function feedHTML() {
    const p = cur(), all = sortIds(Object.keys(G.inv).filter((i) => food(i))), best = bestFood(p);
    const hungry = G.pets.filter((q) => q.full < 60 && !isSleeping(q)).length;
    let h = '';
    if (giftReady()) h += `<div class="cgift">${ico('gift')}<div><b>Daily gift is ready</b><small>${2 * G.pets.length} kibble, ${G.pets.length} water and ${giftBones()} bones</small></div><button class="cmain" data-act="gift">Collect</button></div>`;
    if (p.full >= 90) h += `<div class="cfull"><span>${esc(p.name)} is full. ${p.water < 99 ? 'Drinks are still welcome.' : 'Water is full too.'}</span><button data-tab="play">Games, tricks and quests</button></div>`;
    h += `<div class="cfeedbar"><button class="cmain" data-act="feedall"${hungry ? '' : ' disabled'}>${ico('bowl')}Feed all hungry${hungry ? ' (' + hungry + ')' : ''}</button>${best ? `<span>Best now: <b>${esc(food(best).name)}</b></span>` : ''}</div>`;
    if (lately && G.recent.length) h += `<div class="cnew"><span>Found lately</span>${G.recent.slice(0, lately).map((i) => (FOOD[i] ? `<span class="rr rr${FOOD[i].rar}" title="${esc(FOOD[i].name)} · ${RARITY[FOOD[i].rar]}">${foodIcon(FOOD[i])}</span>` : '')).join('')}</div>`;
    if (!all.length) return h + `<p class="cempty">No food yet. Every ${EVERY} blocked ads and trackers bring a crate of food, or buy some in the Shop.</p>`;
    const cats = [['all', 'All'], ...CATS, ['mix', 'Dishes']].filter(([c]) => c === 'all' || all.some((i) => food(i).cat === c));
    if (!cats.some((c) => c[0] === feedCat)) feedCat = 'all';
    const ids = all.filter((i) => feedCat === 'all' || food(i).cat === feedCat);
    if (sel && !G.inv[sel]) sel = '';
    h += `<div class="cchips">${cats.map(([c, n]) => `<button class="cchip${feedCat === c ? ' on' : ''}" data-fcat="${c}">${n}</button>`).join('')}</div>`;
    h += sel ? detailHTML(food(sel), 'feed') : '<div class="chint">Tap a food to see what is in it, then feed it.</div>';
    return h + '<div class="cgrid">' + ids.map((i) => tile(food(i), esc(food(i).name), 'data-pick="' + i + '"' + (i === sel ? ' aria-pressed="true"' : '') + (i === kitchenPop ? ' data-pop' : ''), G.inv[i], i === best ? '<span class="ctag">Best</span>' : '')).join('') + '</div>';
  }
  function kitchenHTML() {
    const ids = sortIds(Object.keys(G.inv).filter((i) => food(i)));
    if (slotA && !G.inv[slotA]) slotA = ''; if (slotB && leftOf(slotB) < 0) slotB = '';
    const A = slotA && food(slotA), B = slotB && food(slotB), ok = A && B && (slotA === slotB ? (G.inv[slotA] || 0) >= 2 : (G.inv[slotA] || 0) >= 1 && (G.inv[slotB] || 0) >= 1);
    const prev = ok ? fusionOf(slotA, slotB) : null, known = prev && G.recipes.includes(fuseKey(slotA, slotB));
    return `<div class="ckit"><div class="cslotrow"><button class="cslotbtn${A ? ' on' : ''}" data-slot="a" title="${A ? 'Tap to take it out' : 'Empty'}">${A ? foodIcon(A) : ico('plus')}</button><div class="cplus">+</div><button class="cslotbtn${B ? ' on' : ''}" data-slot="b" title="${B ? 'Tap to take it out' : 'Empty'}">${B ? foodIcon(B) : ico('plus')}</button>
        <div class="cplus">=</div><div class="cresult${prev ? ' on' : ''}">${prev ? foodIcon(prev) : '<span>?</span>'}</div></div>
        ${prev ? `<div class="cdetail dr${prev.rar}"><b>${esc(prev.name)}</b><small>${known ? 'Known recipe' : prev.named ? 'Secret recipe!' : 'New mix'} · ${RARITY[prev.rar]} · +${prev.xp} growth</small><div class="ctr">${traitChips(prev)}</div></div>` : `<p class="chint">${A ? 'Now pick a second food.' : 'Tap two foods below. Together they make one better dish with the traits of both.'}</p>`}
        <div class="cbtns"><button class="cmain" data-do="fuse"${ok ? '' : ' disabled'}>Cook</button><button data-do="clear"${A || B ? '' : ' disabled'}>Clear</button><span class="cbook">Recipes found ${G.recipes.length} / ${Object.keys(RECIPES).length}</span></div></div>
        <div class="cgrid">${ids.map((i) => { const l = leftOf(i); return tile(food(i), esc(food(i).name), 'data-fz="' + i + '"' + (l <= 0 ? ' disabled' : '') + (i === slotA || i === slotB ? ' aria-pressed="true"' : ''), l); }).join('')}</div>`;
  }
  function activitiesHTML() {
    ensureQuests();
    const open = G.q.list.filter((q) => q.got >= q.goal && !q.claimed).length, left = Math.max(0, DIG_WAIT - (nowFn() - (G.digAt || 0))), gd = G.gd && G.gd.d === dayNum(nowFn()) ? G.gd.n : 0;
    const c = (v, ic, name, desc, badge) => `<button class="ccard" data-pv="${v}">${ico(ic)}<b>${name}</b><small>${desc}</small>${badge ? `<span class="cbadge">${badge}</span>` : ''}</button>`;
    return `<h4 class="csec">Games and fun <em>Game bones today ${gd} / ${gameCap()}</em></h4><div class="ccards">${c('catch', 'target', 'Catch', '20 seconds, catch food')}${c('memory', 'cards', 'Memory', 'Match the pairs')}${c('dig', 'shovel', 'Dig', left ? 'Back in ' + Math.ceil(left / 60000) + ' min' : 'Find buried treasure')}${c('tricks', 'gradcap', 'Tricks', 'Teach and show off')}${c('quests', 'clipboard', 'Quests', 'Daily rewards', open || '')}</div>`;
  }
  function careHTML(p) {
    if (walkPick) return `<h4 class="csec">Where shall we walk?</h4><div class="ccards">${ROUTES.map(([id, name, desc, ic, col]) => `<button class="ccard" data-route="${id}">${ico(ic, col)}<b>${name}</b><small>${desc}</small></button>`).join('')}</div><button class="cback" data-act="walkback">${ico('back')}Not now</button>`;
    const card = (k, ic, name, desc) => { const r = careLeft(p, k); return `<button class="ccard${!r.ready && k !== 'nap' ? ' wait' : ''}" data-care="${k}" data-desc="${esc(desc)}">${ico(ic)}<b>${name}</b><small class="cwait">${esc(r.txt || desc)}</small><div class="ctrack cdbar"><div class="cfill${r.ready ? ' ready' : ''}" style="width:${r.pct.toFixed(1)}%"></div></div></button>`; };
    const n = needsOf(p);
    return `<h4 class="csec">Care <em>bars fill up until you can do it again</em></h4><div class="ccards">${card('bath', 'tub', 'Bath', 'Rub to wash')}${card('brush', 'paw', 'Brush', 'Soft, shiny fur')}${card('play', 'ball', 'Play ball', 'Throw and fetch')}
      ${card('walk', 'leaf', 'Walk', 'Park, beach or forest')}${card('nap', 'moon', isSleeping(p) ? 'Wake up' : 'Nap', isSleeping(p) ? 'Sleeping' : p.energy > NOT_SLEEPY_AT ? 'Not sleepy yet' : '20 min, +50 energy')}${card('pet', 'heart', 'Pet', 'A little love')}</div>
      <p class="chint">${n.length ? esc(p.name) + ' needs ' + n.join(', ') + '.' : esc(p.name) + ' is happy right now.'} Care takes real time, like a real pet.</p>`;
  }  function playViewHTML() {
    const back = `<button class="cback" data-pv="hub">${ico('back')}Back</button>`, p = cur();
    if (playView === 'catch') return back + '<div class="cgh"><span>Score <b id="cgs">0</b></span><span>Time <b id="cgt">20</b></span></div><div class="cgarena"></div><p class="chint">Move the mouse over the box, or use the arrow keys. Stars are worth 3. Avoid rocks, bombs and socks.</p>';
    if (playView === 'memory') return back + '<div class="cgh"><span>Moves <b id="cgm">0</b></span><span>Match all 6 pairs</span></div><div class="cmemgrid"></div>';
    if (playView === 'dig') return back + '<div class="cgh"><span>Digs left <b id="cgd">3</b></span><span>Tap a mound</span></div><div class="cmemgrid dig"></div>';
    if (playView === 'tricks') {
      const st = stageOfPet(p); p.tricks = p.tricks || {};
      return back + `<div class="ctricks">${TRICKS.map(([id, name, req, , ic]) => { const n = p.tricks[id] || 0, lock = st < req; return `<div class="ctrick${lock ? ' lock' : ''}">${ico(ic)}<div><b>${name}</b><small>${lock ? 'Learns at form ' + (req + 1) : n >= 5 ? 'Mastered' : 'Practice ' + n + ' of 5'}</small>${!lock && n < 5 ? `<div class="cpips">${[1, 2, 3, 4, 5].map((x) => `<span class="${n >= x ? 'on' : ''}"></span>`).join('')}</div>` : ''}</div>${lock ? '' : `<button class="${n >= 5 ? 'cmain' : ''}" data-trick="${id}">${n >= 5 ? 'Perform' : 'Practice'}</button>`}</div>`; }).join('')}</div><p class="chint">New tricks come as ${esc(p.name)} grows. Practising uses a little energy. Learning a trick gives 10 bones.</p>`;
    }
    ensureQuests();
    return back + `<div class="cquests">${G.q.list.map((q, i) => { const done = q.got >= q.goal; return `<div class="cquest${q.claimed ? ' claimed' : ''}"><div><b>${esc(questText(q))}</b><small>${q.got} of ${q.goal} · reward ${bonesTag(rewOf(q))}</small>${track1((q.got / q.goal) * 100)}</div>${q.claimed ? ico('check') : done ? `<button class="cmain" data-claim="${i}">Claim</button>` : ''}</div>`; }).join('')}</div><p class="chint">New quests every day. Finish all three for a ${bonusOf()} bone bonus.${G.q.bonus ? ' Bonus claimed!' : ''} Rewards grow with each companion you have.</p>`;
  }
  function medHTML() {
    const p = cur(), ills = illList(p), sg = p.sugarDays || 0;
    const status = ills.length ? ills.map((k) => `<div class="cillrow"><div><b>${ILL[k][0]}</b><small>${esc(ILL[k][2])}</small></div><span>${p.ill[k].got} / ${p.ill[k].need} doses</span></div>`).join('') : `<div class="cwell">${ico('check')}${esc(p.name)} is healthy.</div>`;
    const sugar = sg >= 2 ? `<div class="csugar"><span>Sugar streak</span>${track1(sg * 10)}<em>${sg} / 10 days</em></div>` : '';
    const rows = MEDS.map((M) => {
      const own = G.med[M[0]] || 0, can = M[3].includes('*') ? ills.length > 0 : M[0] === 'immune' ? true : M[3].some((k) => ills.includes(k));
      return `<div class="cmedrow${can ? ' fit' : ''}">${medSVG(M[4], M[5])}<div class="cmi"><b>${M[1]}</b><small>${curesText(M)}</small></div><span class="cown">${own ? 'x' + own : ''}</span><button data-medbuy="${M[0]}"${bones() < M[2] ? ' disabled' : ''}>${bonesTag(M[2])}</button><button class="${can && own ? 'cmain' : ''}" data-give="${M[0]}"${own && can ? '' : ' disabled'}>Give</button></div>`;
    }).join('');
    return `<h4 class="csec">Check-up</h4><div class="cill">${status}${sugar}</div><div class="csep"></div><h4 class="csec">Medicine${ills.length ? ' <em>highlighted ones help now</em>' : ''}</h4><div class="cmeds">${rows}</div><p class="chint">Keep sugar low and ${esc(p.name)} stays well. Sugar every day for 10 days gives diabetes.</p>`;
  }
  function shopHTML() {
    const seg = `<div class="cseg"><button class="${shopMode === 'food' ? 'on' : ''}" data-shop="food">Food</button><span></span><button class="${shopMode === 'med' ? 'on' : ''}" data-shop="med">Pharmacy</button></div>`;
    if (shopMode === 'med') return seg + medHTML();
    const chips = [['all', 'All'], ...CATS].map(([c, n]) => `<button class="cchip${shopCat === c ? ' on' : ''}" data-cat="${c}">${n}</button>`).join('');
    const items = LIST.filter((l) => shopCat === 'all' || l[2] === shopCat).map((l) => FOOD[l[0]]).sort((a, b) => a.price - b.price);
    return seg + `<div class="cchips">${chips}</div><p class="chint">Tap a food to choose how many. 5 or more of one food are 10% off.</p><div class="cgrid">` + items.map((f) => tile(f, `<span class="cfn">${esc(f.name)}</span>${bonesTag(f.price)}`, 'data-buy="' + f.id + '"' + (bones() < f.price ? ' disabled' : ''), G.inv[f.id] ? G.inv[f.id] : null, f.staple ? '<span class="ctag">Daily</span>' : '')).join('') + '</div>';
  }
  const costFor = (price, n) => (n >= 5 ? Math.round(price * n * 0.9) : price * n);
  /* The most you can buy: what your bones pay for and what fits in the bag. */
  function maxBuy(price, owned) { let n = 0; const room = ITEM_CAP - owned; while (n < room && costFor(price, n + 1) <= bones()) n++; return n; }
  let ask = null;
  function askBuy(kind, id, sk) {
    if (kind === 'food') { const f = FOOD[id]; if (!f) return; const max = maxBuy(f.price, G.inv[id] || 0); if (max < 1) { note = (G.inv[id] || 0) >= ITEM_CAP ? 'Your bag is full of ' + f.name.toLowerCase() + '.' : 'Not enough bones for ' + f.name.toLowerCase() + '.'; return updBody(); } ask = { kind, id, n: 1, max, price: f.price }; }
    else if (kind === 'med') { const M = MEDS.find((m) => m[0] === id); if (!M) return; const max = maxBuy(M[2], G.med[id] || 0); if (max < 1) { note = 'Not enough bones for ' + M[1].toLowerCase() + '.'; return updBody(); } ask = { kind, id, n: 1, max, price: M[2] }; }
    else { const price = priceOf(sk, id); if (bones() < price) { note = 'You need ' + price + ' bones for that.'; return updBody(); } ask = { kind, id, sk, n: 1, max: 1, price }; }
    sound('equip'); drawAsk();
  }
  function askTotalHTML() {
    const a = ask, cost = costFor(a.price, a.n);
    return `Total ${bonesTag(cost)}${a.n >= 5 ? ' <em>10% off</em>' : ''}<br><span>You have ${bonesTag(bones())}, after this ${bonesTag(bones() - cost)}</span>`;
  }
  function askHTML() {
    const a = ask; if (!a) return '';
    if (a.kind === 'style') {
      const o = OPTS[a.sk].find((x) => x[0] === a.id), p = cur(), st = Math.max(1, stageOfPet(p));
      const prev = pet({ sp: p.sp, stage: st, eyes: 'happy', mouth: 'smile', look: Object.assign({}, p.look, { [a.sk]: a.id }), view: viewFor(p.sp, st, 'face') });
      return `<div class="cconfirm" role="dialog" aria-label="Confirm"><div class="ccbox"><div class="ccpic round">${prev}</div><h3>Buy ${esc(o[1])}?</h3><p>It costs ${bonesTag(a.price)}. You have ${bonesTag(bones())}. Once bought, every companion can wear it.</p><div class="cbtns"><button class="cmain" data-ok="1">Buy and wear</button><button data-no="1">Cancel</button></div></div></div>`;
    }
    const isF = a.kind === 'food', name = isF ? FOOD[a.id].name : MEDS.find((m) => m[0] === a.id)[1], pic = isF ? foodIcon(FOOD[a.id]) : (() => { const M = MEDS.find((m) => m[0] === a.id); return medSVG(M[4], M[5]); })();
    const owned = isF ? G.inv[a.id] || 0 : G.med[a.id] || 0;
    return `<div class="cconfirm" role="dialog" aria-label="Confirm"><div class="ccbox"><div class="ccpic">${pic}</div><h3>Buy ${esc(name)}</h3><p>${bonesTag(a.price)} each · you have ${owned}</p>
      <div class="ccqty"><button data-qty="-1" aria-label="One less">-</button><input id="cqty" type="number" inputmode="numeric" min="1" max="${a.max}" value="${a.n}" aria-label="How many"><button data-qty="1" aria-label="One more">+</button><button class="ccmax" data-qty="max">Max ${a.max}</button></div>
      <p class="cctot">${askTotalHTML()}</p><p class="cccap"></p>
      <div class="cbtns"><button class="cmain" data-ok="1">Buy ${a.n}</button><button data-no="1">Cancel</button></div></div></div>`;
  }
  function drawAsk() { if (!panel) return; const old = panel.querySelector('.cconfirm'); if (old) old.remove(); if (ask) { panel.querySelector('.cwrap').insertAdjacentHTML('beforeend', askHTML()); const i = panel.querySelector('#cqty'); if (i) { i.focus(); i.select(); } } }
  /* Any amount typed is clamped to what you can afford and carry. */
  function setQty(n, typed) {
    if (!ask || !panel) return;
    const raw = Math.floor(+n || 0), v = clamp(raw || 1, 1, ask.max); ask.n = v;
    const i = panel.querySelector('#cqty'); if (i && (+i.value !== v || !typed)) i.value = v;
    const cap = panel.querySelector('.cccap'); if (cap) cap.textContent = raw > ask.max ? 'You can buy at most ' + ask.max + ' right now, so it was set to ' + ask.max + '.' : '';
    const t = panel.querySelector('.cctot'); if (t) t.innerHTML = askTotalHTML();
    const ok = panel.querySelector('[data-ok]'); if (ok) ok.textContent = 'Buy ' + v;
  }
  function confirmAsk() {
    const a = ask; if (!a) return; ask = null; drawAsk();
    if (a.kind === 'style') return equip(a.sk, a.id);
    const n = clamp(a.n, 1, a.max), cost = costFor(a.price, n);
    if (cost > bones()) { note = 'Not enough bones.'; return updAll(); }
    G.spent += cost;
    if (a.kind === 'food') { addFood(a.id, n); note = 'Bought ' + n + ' x ' + FOOD[a.id].name + ' for ' + cost + ' bones.'; }
    else { G.med[a.id] = (G.med[a.id] || 0) + n; note = 'Bought ' + n + ' x ' + MEDS.find((m) => m[0] === a.id)[1] + ' for ' + cost + ' bones.'; }
    sound('buy'); touchStreak(); save(); updAll();
  }  function styleHTML(p) {
    const kinds = [['fur', 'Fur'], ['eye', 'Eyes'], ['head', 'Head'], ['neck', 'Neck'], ['eyes', 'Glasses'], ['aura', 'Aura']];
    const st = Math.max(1, stageOfPet(p));
    const swatch = (o) => {
      const id = o[0], price = priceOf(styleKind, id), owned = price === 0 || (G.own[styleKind] || []).includes(id), on = p.look[styleKind] === id;
      let inner;
      if (styleKind === 'fur') inner = o[2] ? `<span class="sw" style="background:linear-gradient(135deg,${o[2]} 55%,${o[3]} 55%)"></span>` : '<span class="sw nat"></span>';
      else if (styleKind === 'eye') inner = `<span class="sw" style="background:${o[2]}"></span>`;
      else inner = `<span class="swp">${pet({ sp: p.sp, stage: st, eyes: 'open', mouth: 'smile', look: Object.assign({}, p.look, { [styleKind]: id }), view: viewFor(p.sp, st, 'face') })}</span>`;
      return `<button class="cstyle${on ? ' on' : ''}" data-style="${id}" title="${esc(o[1])}">${inner}<small>${esc(o[1])}</small><span class="cprice">${on ? 'Wearing' : owned ? 'Owned' : bonesTag(price)}</span></button>`;
    };
    return `<div class="cchips">${kinds.map(([k, n]) => `<button class="cchip${styleKind === k ? ' on' : ''}" data-sk="${k}">${n}</button>`).join('')}</div><div class="cgrid st">${OPTS[styleKind].map(swatch).join('')}</div>
      <p class="chint">Tap to try it on. Things you buy are yours for good, for every companion.</p>`;
  }
  function petsHTML() {
    return `<div class="cpets">${SPECIES.map((S) => {
      const own = G.pets.findIndex((q) => q.sp === S.id), q = G.pets[own], can = bones() >= S.price, st = own >= 0 ? stageOfPet(q) : 6;
      const view = pet({ sp: S.id, stage: st, eyes: 'open', mouth: 'smile', view: viewFor(S.id, st), look: own >= 0 ? q.look : {} });
      const n = own >= 0 ? needsOf(q) : [];
      return `<div class="cpcard${own === G.active ? ' on' : ''}${own < 0 ? ' new' : ''}" style="--t:${TINT[S.id]}"><div class="cpv">${view}</div><div class="cpi"><b>${own >= 0 ? esc(q.name) : S.noun}</b><small>${own >= 0 ? esc(stageName(S.id, st)) + ' · ' + ageText(q) + (n.length ? ' · needs ' + n[0] : '') : esc(S.blurb)}</small></div>
        ${own >= 0 ? (own === G.active ? '<em>With you</em>' : `<button data-switch="${own}">Switch</button>`) : S.price === 0 ? '' : `<button class="cmain" data-adopt="${S.id}"${can ? '' : ' disabled'}>Adopt ${bonesTag(S.price)}</button>`}</div>`;
    }).join('')}</div><p class="chint">You can have all five. Each grows on its own. Companions you are not with get hungry four times slower. The daily gift, game limit and quest rewards grow with each one.</p>`;
  }
  function formsHTML() {
    const p = cur(), st = stageOfPet(p);
    const banner = prevStage != null ? `<div class="cdetail"><b>Showing: ${esc(stageName(p.sp, prevStage))}</b><small>Form ${prevStage + 1} of 32</small><div class="cbtns"><button class="cmain" data-form="now">Back to now</button></div></div>` : '<p class="chint">Tap a form you have grown into to see it on the stage. The rest are a surprise.</p>';
    return banner + `<div class="cgrid forms">${Array.from({ length: 32 }, (_, i) => `<button class="cform${i === st ? ' now' : ''}${i > st ? ' lock' : ''}${prevStage === i ? ' pv' : ''}" ${i > st ? 'disabled' : `data-form="${i}"`} title="${i > st ? 'Not grown yet' : esc(stageName(p.sp, i))}">${pet({ sp: p.sp, stage: i, eyes: 'open', mouth: 'smile', look: p.look, view: viewFor(p.sp, i) })}<small>${i > st ? 'Form ' + (i + 1) : esc(stageName(p.sp, i))}</small></button>`).join('')}</div>`;
  }
  function diaryHTML(p) {
    const tried = Object.keys(G.tried).filter((k) => FOOD[k]).length, mastered = Object.values(p.tricks || {}).filter((n) => n >= 5).length, sg = p.sugarDays || 0;
    const dtile = (v, l) => `<div class="cdt"><b>${v}</b><small>${l}</small></div>`, like = (id, seen) => (seen ? `<span class="clike">${foodIcon(FOOD[id])}${esc(FOOD[id].name)}</span>` : 'Not found yet');
    return `<div class="cdiary">
      <div class="cdtiles">${dtile(tried + '/' + LIST.length, 'Foods tried')}${dtile(G.fedTotal, 'Meals fed')}${dtile(fmt(earned()), 'Blocks')}${dtile(G.best + ' d', 'Best streak')}${dtile(p.petted, 'Pets given')}${dtile(G.recipes.length + '/' + Object.keys(RECIPES).length, 'Recipes')}${dtile(mastered + '/' + TRICKS.length, 'Tricks')}${dtile(G.cured || 0, 'Cured')}</div>
      <h4 class="csec">Taste</h4><div class="ctaste"><div><small>Favourite</small><b>${like(p.fav, p.favSeen)}</b></div><div><small>Dislikes</small><b>${like(p.dis, p.disSeen)}</b></div></div>
      <h4 class="csec">Health record</h4><div class="chealth"><div class="csugar"><span>Sugar streak</span>${track1(sg * 10)}<em>${sg} / 10 days</em></div><small>${esc(p.name)} has been sick ${p.sickN || 0} time${(p.sickN || 0) === 1 ? '' : 's'}. ${illCount(p) ? 'Now: ' + esc(illList(p).map((k) => ILL[k][0]).join(', ')) + '.' : 'Healthy now.'}</small></div>
      <h4 class="csec">Reactions <em>${G.seen.length} / ${REACT_NAMES.length}</em></h4><div class="cdots">${REACT_NAMES.map((r) => `<span class="${G.seen.includes(r) ? 'on' : ''}" title="${G.seen.includes(r) ? r : 'Not found yet'}">${G.seen.includes(r) ? ico(REACT[r].fx[0], REACT[r].fx[1]) : ''}</span>`).join('')}</div>
      <h4 class="csec">Foods tried <em>${tried} / ${LIST.length}</em></h4><div class="cdots">${LIST.map((l) => `<span class="${G.tried[l[0]] ? 'on' : ''}" title="${G.tried[l[0]] ? esc(l[1]) + ' x' + G.tried[l[0]] : 'Not tried yet'}">${G.tried[l[0]] ? foodIcon(FOOD[l[0]]) : ''}</span>`).join('')}</div>
    </div>`;
  }
  function bodyHTML() {
    const p = cur();
    if (tab === 'feed') return feedHTML();
    if (tab === 'kitchen') return kitchenHTML();
    if (tab === 'play') return playView !== 'hub' ? playViewHTML() : activitiesHTML() + careHTML(p);
    if (tab === 'shop') return shopHTML();
    if (tab === 'style') return styleHTML(p);
    if (tab === 'pets') return petsHTML();
    if (tab === 'forms') return formsHTML();
    return diaryHTML(p);
  }
  const HELP = [
    ['Food', 'Every ' + EVERY + ' ads and trackers Thoren blocks, you find a crate with 1 to 3 foods. Every 5th crate has something better.'],
    ['Bones', 'You get 1 bone for every block. Spend them on food, medicine, looks and new companions. The daily gift, games and quests give more.'],
    ['Growing', 'Food and care give growth points. There is a daily limit, so the final form takes about a year.'],
    ['Needs', 'Fullness, water, energy, cleanliness, mood and health drop slowly. Feed and Play look after them. "Feed all hungry" does everyone at once.'],
    ['Streak', 'Come back every day. A missed day costs 30 growth points; you get 5 revives a month to undo it.'],
    ['Health', 'Too much sugar, dirt or tiredness can make a companion ill. Buy medicine in Shop, then Pharmacy.'],
    ['Kitchen', 'Cook two foods into one better dish. There are ' + Object.keys(RECIPES).length + ' recipes to find.'],
    ['Companions', 'Adopt up to four more in Pets. Each one grows on its own.'],
  ];
  const helpHTML = () => `<div class="chelpbox" role="dialog" aria-label="How it works"><h3>How it works</h3>${HELP.map(([t, d]) => `<div class="chrow"><b>${t}</b><span>${esc(d)}</span></div>`).join('')}<button class="cmain" data-act="helpdone">Got it</button></div>`;
  function adoptHTML() {
    return `<div class="cadopt"><div class="cstage">${sceneSVG(new Date(nowFn()).getHours(), false)}<div class="cslot wob">${pet({ stage: 0 })}</div></div><h3>A wolf egg is waiting</h3>
      <p>Every ${EVERY} ads and trackers Thoren blocks, it finds a crate of food. Feed the egg and it hatches, then grows slowly over about a year. You can adopt up to five companions.</p>
      <div class="cadrow"><input id="cname" maxlength="16" value="Cub" spellcheck="false" aria-label="Name"><button class="cmain" id="cadopt">Adopt the egg</button></div></div>`;
  }
  function build() {
    panel = document.createElement('div');
    panel.id = 'cpanel'; panel.className = 'cpanel';
    panel.innerHTML = `<div class="chead"><button class="chelpbtn" aria-label="How it works" title="How it works">${ico('help')}</button><span class="chtitle">Companions</span><span class="chbones"></span><button class="cx" aria-label="Close" title="Close">${ico('close')}</button></div><div class="cwrap"></div>`;
    document.body.appendChild(panel);
    renderPanel();
    requestAnimationFrame(() => panel && panel.classList.add('on'));
    panel.addEventListener('click', onClick);
    panel.addEventListener('input', (e) => { if (e.target.id === 'cqty') setQty(e.target.value, true); });
    panel.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.id === 'cqty') { setQty(e.target.value); return confirmAsk(); } if (e.key === 'Enter' && e.target.id === 'cname') adopt(); if (e.key === 'Enter' && e.target.id === 'crename') rename(); if (e.key === 'Enter' && e.target.id === 'cnewname') adoptNew(); });
  }
  const TABS = [['feed', 'Feed'], ['kitchen', 'Kitchen'], ['play', 'Play'], ['shop', 'Shop'], ['style', 'Style'], ['pets', 'Pets'], ['forms', 'Forms'], ['diary', 'Diary']];
  function renderTabs() { if (!panel) return; for (const b of panel.querySelectorAll('.ctabs button')) b.classList.toggle('on', b.dataset.tab === tab); }
  function renderStage() {
    if (!panel || !cur()) return;
    const slot = panel.querySelector('.cslot'); if (!slot) return;
    slot.innerHTML = pet(looksOf(cur(), 'open', 'smile'));
    slot.className = 'cslot' + (isSleeping(cur()) ? ' p-asleep' : '');
    const sc = panel.querySelector('.cstage .cscene'); if (sc) sc.outerHTML = sceneSVG(new Date(nowFn()).getHours(), isSleeping(cur()));
  }
  function rosterHTML() {
    return SPECIES.map((S) => {
      const i = G.pets.findIndex((q) => q.sp === S.id), q = G.pets[i];
      if (i >= 0) { const st = Math.max(1, stageOfPet(q)), n = needsOf(q).length; return `<button class="cr${i === G.active ? ' on' : ''}" data-switch="${i}" title="${esc(q.name)}${n ? ' needs ' + needsOf(q).join(', ') : ''}" style="--t:${TINT[S.id]}">${stageOfPet(q) === 0 ? pet({ sp: S.id, stage: 0, view: '28 40 104 110' }) : pet({ sp: S.id, stage: st, eyes: illCount(q) ? 'squint' : 'open', mouth: 'smile', look: q.look, view: viewFor(S.id, st, 'face') })}${n ? '<span class="cneed"></span>' : ''}</button>`; }
      return `<button class="cr new" data-tab="pets" title="${S.noun}: adopt for ${S.price} bones" style="--t:${TINT[S.id]}">${pet({ sp: S.id, stage: 6, eyes: 'open', mouth: 'smile', view: viewFor(S.id, 6, 'face') })}</button>`;
    }).join('');
  }
  function renderPanel() {
    if (!panel) return;
    const wrap = panel.querySelector('.cwrap');
    if (!G) { wrap.innerHTML = adoptHTML(); return; }
    tickAll();
    wrap.innerHTML = `<div class="cstage">${sceneSVG(new Date(nowFn()).getHours(), isSleeping(cur()))}<div class="cbubble"></div><div class="cslot"></div><div class="cfx"></div></div><div class="croster">${rosterHTML()}</div><div class="ctop"></div>
      <nav class="ctabs">${TABS.map(([k, n]) => `<button data-tab="${k}"${tab === k ? ' class="on"' : ''}>${n}</button>`).join('')}</nav>
      <div class="cbody"></div><div class="cnote" role="status"></div>
      <div class="cfoot"><button data-act="rename">Rename</button><button data-act="sound">${G.mute ? 'Sound: off' : 'Sound: on'}</button><button data-act="sites">${onSites ? 'On websites: on' : 'On websites: off'}</button><button data-act="help">How it works</button><button data-act="hide">Hide companion</button></div>${helpOpen ? helpHTML() : ''}`;
    updAll(); idleLook();
    renderStage();
    panel.querySelector('.cslot').onclick = stroke;
    if (G.news.length) { say(G.news.shift()); save(); } else chatter();
  }
  function updTop() { if (panel && G) { const h = panel.querySelector('.chtitle'); if (h) h.textContent = cur().name + ' the ' + SPEC[cur().sp].noun; const hb = panel.querySelector('.chbones'); if (hb) hb.innerHTML = bonesTag(bones()); const t = panel.querySelector('.ctop'); if (t) t.innerHTML = topHTML(); const r = panel.querySelector('.croster'); if (r) r.innerHTML = rosterHTML(); } updChip(); }
  function updBody() { if (panel && G) { const b = panel.querySelector('.cbody'); if (b) b.innerHTML = bodyHTML(); const n = panel.querySelector('.cnote'); if (n) n.textContent = note; kitchenPop = ''; } }
  function updAll() { updTop(); updBody(); }
  function toggleHelp(open) {
    helpOpen = open; if (!panel) return;
    const old = panel.querySelector('.chelpbox'); if (old) old.remove();
    if (open && G) { panel.querySelector('.cwrap').insertAdjacentHTML('beforeend', helpHTML()); }
    if (!open && G && !G.help) { G.help = true; save(); }
  }
  function onClick(e) {
    const t = e.target.closest('button'); if (!t) return;
    if (t.classList.contains('cx')) return closePanel();
    if (t.classList.contains('chelpbtn')) return toggleHelp(!helpOpen);
    if (t.id === 'cadopt') return adopt();
    const d = t.dataset;
    if (d.pick) { sel = sel === d.pick ? '' : d.pick; return updBody(); }
    if (d.fcat) { feedCat = d.fcat; return updBody(); }
    if (d.do === 'feed') return feed(sel);
    // Waking redraws the panel, so the food chosen is kept by hand.
    if (d.do === 'wakefeed') { const id = sel; care('nap'); sel = id; return feed(id); }
    if (d.do === 'kit') { tab = 'kitchen'; slotA = slotB = ''; placeSlot(sel); renderTabs(); return updBody(); }
    if (d.do === 'fuse') return fuse();
    if (d.do === 'clear') { slotA = slotB = ''; note = ''; return updBody(); }
    if (d.slot) { if (d.slot === 'a') { slotA = slotB; slotB = ''; } else slotB = ''; note = ''; return updBody(); }
    if (d.fz) { placeSlot(d.fz); return updBody(); }
    if (d.shop) { shopMode = d.shop; return updBody(); }
    if (d.ok) return confirmAsk();
    if (d.no) { ask = null; return drawAsk(); }
    if (d.qty) return setQty(d.qty === 'max' ? ask.max : (ask ? ask.n : 1) + +d.qty);
    if (d.route) return doWalk(d.route);
    if (d.act === 'walkback') { walkPick = false; note = ''; return updBody(); }
    if (d.medbuy) return askBuy('med', d.medbuy);
    if (d.give) return giveMed(d.give);
    if (d.pv) return setView(d.pv);
    if (d.m !== undefined) return memFlip(+d.m);
    if (d.dig !== undefined) return digAt(+d.dig);
    if (d.claim !== undefined) return claim(+d.claim);
    if (d.trick) return trick(d.trick);
    if (d.form) { prevStage = d.form === 'now' || +d.form === stageOfPet(cur()) ? null : +d.form; renderStage(); if (prevStage != null) say('This was ' + stageName(cur().sp, prevStage) + '.'); return updBody(); }
    if (d.buy) return askBuy('food', d.buy);
    if (d.cat) { shopCat = d.cat; return updBody(); }
    if (d.care) return care(d.care);
    if (d.sk) { styleKind = d.sk; return updBody(); }
    if (d.style !== undefined) { const pr = priceOf(styleKind, d.style); return pr > 0 && !(G.own[styleKind] || []).includes(d.style) ? askBuy('style', d.style, styleKind) : equip(styleKind, d.style); }
    if (d.switch !== undefined) return switchTo(+d.switch);
    if (d.adopt) return askName(d.adopt);
    if (d.shopgo) shopMode = d.shopgo;
    if (d.tab) { stopGame(); playView = 'hub'; walkPick = false; if (prevStage != null && d.tab !== 'forms') { prevStage = null; renderStage(); } tab = d.tab; note = ''; renderTabs(); return updBody(); }
    if (d.act === 'gift') return claimGift();
    if (d.act === 'feedall') return feedAll();
    if (d.act === 'help') return toggleHelp(true);
    if (d.act === 'sites') { onSites = !onSites; send({ cmd: 'nt-set', key: 'companion_overlay', value: onSites }); t.textContent = onSites ? 'On websites: on' : 'On websites: off'; sound('equip'); say(onSites ? 'I will come along on other websites now! Right-click me there for options.' : 'OK, I will stay here on the new tab page.'); return; }
    if (d.act === 'helpdone') return toggleHelp(false);
    if (d.act === 'revive') { if (revive()) { sound('revive'); save(); updAll(); say('We got our streak back!'); } return; }
    if (d.act === 'sound') { G.mute = !G.mute; t.textContent = G.mute ? 'Sound: off' : 'Sound: on'; save(); if (!G.mute) sound('pet'); return; }
    if (d.act === 'hide') { send({ cmd: 'nt-set', key: 'newtab_companion', value: false }); closePanel(); return setTimeout(() => window.__refresh && __refresh(), 300); }
    if (d.act === 'rename') {
      const n = panel.querySelector('.cname b'); if (!n) return;
      n.outerHTML = `<input id="crename" maxlength="16" value="${esc(cur().name)}" spellcheck="false" aria-label="New name">`;
      const i = panel.querySelector('#crename'); i.focus(); i.select(); i.onblur = rename;
    }
  }
  function askName(sp) {
    const S = SPEC[sp], b = panel.querySelector('.cbody');
    b.innerHTML = `<div class="cadopt small"><div class="cpv big" style="--t:${TINT[sp]}">${pet({ sp, stage: 0, view: '28 40 104 110' })}</div><h3>Adopt a ${S.noun} egg</h3><p>${esc(S.blurb)} It costs ${bonesTag(S.price)} and comes with 3 kibble.</p><div class="cadrow"><input id="cnewname" maxlength="16" value="${S.young}" spellcheck="false" aria-label="Name" data-sp="${sp}"><button class="cmain" id="cnewbtn">Adopt</button></div></div>`;
    b.querySelector('#cnewbtn').onclick = adoptNew;
    b.querySelector('#cnewname').focus();
  }
  function adoptNew() {
    const i = panel.querySelector('#cnewname'); if (!i) return;
    if (adoptPet(i.dataset.sp, i.value)) { tab = 'feed'; sel = ''; renderPanel(); updChip(); show('adopt'); } else { note = 'Not enough bones yet.'; tab = 'pets'; renderTabs(); updBody(); }
  }
  function rename() {
    const i = panel && panel.querySelector('#crename'); if (!i || !G) return;
    cur().name = i.value.trim().slice(0, 16) || cur().name; i.onblur = null; save(); updTop();
  }
  function adopt() {
    const i = panel.querySelector('#cname');
    G = fresh(i ? i.value : 'Cub'); earn(); helpOpen = true; save(); renderPanel(); updChip();
    show('hatch', 'Thank you! Feed me and I will hatch.'); sound('adopt');
  }
  /* The companion is never still: it blinks, looks around, wags, sniffs, stretches, hops and now and then wanders. */
  function idleLook() {
    clearInterval(idleT);
    idleT = setInterval(() => {
      if (!panel || !G) return clearInterval(idleT);
      tick2++;
      const slot = panel.querySelector('.cslot'), p = cur(), svg = slot && slot.querySelector('svg');
      if (svg && !busy && p && !isSleeping(p)) {
        if (tick2 % 3 === 0) { const c = pick(['p-lookl', 'p-lookr', 'p-bounce', 'p-sniff', 'p-stretch', 'p-tilt', 'p-wagfast']); svg.classList.add(c); setTimeout(() => svg && svg.classList.remove(c), 1400); }
        if (tick2 % 11 === 0 && stageOfPet(p) > 0) { slot.classList.add('p-stroll'); setTimeout(() => slot && slot.classList.remove('p-stroll'), 4200); }
      }
      if (tick2 % 8 === 0 && !helpOpen) chatter();
      updCareBars();
      if (tick2 % 6 === 0 && slot) { tickAll(); updTop(); if (isSleeping(p) !== slot.classList.contains('p-asleep')) renderStage(); }
    }, 1500);
  }
  function openPanel() {
    if (panel) return closePanel();
    loadState().then(() => {
      if (G) { earn(); celebrate(); ensureRevives(); lately = Math.min(G.unseen, 12); G.unseen = 0; helpOpen = !G.help; save(); }
      build();
      if (G && G.news.length === 0 && isBirthdayOf(cur())) show('birthday');
      updChip();
    });
  }
  function closePanel() {
    if (!panel) return;
    clearInterval(idleT); clearTimeout(busy); busy = 0;
    stopGame(); prevStage = null; playView = 'hub'; helpOpen = false; ask = null; walkPick = false; if (scrub) { scrub.off && scrub.off(); clearTimeout(scrub.timer); scrub = null; }
    const p = panel; panel = null; p.classList.remove('on'); setTimeout(() => p.remove(), 180);
    lately = 0;
  }
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && panel) { if (ask) { ask = null; drawAsk(); } else if (helpOpen) toggleHelp(false); else closePanel(); } });
  document.addEventListener('pointerdown', (e) => { if (panel && !panel.contains(e.target) && !(chip && chip.contains(e.target))) closePanel(); }, true);

  /* ================================================================ the corner button */
  function updChip() {
    if (!chip) return;
    const got = G ? earned() % EVERY : 0, p = cur(), st = p ? stageOfPet(p) : 0, need = G && G.pets.some((q) => needsOf(q).length);
    chip.style.setProperty('--p', G ? (got / EVERY) * 100 : 0);
    chip.innerHTML = '<span class="cchipin">' + (p ? pet({ sp: p.sp, stage: st, eyes: illCount(p) ? 'squint' : 'open', mouth: 'smile', hat: isBirthdayOf(p), grey: ageDaysOf(p) >= 365, look: p.look, view: st === 0 ? '28 40 104 110' : viewFor(p.sp, st, 'face') }) : pet({ stage: 0, view: '28 40 104 110' })) + '</span>'
      + (G && G.unseen > 0 && !panel ? `<span class="cbadge">${G.unseen > 9 ? '9+' : G.unseen}</span>` : need && !panel ? '<span class="cneed"></span>' : '');
    chip.title = p ? `${p.name}, your companion` + (G.unseen > 0 ? ` (${G.unseen} new treat${G.unseen === 1 ? '' : 's'})` : need ? ' (someone needs care)' : '') : 'A wolf egg is waiting for you';
    chip.setAttribute('aria-label', chip.title);
  }
  let off = null;
  function ensureChip() {
    if (chip) return;
    chip = document.createElement('button');
    chip.id = 'cchip'; chip.type = 'button'; chip.className = 'cchipbtn';
    chip.onclick = openPanel;
    document.body.appendChild(chip);
    // Point at it and a small cross appears: one click turns the companion off, everywhere.
    off = document.createElement('button');
    off.id = 'cchipx'; off.type = 'button'; off.title = 'Turn the companion off'; off.setAttribute('aria-label', 'Turn the companion off'); off.textContent = '\u00d7';
    off.onclick = () => { send({ cmd: 'nt-set', key: 'newtab_companion', value: false }); removeChip(); setTimeout(() => window.__refresh && __refresh(), 300); };
    document.body.appendChild(off);
  }
  function removeChip() { if (off) { off.remove(); off = null; } if (chip) { chip.remove(); chip = null; } if (panel) { panel.remove(); panel = null; clearInterval(idleT); } }

  /* The page calls this after every state read. */
  async function sync(S) {
    const cfg = (S && S.settings) || {};
    enabled = cfg.newtab_companion !== false && !(S && S.kid) && !document.body.classList.contains('private');
    onSites = cfg.companion_overlay === true;
    allTime = (S && S.shields && (S.shields.allTime || S.shields.total)) || 0;
    if (!enabled) { removeChip(); return; }
    // Read again when nothing here is waiting: the card on a website may have fed or bathed it.
    if (!loaded || (!panel && !dirty)) await loadState();
    ensureChip();
    if (G && earn()) save();
    if (G) { const was = JSON.stringify([G.pets.map((p) => [p.months, p.years]), G.news.length]); celebrate(); if (was !== JSON.stringify([G.pets.map((p) => [p.months, p.years]), G.news.length])) save(); tickAll(); }
    updChip();
    if (panel && G) updTop();
  }
  const refreshView = () => { if (loaded && !dirty) loadState().then(() => { updChip(); if (panel && G && playView === 'hub') { const y = panel.querySelector('.cwrap').scrollTop; renderPanel(); panel.querySelector('.cwrap').scrollTop = y; } }); };
  addEventListener('focus', refreshView);
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') refreshView(); });
  /* What the card on a website shows: its needs, what there is to give it, and what is wrong. */
  const medFor = (p) => MEDS.find((M) => G.med[M[0]] > 0 && (M[3].includes('*') ? illCount(p) > 0 : M[3].some((k) => illList(p).includes(k))));
  function snapshot() {
    const p = cur(), st = stageOfPet(p), give = bestFood(p, 'food'), sip = bestFood(p, 'drink'), med = medFor(p);
    return { name: p.name, noun: SPEC[p.sp].noun, sp: p.sp, stage: st, stageName: stageName(p.sp, st), look: p.look, needs: needsOf(p), ill: illCount(p) > 0, sleeping: isSleeping(p), mood: careWord(p), age: ageText(p),
      face: viewFor(p.sp, st, 'face'), view: viewFor(p.sp, st), mute: !!G.mute, illnesses: illList(p).map((k) => ILL[k][0]), foodName: give ? food(give).name : '', drinkName: sip ? food(sip).name : '', medName: med ? med[1] : '',
      full: p.full, water: p.water, bars: [['Fullness', Math.round(p.full), 'f'], ['Water', Math.round(p.water), 'w'], ['Energy', Math.round(p.energy), 'e'], ['Mood', mood(p), 'm']] };
  }
  async function palInfo() {
    await loadState(); if (!G) return null;
    tickAll();
    return snapshot();
  }
  /* Looking after it from a website: the same rules as on the new tab page, saved at once. */
  async function palDo(what) {
    await loadState();
    if (!G) return { text: 'Adopt the egg on the new tab page first.', state: null };
    tickAll();
    const p = cur(), done = (text) => { flush(); return { text, state: snapshot() }; };
    if (what === 'mute') { G.mute = !G.mute; return done(G.mute ? 'Shh. Going quiet.' : 'I can talk again!'); }
    if (what === 'med') {
      const med = medFor(p); if (!med) return done('No medicine for that in the bag.');
      const before = illCount(p); giveMed(med[0]);
      return done(illCount(p) < before ? 'I feel so much better!' : 'One dose down. Thank you.');
    }
    if (what === 'feed' || what === 'drink') {
      const drink = what === 'drink', id = bestFood(p, drink ? 'drink' : 'food');
      if (isSleeping(p)) return done('Shh... asleep. Wake me first.');
      if (!id) return done(drink ? (p.water >= 99 ? "I'm not thirsty. Water is full!" : 'No drinks in the bag.') : (p.full >= 92 ? "I'm too full to eat. A drink is fine, though!" : 'No food in the bag.'));
      const name = food(id).name, before = stageOfPet(p);
      if (!feedPet(p, id, true)) return done('Not right now.');
      const after = stageOfPet(p);
      return done(after > before ? 'I evolved into ' + stageName(p.sp, after) + '!' : pick(['Yum! ', 'So good! ', 'Mmm. ', 'Thank you! ']) + '(' + name + ')');
    }
    if (stageOfPet(p) === 0) return done('Feed me first, so I can hatch!');
    if (what === 'nap') {
      if (isSleeping(p)) { care('nap'); return done('Mmm... good nap!'); }
      if (p.energy > NOT_SLEEPY_AT) return done(pick(REACT.nonap.say));
      care('nap'); return done('Zzz... I will nap for 20 minutes.');
    }
    if (isSleeping(p)) return done('Shh... asleep. Wake me first.');
    if (what === 'pet') { care('pet'); return done(pick(REACT.pet.say)); }
    if (what === 'play' || what === 'brush') {
      const left = careLeft(p, what);
      if (!left.ready) return done(left.txt + '.');
      if (what === 'play' && p.energy < 15) return done('Too tired to play... a nap helps.');
      care(what);
      return done(pick(what === 'play' ? REACT.play.say : ['So fluffy now!', 'Brush, brush... lovely.', 'My fur feels so soft!']));
    }
    return done('Hm?');
  }
  window.companion = {
    sync,
    // Opens the panel (the card on a website asks for it).
    show() { if (!panel && chip) openPanel(); },
    pal: { info: palInfo, act: palDo, pet, ico, viewFor, babble, unlock() { try { ac = ac || new (window.AudioContext || window.webkitAudioContext)(); ac.resume(); } catch (e) {} } },
    // For tests: look at and drive the companion without the screen.
    _t: { get G() { return G; }, get st() { return G && cur(); }, set now(f) { nowFn = f; }, feed, feedAll, buy, earn, save, touchStreak, celebrate, stageOf, CUM, STAGES: { length: 32 }, stageName, FOOD, LIST, REACT, pet, fresh, set blocks(n) { allTime = n; },
      ageText, nextBirthday, fusionOf, fuse, care, revive, adoptPet, equip, effectsOf, tick, mood, bones, earned, SPECIES, OPTS, FUR, addXp, dailyCap, setSlots(a, b) { slotA = a; slotB = b; }, open: openPanel, adopt, cur, RECIPES, FULL_XP,
      ILL, MEDS, getSick, giveMed, buyMed, dayCheck, illList, EVERY, dropFood, track, ensureQuests, claim, trick, setView, gameBones, gameCap, claimGift, giftReady, bestFood, placeSlot, leftOf, viewFor, TRICKS, get q() { return G.q; },
      set buyN(n) { buyN = n; }, finishBath, doWalk, careLeft, askBuy, setQty, confirmAsk, maxBuy, costFor, get ask() { return ask; }, get mem() { return mem; } },
  };
})();
