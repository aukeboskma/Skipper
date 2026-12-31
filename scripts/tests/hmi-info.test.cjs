// The steps of a unit (apps/skipper-runtime/web/hmi-info.js).
const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');

const web = path.join(__dirname, '../../apps/skipper-runtime/web');
const { programs } = require(path.join(web, 'hmi-info.js'));
const texts = require(path.join(web, 'texts.js'));

texts.set({ Batch: { 10: 'Store' }, Fill: { 2: 'Fill', 1: 'Open' }, Slow: { 1: 'Slowly' }, TA1_CIP: { 3: 'Own' }, Phase_CIP: { 3: 'Rinse', 4: 'Drain' }, '*': { 9: 'Wait' } });
const map = list => new Map(list.map(x => [x.name, x]));
const plant = {
  numbers: texts.numbers,
  objects: map([
    { name: 'TA1', template: 'Tank', parent: 'Area' }, { name: 'Area', template: 'Area' },
    { name: 'TA1_Fill', template: 'Phase_Fill', parent: 'TA1' }, { name: 'TA1_CIP', template: 'Phase_CIP', parent: 'TA1' },
    { name: 'TA1_X', template: 'Phase_X', parent: 'TA2' },
  ]),
  tags: map([
    { name: 'TA1.CIP_StepNo' }, { name: 'TA1.Fill_StepNo', text_list: 'Fill' }, { name: 'TA1.StepNo', text_list: 'Batch' }, { name: 'TA1.Heat_StepNo' },
    { name: 'TA1.Fill_State' }, { name: 'TA1_Fill.StepNo', text_list: 'Slow' }, { name: 'TA1_Fill.State' }, { name: 'TA1_CIP.StepNo' },
    { name: 'TA1_X.StepNo' }, { name: 'TA10.StepNo', text_list: 'Batch' }, { name: 'TA1.Level' },
  ]),
};

test('every program of a unit once, the unit itself first', () => {
  const all = programs('TA1', plant);
  assert.deepEqual(all.map(p => [p.key, p.tag, p.state]), [
    ['', 'TA1.StepNo', null], ['CIP', 'TA1_CIP.StepNo', null], ['Fill', 'TA1_Fill.StepNo', 'TA1_Fill.State'], ['Heat', 'TA1.Heat_StepNo', null]]);
  // An area does not show the steps of its units.
  assert.deepEqual(programs('Area', plant), []);
});

test('the texts come from the same lists as the current step', () => {
  const of = key => programs('TA1', plant).find(p => p.key === key).steps;
  assert.deepEqual(of(''), [[10, 'Store']]);
  assert.deepEqual(of('Fill'), [[1, 'Slowly']]); // only its own list, not the one of the template
  assert.deepEqual(of('CIP'), [[3, 'Own'], [4, 'Drain']]); // the object goes before the template
  assert.deepEqual(of('Heat'), [[9, 'Wait']]);
});
