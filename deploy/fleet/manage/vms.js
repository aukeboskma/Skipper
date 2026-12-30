'use strict';
// The table of the VMs, with this machine as its first row.
const VMS = (() => {
  const COLUMNS = ['name', 'role', 'address', 'state', 'version'];
  let sort = {};
  try { sort = JSON.parse(stored('vms.sort')) || {}; } catch { /* then the order of the list */ }

  const old = (x, newest) => !!(x.version && newest && x.version !== newest);
  /** What a column is sorted by; what needs attention comes first. */
  const value = (x, key, newest) => key === 'state' ? (x.state === 'problem' ? '0' : x.reboot ? '1' : '2') + stateText(x)
    : key === 'version' ? (old(x, newest) ? '0' : x.version ? '1' : '2') + (x.version || '') : String(x[key] || '');
  const stateText = x => x.state === 'problem' ? x.text : t('state.' + x.state);

  function sorted(rows, newest) {
    if (!COLUMNS.includes(sort.key)) return rows;
    const compare = new Intl.Collator(lang, { numeric: true }).compare;
    // Array.sort keeps the order of what is equal.
    return [...rows].sort((a, b) => compare(value(a, sort.key, newest), value(b, sort.key, newest)) * (sort.down ? -1 : 1));
  }
  /** Up, down, and then the order of the list again. */
  function by(key) {
    sort = sort.key !== key ? { key } : sort.down ? {} : { key, down: true };
    stored('vms.sort', JSON.stringify(sort));
    render();
    $(`#vms [data-sort="${key}"]`)?.focus();
  }
  const head = key => el('th', { 'aria-sort': sort.key === key ? (sort.down ? 'descending' : 'ascending') : 'none' },
    el('button', { class: 'sort', 'data-sort': key, on: () => by(key) }, t('vms.' + key), el('span', { 'aria-hidden': 'true' }, sort.key === key ? (sort.down ? '▼' : '▲') : '')));

  function version(x, newest) {
    if (!x.version) return '';
    const is = old(x, newest), text = is ? t('vms.version_old', { version: x.version, newest }) : t('vms.version_new', { version: x.version });
    return el('span', { class: 'mark ' + (is ? 'warn' : 'good'), role: 'img', title: text, 'aria-label': text, tabindex: 0 }, icon(is ? 'old' : 'good'));
  }
  const button = (picture, text, action, o) => {
    const b = go(icon(picture), action, { ...o, cls: 'sec square' });
    b.title = text; b.setAttribute('aria-label', text);
    return b;
  };
  // One window for all terminals: the same name, and after # what to open there.
  const shell = x => {
    const text = t('vms.terminal_on', { name: x.name });
    return el('a', { class: 'button square', href: '/terminal#' + encodeURIComponent(x.own ? '' : x.name), target: 'skipper-terminal', title: text, 'aria-label': text }, icon('terminal'));
  };

  const row = (x, newest) => el('tr', {},
    el('td', { class: 'nw' }, ['plc', 'hmi', 'ide'].includes(x.role) && x.state !== 'problem'
      ? el('a', { href: `https://${x.address}:8443/`, target: '_blank', rel: 'noopener' }, x.name) : el('b', {}, x.name)),
    el('td', {}, x.role), el('td', { class: 'nw' }, x.address),
    el('td', {}, el('span', { class: x.state === 'problem' ? 'bad' : x.state === 'ok' || x.state === 'active' ? 'good' : '' }, stateText(x)),
      x.reboot && el('span', { class: 'warn' }, ', ' + t('vms.reboot')),
      x.connections && el('div', { class: 'small ' + (x.connections[0] >= x.connections[1] * .8 ? 'warn' : 'muted') },
        t('vms.connections', { used: x.connections[0], max: x.connections[1], free: Math.max(0, x.connections[1] - x.connections[0]) }))),
    el('td', {}, version(x, newest)),
    // Every button has its own place, so the same ones stand below each other.
    el('td', { class: 'act' }, el('div', {},
      x.state === 'active' ? button('switch', t('vms.switch'), 'switch', { names: [x.pair] }) : el('i'),
      !x.reboot ? el('i') : x.own ? button('restart', t('vms.restart'), 'restart-self') : button('restart', t('vms.restart'), 'restart', { names: [x.name], database: x.single_database }),
      x.own ? el('i') : button('update', t('vms.ubuntu'), 'os-update', { names: [x.name], database: x.single_database }),
      state.terminal ? shell(x) : el('i'))));

  function render() {
    const v = state.vms, box = $('#vms');
    if (!v) return fill(box, el('p', { class: 'muted' }, t('vms.loading')));
    const list = v.vms || [], own = state.own && { ...state.own, own: true, role: 'manage', state: 'ok' };
    const waiting = list.filter(x => x.reboot && !x.single_database).map(x => x.name);
    fill(box, v.error !== undefined && el('p', { class: 'bad' }, t('vms.failed') + ' ' + v.error),
      v.error === undefined && !list.length && el('p', {}, t('vms.none')),
      el('table', {}, el('thead', {}, el('tr', {}, ...COLUMNS.map(head), el('th', {}))),
        el('tbody', {}, ...sorted(own ? [own, ...list] : list, v.newest).map(x => row(x, v.newest)))),
      waiting.length > 1 && el('div', { class: 'row' }, go(t('vms.restart_all', { names: waiting.join(', ') }), 'restart', { cls: 'sec' })),
      !v.encrypted && list.some(x => x.version) && el('p', { class: 'warn small' }, t('vms.plain')));
  }
  return { render };
})();
