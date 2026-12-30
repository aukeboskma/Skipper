'use strict';
// Small line drawings for buttons and states. The text goes in the title, which also is what
// a screen reader says.
const ICONS = {
  terminal: ['M4 5h16v14H4z', 'M7.5 9.5l3 2.5-3 2.5', 'M13 15h4'],
  restart: ['M19.5 12a7.5 7.5 0 1 1-2.4-5.5L19.5 9', 'M19.5 4v5h-5'],
  update: ['M12 4v11', 'M7.5 10.5L12 15l4.5-4.5', 'M5 19.5h14'],
  switch: ['M4 8.5h15', 'M15 4.5l4 4-4 4', 'M20 15.5H5', 'M9 11.5l-4 4 4 4'],
  good: ['M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17', 'M8 12.3l2.8 2.8L16 9.6'],
  old: ['M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 1 0 0-17', 'M12 16.5v-9', 'M8.5 11L12 7.5l3.5 3.5'],
};
function icon(name) {
  const make = (tag, attrs) => {
    const n = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
    return n;
  };
  const svg = make('svg', { viewBox: '0 0 24 24', class: 'icon', 'aria-hidden': 'true' });
  svg.append(...ICONS[name].map(d => make('path', { d })));
  return svg;
}
