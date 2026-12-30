// Text lists from and to a table (CSV), for /texts. One row per number:
//
//   list;number;en;nl;phase en
//   Conditions;12;Tank is empty;Tank is leeg;
//
// The separator is ; , or a tab. A file without a column for the list is for one list.
'use strict';
(root => {
  const LANG = /^[a-z]{2,3}([-_][a-z0-9]{2,8})*$/i;
  const NAMES = { list: ['list', 'lijst', 'scope', 'name', 'naam'], number: ['number', 'nummer', 'nr', 'no', 'id', 'step', 'stap', 'step_no', 'textid'], text: ['text', 'tekst', 'description', 'omschrijving'] };

  function cells(text) {
    const src = text.replace(/^\uFEFF/, ''), first = src.slice(0, src.search(/\r?\n|$/));
    const sep = [';', '\t', ','].map(s => [s, first.split(s).length]).sort((a, b) => b[1] - a[1])[0][0];
    const rows = []; let row = [], cell = '', quoted = false;
    for (let i = 0; i < src.length; i++) {
      const c = src[i];
      if (quoted) { if (c !== '"') cell += c; else if (src[i + 1] === '"') { cell += '"'; i++; } else quoted = false; }
      else if (c === '"' && !cell.trim()) { quoted = true; cell = ''; }
      else if (c === sep) { row.push(cell); cell = ''; }
      else if (c === '\n') { row.push(cell); rows.push(row); row = []; cell = ''; }
      else if (c !== '\r') cell += c;
    }
    if (cell || row.length) { row.push(cell); rows.push(row); }
    return rows.map(r => r.map(x => x.trim())).filter(r => r.some(Boolean));
  }

  // { lists: Map of name -> { name, texts, phases }, errors: [[line, code, what]] }.
  // `base` is the language of a column that is only called "text".
  function parse(text, base, only) {
    const rows = cells(text), errors = [], lists = new Map(), head = (rows.shift() || []).map(h => h.toLowerCase());
    const at = k => head.findIndex(h => NAMES[k].includes(h));
    const list = at('list'), number = at('number'), columns = [];
    head.forEach((h, i) => {
      if (i === list || i === number || !h) return;
      const phase = /^(phase|fase)([ _](.+))?$/.exec(h), lang = phase ? phase[3] || base : NAMES.text.includes(h) ? base : h;
      if (LANG.test(lang)) columns.push([i, phase ? 'phases' : 'texts', lang.replace('_', '-')]);
      else errors.push([1, 'column', head[i]]);
    });
    if (number < 0) errors.push([1, 'no_number', '']);
    if (list < 0 && !only) errors.push([1, 'no_list', '']);
    if (!columns.some(c => c[1] === 'texts')) errors.push([1, 'no_text', '']);
    if (errors.length) return { lists, errors };
    rows.forEach((r, i) => {
      const name = list < 0 ? only : r[list], no = r[number] || '';
      if (!name) return void errors.push([i + 2, 'no_name', '']);
      if (!/^-?\d{1,10}$/.test(no) || Math.abs(+no) > 2147483647) return void errors.push([i + 2, 'number', no]);
      if (!lists.has(name)) lists.set(name, { name, texts: {}, phases: {} });
      const l = lists.get(name);
      for (const [c, kind, lang] of columns) if (r[c]) (l[kind][+no] ||= {})[lang] = r[c];
    });
    return { lists, errors };
  }

  const quote = s => /[";,\t\r\n]/.test(s) || s !== s.trim() ? `"${s.replaceAll('"', '""')}"` : s;
  // A text that Excel would take for a formula gets a space in front, which reading takes off.
  const safe = s => quote(/^[=+@-]/.test(s) ? ' ' + s : s);
  const languages = (lists, kind) => [...new Set(lists.flatMap(l => Object.values(l[kind] || {}).flatMap(Object.keys)))].sort();
  function table(lists) {
    const langs = languages(lists, 'texts'), phases = languages(lists, 'phases');
    const out = [['list', 'number', ...langs, ...phases.map(l => 'phase ' + l)].join(';')];
    for (const l of lists) for (const no of Object.keys(l.texts).map(Number).sort((a, b) => a - b))
      out.push([safe(l.name), no, ...langs.map(g => safe(l.texts[no][g] || '')), ...phases.map(g => safe(l.phases?.[no]?.[g] || ''))].join(';'));
    return '\uFEFF' + out.join('\r\n') + '\r\n';
  }

  // `file` put over `have`. With `whole` what is not in the file goes away.
  function merge(have, file, whole) {
    const next = { name: file.name, texts: {}, phases: {} }, count = { added: 0, changed: 0, removed: 0 };
    for (const kind of ['texts', 'phases']) {
      const a = have?.[kind] || {}, b = file[kind] || {};
      for (const no of new Set([...Object.keys(whole ? {} : a), ...Object.keys(b)])) next[kind][no] = { ...(whole ? {} : a[no]), ...b[no] };
    }
    const text = (l, no) => JSON.stringify([l?.texts?.[no], l?.phases?.[no]].map(x => Object.entries(x || {}).sort()));
    for (const no in next.texts) if (!have?.texts?.[no]) count.added++; else if (text(have, no) !== text(next, no)) count.changed++;
    for (const no in have?.texts || {}) if (!next.texts[no]) count.removed++;
    // A phase needs a text in the same language.
    for (const no in next.phases) { for (const g in next.phases[no]) if (!next.texts[no]?.[g]) delete next.phases[no][g]; if (!Object.keys(next.phases[no]).length) delete next.phases[no]; }
    return { list: next, count };
  }

  const api = { parse, table, merge, languages };
  if (typeof module === 'object') module.exports = api; else root.TextsFile = api;
})(globalThis);
