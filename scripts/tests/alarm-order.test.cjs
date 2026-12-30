// The live alarm list stays sorted without sorting everything again (web/alarms.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const file = path.join(__dirname, '../../apps/skipper-runtime/web/alarms.js');

/** alarms.js in a page without a screen; `receive` is a message of the server. */
function page() {
  const node = () => ({ append() { }, setAttribute() { }, addEventListener() { }, style: {} });
  let socket;
  const window = {};
  vm.runInNewContext(fs.readFileSync(file, 'utf8'), {
    window, console, setTimeout: () => 0, setInterval: () => 0, addEventListener() { }, location: { protocol: 'http:', host: 'x' },
    document: { createElement: node, head: node(), body: node(), addEventListener() { } },
    WebSocket: class { constructor() { socket = this; } },
  });
  return { A: window.SkipperAlarms, receive: m => socket.onmessage({ data: JSON.stringify(m) }) };
}

test('after any series of changes the lists are as a full sort would give them', () => {
  const { A, receive } = page();
  let seed = 7;
  const rnd = n => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
  const now = new Map(), phases = ['active_unacked', 'active_acked', 'returned_unacked', 'normal'];
  const alarm = i => ({ tag: 'V' + i + '.Fault', alarm: 'Fault', object: 'V' + i, priority: 1 + rnd(4) * 250, phase: phases[rnd(4)], raised_at: '2026-01-01T00:00:' + String(rnd(60)).padStart(2, '0'), shelved: rnd(9) ? null : { until: 'x' } });
  const send = (n, full) => {
    const set = Array.from({ length: n }, () => alarm(rnd(400))), del = full ? [] : Array.from({ length: rnd(4) }, () => ['V' + rnd(400) + '.Fault', 'Fault']);
    if (full) now.clear();
    set.forEach(a => now.set(a.tag, a)); del.forEach(d => now.delete(d[0]));
    receive({ full, set, del });
  };
  const un = a => +a.phase.endsWith('unacked'), str = (a, b) => a < b ? -1 : a > b ? 1 : 0;
  const urgent = (a, b) => un(b) - un(a) || a.priority - b.priority || str(b.raised_at, a.raised_at) || str(a.tag, b.tag);
  const newest = (a, b) => un(b) - un(a) || str(b.raised_at, a.raised_at) || urgent(a, b);
  const same = () => {
    const on = [...now.values()].filter(a => !a.shelved && a.phase !== 'normal');
    assert.deepEqual([...A.active()].map(a => a.tag + a.phase), on.sort(urgent).map(a => a.tag + a.phase));
    assert.deepEqual([...A.latest()].map(a => a.tag + a.phase), on.sort(newest).map(a => a.tag + a.phase));
  };
  send(600, true); same();
  // Sometimes several messages before anybody reads, and once a new full list.
  for (let i = 0; i < 200; i++) { send(1 + rnd(12), false); if (i === 120) send(300, true); if (rnd(3)) same(); }
  same();
});

test('without changes the same list comes back', () => {
  const { A, receive } = page();
  receive({ full: true, set: [{ tag: 'A.X', alarm: 'X', object: 'A', priority: 1, phase: 'active_unacked', raised_at: '1' }] });
  assert.equal(A.active(), A.active());
});
