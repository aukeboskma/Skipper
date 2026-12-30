// The model of the plant for /ide and /eng. The first time everything (tens of megabytes for
// a large plant), after that only what changed since (src/since.rs of skipper-config).
// An editor in a tab of the development environment starts with the model /ide already has.
'use strict';
(root => {
  const KINDS = ['templates', 'instances', 'devices'];

  // `have` with the changes in `m`. Always new lists: others may keep and index the old ones.
  function merge(have, m) {
    const out = { node: m.node, mark: m.mark, deployment: m.deployment, deployed: m.deployed || have.deployed, model: {} };
    for (const k of KINDS) {
      const fresh = new Map(m.model[k].map(o => [o.name, o])), gone = new Set(m.removed[k]);
      if (!fresh.size && !gone.size) { out.model[k] = have.model[k]; continue; }
      const list = [];
      for (const o of have.model[k]) {
        if (fresh.has(o.name)) { list.push(fresh.get(o.name)); fresh.delete(o.name); }
        else if (!gone.has(o.name)) list.push(o);
      }
      out.model[k] = list.concat([...fresh.values()]);
    }
    return out;
  }

  // The window around this one, when that is a page of ours with a model.
  function around() {
    try { return root.parent !== root ? root.parent.SkipperModel?.now() : null; } catch { return null; }
  }

  let current = null;
  // `api` is the page's own function for requests; `all` = ask everything again.
  async function load(api, { node, all } = {}) {
    let have = all ? null : current || around();
    if (have && node && have.node !== node) have = null;
    const q = new URLSearchParams({ ...(node ? { node } : {}), ...(have ? { since: have.mark, deployment: have.deployment } : {}) });
    const m = await api('/api/eng/model' + (q.size ? '?' + q : ''));
    current = m.removed && have ? merge(have, m) : m;
    return current;
  }

  const it = { load, merge, now: () => current };
  if (typeof module === 'object') module.exports = it; else root.SkipperModel = it;
})(globalThis);
