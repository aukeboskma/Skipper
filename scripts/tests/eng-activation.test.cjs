// The editor of the activation matrix (apps/skipper-runtime/web/eng-activation.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');

const { cycle, steps } = require(path.join(__dirname, '../../apps/skipper-runtime/web/eng-activation.js'));

test('a click goes from off to on to sometimes and back', () => {
  const row = { tag: 'PV1', on: [1, 3] };
  cycle(row, 2); assert.deepEqual(row, { tag: 'PV1', on: [1, 2, 3] });
  cycle(row, 2); assert.deepEqual(row, { tag: 'PV1', on: [1, 3], sometimes: [2] });
  cycle(row, 2); assert.deepEqual(row, { tag: 'PV1', on: [1, 3] });
});

test('the steps are those of the texts and those of the matrix', () => {
  assert.deepEqual(steps([1, 10, 2], [{ tag: 'PV1', on: [12], sometimes: [3] }, { tag: 'PV2' }], [5]), [1, 2, 3, 5, 10, 12]);
});
