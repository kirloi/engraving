/** Fonts that something else installed, and taking them over. */

import { act, app, call, draw, say } from './app.js';
import { ask, button, h, hint, icon, redraw } from './dom.js';
import { ago, count } from './model.js';

let found = null, isLooking = false, isTaking = false;
let picked = new Set();
let opened = new Set();
let seen = null;

async function look() {
  isLooking = true;
  try { found = await call('installed'); } catch (error) { say(error); }
  isLooking = false;
  const there = new Set(found?.fonts.map((f) => f.entry));
  picked = new Set([...picked].filter((e) => there.has(e)));
  draw();
}

/** Those of each font manager, this user's, and everyone's. */
function groups() {
  const { system } = app.library;
  const managers = new Map();
  for (const f of found.fonts.filter((f) => f.origin === 'manager')) managers.set(f.who, [...(managers.get(f.who) ?? []), f]);
  return [
    ...[...managers].map(([who, fonts]) => ({ key: `manager ${who}`, title: who ? `Turned on by ${who}` : 'Turned on from elsewhere', fonts,
      text: `The files stay where they are, and any that the library lacks is copied to ${found.home}.${who ? ` Close ${who} afterwards, or it may turn them on again.` : ''}` })),
    { key: 'user', title: 'Installed by you', fonts: found.fonts.filter((f) => f.origin === 'user'), text: `The files move to ${found.home}, which joins the library.` },
    { key: 'everyone', title: 'Installed for everyone', fonts: found.fonts.filter((f) => f.origin === 'everyone'),
      text: system === 'windows' ? `The files move to ${found.home}. Windows asks for an administrator’s permission.` : 'Take these out with the system’s own font app, or its packages.' },
  ].filter((g) => g.fonts.length);
}

async function take(keepOn) {
  const entries = [...picked];
  if (!keepOn) {
    const isSure = await ask({ title: `Turn off ${count(entries.length, 'font')}?`, action: 'Take over and turn off',
      text: 'Apps lose them until you turn them on here. Open documents may show another font in their place. You can put them all back.' });
    if (!isSure) return;
  }
  isTaking = true;
  draw();
  const out = await act('take', { entries, keepOn });
  isTaking = false;
  picked.clear();
  if (out && !out.failed.length) say(`${count(out.done, 'font')} taken over.`);
  await look();
}

export function drawInstalled(place) {
  // Looked at again each time the page is opened, or when the library changed under it.
  if (seen !== app.library) { seen = app.library; if (!isLooking) look(); }
  if (!found) { redraw(place, h('div', { className: 'column' }, hint('Looking at what is installed…'))); return; }
  const all = groups();
  const free = (g) => g.fonts.filter((f) => !f.refused);
  const total = all.reduce((n, g) => n + free(g).length, 0);
  const { taken } = app.library;

  const group = (g) => {
    const can = free(g);
    const inIt = can.filter((f) => picked.has(f.entry)).length;
    const isOpen = opened.has(g.key);
    const box = h('input', { type: 'checkbox', checked: can.length > 0 && inIt === can.length, disabled: !can.length, 'aria-label': g.title, data: { key: `box ${g.key}` },
      onchange: (e) => { can.forEach((f) => (e.target.checked ? picked.add(f.entry) : picked.delete(f.entry))); draw(); } });
    box.indeterminate = inIt > 0 && inIt < can.length;
    return h('section', { className: 'card' },
      h('div', { className: 'row' }, box, h('h2', { className: 'grow' }, `${g.title}, ${g.fonts.length.toLocaleString('en')}`),
        button(isOpen ? 'Hide them' : 'Show them', () => { if (!opened.delete(g.key)) opened.add(g.key); draw(); }, { key: `open ${g.key}` })),
      hint(g.text),
      isOpen && h('ul', { className: 'entries', data: { scroll: g.key } }, g.fonts.map((f) => h('li', {}, h('label', { title: f.refused ?? f.path },
        h('input', { type: 'checkbox', checked: picked.has(f.entry), disabled: Boolean(f.refused), data: { key: `entry ${f.entry}` }, onchange: (e) => { if (e.target.checked) picked.add(f.entry); else picked.delete(f.entry); draw(); } }),
        h('span', { className: 'cut grow' }, `${f.family} ${f.style}`), h('small', { className: 'cut' }, f.refused ? 'Can’t be read' : f.in_library ? 'In your library' : ''))))));
  };

  redraw(place, h('div', { className: 'column', data: { scroll: 'installed' } },
    h('div', { className: 'intro' }, h('h1', {}, total ? `${count(total, 'font')} turned on elsewhere` : 'Engraving has them all'),
      h('p', {}, total ? 'Take them over, and one switch here decides about each of them. Nothing is lost: files are moved, never deleted, and you can put each font back.'
        : 'Apart from the system’s own fonts, everything that is on was turned on here.')),
    all.map(group),
    h('section', { className: 'card still' }, h('div', { className: 'row' }, icon('lock'), h('h2', { className: 'grow' }, `Came with the system, ${found.systems.toLocaleString('en')}`)), hint('The system and its apps need these, so Engraving leaves them alone.')),
    taken.length > 0 && h('section', { className: 'card' }, h('div', { className: 'row' }, h('h2', { className: 'grow' }, `Taken over, ${taken.length.toLocaleString('en')}`),
      button(opened.has('taken') ? 'Hide them' : 'Show them', () => { if (!opened.delete('taken')) opened.add('taken'); draw(); }, { key: 'open taken' })),
      opened.has('taken') && h('ul', { className: 'entries', data: { scroll: 'taken' } }, taken.map((t) => h('li', { className: 'row' }, h('span', { className: 'cut grow', title: t.was.path }, t.name), h('small', {}, ago(t.when)),
        button('Put back', async () => { await act('put_back', { hash: t.hash, entry: t.was.entry }); look(); }, { key: `back ${t.was.entry}`, disabled: isTaking })))))),
  total > 0 && h('div', { className: 'actions' }, h('span', { className: 'grow hint' }, isTaking ? 'Taking them over…' : picked.size ? `${picked.size.toLocaleString('en')} picked` : 'Pick what to take over.'),
    button('Take over and turn off', () => take(false), { disabled: !picked.size || isTaking }),
    button('Take over and keep on', () => take(true), { className: 'main', disabled: !picked.size || isTaking })));
}
