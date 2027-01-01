// The information window of a unit: its programs with every PLC step, and which step runs now.
// Loaded by the viewer after hmi-nav.js; uses its globals (ctx, openFps, runAction, ...).
//
// Opens with the button i of a faceplate, with "Steps" in the menu of the right mouse button,
// and with the click action `info` (`object`) of an element, such as the symbol "Info".
//
// Nothing has to be filled in per unit. A program is an attribute `<name>_StepNo` of the unit,
// or `StepNo` of an object `<unit>_<name>` below it. The texts are the text lists of /texts, the
// same ones as everywhere else (texts.js), so a changed text shows here by itself.
//
// With an activation matrix (`activation` of the object, filled in on /eng) every valve and motor
// is a column next to the steps, with above it whether the PLC says that it is on now.
'use strict';
(root => {
  const STEP = 'StepNo';

  // Every number that has a text for this step attribute: [[number, text], ...]. As in
  // `stepOf` of hmi-render.js: only its own list when it has one, else object before template.
  function steps(tag, object, template, numbers) {
    const out = new Map(), take = l => { for (const [n, t] of numbers(l)) if (!out.has(n)) out.set(n, t); };
    if (tag.text_list) take(tag.text_list);
    else { take(object); if (template) take(template); if (!out.size) take('*'); }
    return [...out].sort((a, b) => a[0] - b[0]);
  }

  // Programs of a unit: [{ object, tag, state, key, steps }]. An object below the unit goes
  // before the attribute of the unit that shows the same step.
  function programs(unit, { tags, objects, numbers }) {
    const own = [], below = new Map(), start = unit + '_';
    for (const t of tags.values()) {
      const dot = t.name.lastIndexOf('.'), object = t.name.slice(0, dot), attr = t.name.slice(dot + 1);
      if (object === unit && (attr === STEP || attr.endsWith('_' + STEP))) own.push([attr.slice(0, -STEP.length - 1), t]);
      else if (attr === STEP && object.startsWith(start) && objects.get(object)?.parent === unit) below.set(object.slice(start.length), t);
    }
    const make = (key, t, object, state) => ({ key, tag: t.name, object, state: tags.has(state) ? state : null, steps: steps(t, object, objects.get(object)?.template, numbers) });
    const out = own.filter(([k]) => !below.has(k)).map(([k, t]) => make(k, t, unit, `${unit}.${k ? k + '_' : ''}State`));
    for (const [k, t] of below) out.push(make(k, t, start + k, `${start}${k}.State`));
    // The order of the unit's own attributes, and the step of the unit itself first.
    const place = p => { const i = own.findIndex(([k]) => k === p.key); return i < 0 ? 1e6 : p.key ? i : -1; };
    return out.sort((a, b) => place(a) - place(b) || a.key.localeCompare(b.key, undefined, { numeric: true }));
  }

  // The columns of the matrix of a program: [{ tag, on, sometimes }], the steps as sets.
  function matrix(p, objects) {
    const rows = objects.get(p.object)?.activation?.[p.tag.slice(p.object.length + 1)] || [];
    return rows.map(r => ({ tag: r.tag, on: new Set(r.on), sometimes: new Set(r.sometimes) }));
  }
  // The steps that are only in the matrix show as well, without a text.
  function withMatrix(steps, columns) {
    const have = new Set(steps.map(([n]) => n)), more = new Set(columns.flatMap(c => [...c.on, ...c.sometimes]));
    return [...steps, ...[...more].filter(n => !have.has(n)).map(n => [n, null])].sort((a, b) => a[0] - b[0]);
  }
  // The tag that says whether a valve or motor is on: a BOOL tag itself, or that of the object.
  const FEEDBACK = ['IsOpen', 'Fwd_FB', 'Open', 'Running', 'Draait'];
  const feedback = (name, tags) => [name, ...FEEDBACK.map(a => `${name}.${a}`)].find(t => tags.has(t)) || null;

  if (typeof module === 'object') { module.exports = { programs, steps, matrix, withMatrix, feedback }; return; }

  // ---------------------------------------------------------------- the window
  const RUNNING = 1152, HELD = 4224;
  const mk = (name, cls, text) => { const n = document.createElement(name); if (cls) n.className = cls; if (text !== undefined) n.textContent = text; return n; };
  document.head.append(Object.assign(mk('style'), { textContent: `
  .fp.info { width:520px; }
  .fp.info.wide { width:min(760px, calc(100% - 20px)); }
  .fp-head button.fp-info { width:22px; height:22px; flex:none; border:1.5px solid var(--accent); border-radius:50%; color:var(--accent); font:italic 700 14px/1 Georgia, serif; padding:0; }
  .info .fp-content { display:flex; padding:0; min-height:160px; }
  .info-list { flex:0 0 190px; border-right:1px solid var(--line); padding:6px; display:flex; flex-direction:column; gap:2px; overflow:auto; }
  .info-list button { text-align:left; font:inherit; color:var(--text); background:none; border:1px solid transparent; border-radius:5px; padding:5px 8px; cursor:pointer; }
  .info-list button:hover { background:var(--bg); }
  .info-list button[aria-pressed=true] { background:var(--bg); border-color:var(--line); font-weight:600; }
  .info-list small { display:block; font-size:12px; font-weight:400; color:var(--muted); }
  .info-steps { flex:1; min-width:0; padding:8px 12px; overflow:auto; }
  .info-steps table { border-collapse:collapse; width:100%; }
  .info-steps th { text-align:left; font-weight:400; font-size:12px; color:var(--muted); padding:2px 8px; }
  .info-steps td { border-top:1px solid var(--line); padding:5px 8px; }
  .info-steps .n { width:1%; text-align:right; white-space:nowrap; font-variant-numeric:tabular-nums; }
  .info-steps .now { width:1%; white-space:nowrap; font-size:12px; }
  .info-steps tr.on td { background:color-mix(in srgb, var(--hmi-active) 22%, var(--panel)); font-weight:600; }
  .info-steps .dev { width:1%; text-align:center; padding:2px 4px; }
  .info-steps td.dev { border-left:1px solid var(--line); }
  .info-steps th.dev { vertical-align:bottom; }
  .info-steps th.dev button { writing-mode:vertical-rl; transform:rotate(180deg); font:inherit; color:var(--text); background:none; border:0; border-radius:4px; padding:4px 2px; cursor:pointer; }
  .info-steps th.dev button:hover { background:var(--bg); }
  .info-steps .real td { font-size:12px; color:var(--muted); }
  .info-dot { display:inline-block; box-sizing:border-box; width:12px; height:12px; border-radius:50%; border:2px solid var(--text); vertical-align:middle; }
  .info-dot.on { background:var(--text); }
  .info-dot.real { border-radius:3px; border-color:var(--muted); }
  .info-dot.real.on { border-color:var(--hmi-active); background:var(--hmi-active); }
  .info-legend { font-size:12px; color:var(--muted); margin:8px 0 0; display:flex; flex-wrap:wrap; gap:4px 14px; }
  @media (max-width:600px) { .fp.info, .fp.info.wide { width:calc(100vw - 40px); } .info-list { flex-basis:120px; } }
  ` }));

  const of = unit => programs(unit, { tags, objects, numbers: SkipperTexts.numbers });
  // Whether there is something to tell, for the i on a faceplate.
  const has = unit => of(unit).some(p => p.steps.length);
  const stateText = n => { const s = H.TP_STATES.find(x => x.value === n); return s ? H.L(s, 'text') : ''; };
  // The name: of the object, or of the attribute without the word "step" when there is none.
  function title(p, unit) {
    if (p.object !== unit) return H.L(objects.get(p.object), 'description') || p.key;
    return p.key || H.L(tags.get(p.tag), 'description') || T('hmi.info.unit');
  }

  function open(unit) {
    if (!unit || SkipperOpen.after(() => open(unit))) return;
    const id = 'info:' + unit;
    if (openFps.has(id)) { openFps.get(id).node.style.zIndex = 11 + openFps.size; return; }
    const canvas = $('#canvas'), node = mk('div', 'fp info'), head = mk('div', 'fp-head'), name = mk('b', '', `${unit} · ${T('hmi.info.steps')}`);
    node.setAttribute('role', 'dialog'); node.setAttribute('aria-label', name.textContent);
    name.append(mk('span', 'sub', H.L(objects.get(unit), 'description') || ''));
    const shut = mk('button', '', '✕'); shut.title = T('common.close'); shut.setAttribute('aria-label', shut.title);
    head.append(name, shut);
    const content = mk('div', 'fp-content'), list = mk('div', 'info-list'), box = mk('div', 'info-steps');
    content.append(list, box); node.append(head, content); canvas.append(node);

    // The server sends only the values that a screen asks for.
    const live = H.live.watch(node);
    const value = tag => { if (!tag) return null; live.read(tag); const s = values.get(tag); return s?.good && s.v !== null && s.v !== undefined ? Number(s.v) : null; };
    let all = of(unit), texts = SkipperTexts.version(), drawn = '';
    const active = p => { const s = value(p.state); return s === null ? !!value(p.tag) : s === RUNNING || s === HELD; };
    const dot = (cls, key) => { const d = mk('span', 'info-dot ' + cls); d.setAttribute('role', 'img'); d.title = T('hmi.info.' + key); d.setAttribute('aria-label', d.title); return d; };
    // Starts at the program that runs. After that it stays where it is, also when another one starts.
    let picked = all.find(p => p.steps.length)?.tag || all[0]?.tag, settled = false;

    function update() {
      // A text list changed: the steps may be others.
      if (texts !== SkipperTexts.version()) { texts = SkipperTexts.version(); all = of(unit); }
      const known = all.map(x => value(x.state) ?? value(x.tag));
      if (!settled && known.every(v => v !== null)) { settled = true; picked = all.find(x => x.key && active(x))?.tag || picked; }
      const p = all.find(x => x.tag === picked), now = p ? value(p.tag) : null;
      const line = x => { const s = value(x.state); return s !== null ? stateText(s) : ''; };
      const columns = p ? matrix(p, objects) : [], real = columns.map(c => value(feedback(c.tag, tags)));
      const key = JSON.stringify([texts, picked, now, all.map(line), real]);
      if (key === drawn) return;
      drawn = key;
      const focus = list.contains(document.activeElement);
      list.textContent = ''; box.textContent = '';
      if (!p) { box.append(mk('p', 'fp-muted', T('hmi.info.none'))); return; }
      for (const x of all) {
        const b = mk('button', '', (active(x) ? '▶ ' : '') + title(x, unit)); b.type = 'button';
        b.setAttribute('aria-pressed', String(x === p));
        if (line(x)) b.append(mk('small', '', line(x)));
        b.onclick = () => { picked = x.tag; settled = true; update(); };
        list.append(b); if (focus && x === p) b.focus();
      }
      // A step without a text still shows when the PLC is in it.
      const rows = withMatrix(p.steps, columns).map(([n, t]) => [n, t ?? T('hmi.unit.no_text', { number: n })]);
      if (now && !rows.some(([n]) => n === now)) { rows.push([now, T('hmi.unit.no_text', { number: now })]); rows.sort((a, b) => a[0] - b[0]); }
      if (now === null) box.append(mk('p', 'fp-note', T('hmi.info.unknown')));
      if (!rows.length) { box.append(mk('p', 'fp-muted', T('hmi.info.no_texts'))); return; }
      const table = mk('table'), hd = table.insertRow();
      for (const [cls, k] of [['n', 'number'], ['', 'step'], ['now', 'now']]) hd.append(mk('th', cls, k === 'now' ? '' : T('hmi.info.' + k)));
      if (columns.length) {
        const r = table.insertRow(), name = mk('td', '', T('hmi.info.real')); r.className = 'real'; name.colSpan = 3; r.append(name);
        columns.forEach((c, i) => {
          const th = mk('th', 'dev'), b = mk('button', '', c.tag), object = c.tag.split('.')[0]; b.type = 'button';
          b.title = [c.tag, H.L(objects.get(object), 'description')].filter(Boolean).join(' · ');
          b.onclick = ev => { if (objects.has(object)) openFaceplate(object, undefined, ev); };
          th.append(b); hd.append(th);
          const td = mk('td', 'dev'); td.append(real[i] === null ? mk('span', '', '?') : dot(real[i] ? 'real on' : 'real', real[i] ? 'is_on' : 'is_off')); r.append(td);
        });
      }
      for (const [n, t] of rows) {
        const r = table.insertRow(), on = n === now;
        r.append(mk('td', 'n', String(n)), mk('td', '', t), mk('td', 'now', on ? '◀ ' + T('hmi.info.now') : ''));
        for (const c of columns) { const td = mk('td', 'dev'); if (c.on.has(n)) td.append(dot('on', 'on')); else if (c.sometimes.has(n)) td.append(dot('', 'sometimes')); r.append(td); }
        if (on) { r.className = 'on'; r.setAttribute('aria-current', 'step'); }
      }
      box.append(table);
      if (columns.length) {
        const legend = mk('p', 'info-legend');
        for (const [cls, k] of [['on', 'on'], ['', 'sometimes'], ['real on', 'is_on']]) { const s = mk('span'); s.append(dot(cls, k), ' ' + T('hmi.info.' + k)); legend.append(s); }
        box.append(legend);
      }
    }
    node.classList.toggle('wide', all.some(p => matrix(p, objects).length));
    update();
    // In the middle, a bit lower and to the right for every window that is open.
    const cr = canvas.getBoundingClientRect(), nr = node.getBoundingClientRect(), shift = (openFps.size % 6) * 24;
    node.style.left = Math.max(10, Math.min(cr.width - nr.width - 10, (cr.width - nr.width) / 2 + shift)) + 'px';
    node.style.top = Math.max(10, Math.min(cr.height - nr.height - 10, (cr.height - nr.height) / 3 + shift)) + 'px';
    node.style.zIndex = 11 + openFps.size;
    openFps.set(id, { node, view: { update } });
    shut.onclick = () => { live.release(); node.remove(); openFps.delete(id); };
    let drag = null;
    head.addEventListener('pointerdown', ev => { if (ev.target === shut) return; drag = { x: ev.clientX - node.offsetLeft, y: ev.clientY - node.offsetTop }; head.setPointerCapture(ev.pointerId); node.style.zIndex = 11 + openFps.size; });
    head.addEventListener('pointermove', ev => { if (drag) { node.style.left = (ev.clientX - drag.x) + 'px'; node.style.top = (ev.clientY - drag.y) + 'px'; } });
    head.addEventListener('pointerup', () => { drag = null; });
  }

  // The button i in the title of a faceplate; null for an object without steps.
  function button(unit) {
    if (!has(unit)) return null;
    const b = mk('button', 'fp-info', 'i'); b.type = 'button'; b.title = T('hmi.info.open'); b.setAttribute('aria-label', b.title);
    b.onclick = () => open(unit);
    return b;
  }

  const run = root.runAction;
  root.runAction = function (e, ev) {
    if (e.action?.type === 'info') return open(e.action.object || e.object);
    return run.call(this, e, ev);
  };
  root.SkipperInfo = { open, has, button };
})(globalThis);
