/** Icons that become a font. */

import { act, app, draw, pick, say } from './app.js';
import { ask, button, choices, h, hint, icon, iconButton, openMenu, redraw, switchRow } from './dom.js';
import { address } from './fonts.js';
import { reach } from './list.js';
import { ago, count } from './model.js';

let style = null;
let picked = new Set();
let shownSet = null;

export const current = () => app.library.icon_sets.find((s) => s.id === app.scope.id);

export function openSet(id) {
  app.scope = { type: 'icons', id };
  app.page = 'icons';
  draw();
}

/** Says what came of adding icons, and shows them. */
export function added(out) {
  if (!out) return;
  const { set, done, failed } = out;
  if (failed.length) {
    const [first] = failed;
    say(`${done ? `${count(done, 'icon')} added. ` : ''}${failed.length === 1 ? '' : `${failed.length} couldn’t be used. `}${first.name}: ${first.why}`);
  } else if (!done) say('There is no SVG in it. Export your icons as SVG first.');
  if (done) openSet(set);
}

export async function newSet() {
  added(await act('icons_choose', { id: null, folder: false }));
}

const more = (set) => (event) => openMenu(event, [
  { title: 'Add SVG files…', act: async () => added(await act('icons_choose', { id: set.id, folder: false })) },
  { title: 'Add a folder of SVG files…', act: async () => added(await act('icons_choose', { id: set.id, folder: true })) },
]);

async function rename(set) {
  const name = await ask({ title: 'Name the font', value: set.name, action: 'Rename', text: 'Apps show this name in their font menus.' });
  if (name) act('icons_rename', { id: set.id, name });
}

async function forget(set) {
  const isSure = await ask({ title: `Forget ${set.name}?`, action: 'Forget it',
    text: set.made.length ? 'Its font stays in the library, but it can’t be changed any more. Your SVG files stay where they are.' : 'Your SVG files stay where they are.' });
  if (isSure) act('icons_forget', { id: set.id });
}

export const setMenu = (set) => (event) => openMenu(event, [
  { title: 'Rename…', act: () => rename(set) },
  { title: 'Show its files', disabled: !set.made.length, act: () => act('icons_reveal', { id: set.id }) },
  null,
  { title: 'Forget it…', act: () => forget(set) },
]);

async function make(set) {
  const out = await act('icons_make', { id: set.id });
  if (out && !out.failed.length) say(`${set.name} is made, with ${count(out.done, 'style')}. It is in your library and on.`);
}

function choose(event, set, one) {
  if (event.ctrlKey || event.metaKey) {
    if (!picked.delete(one.code)) picked.add(one.code);
  } else picked = new Set(picked.size === 1 && picked.has(one.code) ? [] : [one.code]);
  draw();
}

const code = (n) => n.toString(16).toUpperCase();

async function copy(text, done) {
  try { await navigator.clipboard.writeText(text); say(done); } catch { say('It couldn’t be copied.'); }
}

export function drawIcons(place) {
  const set = current();
  if (!set) return;
  if (shownSet !== set.id) { shownSet = set.id; picked.clear(); style = null; }
  const there = new Set(set.icons.map((i) => i.code));
  for (const c of picked) if (!there.has(c)) picked.delete(c);
  const names = set.styles.map(([name]) => name);
  if (!names.includes(style)) style = names.includes('Regular') ? 'Regular' : names[0];
  const thicker = set.styles.find(([name]) => name === style)?.[1] ?? 1;
  const isWorking = app.status.is_working;

  const tile = (one) => {
    const drawing = one.drawings[style] ?? one.drawings.Regular ?? Object.values(one.drawings)[0];
    const lacks = drawing.left_out ?? [];
    return h('button', { type: 'button', className: 'glyph', 'aria-pressed': String(picked.has(one.code)), data: { key: `icon ${one.code}` },
      title: `${one.name}, U+${code(one.code)}${lacks.length ? `. Left out: ${lacks.join(' and ')}` : ''}`, onclick: (e) => choose(e, set, one) },
      h('img', { src: address(`icon/${drawing.svg}/${Math.round(thicker * 100)}`), alt: '', loading: 'lazy' }),
      h('span', { className: 'cut' }, one.name),
      lacks.length > 0 && icon('warning'));
  };

  const one = picked.size === 1 && set.icons.find((i) => picked.has(i.code));
  const letter = one && String.fromCodePoint(one.code);
  redraw(place,
    h('div', { className: 'bar' },
      h('button', { type: 'button', className: 'title', title: 'Rename', onclick: () => rename(set) }, h('h1', { className: 'cut' }, set.name)),
      h('span', { className: 'hint grow cut' }, count(set.icons.length, 'icon'), set.made.length && !set.is_changed ? `, made ${ago(set.when)}` : set.made.length ? ', changed since it was made' : ''),
      names.length > 1 && h('div', { className: 'styles-choice' }, choices('Style', names.map((n) => [n, n]), style, (s) => { style = s; draw(); })),
      button('Add icons', more(set), {}, 'plus')),
    h('div', { className: 'glyphs', data: { scroll: `icons ${set.id}` } }, set.icons.map(tile),
      !set.icons.length && h('p', { className: 'nothing' }, 'This set is empty. Drop SVG icons on it.')),
    h('div', { className: 'actions' },
      one ? h('div', { className: 'row grow' },
        h('input', { type: 'text', value: one.name, 'aria-label': 'Name of the icon', data: { key: `name ${one.code}` }, onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); },
          onchange: (e) => act('icon_rename', { id: set.id, code: one.code, name: e.target.value }) }),
        h('span', { className: 'hint' }, `U+${code(one.code)}`),
        iconButton('Copy the character', 'copy', () => copy(letter, `${one.name} is copied. Paste it in text set in ${set.name}.`), { className: 'small' }),
        button('Take it out', () => act('icon_remove', { id: set.id, codes: [one.code] })))
      : picked.size ? h('div', { className: 'row grow' }, h('span', { className: 'hint' }, `${picked.size} picked`), button('Take them out', () => act('icon_remove', { id: set.id, codes: [...picked] })))
      : h('div', { className: 'grow weights', title: set.can_have_weights ? '' : 'Only for icons that are all drawn with lines' },
        switchRow('Light and Bold too', set.weights && set.can_have_weights, (on) => act('icons_weights', { id: set.id, on }), !set.can_have_weights),
        !set.can_have_weights && set.icons.length > 0 && hint('Only for icons drawn with lines.')),
      set.made.length > 0 && !set.is_changed && button('Show it in the library', () => {
        app.kinds.clear();
        app.search = '';
        pick({ type: 'all' });
        app.picked.add(set.name);
        app.font = { family: set.name, id: '' };
        reach(set.name);
      }),
      button(isWorking ? 'Making it…' : set.made.length ? 'Make it again' : 'Make the font', () => make(set), { className: 'main', disabled: isWorking || !set.icons.length || (set.made.length > 0 && !set.is_changed), key: 'make' })));
}
