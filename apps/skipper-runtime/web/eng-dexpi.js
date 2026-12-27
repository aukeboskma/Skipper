// DEXPI proposes objects; the engineering editor completes and saves them.
(() => {
  'use strict';
  const MAX_XML = 32 * 1024 * 1024;
  const el = (tag, props = {}, ...kids) => { const n = Object.assign(document.createElement(tag), props); for (const [k, v] of Object.entries(props)) if (k.startsWith('aria-') || k === 'role') n.setAttribute(k, v); n.append(...kids); return n; };
  const t = (key, args) => T('dexpi.' + key, args);
  let result = null, mapping = null, xml = '', mappingText = null, busy = false;
  const dlg = el('dialog', { className: 'dexpi-dialog' });
  const title = el('h2'), tip = el('p'), err = el('p', { className: 'err', role: 'alert' });
  const file = el('input', { type: 'file', accept: '.xml,.dexpi', id: 'dexpi-file' });
  const mapFile = el('input', { type: 'file', accept: '.toml,.json', id: 'dexpi-map' });
  const fileLabel = el('label', { htmlFor: file.id }), mapLabel = el('label', { htmlFor: mapFile.id });
  const maps = el('div', { className: 'dexpi-scroll' }), report = el('div', { className: 'dexpi-scroll', 'aria-live': 'polite' });
  const preview = el('button', { type: 'button', className: 'btn sec' });
  const csv = el('button', { type: 'button', className: 'btn sec', disabled: true });
  const add = el('button', { type: 'button', className: 'btn', disabled: true });
  const close = el('button', { type: 'button', className: 'btn sec' });
  dlg.append(title, tip, fileLabel, file, mapLabel, mapFile, maps, report, err, el('div', { className: 'dexpi-actions' }, close, preview, csv, add));
  document.body.append(dlg);
  document.head.append(el('style', { textContent: `
    .dexpi-dialog { width:min(1000px,94vw); max-height:90svh; overflow:auto; }
    .dexpi-dialog label { display:block; margin-top:12px; }
    .dexpi-dialog input[type=file] { max-width:100%; }
    .dexpi-scroll { overflow-x:auto; margin-top:12px; }
    .dexpi-scroll table { width:100%; }
    .dexpi-scroll td, .dexpi-scroll th { padding:6px; text-align:left; }
    .dexpi-scroll select { max-width:100%; }
    .dexpi-actions { display:flex; flex-wrap:wrap; gap:8px; justify-content:flex-end; margin-top:16px;
      position:sticky; bottom:-1em; margin-bottom:-1em; padding:10px 0 1em; background:var(--panel); border-top:1px solid var(--line); }
    .dexpi-dialog .err { white-space:pre-wrap; }
  ` }));
  function invalidate() { result = null; add.disabled = csv.disabled = true; report.replaceChildren(); err.textContent = ''; }
  file.onchange = () => { xml = ''; mapping = null; maps.replaceChildren(); invalidate(); };
  mapFile.onchange = () => { mapping = null; maps.replaceChildren(); invalidate(); };
  function lock(value) {
    busy = value;
    for (const n of [file, mapFile, preview, close, ...maps.querySelectorAll('select')]) n.disabled = value;
    csv.disabled = add.disabled = value || !result?.plan.instances.length || !!result.plan.unknown_templates.length;
  }
  dlg.addEventListener('cancel', ev => { if (busy) ev.preventDefault(); });
  close.onclick = () => dlg.close();
  // Importing a second time gives thousands of names here.
  const some = names => names.length > 20 ? names.slice(0, 20).join(', ') + ' ' + t('more', { count: names.length - 20 }) : names.join(', ');
  function draw(r) {
    maps.replaceChildren();
    const body = el('tbody');
    for (const [group, classes] of Object.entries(r.groups)) for (const [name, count] of Object.entries(classes)) {
      const select = el('select', { 'aria-label': `${group}: ${name}` }, el('option', { value: '', textContent: t('skip') }));
      for (const template of r.templates) select.append(el('option', { value: template, textContent: template }));
      const selected = mapping[group][name] || '';
      if (selected && !r.templates.includes(selected)) select.append(el('option', { value: selected, textContent: selected + ' (' + t('missing') + ')' }));
      select.value = selected;
      select.onchange = () => { if (select.value) mapping[group][name] = select.value; else delete mapping[group][name]; mappingText = null; invalidate(); };
      body.append(el('tr', {}, el('td', { textContent: `${name} (${count})` }), el('td', {}, select)));
    }
    maps.append(el('p', { textContent: t('mapping_tip') }), el('table', {}, body));
    report.replaceChildren(el('p', { textContent: t('summary', { name: r.name, count: r.plan.instances.length, existing: r.existing.length, untagged: r.untagged }) }));
    if (r.no_hierarchy.length) report.append(el('p', { textContent: t('no_hierarchy', { names: r.no_hierarchy.join(', ') }) }));
    for (const [key, values] of [['existing', r.existing], ['duplicates', r.plan.duplicates], ['unknown', r.plan.unknown_templates], ['unmapped', Object.entries(r.plan.unmapped).map(([k, n]) => `${k}: ${n}`)]]) {
      if (values.length) report.append(el('p', { textContent: t(key) + ': ' + some(values) }));
    }
    const rows = el('tbody');
    for (const i of r.plan.instances.slice(0, 200)) rows.append(el('tr', {}, ...[i.name, i.template, i.parent || ''].map(textContent => el('td', { textContent }))));
    report.append(el('table', {}, el('thead', {}, el('tr', {}, ...['object', 'template', 'parent'].map(k => el('th', { textContent: t(k) })))), rows));
    if (r.plan.instances.length > 200) report.append(el('p', { textContent: t('limited') }));
  }
  preview.onclick = async () => {
    invalidate(); lock(true);
    try {
      const f = file.files[0];
      if (!f) throw new Error(t('choose'));
      if (f.size > MAX_XML) throw new Error(t('large'));
      if (!xml) xml = await f.text();
      if (!mapping) {
        const mf = mapFile.files[0];
        if (mf?.size > 256 * 1024) throw new Error(t('map_large'));
        mappingText = mf ? await mf.text() : null;
      }
      const r = await post('/api/eng/import/dexpi', { xml, mapping: mappingText === null ? mapping : null, mapping_text: mappingText });
      mapping = r.mapping; mappingText = null; result = r;
      draw(r);
    } catch (e) { err.textContent = e.message; }
    finally { lock(false); }
  };
  // Thousands of addresses are filled in faster in Excel; the import in /eng reads the file.
  csv.onclick = () => {
    // With a BOM, or Excel shows accents wrongly.
    const a = el('a', { href: URL.createObjectURL(new Blob(['\ufeff', result.csv], { type: 'text/csv' })), download: 'dexpi.csv' });
    a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  };
  add.onclick = async () => {
    if (!result || busy) return;
    lock(true); err.textContent = '';
    try {
      // Re-read configured names; also preserve unsaved edits already in this browser.
      const current = await api('/api/eng/model');
      const used = new Set([...current.model.instances.map(i => i.name), ...S.pending.instances.keys()]);
      const instances = result.plan.instances.filter(i => !used.has(i.name));
      if (!instances.length) throw new Error(t('empty'));
      stage({ instances });
      afterChange(); renderList();
      if (!S.draft) document.querySelector('nav button[data-tab="instances"]').click();
      toast(T('eng.import_done', { count: instances.length }));
      invalidate(); dlg.close();
    } catch (e) { err.textContent = e.message; }
    finally { lock(false); }
  };
  function open() {
    title.textContent = t('title'); tip.textContent = t('tip');
    fileLabel.textContent = t('file'); mapLabel.textContent = t('map');
    close.textContent = T('common.cancel'); preview.textContent = t('preview'); add.textContent = t('add');
    csv.textContent = t('csv'); csv.title = t('csv_tip');
    document.getElementById('import-dlg').close();
    dlg.showModal(); file.focus();
  }
  document.getElementById('dexpi-import').onclick = open;
  if (new URLSearchParams(location.search).has('dexpi')) {
    // The IDE must ask before closing an import tab with unsaved objects.
    if (parent !== window) {
      const render = window.renderPending;
      window.renderPending = function () {
        render();
        parent.postMessage({ skipper: 'dirty', dirty: pendingCount() > 0 }, location.origin);
      };
    }
    I18n.init().then(open);
  }
})();
