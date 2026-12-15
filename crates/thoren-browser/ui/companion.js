/* Cub, the Thoren companion: a wolf cub that lives in the corner of the new tab page. Every 25 ads
   and trackers Thoren blocks, it finds some food. You feed it, it grows through 32 forms, grows
   older (and remembers its birthday), and keeps a streak. Everything is drawn here and kept on this
   PC (companion.json in the profile); nothing is sent anywhere. */
(() => {
  'use strict';
  const DAY = 864e5, EVERY = 25, FULL_MINUTES = 6.5, JOY_MINUTES = 12, TREAT_CAP = 99, VERSION = 1;
  const send = (m) => window.ipc.postMessage(JSON.stringify(m));
  const esc = (t) => String(t).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  let nowFn = () => Date.now();

  /* ------------------------------------------------------------------ food */
  const CATS = [['meat', 'Meat'], ['meal', 'Meals'], ['sweet', 'Sweets'], ['fruit', 'Fresh'], ['drink', 'Drinks']];
  const RARITY = ['Common', 'Uncommon', 'Rare', 'Epic'];
  const RCOL = ['#8a93a6', '#4cc38a', '#4c9bff', '#c06bff'];
  const PRICE = [12, 38, 100, 280], XPR = [4, 9, 16, 30], FILL = { meat: 24, meal: 26, sweet: 14, fruit: 12, drink: 10 };
  // id, emoji, name, group, rarity, tastes
  const LIST = [
    ['chicken', '🍗', 'Fried chicken', 'meat', 0, 'crunchy juicy salty'], ['pork', '🍖', 'Roast pork', 'meat', 0, 'juicy meaty'],
    ['bacon', '🥓', 'Crispy bacon', 'meat', 0, 'crunchy salty meaty'], ['fish', '🐟', 'Fresh fish', 'meat', 0, 'salty'],
    ['steak', '🥩', 'Juicy steak', 'meat', 1, 'juicy meaty'], ['shrimp', '🍤', 'Fried shrimp', 'meat', 1, 'crunchy salty'],
    ['ribs', '🍖', 'BBQ ribs', 'meat', 1, 'juicy meaty hot'], ['crab', '🦀', 'Steamed crab', 'meat', 2, 'juicy fancy'],
    ['squid', '🦑', 'Grilled squid', 'meat', 2, 'salty fancy'], ['lobster', '🦞', 'Lobster', 'meat', 3, 'fancy juicy'],
    ['sushi', '🍣', 'Salmon sushi', 'meal', 1, 'fancy salty'], ['ramen', '🍜', 'Ramen', 'meal', 1, 'hot salty'],
    ['rice', '🍙', 'Rice ball', 'meal', 0, 'salty'], ['curry', '🍛', 'Spicy curry', 'meal', 1, 'spicy hot'],
    ['taco', '🌮', 'Taco', 'meal', 0, 'spicy crunchy'], ['burrito', '🌯', 'Burrito', 'meal', 1, 'spicy meaty'],
    ['pizza', '🍕', 'Pizza', 'meal', 0, 'creamy salty hot'], ['burger', '🍔', 'Burger', 'meal', 0, 'juicy meaty'],
    ['fries', '🍟', 'French fries', 'meal', 0, 'crunchy salty'], ['hotdog', '🌭', 'Hot dog', 'meal', 0, 'meaty salty'],
    ['spaghetti', '🍝', 'Spaghetti', 'meal', 1, 'hot salty'], ['dumpling', '🥟', 'Dumplings', 'meal', 1, 'juicy hot'],
    ['sandwich', '🥪', 'Sandwich', 'meal', 0, 'crunchy'], ['salad', '🥗', 'Salad', 'meal', 0, 'crunchy'],
    ['stew', '🍲', 'Hearty stew', 'meal', 1, 'hot meaty'], ['pancakes', '🥞', 'Pancakes', 'meal', 1, 'sweet creamy'],
    ['paella', '🥘', 'Paella', 'meal', 2, 'fancy hot'], ['bento', '🍱', 'Bento box', 'meal', 2, 'fancy salty'],
    ['popcorn', '🍿', 'Popcorn', 'meal', 0, 'crunchy salty'], ['cheese', '🧀', 'Cheese', 'meal', 0, 'creamy salty'],
    ['egg', '🍳', 'Fried egg', 'meal', 0, 'creamy hot'], ['pepper', '🌶️', 'Hot pepper', 'meal', 1, 'spicy'],
    ['cookie', '🍪', 'Cookie', 'sweet', 0, 'sweet crunchy'], ['donut', '🍩', 'Donut', 'sweet', 0, 'sweet'],
    ['chocolate', '🍫', 'Chocolate', 'sweet', 0, 'sweet bitter'], ['candy', '🍬', 'Candy', 'sweet', 0, 'sweet'],
    ['lollipop', '🍭', 'Lollipop', 'sweet', 0, 'sweet'], ['cupcake', '🧁', 'Cupcake', 'sweet', 1, 'sweet creamy'],
    ['cake', '🍰', 'Strawberry cake', 'sweet', 1, 'sweet creamy fancy'], ['icecream', '🍦', 'Ice cream', 'sweet', 1, 'cold sweet creamy'],
    ['pie', '🥧', 'Apple pie', 'sweet', 1, 'sweet hot'], ['waffle', '🧇', 'Waffle', 'sweet', 1, 'sweet crunchy'],
    ['pudding', '🍮', 'Pudding', 'sweet', 1, 'creamy sweet'], ['shavedice', '🍧', 'Shaved ice', 'sweet', 1, 'cold sweet'],
    ['honey', '🍯', 'Honey', 'sweet', 1, 'sweet'], ['dango', '🍡', 'Dango', 'sweet', 2, 'sweet fancy'],
    ['mooncake', '🥮', 'Mooncake', 'sweet', 3, 'sweet fancy'], ['bdaycake', '🎂', 'Birthday cake', 'sweet', 3, 'sweet creamy fancy'],
    ['apple', '🍎', 'Apple', 'fruit', 0, 'crunchy juicy'], ['banana', '🍌', 'Banana', 'fruit', 0, 'sweet'],
    ['watermelon', '🍉', 'Watermelon', 'fruit', 0, 'juicy sweet'], ['strawberry', '🍓', 'Strawberry', 'fruit', 0, 'sweet juicy'],
    ['grapes', '🍇', 'Grapes', 'fruit', 0, 'juicy sweet'], ['lemon', '🍋', 'Lemon', 'fruit', 0, 'sour'],
    ['carrot', '🥕', 'Carrot', 'fruit', 0, 'crunchy'], ['corn', '🌽', 'Corn', 'fruit', 0, 'sweet crunchy'],
    ['peach', '🍑', 'Peach', 'fruit', 1, 'juicy sweet'], ['mango', '🥭', 'Mango', 'fruit', 1, 'juicy sweet'],
    ['pineapple', '🍍', 'Pineapple', 'fruit', 1, 'sour juicy'], ['cherries', '🍒', 'Cherries', 'fruit', 1, 'sweet sour'],
    ['kiwi', '🥝', 'Kiwi', 'fruit', 1, 'sour juicy'], ['avocado', '🥑', 'Avocado', 'fruit', 1, 'creamy'],
    ['coconut', '🥥', 'Coconut', 'fruit', 2, 'sweet creamy fancy'],
    ['water', '💧', 'Cold water', 'drink', 0, 'cold'], ['milk', '🥛', 'Milk', 'drink', 0, 'creamy cold'],
    ['juice', '🧃', 'Juice box', 'drink', 0, 'sweet'], ['soda', '🥤', 'Fizzy soda', 'drink', 0, 'fizzy sweet'],
    ['tea', '🍵', 'Green tea', 'drink', 0, 'hot bitter'], ['coffee', '☕', 'Coffee', 'drink', 1, 'hot bitter'],
    ['boba', '🧋', 'Boba tea', 'drink', 1, 'sweet creamy'], ['smoothie', '🍹', 'Tropical smoothie', 'drink', 1, 'cold sweet'],
    ['iced', '🧊', 'Iced drink', 'drink', 1, 'cold'], ['nectar', '✨', 'Star nectar', 'drink', 3, 'fancy sweet'],
  ];
  const FOOD = {};
  for (const [id, emoji, name, cat, rar, tastes] of LIST) {
    FOOD[id] = { id, emoji, name, cat, rar, tastes: tastes.split(' '), price: PRICE[rar] + (cat === 'meat' ? 4 : cat === 'drink' ? -4 : 0) + (rar === 0 ? 0 : 0), fill: FILL[cat] + rar * 2, xp: XPR[rar] };
  }
  // The birthday cake is a gift; it can still be bought, dearly.
  const BY_RARITY = [0, 1, 2, 3].map((r) => LIST.filter((f) => f[4] === r).map((f) => f[0]));
  const dropFood = () => {
    let roll = Math.random() * 100;
    const r = roll < 70 ? 0 : roll < 92 ? 1 : roll < 99 ? 2 : 3;
    return pick(BY_RARITY[r]);
  };

  /* ------------------------------------------------------------------ sounds
     Tiny synthesised sounds (no files), quiet, only as an answer to a click in the panel. Turn off with "Sound". */
  let ac = null;
  const tone = (f, at, len, type, vol, slide) => {
    const o = ac.createOscillator(), g = ac.createGain(), t = ac.currentTime + at;
    o.type = type || 'sine'; o.frequency.setValueAtTime(f, t);
    if (slide) o.frequency.exponentialRampToValueAtTime(Math.max(30, slide), t + len);
    g.gain.setValueAtTime(0.0001, t); g.gain.exponentialRampToValueAtTime(vol || 0.05, t + 0.012); g.gain.exponentialRampToValueAtTime(0.0001, t + len);
    o.connect(g).connect(ac.destination); o.start(t); o.stop(t + len + 0.03);
  };
  const crunch = (at, vol) => {
    const n = Math.floor(ac.sampleRate * 0.05), b = ac.createBuffer(1, n, ac.sampleRate), d = b.getChannelData(0);
    for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / n);
    const s = ac.createBufferSource(), g = ac.createGain(), fl = ac.createBiquadFilter();
    fl.type = 'bandpass'; fl.frequency.value = 1800; g.gain.value = vol || 0.07; s.buffer = b;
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
  };
  const SOUND_OF = { yum: 'yum', delicious: 'delicious', spicy: 'spicy', cough: 'spicy', sweat: 'spicy', sweet: 'sweet', love: 'sweet', dance: 'dance', sour: 'sour', shiver: 'sour', brainfreeze: 'cold',
    hot: 'yum', crunch: 'crunch', juicy: 'yum', wow: 'wow', sparkle: 'wow', flex: 'wow', zoomies: 'dance', burp: 'burp', hiccup: 'hiccup', sneeze: 'hiccup', yuck: 'yuck', sleepy: 'full', full: 'full',
    pet: 'pet', birthday: 'birthday', evolve: 'evolve', hatch: 'hatch', bone: 'buy' };
  function sound(name) {
    try {
      if (!st || st.mute || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
      ac = ac || new (window.AudioContext || window.webkitAudioContext)();
      if (ac.state === 'suspended') ac.resume();
      (SONGS[name] || SONGS[SOUND_OF[name]] || (() => {}))();
    } catch (e) {}
  }

  /* ------------------------------------------------------------------ reactions */
  // eyes: open happy closed sparkle hearts squint tears; mouth: smile open tongue o flat sad
  const REACT = {
    yum: { say: ['Yum!', 'So good!', 'Mmm, tasty!'], eyes: 'happy', mouth: 'open', fx: '😋', cls: 'hop' },
    delicious: { say: ['Delicious!', "Chef's kiss!"], eyes: 'sparkle', mouth: 'smile', fx: '✨', cls: 'hop' },
    spicy: { say: ['Spicy! Spicy!', 'Hot hot hot!', 'My tongue is on fire!'], eyes: 'tears', mouth: 'open', fx: '🔥', cls: 'shake' },
    cough: { say: ['*cough* So spicy!', 'Water, please!'], eyes: 'squint', mouth: 'flat', fx: '💨', cls: 'shake' },
    sweat: { say: ['Phew, that kicks!', 'Whoa, warm!'], eyes: 'tears', mouth: 'smile', fx: '💦', cls: 'shake' },
    sweet: { say: ['So sweet!', 'Sugar rush!'], eyes: 'hearts', mouth: 'smile', fx: '🍬', cls: 'hop' },
    love: { say: ['I love this!', 'My favourite!', 'Best day ever!'], eyes: 'hearts', mouth: 'open', fx: '❤️', cls: 'dance' },
    dance: { say: ['Time to dance!', 'Happy dance!'], eyes: 'happy', mouth: 'open', fx: '🎵', cls: 'dance' },
    sour: { say: ['Sour!', "Ooh, that's tangy!"], eyes: 'squint', mouth: 'o', fx: '🍋', cls: 'shiver' },
    shiver: { say: ['Brrr, tangy!', 'My whiskers curled!'], eyes: 'squint', mouth: 'o', fx: '💫', cls: 'shiver' },
    brainfreeze: { say: ['Brain freeze!', 'So cold!'], eyes: 'squint', mouth: 'o', fx: '❄️', cls: 'shiver' },
    hot: { say: ['Hot! Blow on it...', 'Warm and cosy.'], eyes: 'closed', mouth: 'o', fx: '♨️', cls: 'hop' },
    crunch: { say: ['Crunchy!', 'Crunch crunch!'], eyes: 'happy', mouth: 'open', fx: '💥', cls: 'chew' },
    juicy: { say: ['So juicy!', 'Juice everywhere!'], eyes: 'sparkle', mouth: 'open', fx: '💦', cls: 'chew' },
    wow: { say: ['Wow!', 'Where has this been all my life?'], eyes: 'sparkle', mouth: 'o', fx: '⭐', cls: 'hop' },
    sparkle: { say: ['Fancy!', 'I feel posh.'], eyes: 'sparkle', mouth: 'smile', fx: '✨', cls: 'hop' },
    flex: { say: ['Feeling strong!', 'Look at me!'], eyes: 'happy', mouth: 'smile', fx: '💪', cls: 'hop' },
    zoomies: { say: ['ZOOMIES!', "Can't sit still!"], eyes: 'sparkle', mouth: 'tongue', fx: '💨', cls: 'spin' },
    burp: { say: ['*burp* Excuse me!', 'Bubbly!'], eyes: 'closed', mouth: 'o', fx: '💨', cls: 'hop' },
    hiccup: { say: ['*hic!*', '*hic* Oops!'], eyes: 'squint', mouth: 'o', fx: '💫', cls: 'hic' },
    sneeze: { say: ['Ah... ah... CHOO!'], eyes: 'squint', mouth: 'o', fx: '💨', cls: 'hic' },
    yuck: { say: ['Bleh... not my favourite.', 'Hmm. Not for me.'], eyes: 'squint', mouth: 'sad', fx: '🤢', cls: 'shake' },
    sleepy: { say: ['So full... sleepy...', 'Food coma. Zzz.'], eyes: 'closed', mouth: 'smile', fx: '💤', cls: 'doze' },
    full: { say: ["I'm too full right now!", 'Maybe a bit later?'], eyes: 'closed', mouth: 'flat', fx: '💭', cls: 'shake' },
    pet: { say: ['Aww!', 'Awoo!', 'More scratches, please.'], eyes: 'happy', mouth: 'smile', fx: '❤️', cls: 'hop' },
    birthday: { say: ['Happy birthday to me!'], eyes: 'sparkle', mouth: 'open', fx: '🎉', cls: 'dance' },
    evolve: { say: ['I feel different!', 'I am growing!'], eyes: 'sparkle', mouth: 'open', fx: '🌟', cls: 'grow' },
    hatch: { say: ['*crack* Hello, world!', 'Awoo! I hatched!'], eyes: 'sparkle', mouth: 'open', fx: '🥚', cls: 'grow' },
    bone: { say: ['A bone! Thank you!'], eyes: 'hearts', mouth: 'open', fx: '🦴', cls: 'hop' },
  };
  const BY_TASTE = {
    spicy: ['spicy', 'cough', 'sweat'], sweet: ['sweet', 'love', 'dance'], sour: ['sour', 'shiver'], cold: ['brainfreeze', 'yum', 'wow'],
    hot: ['hot', 'yum'], crunchy: ['crunch', 'yum'], juicy: ['juicy', 'yum', 'wow'], salty: ['yum', 'delicious'], fizzy: ['burp', 'hiccup', 'wow'],
    creamy: ['love', 'yum', 'delicious'], fancy: ['wow', 'sparkle', 'flex'], bitter: ['wow', 'sleepy'], meaty: ['yum', 'flex', 'zoomies'],
  };
  const REACT_NAMES = Object.keys(REACT).filter((r) => !['pet', 'full', 'birthday', 'evolve', 'hatch', 'bone'].includes(r));
  const reactFor = (food, who) => {
    if (food.id === who.fav) return 'love';
    if (food.id === who.dis) return 'yuck';
    if (Math.random() < 0.1) return pick(['burp', 'hiccup', 'zoomies', 'dance', 'flex']);
    const pool = food.tastes.flatMap((t) => BY_TASTE[t] || []);
    return pick(pool.length ? pool : ['yum', 'delicious']);
  };

  /* ------------------------------------------------------------------ growing */
  const STAGES = ['Moonlit Egg', 'Newborn Cub', 'Tiny Cub', 'Playful Cub', 'Curious Pup', 'Scout Pup', 'Young Wolf', 'Trail Runner', 'Pathfinder', 'Night Prowler', 'Shield Pup',
    'Silver Fang', 'Frost Howler', 'Ember Wolf', 'Storm Runner', 'Shadow Stalker', 'Guardian', 'Packleader', 'Alpha', 'Moon Alpha', 'Dire Wolf', 'Star Howler', 'Aurora Wolf',
    'Crystal Fang', 'Thunder Alpha', 'Phoenix Wolf', 'Void Walker', 'Celestial Wolf', 'Cosmic Guardian', 'Eternal Alpha', 'Legendary Thoren', 'Mythic Thoren'];
  const MAXSTAGE = STAGES.length - 1;
  const CUM = STAGES.map((_, n) => (n === 0 ? 0 : Math.round(6 * Math.pow(n, 1.8))));
  const stageOf = (xp) => { let s = 0; while (s < MAXSTAGE && xp >= CUM[s + 1]) s++; return s; };
  const PALS = [
    ['#8d97a8', '#e8ecf3', '#f2a7b5', '#5b9cff', '#8bb8ff'], ['#b9c2d0', '#f5f7fb', '#f6b5c0', '#41c7e8', '#9fe0f3'], ['#c99a5b', '#f6e3c4', '#f0a79a', '#ef8a3b', '#ffc98a'],
    ['#c2593f', '#f7d7c4', '#f4a08c', '#ff5a36', '#ff9a7a'], ['#4f78c9', '#dbe6fb', '#f0a7c0', '#37d5ff', '#8ae6ff'], ['#6a4fa3', '#e5dbf7', '#f1a5d0', '#c06bff', '#d9a8ff'],
    ['#2f9a74', '#d8f5e8', '#f4b5a8', '#34e3a1', '#8ff0c8'], ['#e1b94a', '#fff4cf', '#f7b4a0', '#ffd34d', '#ffe58a'], ['#3a3f78', '#c9d2ff', '#ff9fd0', '#ff6ad5', '#a98bff'],
  ];
  const palFor = (s) => PALS[s >= 30 ? 8 : Math.floor((s - 1) / 4)];

  /* ------------------------------------------------------------------ drawing */
  let uid = 0;
  const star = (x, y, r, fill) => `<path d="M${x} ${y - r} L${x + r * .3} ${y - r * .3} L${x + r} ${y} L${x + r * .3} ${y + r * .3} L${x} ${y + r} L${x - r * .3} ${y + r * .3} L${x - r} ${y} L${x - r * .3} ${y - r * .3}Z" fill="${fill}"/>`;
  const eye = (kind, x, y, right) => {
    const ink = '#1b2233';
    switch (kind) {
      case 'happy': return `<path d="M${x - 6} ${y + 3} Q${x} ${y - 6} ${x + 6} ${y + 3}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round"/>`;
      case 'closed': return `<path d="M${x - 6} ${y} Q${x} ${y + 5} ${x + 6} ${y}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round"/>`;
      case 'sparkle': return `<ellipse cx="${x}" cy="${y}" rx="5.6" ry="6.6" fill="${ink}"/>${star(x, y - 1, 5.5, '#fff')}`;
      case 'hearts': return `<path d="M${x} ${y + 6} C${x - 10} ${y - 1} ${x - 4} ${y - 8} ${x} ${y - 2} C${x + 4} ${y - 8} ${x + 10} ${y - 1} ${x} ${y + 6}Z" fill="#ff4d79"/>`;
      case 'squint': return right
        ? `<path d="M${x + 5} ${y - 4} L${x - 4} ${y} L${x + 5} ${y + 4}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`
        : `<path d="M${x - 5} ${y - 4} L${x + 4} ${y} L${x - 5} ${y + 4}" stroke="${ink}" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`;
      case 'tears': return `<ellipse cx="${x}" cy="${y}" rx="5" ry="6" fill="${ink}"/><circle cx="${x + 1.8}" cy="${y - 2.2}" r="2.2" fill="#fff"/><path d="M${x - 5} ${y + 7} Q${x - 9} ${y + 15} ${x - 5} ${y + 18} Q${x - 1} ${y + 15} ${x - 5} ${y + 7}Z" fill="#59c3ff" opacity=".9"/>`;
      default: return `<ellipse cx="${x}" cy="${y}" rx="5" ry="6.2" fill="${ink}"/><circle cx="${x + 1.8}" cy="${y - 2.2}" r="2" fill="#fff"/><circle cx="${x - 1.6}" cy="${y + 2}" r="1" fill="#fff" opacity=".8"/>`;
    }
  };
  const mouth = (kind) => {
    const ink = '#1b2233', deep = '#3a1a24', tongue = '#ff7a93';
    switch (kind) {
      case 'open': return `<path d="M72 82 Q80 101 88 82 Z" fill="${deep}"/><path d="M76 92 Q80 87 84 92 Q80 97 76 92Z" fill="${tongue}"/>`;
      case 'tongue': return `<path d="M71 83 Q75.500 88 80 82 Q84.500 88 89 83" stroke="${ink}" stroke-width="2" fill="none" stroke-linecap="round"/><path d="M76 85 Q80 99 84 85Z" fill="${tongue}"/>`;
      case 'o': return `<ellipse cx="80" cy="87" rx="4" ry="5" fill="${deep}"/>`;
      case 'flat': return `<path d="M74 86 H86" stroke="${ink}" stroke-width="2.200" stroke-linecap="round"/>`;
      case 'sad': return `<path d="M72 89 Q80 82 88 89" stroke="${ink}" stroke-width="2" fill="none" stroke-linecap="round"/>`;
      default: return `<path d="M71 83 Q75.500 88 80 82 Q84.500 88 89 83" stroke="${ink}" stroke-width="2" fill="none" stroke-linecap="round"/>`;
    }
  };
  const egg = (o) => {
    const id = 'e' + ++uid;
    return `<svg class="cpet" viewBox="${o.view || '0 0 160 150'}" role="img" aria-label="Moonlit egg"><defs><radialGradient id="${id}" cx="40%" cy="30%"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#c9d2e6"/></radialGradient></defs>
      <ellipse cx="80" cy="140" rx="34" ry="6" fill="#000" opacity=".25"/><g class="eggbody"><ellipse cx="80" cy="92" rx="34" ry="43" fill="url(#${id})"/>
      <circle cx="66" cy="76" r="6" fill="#5b9cff" opacity=".7"/><circle cx="92" cy="98" r="8" fill="#8bb8ff" opacity=".7"/><circle cx="72" cy="112" r="4" fill="#5b9cff" opacity=".6"/><circle cx="94" cy="70" r="3.500" fill="#ffd34d" opacity=".8"/>
      <path d="M62 62 L70 70 L66 78 L76 84" stroke="#8d97a8" stroke-width="1.600" fill="none" opacity=".6" stroke-linejoin="round"/></g></svg>`;
  };
  /* o: stage, eyes, mouth, hat, grey, glasses, view */
  function pet(o) {
    const s = o.stage | 0;
    if (s === 0) return egg(o);
    const [body, belly, ear, acc, glow] = palFor(s), ink = '#1b2233', id = 'g' + ++uid;
    const k = 0.72 + s * 0.009;
    const metal = s < 15 ? '#aab4c6' : s < 25 ? '#e6c15a' : acc;
    const tails = s >= 30 ? 5 : s >= 24 ? 3 : s >= 16 ? 2 : 1;
    const angles = { 1: [0], 2: [-16, 14], 3: [-32, 0, 30], 5: [-52, -26, 0, 26, 52] }[tails];
    let back = '';
    if (s >= 12) back += `<circle cx="80" cy="84" r="${54 + Math.min(s, 31)}" fill="url(#${id})"/>`;
    if (s >= 25) back += `<g class="wings"><path d="M100 94 C124 80 144 62 154 34 C142 42 134 44 126 46 C134 50 136 56 130 62 C120 58 112 60 104 70Z" fill="${acc}" opacity=".85"/><path d="M60 94 C36 80 16 62 6 34 C18 42 26 44 34 46 C26 50 24 56 30 62 C40 58 48 60 56 70Z" fill="${acc}" opacity=".85"/></g>`;
    if (s >= 15) back += `<path d="M58 92 L46 142 Q80 152 114 142 L102 92Z" fill="${acc}" opacity=".9"/><path d="M58 92 L46 142 Q80 152 114 142 L102 92Z" fill="#000" opacity=".16"/>`;
    back += `<g class="tails">${angles.map((a) => `<g transform="rotate(${a} 108 112)"><path d="M106 114 C132 118 150 98 140 70 C136 90 124 102 104 102Z" fill="${body}"/><path d="M140 70 C137 82 133 90 128 95 C134 92 142 84 140 70Z" fill="${belly}"/></g>`).join('')}</g>`;
    let front = `<ellipse cx="80" cy="112" rx="29" ry="26" fill="${body}"/><ellipse cx="80" cy="118" rx="16" ry="17" fill="${belly}"/><ellipse cx="66" cy="136" rx="9" ry="6" fill="${body}"/><ellipse cx="94" cy="136" rx="9" ry="6" fill="${body}"/>`;
    if (s >= 10) front += `<ellipse cx="53" cy="100" rx="10" ry="6" transform="rotate(-28 53 100)" fill="${metal}" stroke="#00000033"/><ellipse cx="107" cy="100" rx="10" ry="6" transform="rotate(28 107 100)" fill="${metal}" stroke="#00000033"/>`;
    if (s >= 3 && s < 6) front += `<path d="M60 95 Q80 105 100 95" stroke="${acc}" stroke-width="4.500" fill="none" stroke-linecap="round"/><circle cx="80" cy="102" r="3.200" fill="#f2c94c"/>`;
    if (s >= 6 && s < 15) front += `<path d="M56 94 Q80 107 104 94 L104 101 Q80 114 56 101Z" fill="${acc}"/><path d="M98 104 L107 124 L97 120Z" fill="${acc}"/>`;
    if (s >= 15) front += `<path d="M58 94 Q80 106 102 94" stroke="${metal}" stroke-width="4" fill="none"/><circle cx="80" cy="101" r="4.500" fill="${acc}" stroke="#fff" stroke-opacity=".6"/>`;
    const cheeks = o.eyes === 'hearts' || o.eyes === 'happy' || o.eyes === 'sparkle' ? `<ellipse cx="50" cy="78" rx="6" ry="3.600" fill="#ff7a93" opacity=".38"/><ellipse cx="110" cy="78" rx="6" ry="3.600" fill="#ff7a93" opacity=".38"/>` : '';
    let head = `<g class="head"><path d="M47 58 L40 12 Q60 16 74 40Z" fill="${body}"/><path d="M113 58 L120 12 Q100 16 86 40Z" fill="${body}"/><path d="M50 50 L46 26 Q58 30 67 42Z" fill="${ear}"/><path d="M110 50 L114 26 Q102 30 93 42Z" fill="${ear}"/>
      <ellipse cx="80" cy="68" rx="40" ry="34" fill="${body}"/><path d="M40 74 L29 85 L46 85Z" fill="${body}"/><path d="M120 74 L131 85 L114 85Z" fill="${body}"/>`;
    if (s >= 8) head += `<path d="M80 40 L83.500 47 L80 54 L76.500 47Z" fill="${acc}"/>`;
    if (s >= 20) head += `<path d="M66 46 L68 50 L66 54 L64 50Z M94 46 L96 50 L94 54 L92 50Z" fill="${acc}" opacity=".85"/>`;
    head += `<ellipse cx="80" cy="82" rx="20" ry="16" fill="${belly}"/>`;
    if (o.grey) head += `<ellipse cx="80" cy="84" rx="15" ry="9" fill="#c9ced8" opacity=".55"/><ellipse cx="63" cy="52" rx="7" ry="2.600" fill="#e9ecf2" opacity=".9"/><ellipse cx="97" cy="52" rx="7" ry="2.600" fill="#e9ecf2" opacity=".9"/>`;
    head += `<path d="M74 72 Q80 68 86 72 Q84 79 80 79 Q76 79 74 72Z" fill="${ink}"/><path d="M80 79 V82" stroke="${ink}" stroke-width="1.600"/>${mouth(o.mouth)}${cheeks}<g class="eyes">${eye(o.eyes, 62, 64, false)}${eye(o.eyes, 98, 64, true)}</g>`;
    if (o.glasses) head += `<circle cx="62" cy="64" r="9" fill="#ffffff22" stroke="#3a3f4f" stroke-width="2"/><circle cx="98" cy="64" r="9" fill="#ffffff22" stroke="#3a3f4f" stroke-width="2"/><path d="M71 64 H89" stroke="#3a3f4f" stroke-width="2"/>`;
    if (s >= 20) head += `<path d="M62 33 L66 18 L73 28 L80 13 L87 28 L94 18 L98 33Z" fill="${s >= 25 ? '#f2c94c' : '#cfd6e4'}" stroke="#00000044"/><circle cx="80" cy="25" r="2.600" fill="${acc}"/>`;
    if (s >= 28) head += `<ellipse cx="80" cy="8" rx="21" ry="5" fill="none" stroke="#ffe58a" stroke-width="3" opacity=".95"/>`;
    if (o.hat) head += `<g transform="rotate(-9 80 34)"><path d="M66 36 L80 4 L94 36Z" fill="${acc}"/><path d="M71 26 L89 26 M68 32 L92 32" stroke="#fff" stroke-width="3" opacity=".75"/><circle cx="80" cy="4" r="4" fill="#fff"/></g>`;
    head += '</g>';
    let sparkles = '';
    if (s >= 18) sparkles = [[28, 40], [134, 52], [22, 100], [140, 104], [120, 20]].slice(0, Math.min(5, 1 + Math.floor((s - 18) / 3))).map(([x, y], i) => `<g class="twk" style="animation-delay:${i * .5}s">${star(x, y, 4 + (i % 2), glow)}</g>`).join('');
    const defs = s >= 12 ? `<defs><radialGradient id="${id}"><stop offset="0" stop-color="${glow}" stop-opacity="${Math.min(.55, .12 + s * .014)}"/><stop offset="1" stop-color="${glow}" stop-opacity="0"/></radialGradient></defs>` : '';
    return `<svg class="cpet" viewBox="${o.view || '0 0 160 150'}" role="img" aria-label="${esc(STAGES[s])}">${defs}<ellipse cx="80" cy="141" rx="${30 + s * .4}" ry="6" fill="#000" opacity=".25"/>
      <g class="pbody" transform="translate(80 140) scale(${k.toFixed(3)}) translate(-80 -140)">${back}${front}${head}${sparkles}</g></svg>`;
  }

  /* ------------------------------------------------------------------ state */
  let st = null, loaded = false, saveT = 0, allTime = 0, enabled = true, hidden = false;
  const dayNum = (t) => { const d = new Date(t); return Math.round(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / DAY); };
  const clamp = (n, a, b) => Math.max(a, Math.min(b, n));
  const fullness = () => (st ? clamp(st.full - (nowFn() - st.fat) / 60000 / FULL_MINUTES, 0, 100) : 0);
  const joy = () => (st ? clamp(st.joy - (nowFn() - st.jat) / 60000 / JOY_MINUTES, 0, 100) : 0);
  const setFull = (v) => { st.full = clamp(v, 0, 100); st.fat = nowFn(); };
  const setJoy = (v) => { st.joy = clamp(v, 0, 100); st.jat = nowFn(); };
  const earned = () => (st ? Math.max(0, allTime - st.base) : 0);
  const bones = () => (st ? earned() + st.extra - st.spent : 0);
  const stage = () => (st ? stageOf(st.xp) : 0);
  const ageDays = () => (st ? Math.max(0, Math.floor((nowFn() - st.born) / DAY)) : 0);
  const born = () => new Date(st.born);
  const isBirthday = () => { if (!st) return false; const n = new Date(nowFn()), b = born(); return n.getMonth() === b.getMonth() && n.getDate() === b.getDate() && n.getFullYear() > b.getFullYear(); };
  const nextBirthday = () => {
    const n = new Date(nowFn()), b = born(), today = new Date(n.getFullYear(), n.getMonth(), n.getDate());
    let y = n.getFullYear(), c = new Date(y, b.getMonth(), b.getDate());
    if (c < today || (y === b.getFullYear() && c <= today)) c = new Date(++y, b.getMonth(), b.getDate());
    return Math.round((c - today) / DAY);
  };
  const ageText = () => {
    const d = ageDays();
    if (d < 1) return 'Less than a day old';
    if (d < 14) return d + (d === 1 ? ' day old' : ' days old');
    if (d < 60) return Math.floor(d / 7) + ' weeks old';
    if (d < 365) return Math.floor(d / 30) + ' months old';
    const y = Math.floor(d / 365), m = Math.floor((d % 365) / 30);
    return y + (y === 1 ? ' year' : ' years') + (m ? ', ' + m + (m === 1 ? ' month' : ' months') : '') + ' old';
  };
  const lifeStage = () => { const d = ageDays(); return d < 3 ? 'Baby' : d < 30 ? 'Young' : d < 365 ? 'Adult' : d < 1095 ? 'Veteran' : 'Elder'; };
  const lookOf = (eyes, mood) => ({ stage: stage(), eyes, mouth: mood, hat: isBirthday(), grey: ageDays() >= 365, glasses: ageDays() >= 1095 });

  const fresh = (name) => {
    const ids = Object.keys(FOOD).filter((i) => FOOD[i].rar < 3), a = pick(ids);
    let b = pick(ids); while (b === a) b = pick(ids);
    const now = nowFn();
    return { v: VERSION, name: (name || 'Cub').trim().slice(0, 16) || 'Cub', born: now, base: allTime, drops: 0, spent: 0, extra: 30, xp: 0, full: 70, fat: now, joy: 60, jat: now,
      inv: { apple: 1, chicken: 1, water: 1 }, tried: {}, fed: 0, fav: a, dis: b, favSeen: false, disSeen: false, streak: 0, best: 0, last: 0, freezes: 0, seen: [], shown: 0,
      years: 0, months: 0, recent: [], unseen: 0, news: [], petted: 0, mute: false };
  };
  const migrate = (j) => Object.assign(fresh(j.name), j, { v: VERSION });
  let dirty = false;
  const save = () => { dirty = true; clearTimeout(saveT); saveT = setTimeout(() => { dirty = false; if (st) send({ cmd: 'companion-save', data: JSON.stringify(st) }); }, 350); };
  async function loadState() {
    try { const j = await (await fetch('/api/companion', { cache: 'no-store' })).json(); st = j && j.born ? migrate(j) : null; } catch (e) { st = null; }
    loaded = true;
  }

  function addFood(id, n) {
    if ((st.inv[id] || 0) + n > TREAT_CAP) { st.extra += 3 * n; return; }
    st.inv[id] = (st.inv[id] || 0) + n;
  }
  /* Food from blocking: one find for every 25 blocks since the egg was adopted. */
  function earn() {
    if (!st) return false;
    if (allTime < st.base) st.base = allTime;
    const want = Math.floor((allTime - st.base) / EVERY);
    let n = 0, changed = false;
    while (st.drops < want && n < 40) {
      const id = dropFood();
      addFood(id, 1); st.drops++; n++; st.unseen++; changed = true;
      st.recent.unshift(id); st.recent.length = Math.min(st.recent.length, 8);
    }
    return changed;
  }
  /* A day with the cub counts for the streak; a missed day ends it unless a freeze covers it. */
  const MILESTONES = { 3: 30, 7: 100, 14: 200, 30: 500, 60: 1000, 100: 2000, 200: 4000, 365: 8000 };
  function touchStreak() {
    const today = dayNum(nowFn());
    if (st.last === today) return;
    if (!st.last) st.streak = 1;
    else {
      const gap = today - st.last;
      if (gap === 1) st.streak++;
      else if (gap > 1 && st.freezes >= gap - 1) { st.freezes -= gap - 1; st.streak++; st.news.push('❄️ A streak freeze kept your ' + st.streak + ' day streak alive.'); }
      else st.streak = 1;
    }
    st.last = today; st.best = Math.max(st.best, st.streak);
    if (MILESTONES[st.streak]) { st.extra += MILESTONES[st.streak]; st.news.push('🔥 ' + st.streak + ' day streak! +' + MILESTONES[st.streak] + ' 🦴'); }
    if (st.streak % 7 === 0 && st.freezes < 3) { st.freezes++; st.news.push('❄️ You earned a streak freeze.'); }
  }
  /* Birthdays and monthly celebrations. */
  function celebrate() {
    const now = new Date(nowFn()), months = Math.floor(ageDays() / 30);
    if (months > st.months) {
      st.months = months;
      st.extra += 40; addFood(dropFood(), 1); st.unseen++;
      st.news.push('🎈 ' + st.name + ' is ' + ageText().replace(' old', '') + ' old! A gift is in the bag.');
    }
    if (isBirthday() && st.years !== now.getFullYear()) {
      st.years = now.getFullYear();
      const age = now.getFullYear() - born().getFullYear();
      st.extra += 150; addFood('bdaycake', 1); addFood(pick(BY_RARITY[2]), 1); addFood(pick(BY_RARITY[1]), 1); st.unseen += 3;
      st.news.push('🎂 Happy ' + age + (age === 1 ? 'st' : age === 2 ? 'nd' : age === 3 ? 'rd' : 'th') + ' birthday, ' + st.name + '! Cake, treats and 150 🦴 added.');
    }
  }

  /* ------------------------------------------------------------------ actions */
  let lately = 0, panel = null, chip = null, tab = 'feed', shopCat = 'all', busy = 0, bubbleT = 0, idleT = 0, tick = 0, note = '';
  const open = () => !!panel;

  function show(react, text) {
    if (!panel) return;
    const r = REACT[react] || REACT.yum, stageEl = panel.querySelector('.cstage');
    sound(react);
    const svg = stageEl.querySelector('.cslot');
    svg.innerHTML = pet(lookOf(stage() === 0 ? 'open' : r.eyes, r.mouth));
    svg.className = 'cslot ' + r.cls;
    clearTimeout(busy);
    busy = setTimeout(() => { busy = 0; if (panel) { svg.innerHTML = pet(lookOf('open', 'smile')); svg.className = 'cslot'; } }, react === 'evolve' || react === 'hatch' ? 2600 : 1900);
    say(text || pick(r.say));
    const layer = stageEl.querySelector('.cfx');
    for (let i = 0; i < (react === 'evolve' ? 9 : 5); i++) {
      const el = document.createElement('span');
      el.textContent = react === 'love' || react === 'sweet' ? pick(['❤️', '💖', r.fx]) : r.fx;
      el.style.cssText = `left:${20 + Math.random() * 60}%;animation-delay:${i * 0.09}s;--dx:${Math.round(Math.random() * 60 - 30)}px`;
      layer.appendChild(el);
      setTimeout(() => el.remove(), 1700 + i * 90);
    }
  }
  function say(text) {
    if (!panel) return;
    const b = panel.querySelector('.cbubble');
    b.textContent = text; b.classList.add('on');
    clearTimeout(bubbleT);
    bubbleT = setTimeout(() => b.classList.remove('on'), 3600);
  }
  function say2() {
    if (!st) return;
    const f = fullness(), hour = new Date(nowFn()).getHours(), pool = [];
    if (f < 25) pool.push('My tummy is rumbling...', 'Got any snacks?', 'Is it dinner time yet?');
    if (f > 92) pool.push('*burp* I am stuffed.', 'Too full to move...');
    if (st.unseen > 0) pool.push('You have new treats waiting!');
    if (isBirthday()) pool.push("It's my birthday! Awoo!");
    if (st.streak > 1) pool.push('Day ' + st.streak + ' together!');
    if (hour >= 22 || hour < 5) pool.push("It's late... awoo?", 'Shall we rest soon?');
    else if (hour < 11) pool.push('Good morning!');
    else if (hour >= 18) pool.push('Good evening!');
    if (earned() > 0) pool.push('Shields stopped ' + earned().toLocaleString() + ' things since we met.');
    pool.push('Awoo!', 'Ads cannot catch us.', 'Let us keep the pack safe.', 'I like it here.');
    say(pick(pool));
  }
  function feed(id) {
    const f = FOOD[id];
    if (!st || !f || !(st.inv[id] > 0)) return;
    touchStreak();
    const fl = fullness();
    if (fl >= 92) { show('full'); save(); updTop(); return; }
    st.inv[id]--; if (!st.inv[id]) delete st.inv[id];
    const first = !st.tried[id];
    st.tried[id] = (st.tried[id] || 0) + 1; st.fed++;
    const mult = id === st.fav ? 2 : id === st.dis ? 0.5 : 1, gain = Math.round(f.xp * mult) + (first ? 5 : 0);
    setFull(fl + f.fill); setJoy(joy() + (id === st.fav ? 18 : id === st.dis ? -2 : 8));
    const before = stageOf(st.xp);
    st.xp += gain;
    const after = stageOf(st.xp);
    let react = reactFor(f, st);
    if (fullness() > 96 && react !== 'love' && Math.random() < 0.35) react = 'sleepy';
    if (id === st.fav) st.favSeen = true;
    if (id === st.dis) st.disSeen = true;
    const newReact = !st.seen.includes(react) && REACT_NAMES.includes(react);
    if (newReact) st.seen.push(react);
    let text = pick(REACT[react].say) + '  +' + gain + ' XP' + (first ? ' · new food!' : '') + (newReact ? ' · new reaction!' : '');
    if (after > before) {
      show(before === 0 ? 'hatch' : 'evolve', before === 0 ? 'Awoo! I hatched!' : 'I evolved into a ' + STAGES[after] + '!');
    } else show(react, text);
    save(); updAll();
  }
  function buy(id) {
    const f = FOOD[id];
    if (!st || !f || bones() < f.price) return;
    st.spent += f.price; addFood(id, 1); sound('buy');
    note = 'Bought ' + f.emoji + ' ' + f.name + ' for ' + f.price + ' 🦴';
    touchStreak(); save(); updAll();
  }
  function stroke() {
    if (!st) return;
    touchStreak();
    if (stage() === 0) { show('hatch', 'Something is moving inside... feed me to hatch!'); return; }
    setJoy(joy() + 2); st.petted++;
    show('pet'); save(); updTop();
  }

  /* ------------------------------------------------------------------ the panel */
  const bar = (label, v, cls) => `<div class="cbar"><span>${label}</span><i><b class="${cls}" style="width:${Math.round(v)}%"></b></i><em>${Math.round(v)}</em></div>`;
  const tile = (f, extra, attrs, count) => `<button class="cfood rar${f.rar}" ${attrs} title="${esc(f.name)} · ${RARITY[f.rar]} · fills ${f.fill}, +${f.xp} XP">${f.emoji}${count ? '<u>' + count + '</u>' : ''}<small>${esc(extra)}</small></button>`;
  function topHTML() {
    const s = stage(), next = s < MAXSTAGE ? CUM[s + 1] : 0, from = CUM[s];
    const pct = next ? clamp(((st.xp - from) / (next - from)) * 100, 0, 100) : 100;
    const got = earned() % EVERY, f = fullness(), j = joy(), mood = Math.round(0.6 * j + 0.4 * f);
    return `<div class="cname"><b>${esc(st.name)}</b><span>${esc(STAGES[s])} · ${lifeStage()}</span></div>
      <div class="cage">${ageText()} · Born ${born().toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })} · ${isBirthday() ? '🎂 Birthday today!' : '🎂 in ' + nextBirthday() + ' days'}</div>
      <div class="cxp"><span>Form ${s + 1} of ${STAGES.length}${s < MAXSTAGE ? ' · next: ' + esc(STAGES[s + 1]) : ' · fully grown'}</span><i><b style="width:${pct}%"></b></i><em>${s < MAXSTAGE ? st.xp - from + ' / ' + (next - from) + ' XP' : st.xp + ' XP'}</em></div>
      ${bar('Fullness', f, 'f')}${bar('Mood', mood, 'm')}
      <div class="cline"><span title="Bones: one for every ad or tracker blocked since you adopted the egg">🦴 <b>${bones().toLocaleString()}</b></span><span title="Days in a row you looked after ${esc(st.name)}. Best: ${st.best}">🔥 <b>${st.streak}</b> day${st.streak === 1 ? '' : 's'}</span><span title="Streak freezes cover a missed day. You earn one every 7 days (up to 3).">❄️ <b>${st.freezes}</b></span></div>
      <div class="ctreat"><span>Next treat in ${EVERY - got} block${EVERY - got === 1 ? '' : 's'}</span><i><b style="width:${(got / EVERY) * 100}%"></b></i></div>`;
  }
  function bodyHTML() {
    if (tab === 'feed') {
      const ids = Object.keys(st.inv).sort((a, b) => FOOD[b].rar - FOOD[a].rar || FOOD[a].name.localeCompare(FOOD[b].name));
      const recent = lately && st.recent.length ? `<div class="cnew">Found lately: ${st.recent.slice(0, lately).map((i) => FOOD[i] ? FOOD[i].emoji : '').join(' ')}</div>` : '';
      if (!ids.length) return recent + '<p class="cempty">No food yet. Every 25 blocked ads and trackers bring a treat, or buy some in the shop.</p>';
      return recent + '<div class="cgrid">' + ids.map((i) => tile(FOOD[i], FOOD[i].name, 'data-feed="' + i + '"', st.inv[i])).join('') + '</div>';
    }
    if (tab === 'shop') {
      const chips = [['all', 'All'], ...CATS].map(([c, n]) => `<button class="cchip${shopCat === c ? ' on' : ''}" data-cat="${c}">${n}</button>`).join('');
      const items = LIST.filter((l) => shopCat === 'all' || l[3] === shopCat).map((l) => FOOD[l[0]]).sort((a, b) => a.price - b.price);
      return `<div class="cchips">${chips}</div><div class="cgrid">` + items.map((f) => tile(f, f.price + ' 🦴', 'data-buy="' + f.id + '"' + (bones() < f.price ? ' disabled' : ''), 0)).join('') + '</div>';
    }
    if (tab === 'forms') {
      const s = stage();
      return '<div class="cgrid forms">' + STAGES.map((n, i) => `<div class="cform${i === s ? ' now' : ''}${i > s ? ' lock' : ''}" title="${i > s ? 'Not grown yet' : esc(n)}">${pet({ stage: i, eyes: 'open', mouth: 'smile', view: i === 0 ? '30 40 100 110' : '14 0 132 150' })}<small>${i > s ? '???' : esc(n)}</small></div>`).join('') + '</div>';
    }
    // diary
    const tried = Object.keys(st.tried).length, total = LIST.length;
    return `<div class="cdiary"><p>Foods tried <b>${tried} / ${total}</b> · Meals fed <b>${st.fed}</b> · Blocks since we met <b>${earned().toLocaleString()}</b></p>
      <p>Favourite food: <b>${st.favSeen ? FOOD[st.fav].emoji + ' ' + FOOD[st.fav].name : '??? (try everything!)'}</b><br>Not a fan of: <b>${st.disSeen ? FOOD[st.dis].emoji + ' ' + FOOD[st.dis].name : '???'}</b></p>
      <p>Best streak <b>${st.best}</b> days · Petted <b>${st.petted}</b> times</p>
      <h4>Reactions found ${st.seen.length} / ${REACT_NAMES.length}</h4><div class="cchips">${REACT_NAMES.map((r) => `<span class="cchip${st.seen.includes(r) ? ' on' : ''}">${st.seen.includes(r) ? REACT[r].fx + ' ' + r : '?'}</span>`).join('')}</div>
      <h4>Foods tried</h4><div class="cchips">${LIST.map((l) => `<span class="cchip${st.tried[l[0]] ? ' on' : ''}" title="${st.tried[l[0]] ? esc(l[2]) + ' ×' + st.tried[l[0]] : 'Not tried yet'}">${st.tried[l[0]] ? l[1] : '·'}</span>`).join('')}</div></div>`;
  }
  function adoptHTML() {
    return `<div class="cadopt"><div class="cstage"><div class="cslot wob">${pet({ stage: 0 })}</div></div><h3>A wolf egg is waiting</h3>
      <p>Every 25 ads and trackers Thoren blocks, it finds some food. Feed it and it will hatch, grow through 32 forms, and have a birthday of its own: today.</p>
      <input id="cname" maxlength="16" value="Cub" spellcheck="false" aria-label="Name"><button class="cmain" id="cadopt">Adopt the egg</button></div>`;
  }
  function build() {
    panel = document.createElement('div');
    panel.id = 'cpanel'; panel.className = 'cpanel';
    panel.innerHTML = '<button class="cx" aria-label="Close">×</button><div class="cwrap"></div>';
    document.body.appendChild(panel);
    renderPanel();
    requestAnimationFrame(() => panel && panel.classList.add('on'));
    panel.addEventListener('click', onClick);
    panel.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.id === 'cname') adopt(); if (e.key === 'Enter' && e.target.id === 'crename') rename(); });
  }
  function renderPanel() {
    if (!panel) return;
    const wrap = panel.querySelector('.cwrap');
    if (!st) { wrap.innerHTML = adoptHTML(); return; }
    wrap.innerHTML = `<div class="cstage"><div class="cbubble"></div><div class="cslot"></div><div class="cfx"></div></div><div class="ctop"></div>
      <nav class="ctabs">${[['feed', 'Feed'], ['shop', 'Shop'], ['forms', 'Forms'], ['diary', 'Diary']].map(([k, n]) => `<button data-tab="${k}"${tab === k ? ' class="on"' : ''}>${n}</button>`).join('')}</nav>
      <div class="cbody"></div><div class="cnote" role="status"></div>
      <div class="cfoot"><button data-act="rename">Rename</button><button data-act="sound">${st.mute ? 'Sound: off' : 'Sound: on'}</button><button data-act="hide">Hide companion</button></div>`;
    updAll(); idleLook();
    const slot = wrap.querySelector('.cslot');
    slot.innerHTML = pet(lookOf('open', 'smile'));
    slot.onclick = stroke;
    if (st.news.length) { say(st.news.shift()); save(); }
    else say2();
  }
  function updTop() { if (panel && st) { const t = panel.querySelector('.ctop'); if (t) t.innerHTML = topHTML(); } updChip(); }
  function updBody() { if (panel && st) { const b = panel.querySelector('.cbody'); if (b) b.innerHTML = bodyHTML(); const n = panel.querySelector('.cnote'); if (n) { n.textContent = note; } } }
  function updAll() { updTop(); updBody(); }
  function onClick(e) {
    const t = e.target.closest('button'); if (!t) return;
    if (t.classList.contains('cx')) return closePanel();
    if (t.id === 'cadopt') return adopt();
    if (t.dataset.feed) return feed(t.dataset.feed);
    if (t.dataset.buy) return buy(t.dataset.buy);
    if (t.dataset.cat) { shopCat = t.dataset.cat; return updBody(); }
    if (t.dataset.tab) { tab = t.dataset.tab; note = ''; for (const b of panel.querySelectorAll('.ctabs button')) b.classList.toggle('on', b.dataset.tab === tab); return updBody(); }
    if (t.dataset.act === 'hide') { send({ cmd: 'nt-set', key: 'newtab_companion', value: false }); closePanel(); return setTimeout(() => window.__refresh && __refresh(), 300); }
    if (t.dataset.act === 'sound') { st.mute = !st.mute; t.textContent = st.mute ? 'Sound: off' : 'Sound: on'; save(); if (!st.mute) sound('pet'); return; }
    if (t.dataset.act === 'rename') {
      const n = panel.querySelector('.cname b'); if (!n) return;
      n.outerHTML = `<input id="crename" maxlength="16" value="${esc(st.name)}" spellcheck="false" aria-label="New name">`;
      const i = panel.querySelector('#crename'); i.focus(); i.select(); i.onblur = rename;
    }
  }
  function rename() {
    const i = panel && panel.querySelector('#crename'); if (!i || !st) return;
    st.name = i.value.trim().slice(0, 16) || st.name; i.onblur = null; save(); updTop();
  }
  function adopt() {
    const i = panel.querySelector('#cname');
    st = fresh(i ? i.value : 'Cub'); earn(); save(); renderPanel(); updChip();
    show('hatch', 'Thank you! Feed me and I will hatch.');
  }
  function idleLook() {
    clearInterval(idleT);
    idleT = setInterval(() => {
      if (!panel || !st) return clearInterval(idleT);
      tick++;
      if (tick % 4 === 0) { const svg = panel.querySelector('.cslot svg'); if (svg && !busy) { svg.classList.add(pick(['lookl', 'lookr', 'bounce'])); setTimeout(() => svg && svg.classList.remove('lookl', 'lookr', 'bounce'), 1300); } }
      if (tick % 9 === 0) say2();
      if (tick % 15 === 0) updTop();
    }, 1500);
  }
  function openPanel() {
    if (panel) return closePanel();
    loadState().then(() => {
      if (st) { earn(); celebrate(); lately = Math.min(st.unseen, 8); st.unseen = 0; save(); }
      build();
      if (st && st.news.length === 0 && isBirthday()) show('birthday');
      updChip();
    });
  }
  function closePanel() {
    if (!panel) return;
    clearInterval(idleT); clearTimeout(busy); busy = 0;
    const p = panel; panel = null; p.classList.remove('on'); setTimeout(() => p.remove(), 180);
    lately = 0;
  }
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && panel) closePanel(); });
  document.addEventListener('pointerdown', (e) => { if (panel && !panel.contains(e.target) && !(chip && chip.contains(e.target))) closePanel(); }, true);

  /* ------------------------------------------------------------------ the corner button */
  function updChip() {
    if (!chip) return;
    const got = st ? earned() % EVERY : 0;
    chip.style.setProperty('--p', st ? (got / EVERY) * 100 : 0);
    chip.innerHTML = (st ? pet({ stage: stage(), eyes: 'open', mouth: 'smile', hat: isBirthday(), grey: ageDays() >= 365, glasses: ageDays() >= 1095, view: stage() === 0 ? '30 40 100 110' : '22 6 116 100' }) : pet({ stage: 0, view: '30 40 100 110' })) + (st && st.unseen > 0 && !panel ? `<u>${st.unseen > 9 ? '9+' : st.unseen}</u>` : '');
    chip.title = st ? `${st.name}, your companion` + (st.unseen > 0 ? ` (${st.unseen} new treat${st.unseen === 1 ? '' : 's'})` : '') : 'A wolf egg is waiting for you';
    chip.setAttribute('aria-label', chip.title);
  }
  function ensureChip() {
    if (chip) return;
    chip = document.createElement('button');
    chip.id = 'cchip'; chip.type = 'button'; chip.className = 'cchipbtn';
    chip.onclick = openPanel;
    document.body.appendChild(chip);
  }
  function removeChip() { if (chip) { chip.remove(); chip = null; } if (panel) { panel.remove(); panel = null; clearInterval(idleT); } }

  /* The page calls this after every state read. */
  async function sync(S) {
    const cfg = (S && S.settings) || {};
    enabled = cfg.newtab_companion !== false && !(S && S.kid) && !document.body.classList.contains('private');
    allTime = (S && S.shields && (S.shields.allTime || S.shields.total)) || 0;
    if (!enabled) { removeChip(); return; }
    if (!loaded) await loadState();
    ensureChip();
    if (st && earn()) save();
    if (st) { const was = st.months + '|' + st.years; celebrate(); if (was !== st.months + '|' + st.years) save(); }
    updChip();
    if (panel && st) { updTop(); }
  }
  addEventListener('focus', () => { if (loaded && !panel && !dirty) loadState().then(() => { updChip(); }); });
  window.companion = {
    sync,
    // For tests: look at and drive the companion without the screen.
    _t: { get st() { return st; }, set now(f) { nowFn = f; }, feed, buy, earn, save, touchStreak, celebrate, stageOf, CUM, STAGES, FOOD, LIST, REACT, pet, fresh, set st2(v) { st = v; }, set blocks(n) { allTime = n; }, ageText, nextBirthday, isBirthday, fullness, bones, open: openPanel, adopt },
  };
})();
