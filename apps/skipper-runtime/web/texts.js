// Text lists: what a number from the PLC means, such as a step or the reason of an interlock.
// window.SkipperTexts. The browser gets all lists once, in the language of the user, and looks
// a text up itself: a display with fifty texts asks the server for nothing. The browser keeps
// the lists, so opening a screen only asks whether they changed. See docs/text-lists.md.
'use strict';
(root => {
  let lists = {}, busy = null, again = false;
  const listeners = new Set();
  const whole = v => { const n = typeof v === 'string' && v.trim() === '' ? NaN : Number(v); return Number.isInteger(n) ? n : null; };

  // The text of a number in one list, or ''.
  function text(list, v) {
    const n = whole(v);
    return n === null || !Object.hasOwn(lists, list) ? '' : lists[list][n] || '';
  }
  // Step texts: of the unit, else of its template, else for everything.
  function step(object, template, v) {
    for (const l of [object, template, '*']) { const t = l && text(l, v); if (t) return t; }
    return '';
  }
  function set(l) { lists = l || {}; for (const f of listeners) try { f(); } catch (e) { console.error(e); } }
  // Reads what changed. Never fails: without the lists the screens show the numbers.
  function load() {
    if (busy) { again = true; return busy; }
    busy = (async () => {
      do {
        again = false;
        try {
          const r = await fetch('/api/texts?lang=' + encodeURIComponent(root.I18n?.lang || ''));
          if (r.ok) set((await r.json()).lists);
        } catch (e) { console.warn('texts:', e); }
      } while (again);
      busy = null;
    })();
    return busy;
  }
  const api = { text, step, load, set, onChange: f => listeners.add(f) };
  if (typeof module === 'object') { module.exports = api; return; }
  root.SkipperTexts = api;
})(globalThis);
