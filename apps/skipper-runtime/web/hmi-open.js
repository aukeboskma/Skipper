// Opening the viewer (/hmi) quickly, and on the right display. Loaded by hmi.html before its
// own script; uses its globals (api, lib, ...) only once it runs.
//
// The first display needs the list of displays, the symbols it draws with and its values.
// All tags and objects of a plant are many megabytes: those come behind it (`rest`). Until
// they are there, what an operator clicks waits a moment instead of failing (`after`).
//
// Which display comes first: the one in the address, else the one this tab showed last, else
// the start display of the layout (/hmi/layout), else the display marked as start display.
'use strict';
(root => {
  const KEY = 'skipper.hmi.last'; // also in /session.js: logging out forgets it

  // ---------------------------------------------------------------- which display
  // `saved` is what `KEY` holds, `start` the choice in the layout.
  function first(docs, { asked, user, saved, start } = {}) {
    if (asked) return asked;
    const shown = docs.filter(d => d.kind === 'display' && d.released);
    const has = name => name && shown.some(d => d.name === name) ? name : null;
    let last = null;
    try { const s = JSON.parse(saved || 'null'); if (s && s.user === user) last = s.name; } catch { /* not ours */ }
    return has(last) || has(start) || (shown.find(d => d.home) || shown[0])?.name || null;
  }
  if (typeof module === 'object') { module.exports = { first }; return; }

  // A pane of a workstation has its own first display, set on /stations.
  const own = window.top !== window;
  const saved = () => { try { return own ? null : sessionStorage.getItem(KEY); } catch { return null; } };
  function remember(user, name) { if (!own) try { sessionStorage.setItem(KEY, JSON.stringify({ user, name })); } catch { /* private window */ } }

  // ---------------------------------------------------------------- symbols
  const large = new Map(); // name -> null, or the request that reads it
  let version = ''; // which one of the large symbols: the released one, or for a preview the newest
  // All faceplates and symbols, but the large symbols without their drawing.
  async function library(drafts) {
    const l = await api('/api/hmi/library?lean=1' + (drafts ? '&drafts=1' : ''));
    if (drafts) { version = '&version=latest'; for (const [n, s] of Object.entries(l.symbols)) if (s.stub) large.set(n, null); }
    for (const n of l.large || []) large.set(n, null);
    return l;
  }
  // Reads the pictures that `doc` has by their address, so that they show together with the rest.
  // The browser keeps them: the next display with the same picture has it at once.
  const shown = new Map(); // address -> the request
  function pictures(doc) {
    const need = new Set([...(doc?.elements || []), ...(doc?.shapes || [])].map(e => e.href).filter(h => h?.startsWith('/api/hmi/image/')));
    const all = Promise.all([...need].map(h => {
      if (!shown.has(h)) { const i = new Image(); i.src = h; shown.set(h, i.decode().catch(() => { shown.delete(h); })); }
      return shown.get(h);
    }));
    // A slow picture does not hold up the display.
    return Promise.race([all, new Promise(r => setTimeout(r, 2000))]);
  }
  // Reads the large symbols that `doc` draws with. To be called before drawing it.
  async function symbols(doc) {
    const need = new Set((doc?.elements || []).map(e => e.symbol).filter(n => large.has(n)));
    await Promise.all([...need].map(n => {
      if (!large.get(n)) large.set(n, api('/api/hmi/doc?kind=symbol&name=' + encodeURIComponent(n) + (version || '&images=ref'))
        .then(async r => { await pictures(r.doc); lib.symbols[n] = { ...r.doc, version: r.version }; })
        .catch(() => { large.set(n, null); })); // drawn as unknown; the next display tries again
      return large.get(n);
    }));
  }

  // ---------------------------------------------------------------- everything else
  let done = false, finish;
  const complete = new Promise(r => { finish = r; });
  // `load` reads the tags and objects. A failure (server just restarted) is tried again.
  async function rest(load) {
    for (let wait = 1000; !done; wait = Math.min(wait * 2, 30000)) {
      try { await load(); done = true; } catch (e) { console.warn('tags and objects:', e); await new Promise(r => setTimeout(r, wait)); }
    }
    finish();
  }
  // Runs `fn` when tags and objects are there. True if that is later.
  function after(fn) {
    if (done) return false;
    toast(T('common.loading'));
    complete.then(fn);
    return true;
  }

  root.SkipperOpen = { first, saved, remember, library, symbols, pictures, rest, after, complete };
})(globalThis);
