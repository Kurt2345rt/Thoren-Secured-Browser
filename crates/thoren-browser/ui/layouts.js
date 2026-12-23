/* The layouts: their names, and small drawings of them. Settings and the new tab page's Customize
   panel both use these, so they always show the same thing. */
window.ThorenLayouts = (() => {
  // Left, top, width and height in percent, and what the piece is.
  const DRAW = {
    classic: [[0, 0, 100, 14, 'bar'], [3, 4, 18, 10, 'tab on'], [22, 4, 18, 10, 'tab'], [0, 14, 100, 13, 'tool'], [20, 17, 60, 7, 'field'], [0, 27, 100, 8, 'tool'], [4, 29, 9, 4, 'chip'], [15, 29, 9, 4, 'chip'], [26, 29, 9, 4, 'chip'], [3, 39, 94, 56, 'page']],
    soft: [[0, 0, 100, 16, 'bar'], [3, 4, 18, 9, 'tab on'], [23, 4, 18, 9, 'tab'], [43, 4, 18, 9, 'tab'], [0, 16, 100, 13, 'tool'], [22, 19, 56, 7, 'field round'], [0, 29, 100, 8, 'tool'], [4, 31, 9, 4, 'chip'], [15, 31, 9, 4, 'chip'], [3, 41, 94, 54, 'page']],
    sidebar: [[0, 0, 100, 100, 'bar'], [0, 0, 26, 100, 'tool'], [4, 5, 13, 6, 'text'], [3, 15, 20, 8, 'tab on'], [3, 27, 9, 8, 'tab'], [14, 27, 9, 8, 'tab'], [3, 40, 20, 6, 'tab'], [3, 49, 20, 6, 'tab'], [3, 74, 16, 4, 'chip'], [3, 82, 16, 4, 'chip'], [3, 90, 16, 4, 'chip'], [29, 4, 68, 12, 'tool'], [40, 7, 44, 6, 'field'], [28, 19, 70, 77, 'page round']],
    side: [[0, 0, 100, 100, 'bar'], [23, 4, 74, 12, 'tool'], [34, 7, 50, 6, 'field'], [3, 8, 17, 9, 'tab on'], [3, 20, 17, 7, 'tab'], [3, 30, 17, 7, 'tab'], [3, 40, 17, 7, 'tab'], [23, 19, 74, 76, 'page round']],
    right: [[0, 0, 100, 100, 'bar'], [3, 4, 74, 12, 'tool'], [14, 7, 50, 6, 'field'], [80, 8, 17, 9, 'tab on'], [80, 20, 17, 7, 'tab'], [80, 30, 17, 7, 'tab'], [80, 40, 17, 7, 'tab'], [3, 19, 74, 76, 'page round']],
    rail: [[0, 0, 100, 100, 'bar'], [11, 3, 86, 10, 'tool'], [28, 5, 52, 6, 'field'], [2.5, 6, 6, 9, 'tab on'], [2.5, 19, 6, 9, 'tab'], [2.5, 32, 6, 9, 'tab'], [2.5, 45, 6, 9, 'tab'], [11, 16, 86, 80, 'page round']],
    floating: [[0, 0, 100, 100, 'bar'], [28, 4, 68, 15, 'tool'], [44, 8, 36, 7, 'field'], [4, 10, 20, 11, 'tab on'], [4, 25, 20, 9, 'tab'], [4, 38, 20, 9, 'tab'], [28, 23, 68, 72, 'page rounder']],
    compact: [[0, 0, 100, 10, 'bar'], [3, 3, 15, 7, 'tab on'], [19, 3, 15, 7, 'tab'], [35, 3, 15, 7, 'tab'], [0, 10, 100, 9, 'tool'], [26, 12, 48, 5, 'field'], [0, 19, 100, 81, 'page']],
    comfy: [[0, 0, 100, 18, 'bar'], [3, 5, 27, 13, 'tab on'], [31, 5, 27, 13, 'tab'], [0, 18, 100, 17, 'tool'], [18, 21, 64, 11, 'field'], [0, 35, 100, 10, 'tool'], [4, 37, 12, 6, 'chip'], [19, 37, 12, 6, 'chip'], [3, 49, 94, 46, 'page']],
    'side-icons': [[0, 0, 100, 100, 'bar'], [0, 0, 100, 14, 'tool'], [3, 20, 7, 9, 'tab on'], [3, 33, 7, 9, 'chip'], [3, 46, 7, 9, 'chip'], [3, 59, 7, 9, 'chip'], [3, 82, 7, 9, 'chip'], [14, 18, 83, 78, 'page round']],
    'side-labels': [[0, 0, 100, 100, 'bar'], [0, 0, 100, 14, 'tool'], [3, 19, 9, 9, 'tab on'], [3, 30, 9, 3, 'text'], [3, 39, 9, 9, 'chip'], [3, 50, 9, 3, 'text'], [3, 59, 9, 9, 'chip'], [3, 70, 9, 3, 'text'], [3, 80, 9, 9, 'chip'], [3, 91, 9, 3, 'text'], [15, 18, 82, 78, 'page round']],
    'side-grid': [[0, 0, 100, 100, 'bar'], [0, 0, 100, 14, 'tool'], [3, 19, 16, 5, 'text'], [3, 28, 7.500, 13, 'tab on'], [11.500, 28, 7.500, 13, 'chip'], [20, 28, 7.500, 13, 'chip'], [3, 44, 7.500, 13, 'chip'], [11.500, 44, 7.500, 13, 'chip'], [20, 44, 7.500, 13, 'chip'], [3, 66, 24.500, 6, 'chip'], [3, 76, 24.500, 6, 'chip'], [3, 86, 24.500, 6, 'chip'], [31, 18, 66, 78, 'page round']],
    'side-float': [[0, 0, 100, 100, 'bar'], [0, 0, 100, 14, 'tool'], [3, 19, 9, 76, 'card'], [4.500, 24, 6, 9, 'tab on'], [4.500, 37, 6, 9, 'chip'], [4.500, 50, 6, 9, 'chip'], [4.500, 63, 6, 9, 'chip'], [15, 18, 82, 78, 'page round']],
    'side-wide': [[0, 0, 100, 100, 'bar'], [0, 0, 100, 14, 'tool'], [3, 18, 16, 6, 'text'], [3, 29, 24, 9, 'tab on'], [3, 42, 24, 7, 'chip'], [3, 53, 24, 7, 'chip'], [3, 64, 24, 7, 'chip'], [3, 84, 24, 7, 'chip'], [31, 18, 66, 78, 'page round']],
    'home-center': [[44, 12, 12, 14, 'logo'], [24, 34, 52, 12, 'field round'], [33, 56, 8, 12, 'chip'], [46, 56, 8, 12, 'chip'], [59, 56, 8, 12, 'chip'], [28, 80, 44, 9, 'card']],
    'home-minimal': [[24, 42, 52, 13, 'field round']],
    'home-left': [[8, 14, 24, 14, 'text'], [8, 36, 42, 12, 'field round'], [8, 58, 8, 12, 'chip'], [20, 58, 8, 12, 'chip'], [32, 58, 8, 12, 'chip'], [8, 80, 36, 9, 'card']],
    'home-right': [[68, 14, 24, 14, 'text'], [50, 36, 42, 12, 'field round'], [60, 58, 8, 12, 'chip'], [72, 58, 8, 12, 'chip'], [84, 58, 8, 12, 'chip'], [56, 80, 36, 9, 'card']],
    'home-top': [[24, 9, 24, 9, 'text'], [66, 9, 10, 9, 'text'], [24, 23, 52, 12, 'field round'], [33, 41, 8, 12, 'chip'], [46, 41, 8, 12, 'chip'], [59, 41, 8, 12, 'chip']],
    'home-split': [[8, 34, 28, 16, 'text'], [10, 56, 22, 8, 'card'], [46, 32, 46, 12, 'field round'], [52, 52, 8, 12, 'chip'], [65, 52, 8, 12, 'chip'], [78, 52, 8, 12, 'chip']],
    'home-corner': [[26, 32, 48, 12, 'field round'], [6, 74, 26, 18, 'text'], [42, 66, 52, 26, 'card']],
    'home-tiles': [[24, 9, 52, 12, 'field round'], [18, 31, 18, 27, 'card'], [41, 31, 18, 27, 'card'], [64, 31, 18, 27, 'card'], [18, 64, 18, 27, 'card'], [41, 64, 18, 27, 'card'], [64, 64, 18, 27, 'card']],
    'home-dock': [[36, 14, 28, 22, 'text'], [24, 58, 52, 12, 'field round'], [30, 76, 40, 16, 'card'], [34, 79, 7, 10, 'chip'], [46.5, 79, 7, 10, 'chip'], [59, 79, 7, 10, 'chip']],
    'home-dashboard': [[42, 7, 16, 9, 'text'], [26, 21, 48, 10, 'field round'], [6, 42, 27, 50, 'card'], [36.5, 42, 27, 50, 'card'], [67, 42, 27, 50, 'card']],
  };
  const HOMES = [['center', 'Centred', 'Logo, search and your sites in the middle'], ['minimal', 'Just search', 'A clock and a search box, nothing else'], ['left', 'Left column', 'Everything on the left, the scene gets the rest'], ['right', 'Right column', 'Everything on the right'], ['top', 'Top', 'Search up high, the scene below'], ['split', 'Split', 'Clock on one side, search and sites on the other'], ['corner', 'Lock screen', 'A big clock in the corner'], ['tiles', 'Big icons', 'Your sites as large tiles'], ['dock', 'Dock', 'A big clock, with search and sites at the bottom'], ['dashboard', 'Dashboard', 'Weather, calendar and news up front']];
  const SIDES = [['icons', 'Icons', 'A narrow strip of icons', 'side-icons'], ['labels', 'Icons with labels', 'Names under each icon', 'side-labels'], ['names', 'With names', 'A wide list, in named groups', 'side-wide'], ['grid', 'App tiles', 'Your apps as big tiles', 'side-grid'], ['float', 'Floating dock', 'A rounded strip off the edge', 'side-float']];
  const thumb = (key) => (DRAW[key] || []).map(([x, y, w, h, kind]) => '<i class="d-' + kind.split(' ').join(' d-') + '" style="left:' + x + '%;top:' + y + '%;width:' + w + '%;height:' + h + '%"></i>').join('');
  return { HOMES, SIDES, thumb };
})();
