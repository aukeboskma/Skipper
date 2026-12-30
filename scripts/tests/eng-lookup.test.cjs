'use strict';
const test = require('node:test'), assert = require('node:assert/strict');
const fs = require('node:fs'), path = require('node:path');
const html = fs.readFileSync(path.join(__dirname, '../../apps/skipper-runtime/web/eng.html'), 'utf8');
const code = html.slice(html.indexOf('const lookups ='), html.indexOf('function status(kind, name)'));

function editor(instances) {
  const S = { model: { instances }, pending: { instances: new Map() }, deleted: { instances: new Set() } };
  const compares = { count: 0 };
  const order = new Intl.Collator('en', { numeric: true });
  const I18n = { compare: (a, b) => { compares.count++; return order.compare(a, b); } };
  return { S, compares, ...new Function('S', 'I18n', code + 'return { list, find, saved };')(S, I18n) };
}
const names = l => l.map(o => o.name);

test('local changes are part of the list, also after a reload', () => {
  const { S, list, find, saved } = editor([{ name: 'TA10' }, { name: 'TA9' }, { name: 'TA1' }]);
  assert.deepEqual(names(list('instances')), ['TA1', 'TA9', 'TA10']);
  S.pending.instances.set('TA5', { name: 'TA5' });
  S.pending.instances.set('TA9', { name: 'TA9', changed: true });
  S.deleted.instances.add('TA1');
  assert.deepEqual(names(list('instances')), ['TA5', 'TA9', 'TA10']);
  assert.equal(find('instances', 'TA9').changed, true);
  assert.equal(saved('instances', 'TA9').changed, undefined);
  assert.equal(find('instances', 'TA1'), undefined);
  assert.equal(saved('instances', 'TA1').name, 'TA1');
  S.pending.instances.clear(); S.deleted.instances.clear();
  S.model = { instances: [{ name: 'TA2' }] };
  assert.deepEqual(names(list('instances')), ['TA2']);
  assert.equal(find('instances', 'TA9'), undefined);
});

test('looking up an object does not sort the plant again', () => {
  const { compares, list, find } = editor(Array.from({ length: 5000 }, (_, i) => ({ name: 'TA' + (i * 7919) % 5000 })));
  list('instances');
  const once = compares.count;
  for (let i = 0; i < 5000; i++) assert.equal(find('instances', 'TA' + i).name, 'TA' + i);
  list('instances');
  assert.equal(compares.count, once);
});
