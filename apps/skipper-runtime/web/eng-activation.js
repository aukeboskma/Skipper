// Engineering screen: the activation matrix of an object, which valves and motors are on in
// which step. The operator sees it next to the steps of the unit (hmi-info.js).
// Uses the globals of eng.html (S, T, esc, opt, list, effAttrs). Every click changes S.draft at
// once, so there is nothing to read back from the form.
(() => {
  'use strict';
  const isStep = name => name === 'StepNo' || name.endsWith('_StepNo');
  const by = (a, b) => a - b;

  // blank -> on -> sometimes -> blank
  function cycle(row, step) {
    const drop = k => { const l = (row[k] || []).filter(n => n !== step); if (l.length) row[k] = l; else delete row[k]; };
    const add = k => { row[k] = [...(row[k] || []), step].sort(by); };
    if (row.on?.includes(step)) { drop('on'); add('sometimes'); } else if (row.sometimes?.includes(step)) drop('sometimes'); else add('on');
  }
  // The numbers of the steps: those with a text, and those that the matrix has.
  const steps = (numbers, rows, more = []) => [...new Set([...numbers, ...more, ...rows.flatMap(r => [...(r.on || []), ...(r.sometimes || [])])])].sort(by);

  if (typeof module === 'object') { module.exports = { cycle, steps }; return; }

  document.head.append(Object.assign(document.createElement('style'), { textContent: `
  #activation td.act { text-align:center; padding:2px; }
  #activation td.act button { min-width:34px; height:28px; padding:0; border:1px solid var(--line); border-radius:4px; background:var(--panel); color:var(--text); cursor:pointer; }` }));

  let lists = null, picked = null, extra = [], shown = '';
  function texts(attr) {
    const d = S.draft, a = effAttrs(d.template).find(x => x.name === attr) || {}, of = n => (n && lists?.[n]) || null;
    const own = d.overrides?.[attr]?.text_list || a.text_list;
    return (own ? of(own) : of(d.name) || of(d.template) || of('*')) || {};
  }

  function show() {
    const box = document.getElementById('activation'), d = S.draft;
    if (!box || !d) return;
    const names = effAttrs(d.template || '').map(a => a.name).filter(isStep);
    for (const k of Object.keys(d.activation || {})) if (!names.includes(k)) names.push(k);
    if (!names.length) { box.innerHTML = ''; return; }
    if (!lists) { lists = {}; fetch('/api/texts?lang=' + encodeURIComponent(I18n.lang)).then(r => r.json()).then(r => { lists = r.lists || {}; show(); }).catch(() => {}); }
    if (shown !== d.name || !names.includes(picked)) { shown = d.name; extra = []; picked = names.find(n => d.activation?.[n]) || names[0]; }
    const rows = d.activation?.[picked] || [], text = texts(picked), all = steps(Object.keys(text).map(Number), rows, extra);
    const mark = (r, n) => r.on?.includes(n) ? ['●', 'on'] : r.sometimes?.includes(n) ? ['○', 'sometimes'] : ['', 'off'];
    box.innerHTML = `<h3>${esc(T('eng.activation.title'))}</h3><p class="muted" style="margin:0 0 6px">${esc(T('eng.activation.help'))}</p>
      ${names.length > 1 ? `<p><select id="act-attr" aria-label="${esc(T('eng.activation.program'))}">${names.map(n => opt(n, picked, n + (d.activation?.[n] ? ' ●' : ''))).join('')}</select></p>` : ''}
      <datalist id="act-tags">${near().map(n => `<option value="${esc(n)}">`).join('')}</datalist>
      <div class="wide"><table><thead><tr><th>${esc(T('eng.activation.device'))}</th>${all.map(n => `<th style="white-space:normal;max-width:110px">${n}<br><span class="sub">${esc(text[n] || '')}</span></th>`).join('')}<th></th></tr></thead>
      <tbody>${rows.map((r, i) => `<tr data-i="${i}"><td><input value="${esc(r.tag)}" list="act-tags" aria-label="${esc(T('eng.activation.device'))}" style="min-width:130px"></td>${all.map(n => { const [m, k] = mark(r, n), label = `${r.tag}, ${n} ${text[n] || ''}: ${T('eng.activation.' + k)}`; return `<td class="act"><button type="button" data-n="${n}" title="${esc(label)}" aria-label="${esc(label)}">${m}</button></td>`; }).join('')}<td><button type="button" class="btn small danger" data-del title="${esc(T('eng.delete'))}">✕</button></td></tr>`).join('') || `<tr><td colspan="${all.length + 2}" class="muted">${esc(T('eng.activation.none'))}</td></tr>`}</tbody></table></div>
      <p style="display:flex;gap:6px;align-items:center;flex-wrap:wrap"><button type="button" class="btn small sec" id="act-add">${esc(T('eng.activation.add'))}</button>
      <input id="act-step" type="number" min="0" class="num" aria-label="${esc(T('eng.activation.step'))}" placeholder="${esc(T('eng.activation.step'))}"><button type="button" class="btn small sec" id="act-more">${esc(T('eng.activation.add_step'))}</button></p>`;
    // Read again every time: a typed tag changes the rows without drawing them anew.
    const now = () => d.activation?.[picked] || [];
    const q = s => box.querySelector(s);
    // Without devices there is no matrix.
    const keep = l => { d.activation = { ...d.activation, [picked]: l }; if (!l.length) delete d.activation[picked]; if (!Object.keys(d.activation).length) delete d.activation; };
    if (q('#act-attr')) q('#act-attr').onchange = ev => { picked = ev.target.value; extra = []; show(); };
    q('#act-add').onclick = () => { keep([...now(), { tag: '' }]); show(); [...box.querySelectorAll('tbody input')].at(-1)?.focus(); };
    q('#act-more').onclick = () => { const v = q('#act-step').value; if (v !== '' && Number.isInteger(+v)) { extra.push(+v); show(); } };
    for (const tr of box.querySelectorAll('tr[data-i]')) {
      const i = +tr.dataset.i, change = f => keep(now().map((r, j) => { if (j !== i) return r; const c = clone(r); f(c); return c; }));
      tr.querySelector('input').onchange = ev => change(r => { r.tag = ev.target.value.trim(); });
      tr.querySelector('[data-del]').onclick = () => { keep(now().filter((_, j) => j !== i)); show(); };
      for (const b of tr.querySelectorAll('[data-n]')) b.onclick = () => { change(r => cycle(r, +b.dataset.n)); show(); box.querySelector(`tr[data-i="${i}"] [data-n="${b.dataset.n}"]`)?.focus(); };
    }
  }
  // To choose from: the objects of the same unit and of its area.
  function near() {
    const all = list('instances'), parent = n => all.find(i => i.name === n)?.parent, unit = S.draft.parent, area = unit && parent(unit);
    return all.filter(i => i.name !== S.draft.name && (i.parent === S.draft.name || (unit && i.parent === unit) || (area && i.parent === area))).map(i => i.name).sort();
  }
  window.SkipperActivation = { show };
})();
