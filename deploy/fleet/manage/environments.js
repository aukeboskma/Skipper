'use strict';
// Which VM belongs to which environment. The list comes from skipper_environments.py.

function renderEnvironments() {
  const v = state.vms, found = v?.environments, box = $('#environments');
  $('#environments-section').hidden = !found;
  if (!found) return;
  const link = (url, text, cls) => el('a', { class: cls, href: url, target: '_blank', rel: 'noopener' }, text);
  const row = e => el('tr', {},
    el('td', {}, el('b', {}, e.name || t('env.main')), e.kind && el('div', { class: 'small muted' }, t('env.' + e.kind)),
      ['stopped', 'problem'].includes(e.state) && el('div', { class: 'small ' + (e.state === 'problem' ? 'bad' : 'muted') }, t('env.' + e.state))),
    el('td', {}, ...e.screens.flatMap((s, i) => [i ? ', ' : null, e.state === 'stopped' ? s.vm : link(s.url, s.vm)])),
    el('td', {}, e.runs.join(', ') || '–'), el('td', {}, e.databases.join(', ') || '–'));
  // Extra environments are managed on the engineering server, or else on a screen server.
  const manager = v.vms.find(x => x.role === 'ide') || v.vms.find(x => x.role === 'hmi');
  fill(box, el('table', {}, el('thead', {}, el('tr', {}, ...['name', 'open', 'runs', 'databases'].map(k => el('th', {}, t('env.' + k))))),
    el('tbody', {}, ...found.list.map(row))),
  found.shared.length > 0 && el('p', { class: 'muted small' }, t('env.shared', { names: found.shared.join(', ') })),
  found.unknown.length > 0 && el('p', { class: 'warn small' }, t('env.unknown', { names: found.unknown.join(', ') })),
  manager && manager.state !== 'problem' && el('div', { class: 'row' }, link(`https://${manager.address}:8443/environments`, t('env.manage'), 'button')));
}
