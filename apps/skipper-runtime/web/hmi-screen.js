// Screen variables: values that live only in this browser window, like InTouch's local tags.
// A click (action `set`) or a display script (`screen.Menu := 2`) sets one; visibleWhen,
// formulas, colours and other animations read it as `screen.<name>`, like a tag. They are not
// stored, not sent to the server and not seen by other windows or other operators. They keep
// their value while the operator opens other displays in the same window (a menu in the
// header of a screen layout remembers its choice) and are gone after a reload.
//
//   { "type": "set", "var": "Menu", "value": 2 }                     one variable
//   { "type": "set", "values": { "Menu": 2, "SubMenu": 0 } }          several at once
//
// A variable that was never set has no value: a condition on it is false.
'use strict';
(() => {
  const PREFIX = 'screen.';
  const vars = new Map();
  const isScreen = name => typeof name === 'string' && name.startsWith(PREFIX);
  const sample = tag => vars.has(tag.slice(PREFIX.length)) ? { tag, v: vars.get(tag.slice(PREFIX.length)), good: true, q: 'good' } : undefined;
  // Redraw only what reads the changed variables, here and in the areas of a screen layout.
  function changed(names) {
    const tags = new Set(names.map(n => PREFIX + n));
    if (typeof view !== 'undefined') view?.redraw(tags);
    window.SkipperLayout?.redraw(tags);
    if (typeof openFps !== 'undefined') openFps.forEach(f => f.view.update());
  }
  function set(values) {
    const names = [];
    for (const [k, v] of Object.entries(values || {})) {
      const n = isScreen(k) ? k.slice(PREFIX.length) : k;
      if (!n || vars.get(n) === v) continue;
      vars.set(n, v); names.push(n);
    }
    if (names.length) changed(names);
  }
  window.SkipperScreen = {
    PREFIX, isScreen, set,
    /** The value of `screen.<name>` (or `<name>`); undefined when never set. */
    get: name => vars.get(isScreen(name) ? name.slice(PREFIX.length) : name),
    sample,
  };

  // In the operator screen: the values for drawing and the click action.
  if (typeof ctx === 'undefined' || typeof window.runAction !== 'function') return;
  const value = ctx.value;
  ctx.value = tag => isScreen(tag) ? sample(tag) : value(tag);
  const origRun = window.runAction;
  window.runAction = function (e, ev) {
    const a = e.action || {};
    if (a.type !== 'set') return origRun.call(this, e, ev);
    set(a.values && typeof a.values === 'object' ? a.values : a.var ? { [a.var]: a.value } : {});
  };
})();
