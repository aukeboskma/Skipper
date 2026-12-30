// Text lists: looking up in the browser, and a list from and to a table
// (apps/skipper-runtime/web/texts.js and texts-file.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');

const web = path.join(__dirname, '../../apps/skipper-runtime/web');
const texts = require(path.join(web, 'texts.js'));
const file = require(path.join(web, 'texts-file.js'));

test('a number has a text, or none', () => {
  let told = 0; texts.onChange(() => told++);
  texts.set({ Reasons: { 7: 'Empty' }, TA1: { 10: 'Own' }, Tank: { 10: 'Fill', 20: 'Rinse' }, '*': { 30: 'Wait' } });
  assert.equal(told, 1);
  assert.equal(texts.text('Reasons', 7), 'Empty');
  assert.equal(texts.text('Reasons', '7'), 'Empty');
  for (const v of [8, 7.5, null, undefined, '', 'toString', NaN]) assert.equal(texts.text('Reasons', v), '', String(v));
  assert.equal(texts.text('constructor', 1), '');
  assert.deepEqual([10, 20, 30, 40].map(n => texts.step('TA1', 'Tank', n)), ['Own', 'Rinse', 'Wait', '']);
});

test('a table goes out and comes back the same', () => {
  const lists = [{ name: 'Reasons', texts: { 7: { en: 'Empty; "really"', nl: 'Leeg' }, 12: { en: '=1+1' } }, phases: { 7: { en: 'Stop' } } }];
  const { lists: back, errors } = file.parse(file.table(lists), 'en');
  assert.deepEqual(errors, []);
  assert.deepEqual([...back.values()], lists);
});

test('a table from Excel or a query', () => {
  const { lists, errors } = file.parse('TextID,Description\n1,"Tank, full"\n2,Empty\n', 'nl', 'Reasons');
  assert.deepEqual(errors, []);
  assert.deepEqual(lists.get('Reasons').texts, { 1: { nl: 'Tank, full' }, 2: { nl: 'Empty' } });
  assert.deepEqual(file.parse('list;number;en\nA;x;Text\nA;1.5;Text\n;3;Text', 'en').errors.map(e => e.slice(0, 2)), [[2, 'number'], [3, 'number'], [4, 'no_name']]);
  assert.deepEqual(file.parse('en;nl\na;b', 'en').errors.map(e => e[1]), ['no_number', 'no_list']);
});

test('adding a file keeps the rest, replacing does not', () => {
  const have = { name: 'A', texts: { 1: { en: 'One', nl: 'Een' }, 2: { en: 'Two' } }, phases: { 2: { en: 'P' } } };
  const from = { name: 'A', texts: { 1: { en: 'First' }, 3: { en: 'Three' } }, phases: {} };
  const add = file.merge(have, from, false), all = file.merge(have, from, true);
  assert.deepEqual(add.count, { added: 1, changed: 1, removed: 0 });
  assert.deepEqual(add.list.texts[1], { en: 'First', nl: 'Een' });
  assert.deepEqual(all.count, { added: 1, changed: 1, removed: 1 });
  assert.deepEqual(all.list, from);
  assert.deepEqual(file.merge(have, have, true).count, { added: 0, changed: 0, removed: 0 });
});
