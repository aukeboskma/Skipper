// A terminal on a VM, in a tab of its own: /terminal?vm=conf-1, or without a name on the
// management VM itself. The server checks who asks and starts the shell (skipper_terminal.py).
// Output is fetched with a request that waits for it; keys go one request at a time, in order.
'use strict';
const $ = s => document.querySelector(s);
let lang = null;
try { lang = localStorage.getItem('lang'); } catch { /* then the language of the browser */ }
if (!TEXTS[lang]) lang = navigator.language.startsWith('nl') ? 'nl' : 'en';
const has = k => k in TEXTS[lang];
const t = (k, p = {}) => (TEXTS[lang][k] ?? k).replace(/\{(\w+)\}/g, (_, x) => p[x] ?? '');
const vm = new URLSearchParams(location.search).get('vm') || '';
const pause = ms => new Promise(done => setTimeout(done, ms));

async function api(path, body, more = {}) {
  let r;
  try {
    r = await fetch('/api/' + path, body === undefined ? { cache: 'no-store' }
      : { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Skipper': '1' }, body: JSON.stringify(body), ...more });
  } catch { throw Object.assign(new Error('offline'), { offline: true }); }
  const d = await r.json().catch(() => ({}));
  if (!r.ok) throw Object.assign(new Error(d.error || r.status), { status: r.status, data: d, offline: r.status === 503 });
  return d;
}
const reason = e => e.message === 'locked' ? t('error.locked', { minutes: Math.ceil((e.data.seconds || 300) / 60) })
  : has('error.' + e.message) ? t('error.' + e.message) : t('error.other', { error: e.message });

const term = new Terminal({ cursorBlink: true, fontSize: 14, fontFamily: 'ui-monospace, Consolas, "DejaVu Sans Mono", monospace', scrollback: 10000, theme: { background: '#14171a', foreground: '#e6e9ec' } });
const fit = new FitAddon.FitAddon();
term.loadAddon(fit);
term.open($('#screen'));

let id = null;
const size = () => ({ cols: term.cols, rows: term.rows });

function show(key, closed) {
  $('#state').textContent = t(key);
  $('#again').hidden = !closed; $('#close').hidden = closed;
}
function ended(key) {
  id = null; waiting = []; show(key, true);
}

async function open(password) {
  fit.fit();
  $('#again').hidden = true;
  try {
    const d = await api('terminal-open', { vm, ...size(), password });
    $('#door').hidden = true; $('#password').value = ''; $('#error').textContent = '';
    id = d.id; term.reset(); show('terminal.open', false); term.focus();
    read(d.id);
  } catch (e) {
    $('#password').value = '';
    if (e.message === 'session') return location.assign('/');
    if (e.message === 'password' || e.message === 'wrong') {
      $('#door').hidden = false; $('#password').focus();
      $('#error').textContent = e.message === 'wrong' ? t('error.wrong_password') : '';
    } else if ($('#door').hidden) { show('terminal.failed', true); term.writeln(reason(e)); } else $('#error').textContent = reason(e);
  }
}

async function read(mine) {
  let from = 0, missed = 0;
  while (id === mine) {
    let d;
    try { d = await api(`terminal-read?id=${mine}&from=${from}`); missed = 0; } catch (e) {
      if (id !== mine) return;
      if (!e.offline || ++missed > 20) return ended('terminal.lost');
      show('terminal.waiting', false);
      await pause(1000);
      continue;
    }
    if (id !== mine) return;
    show('terminal.open', false);
    from = d.next;
    if (d.data) await new Promise(done => term.write(Uint8Array.from(atob(d.data), c => c.charCodeAt(0)), done));
    if (d.closed) return ended('terminal.closed');
  }
}

let waiting = [], sending = false;
async function send() {
  if (sending) return;
  sending = true;
  while (waiting.length && id) {
    // Together what was typed meanwhile, but not more than the server takes at once.
    const bytes = waiting.splice(0, 4000);
    try { await api('terminal-write', { id, data: btoa(String.fromCharCode(...bytes)) }); } catch (e) {
      // Not again: nobody knows whether it arrived.
      if (!e.offline) ended('terminal.lost');
    }
  }
  sending = false;
}
const type = bytes => { if (id) { for (const b of bytes) waiting.push(b); send(); } };
term.onData(text => type(new TextEncoder().encode(text)));
term.onBinary(text => type(Uint8Array.from(text, c => c.charCodeAt(0))));
term.onResize(() => { if (id) api('terminal-write', { id, ...size() }).catch(() => {}); });

let later = 0;
addEventListener('resize', () => { clearTimeout(later); later = setTimeout(() => fit.fit(), 150); });
addEventListener('pagehide', () => { if (id) api('terminal-write', { id, close: true }, { keepalive: true }).catch(() => {}); });
// Ctrl+Shift+C and V copy and paste, because Ctrl+C is for the program.
term.attachCustomKeyEventHandler(e => {
  if (e.type !== 'keydown' || !e.ctrlKey || !e.shiftKey || e.code !== 'KeyC') return !(e.ctrlKey && e.shiftKey && e.code === 'KeyV');
  if (term.hasSelection()) navigator.clipboard?.writeText(term.getSelection());
  e.preventDefault();
  return false;
});
$('#close').addEventListener('click', () => { if (id) api('terminal-write', { id, close: true }).catch(() => {}); });
$('#again').addEventListener('click', () => open());
$('#door').addEventListener('submit', async ev => {
  ev.preventDefault();
  $('#go').disabled = true;
  await open($('#password').value);
  $('#go').disabled = false;
});

document.documentElement.lang = lang;
document.title = (vm || t('terminal.own')) + ' · Terminal';
$('#name').textContent = vm || t('terminal.own');
for (const [k, key] of [['again', 'terminal.again'], ['close', 'terminal.close'], ['door-title', 'terminal.title'], ['door-text', 'terminal.password'], ['door-label', 'login.password'], ['go', 'terminal.go']]) $('#' + k).textContent = t(key, { name: vm || t('terminal.own') });
open();
