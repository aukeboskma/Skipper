// A value redraws only the shapes that use it, also in a symbol with many embedded graphics
// (apps/skipper-runtime/web/hmi-render.js with hmi-draw.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const web = path.join(__dirname, '../../apps/skipper-runtime/web');

/** The little of the DOM that drawing uses. `made` counts the nodes. */
function page() {
  let made = 0; const frames = [];
  class Node {
    constructor(name) { made++; this.nodeName = name; this.nodeType = 1; this.map = new Map(); this.childNodes = []; this.parentNode = null; this.isConnected = true; this.dataset = {}; this.classList = { add: c => this.setAttribute('class', ((this.getAttribute('class') || '') + ' ' + c).trim()), remove() { } }; }
    get attributes() { return [...this.map].map(([name, value]) => ({ name, value })); }
    getAttribute(k) { return this.map.has(k) ? this.map.get(k) : null; }
    setAttribute(k, v) { this.map.set(k, String(v)); }
    hasAttribute(k) { return this.map.has(k); }
    removeAttribute(k) { this.map.delete(k); }
    appendChild(n) { n.remove(); n.parentNode = this; this.childNodes.push(n); return n; }
    remove() { const p = this.parentNode; if (p) p.childNodes.splice(p.childNodes.indexOf(this), 1); this.parentNode = null; }
    replaceWith(n) { n.remove(); const p = this.parentNode; p.childNodes[p.childNodes.indexOf(this)] = n; n.parentNode = p; this.parentNode = null; }
    querySelector() { for (const c of this.childNodes) { if (c.nodeType !== 1) continue; if (c.hasAttribute('data-parts')) return c; const d = c.querySelector(); if (d) return d; } return null; }
    set textContent(t) { this.childNodes = t === '' ? [] : [{ nodeType: 3, nodeName: '#text', data: String(t), remove() { } }]; }
    dump() { return [this.nodeName, [...this.map].filter(([k]) => k !== 'clip-path' && k !== 'id').sort().join(';'), this.childNodes.map(c => c.dump ? c.dump() : c.data)]; }
  }
  const document = { createElementNS: (_, n) => new Node(n), documentElement: new Node('html'), getElementsByClassName: () => [] };
  const window = { document, requestAnimationFrame: f => frames.push(f), SkipperTheme: { css: v => v, hex: v => v, ink: () => '#fff', isRef: () => false } };
  window.window = window;
  const box = vm.createContext(Object.assign(window, { performance, setInterval() { }, console }));
  for (const f of ['hmi-expr.js', 'hmi-render.js', 'hmi-draw.js']) vm.runInContext(fs.readFileSync(path.join(web, f), 'utf8'), box);
  return { H: window.SkipperHMI, svg: () => new Node('svg'), run: () => { while (frames.length) frames.shift()(); }, count: f => { const m = made; f(); return made - m; } };
}

const shapes = [
  ...Array.from({ length: 500 }, (_, i) => ({ id: 'fixed' + i, type: 'rect', x: i, y: 0, w: 5, h: 5, fill: '#ccc' })),
  { id: 'a', type: 'rect', x: 0, y: 0, w: 5, h: 5, fill: '#fff', visibleWhen: [{ tag: 'V1.Fault', op: '==', value: true }] },
  { id: 'b', type: 'text', x: 0, y: 0, expr: '{T1.PV} + {T2.PV}' },
  { id: 'c', type: 'rect', x: 0, y: 0, w: 5, h: 5, anim: [{ type: 'color', rules: [{ when: [{ expr: '{T2.PV} > 5' }], color: '#f00' }], else: '#0f0' }] },
  { id: 'd', type: 'rect', x: 9, y: 0, w: 5, h: 5, fill: '#ccc' },
];
const doc = { width: 100, height: 100, layers: [{ id: 'l', name: 'l' }], elements: [{ id: 'e', type: 'symbol', symbol: 'Back', layer: 'l', x: 0, y: 0, w: 100, h: 100, label: { show: false } }] };
function display() {
  const p = page(), values = new Map([['T1.PV', { v: 1, good: true }], ['T2.PV', { v: 2, good: true }]]);
  const ctx = { value: t => values.get(t), lib: { symbols: { Back: { w: 100, h: 100, shapes } } } }, svg = p.svg();
  const view = p.H.renderDisplay(svg, doc, ctx);
  const set = (tag, v) => { values.set(tag, { v, good: true }); view.redraw([tag]); p.run(); };
  const full = () => { const s = p.svg(); p.H.renderDisplay(s, doc, Object.assign({}, ctx)); return s.dump(); };
  return { ...p, svg, view, set, full };
}

test('changed values give the same picture as drawing everything', () => {
  const d = display();
  for (const [t, v] of [['V1.Fault', true], ['T1.PV', 7], ['T2.PV', 9], ['V1.Fault', false], ['T2.PV', 1], ['V1.Fault', true]]) {
    d.set(t, v); assert.deepEqual(d.svg.dump(), d.full());
  }
});

test('one value does not draw the rest of the symbol again', () => {
  const d = display();
  assert.ok(d.count(() => d.view.redrawAll() || d.run()) > 500);
  assert.ok(d.count(() => d.set('V1.Fault', true)) < 6);
});

test('an object with a list of its own never shows a step text of its template', () => {
  const { H } = page(), lists = { Slow: { 2: 'Fill slowly' } };
  const ctx = {
    tags: new Map([['TA1.StepNo', {}], ['TA2.StepNo', { text_list: 'Slow' }]]),
    listText: (l, v) => lists[l]?.[v] || '', stepText: (o, v) => ({ 2: 'Rinse', 3: 'Fill' })[v] || '',
  };
  assert.deepEqual([2, 3].map(v => H.stepOf('TA1', 'TA1.StepNo', v, ctx)), ['Rinse', 'Fill']);
  assert.deepEqual([2, 3].map(v => H.stepOf('TA2', 'TA2.StepNo', v, ctx)), ['Fill slowly', '']);
});
