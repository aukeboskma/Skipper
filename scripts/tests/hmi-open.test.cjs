// Which display the viewer opens first (apps/skipper-runtime/web/hmi-open.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { first } = require('../../apps/skipper-runtime/web/hmi-open.js');

const d = (name, more) => ({ kind: 'display', name, released: '1.0.0', ...more });
const docs = [{ kind: 'layout', name: 'Room', released: '1.0.0' }, d('Alarms'), d('Overview', { home: true }), d('Tanks'), d('Draft', { released: null })];
const saved = (name, user = 'jan') => JSON.stringify({ user, name });

test('the address, then the last display, then the layout, then the mark, then any', () => {
  const all = { asked: 'Asked', user: 'jan', saved: saved('Tanks'), start: 'Alarms' };
  assert.equal(first(docs, all), 'Asked');
  assert.equal(first(docs, { ...all, asked: null }), 'Tanks');
  assert.equal(first(docs, { user: 'jan', start: 'Alarms' }), 'Alarms');
  assert.equal(first(docs, { user: 'jan' }), 'Overview');
  assert.equal(first([d('B'), d('C')], {}), 'B');
  assert.equal(first([], {}), null);
});

test('what is gone, not released or of somebody else is skipped', () => {
  assert.equal(first(docs, { user: 'jan', saved: saved('Gone'), start: 'Tanks' }), 'Tanks');
  assert.equal(first(docs, { user: 'jan', saved: saved('Tanks', 'piet'), start: 'Alarms' }), 'Alarms');
  assert.equal(first(docs, { user: 'jan', saved: 'no json', start: 'Draft' }), 'Overview');
});
