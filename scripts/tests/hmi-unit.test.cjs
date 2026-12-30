// Phases of a unit on a faceplate (apps/skipper-runtime/web/hmi-unit.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const file = path.join(__dirname, '../../apps/skipper-runtime/web/hmi-unit.js');

function unit() {
  const any = new Proxy({}, { get: (_, k) => typeof k === 'symbol' ? () => '' : any });
  const window = { SkipperHMI: { C: any, CONTROLS: {}, BUILTIN_FACEPLATES: {}, L: (o, k) => o[k], tagOf: (o, a) => `${o}.${a}` } };
  const document = { createElement: () => ({}), head: { append() { } } };
  const T = k => k;
  vm.runInContext(fs.readFileSync(file, 'utf8'), vm.createContext({ window, document, T, console }));
  return window.SkipperHMI.unit;
}

const objects = new Map(['Fill', 'CIP', 'Agit', 'Cool', 'Empt'].map(k => [`TA1_${k}`, { name: `TA1_${k}`, parent: 'TA1', template: 'Phase', templates: ['Phase'] }]));

test('the phase board follows the order of `phases`', () => {
  const keys = only => Array.from(unit().phasesOf('TA1', { objects }, 'Phase', only), p => p.key);
  assert.deepEqual(keys(['Fill', 'Agit', 'Empt', 'CIP']), ['Fill', 'Agit', 'Empt', 'CIP']);
  assert.deepEqual(keys(), ['CIP', 'Cool', 'Agit', 'Empt', 'Fill']);
});
