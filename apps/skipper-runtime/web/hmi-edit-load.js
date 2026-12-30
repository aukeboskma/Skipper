// Opening the display editor (/hmi/edit) quickly in a large plant. Loaded by hmi-edit.html
// before its own script; uses its globals (api, lib, tags, ...) only once it runs.
//
// The display comes first. Behind it come the objects and tags (`rest`), in pieces, so that the
// editor does not stand still while they are read. The rest is read when somebody looks at it:
//   - the drawing of a large symbol (`symbols`, `card`): the library first has it as a `stub`,
//     that is without its shapes;
//   - values (`values`): only of tags that are asked for;
//   - names for the fields with a list (`names`): the ones that fit what was typed.
'use strict';
window.SkipperEditLoad = (() => {
  const PIECE = 10000, NAMES = 200;

  // ---------------------------------------------------------------- symbols
  const reading = new Map();
  function symbol(name) {
    const old = lib.symbols[name]; if (!old?.stub) return null;
    if (!reading.has(name)) reading.set(name, api(`/api/hmi/doc?kind=symbol&name=${encodeURIComponent(name)}&version=latest`)
      .then(r => { lib.symbols[name] = { ...r.doc, version: r.version }; return true; }, () => false)
      .finally(() => reading.delete(name)));
    return reading.get(name);
  }
  // Reads the symbols that `d` draws with. Null when they are there already.
  function symbols(d) {
    const l = [...new Set((d?.elements || []).map(e => e.symbol).filter(n => lib.symbols[n]?.stub))];
    return l.length ? Promise.all(l.map(symbol)).then(r => r.some(Boolean)) : null;
  }
  // The small picture in the list of symbols, once it is in sight.
  const seen = new IntersectionObserver(list => {
    for (const x of list) if (x.isIntersecting) { seen.unobserve(x.target); x.target.fill?.(); }
  });
  function card(svg, name, draw) {
    if (!lib.symbols[name]?.stub) return;
    svg.fill = () => symbol(name)?.then(ok => { if (ok && svg.isConnected) draw(lib.symbols[name]); });
    seen.observe(svg);
  }

  // ---------------------------------------------------------------- tags and objects
  let done = false, finish;
  const complete = new Promise(r => { finish = r; });
  const parts = new Map(); // object -> its tags, also those of the parts in its name
  // Handed over at once: half a list would make tags look unknown that are still to come.
  async function rest() {
    const own = new Map(), all = [], list = await api('/api/objects');
    for (let after = ''; after !== null;) {
      const l = await api(`/api/tags?limit=${PIECE}${after && '&after=' + encodeURIComponent(after)}`);
      for (const t of l) {
        all.push(t);
        for (let i = t.name.indexOf('.'); i > 0; i = t.name.indexOf('.', i + 1)) {
          const o = t.name.slice(0, i); if (own.has(o)) own.get(o).push(t); else own.set(o, [t]);
        }
      }
      after = l.length < PIECE ? null : l.at(-1).name;
    }
    for (const o of list) objects.set(o.name, o);
    for (const t of all) tags.set(t.name, t);
    for (const [o, l] of own) parts.set(o, l);
    done = true; finish();
  }
  // A failure (server just restarted) is tried again.
  async function start() {
    for (let wait = 1000; !done; wait = Math.min(wait * 2, 30000)) {
      try { await rest(); } catch (e) { console.warn('tags and objects:', e); await new Promise(r => setTimeout(r, wait)); }
    }
  }
  // Runs `fn` when tags and objects are there. True if that is later.
  function after(fn) {
    if (done) return false;
    toast(T('common.loading')); complete.then(fn); return true;
  }

  // ---------------------------------------------------------------- names to choose from
  const extra = {}; // id of a list -> names that always come first (hmi-template.js)
  function fits(all, typed) {
    const f = typed.trim().toLowerCase(), first = [], other = [];
    for (const n of all) {
      const at = f ? n.toLowerCase().indexOf(f) : 0;
      if (at === 0) { if (first.push(n) >= NAMES) break; } else if (at > 0 && other.length < NAMES) other.push(n);
    }
    return first.concat(other).slice(0, NAMES);
  }
  function names(ev) {
    const id = ev.target.getAttribute?.('list'), from = { 'dl-obj': objects, 'dl-tag': tags }[id]; if (!from) return;
    document.getElementById(id)?.replaceChildren(...[...(extra[id] || []), ...fits(from.keys(), ev.target.value)].map(n => new Option('', n)));
  }
  for (const t of ['focusin', 'input']) document.addEventListener(t, names);

  // ---------------------------------------------------------------- values
  // A map that asks the server for what is read from it. `changed` is called after new values.
  function values(changed) {
    const wanted = new Set(); let ws = null, revision = 0, asking = 0;
    const ask = () => { asking = 0; if (ws?.readyState === 1) ws.send(JSON.stringify({ tags: [...wanted], revision: ++revision })); };
    function connect() {
      ws = new WebSocket((location.protocol === 'https:' ? 'wss://' : 'ws://') + location.host + '/api/ws?scoped=true');
      revision = 0;
      ws.onopen = ask;
      ws.onmessage = ev => { const m = JSON.parse(ev.data), l = m.snapshot || m.updates || []; for (const s of l) map.set(s.tag, s); if (l.length) changed(); };
      ws.onclose = () => { ws = null; Map.prototype.clear.call(map); setTimeout(connect, 2000); };
    }
    const map = new class extends Map {
      get(tag) {
        if (tag && !wanted.has(tag)) { wanted.add(tag); if (!ws) connect(); asking ||= setTimeout(ask, 50); }
        return super.get(tag);
      }
      // Another display: what the last one showed is no longer of interest.
      forget() { wanted.clear(); super.clear(); }
    }();
    return map;
  }

  return { symbols, card, start, ready: () => done, after, complete, parts, extra, fits, values };
})();
