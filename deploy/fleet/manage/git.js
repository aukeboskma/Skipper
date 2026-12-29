// The git server on the page of the management VM: where it is and how to log in the first
// time. Uses the dialog of hosts.js and the helpers of manage.js.
'use strict';
const GIT = (() => {
  function askLogin() {
    const box = el('div', {}, el('p', {}, t('git.login_about')));
    let shown = false;
    HOSTS.show(t('git.login'), [box], t('git.show'), async password => {
      if (shown) return true;
      const d = await api('git', { password });
      shown = true;
      box.replaceChildren(el('p', {}, t('git.user'), ' ', el('code', {}, d.user)), el('p', {}, t('git.password'), ' ', el('code', {}, d.password)), el('p', { class: 'muted' }, t('git.once')));
      document.getElementById('host-own-label').hidden = true;
      document.getElementById('host-go').textContent = t('git.close');
      return false;
    });
  }
  function render() {
    const g = state.git;
    document.getElementById('git-section').hidden = !g;
    if (!g) return;
    const url = `https://${g.address}/`;
    fill(document.getElementById('git'),
      el('p', {}, el('a', { href: url, target: '_blank', rel: 'noopener' }, g.name), ' ', el('span', { class: 'muted small' }, url)),
      el('p', {}, t('git.about')),
      el('p', { class: 'muted small' }, t('git.backup', { date: backupTime(g.backup) })),
      el('div', { class: 'row' }, el('button', { class: 'sec', on: askLogin }, t('git.login'))));
  }
  return { render };
})();
