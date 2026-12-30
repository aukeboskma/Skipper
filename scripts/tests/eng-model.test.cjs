'use strict';
const test = require('node:test'), assert = require('node:assert/strict');
const M = require('../../apps/skipper-runtime/web/eng-model.js');
const model = (instances, templates = []) => ({ templates, instances, devices: [] });
const names = l => l.map(o => o.name);

test('after the first time only the changes are asked and merged', async () => {
  const asked = [], answers = [
    { node: 'n', mark: 10, deployment: 1, deployed: { instances: { A: '1.0.0' } }, model: model([{ name: 'A', v: 1 }, { name: 'B', v: 1 }, { name: 'C', v: 1 }], [{ name: 'T' }]) },
    { node: 'n', mark: 20, deployment: 1, removed: { templates: [], instances: ['C'], devices: [] }, model: model([{ name: 'B', v: 2 }, { name: 'D', v: 1 }]) },
    { node: 'n', mark: 30, deployment: 2, deployed: { instances: {} }, model: model([]) },
  ];
  const api = async path => { asked.push(path); return answers[asked.length - 1]; };
  const first = await M.load(api), second = await M.load(api, { node: 'n' });
  assert.deepEqual(asked, ['/api/eng/model', '/api/eng/model?node=n&since=10&deployment=1']);
  assert.deepEqual(second.model.instances, [{ name: 'A', v: 1 }, { name: 'B', v: 2 }, { name: 'D', v: 1 }]);
  assert.deepEqual(second.deployed, first.deployed);
  assert.equal(second.model.templates, first.model.templates);
  // The old lists stay as they were: an index was made of them.
  assert.deepEqual(names(first.model.instances), ['A', 'B', 'C']);
  await M.load(api, { all: true });
  assert.equal(asked[2], '/api/eng/model');
  assert.equal(M.now().deployment, 2);
});
