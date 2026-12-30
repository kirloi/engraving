/** The fonts in the middle. Only the rows in view exist, so ten thousand are as quick as ten. */

import { act, app, call, draw, link, say, turn } from './app.js';
import { ask, button, choices, h, icon, iconButton, openMenu, redraw } from './dom.js';
import { drawing, setIn } from './fonts.js';
import { getIt, googleDoor, isGetting } from './google.js';
import { count, idOf, inScope, ofKinds, onState, rowAt, rows, search, usable, usual } from './model.js';
import { newCollection } from './side.js';

const SAMPLE = 'Hamburgefonstiv 0123';
const list = document.getElementById('list');
const place = document.getElementById('rows');
let all = { rows: [], height: 0 };
let shown = [];
/** Rows that are on screen, by what they show, so that scrolling makes only the new ones. */
let made = new Map();
let anchor = null;

/** What a font is shown with. One without letters shows its own signs. */
export const sample = (font) => font?.own || app.library.settings.sample || SAMPLE;

export function drawList() {
  const { settings } = app.library;
  shown = ofKinds(search(inScope(app.library, app.scope), app.search), app.kinds);
  const tall = Math.round(settings.size * 1.45 + 34);
  all = rows(shown, app.open, tall, Math.round(Math.max(settings.size * 0.7, 18) * 1.45 + 14));
  if (!app.font || !shown.some((f) => f.name === app.font.family)) {
    app.picked = new Set([...app.picked].filter((name) => shown.some((f) => f.name === name)));
    const first = shown.find((f) => app.picked.has(f.name)) ?? shown[0];
    app.font = first ? { family: first.name, id: idOf(usual(first)) } : null;
  }
  place.style.height = `${all.height}px`;
  made = new Map();
  place.replaceChildren();
  if (!shown.length) place.append(nothing());
  drawRows();
}

function nothing() {
  const { scope, kinds, status } = app;
  if (scope.type === 'google' && !app.google) return googleDoor();
  if (status.reading.length && !app.search && !kinds.size) return h('p', { className: 'nothing' }, 'Reading your fonts…');
  if (app.search || kinds.size) {
    return h('div', { className: 'nothing' }, h('p', {}, app.search ? `No font here matches “${app.search}”.` : 'No font here is all of these.'),
      button('Show everything here', () => { app.search = ''; kinds.clear(); draw(); }));
  }
  const words = { on: 'No font is on. Turn one on with the switch beside it.', starred: 'Star the fonts you reach for most, and find them here.', collection: 'This collection is empty. Add fonts to it from their menu.' };
  return h('p', { className: 'nothing' }, words[scope.type] ?? 'There are no fonts in this folder.');
}

function drawRows() {
  const from = rowAt(all.rows, list.scrollTop - 300);
  const to = rowAt(all.rows, list.scrollTop + list.clientHeight + 300);
  const next = new Map();
  for (const row of all.rows.slice(from, to + 1)) {
    const key = `${row.family.name}\n${row.isStyle ? idOf(row.font) : ''}`;
    const element = made.get(key) ?? makeRow(row);
    element.style.top = `${row.top}px`;
    next.set(key, element);
    if (!made.has(key)) place.append(element);
  }
  for (const [key, element] of made) if (!next.has(key)) element.remove();
  made = next;
}
list.addEventListener('scroll', drawRows, { passive: true });
new ResizeObserver(drawRows).observe(list);

function makeRow({ family, font, isStyle, tall }) {
  const isGoogle = Boolean(family.google);
  const { settings, starred } = app.library;
  const fonts = isStyle ? [font] : family.fonts;
  const state = onState(fonts);
  const isOpen = app.open.has(family.name);
  const isPicked = isStyle ? app.font?.id === idOf(font) && app.font.family === family.name : app.picked.has(family.name);
  const word = h('span', { className: 'word', css: { 'font-size': `${isStyle ? Math.max(settings.size * 0.7, 18) : settings.size}px` } }, sample(font));
  setIn(word, font, (why) => {
    word.classList.add('missing');
    const image = h('img', { src: drawing(font), alt: '', onerror: () => word.replaceChildren(family.name) });
    word.replaceChildren(why === 'away' ? image : 'This font can’t be shown.');
  });
  const isAway = fonts.every((f) => f.is_away);
  const isKept = isAway && fonts.some((f) => f.is_kept);
  const star = !isStyle && fonts.some((f) => starred.includes(f.hash));
  const toggle = h('input', { type: 'checkbox', role: 'switch', checked: state === 'on', disabled: state === 'never' || (isAway && !isKept && state === 'off'),
    'aria-label': `${family.name} ${isStyle ? font.style : ''}`, title: state === 'never' ? 'A web font, for browsers only' : state === 'some' ? 'Some styles are on' : '',
    onclick: (e) => e.stopPropagation(), onchange: (e) => turn(fonts, e.target.checked) });
  toggle.indeterminate = state === 'some';
  const isBusy = isGoogle && isGetting(family.name);
  const end = !isGoogle ? toggle : isStyle ? null
    : family.is_here ? h('span', { className: 'hint here' }, icon('check'), 'In your library')
    : button(isBusy || 'Get', (e) => { e.stopPropagation(); getIt(family.name); }, { disabled: Boolean(isBusy), key: `get ${family.name}`, tabIndex: -1 });
  const signs = isGoogle ? [family.google.axes.length > 0 && h('span', { className: 'sign', title: 'Variable' }, icon('variable'))] : [
    isAway && h('span', { className: 'sign', title: isKept ? 'Its drive is away. The copy on this computer works.' : 'Its drive is away.' }, icon('away')),
    fonts.every((f) => f.is_web) && h('span', { className: 'sign', title: 'A web font, for browsers only' }, icon('web')),
    fonts.some((f) => f.is_variable) && h('span', { className: 'sign', title: 'Variable' }, icon('variable')),
    star && h('span', { className: 'sign red', title: 'Starred' }, icon('starred')),
  ];
  return h('div', { className: `font ${isStyle ? 'style' : ''} ${isAway && !isKept ? 'away' : ''}`, role: 'option', 'aria-selected': String(isPicked), css: { height: `${tall}px` },
    onclick: (e) => choose(e, family, font, isStyle), ondblclick: () => !isStyle && twist(family), oncontextmenu: (e) => !isGoogle && menu(e, family, font, isStyle) },
    !isStyle && family.fonts.length > 1
      ? iconButton(isOpen ? 'Hide the styles' : 'Show the styles', 'right', (e) => { e.stopPropagation(); twist(family); }, { className: `small twist ${isOpen ? 'down' : ''}`, tabIndex: -1 })
      : h('span', { className: 'twist' }),
    h('div', { className: 'text' },
      h('div', { className: 'label' }, h('strong', { className: 'cut' }, isStyle ? font.style : family.name),
        !isStyle && h('small', {}, family.fonts.length > 1 ? count(family.fonts.length, 'style') : font.style), signs),
      word),
    end);
}

function twist(family) {
  if (!app.open.delete(family.name)) app.open.add(family.name);
  draw();
}

function choose(event, family, font, isStyle) {
  const { picked } = app;
  if (event.shiftKey && anchor) {
    const [a, b] = [anchor, family.name].map((name) => shown.findIndex((f) => f.name === name)).sort((x, y) => x - y);
    shown.slice(Math.max(a, 0), b + 1).forEach((f) => picked.add(f.name));
  } else if (event.ctrlKey || event.metaKey) {
    if (!picked.delete(family.name)) picked.add(family.name);
    anchor = family.name;
  } else {
    picked.clear();
    picked.add(family.name);
    anchor = family.name;
  }
  app.font = { family: family.name, id: idOf(isStyle ? font : usual(family)) };
  draw();
}

/** What a menu or a button is about: the picked families, or only the one under the pointer. */
function meant(family, font, isStyle) {
  if (isStyle) return [font];
  const names = app.picked.has(family.name) ? app.picked : new Set([family.name]);
  return shown.filter((f) => names.has(f.name)).flatMap((f) => f.fonts);
}

function menu(event, family, font, isStyle) {
  const fonts = meant(family, font, isStyle);
  const hashes = [...new Set(fonts.map((f) => f.hash))];
  const { starred, collections } = app.library;
  const isStarred = hashes.every((x) => starred.includes(x));
  const state = onState(fonts);
  const { scope } = app;
  openMenu(event, [
    { title: 'Turn on', disabled: state === 'on' || state === 'never', act: () => turnMany(fonts) },
    { title: 'Turn off', disabled: state === 'off' || state === 'never', act: () => turn(fonts, false) },
    null,
    { title: 'Star', on: isStarred, act: () => act('star', { fonts: hashes, on: !isStarred }) },
    ...collections.map((c) => {
      const isIn = hashes.every((x) => c.fonts.includes(x));
      return { title: `In ${c.name}`, on: isIn, act: () => act('put_in', { id: c.id, fonts: hashes, on: !isIn }) };
    }),
    { title: 'New collection…', act: () => newCollection(hashes) },
    null,
    { title: 'Show the file', disabled: font.is_away, act: () => act('reveal', { hash: font.hash }) },
    scope.type === 'collection' && { title: 'Take out of this collection', act: () => act('put_in', { id: scope.id, fonts: hashes, on: false }) },
  ].filter(Boolean).flatMap((item, i, items) => (item === null && items[i - 1] === null ? [] : [item])));
}

export function keys(event) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  const at = shown.findIndex((f) => f.name === app.font?.family);
  if (step && shown.length) {
    event.preventDefault();
    const family = shown[Math.max(0, Math.min(shown.length - 1, at + step))];
    choose({ shiftKey: event.shiftKey }, family, usual(family));
    const row = all.rows.find((r) => r.family.name === family.name);
    if (row.top < list.scrollTop) list.scrollTop = row.top;
    if (row.top + row.tall > list.scrollTop + list.clientHeight) list.scrollTop = row.top + row.tall - list.clientHeight;
  } else if (event.key === ' ' && at >= 0 && event.target === list && !shown[at].google) {
    event.preventDefault();
    const fonts = meant(shown[at]);
    turn(fonts, onState(fonts) !== 'on');
  } else if (event.key === 'a' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    shown.forEach((f) => app.picked.add(f.name));
    draw();
  }
}

/** Brings a family into view, once the list is drawn. */
export function reach(name) {
  requestAnimationFrame(() => requestAnimationFrame(() => {
    const row = all.rows.find((r) => r.family.name === name);
    if (row) list.scrollTop = Math.max(0, row.top - list.clientHeight / 3);
  }));
}

let saving = 0;
let typing = 0;
function set(patch) {
  Object.assign(app.library.settings, patch);
  // Each text is asked of Google anew, so it waits until the typing stops.
  clearTimeout(typing);
  if (app.scope.type === 'google' && 'sample' in patch) typing = setTimeout(draw, 500);
  else draw();
  clearTimeout(saving);
  saving = setTimeout(() => call('set', { patch: { sample: app.library.settings.sample, size: app.library.settings.size } }).catch(say), 400);
}

/** Hundreds of fonts at once slow down every app that lists them, so that is asked first. */
async function turnMany(fonts) {
  const many = usable(fonts).length;
  if (many > 150 && !(await ask({ title: `Turn on ${many.toLocaleString('en')} fonts?`, action: 'Turn them on',
    text: 'Apps get slower with every font that is on. It is quicker to turn on only the families you need.' }))) return;
  turn(fonts, true);
}

export function drawFoot(foot) {
  const { settings } = app.library;
  const isPart = app.picked.size > 1;
  const fonts = (isPart ? shown.filter((f) => app.picked.has(f.name)) : shown).flatMap((f) => f.fonts);
  const isGoogle = app.scope.type === 'google';
  const [can, on] = isGoogle ? [0, 0] : [usable(fonts).length, fonts.filter((f) => f.is_on).length];
  redraw(foot,
    h('input', { type: 'text', className: 'sample', value: settings.sample, placeholder: SAMPLE, 'aria-label': 'Text to look at', data: { key: 'sample' }, oninput: (e) => set({ sample: e.target.value }) }),
    h('input', { type: 'range', min: 14, max: 120, value: settings.size, 'aria-label': 'Size', title: `${settings.size} px`, data: { key: 'size' }, oninput: (e) => set({ size: Number(e.target.value) }) }),
    h('span', { className: 'hint cut' }, `${isPart ? `${app.picked.size.toLocaleString('en')} picked` : count(shown.length, 'family', 'families')}, ${count(fonts.length, 'font')}`),
    isGoogle ? h('div', { className: 'orders' }, app.google && choices('Order', [['popular', 'Popular'], ['new', 'New'], ['name', 'A to Z']], app.order, (order) => {
      app.order = order;
      link();
      list.scrollTop = 0;
      draw();
    })) : h('div', { className: 'row' },
      on > 0 && button(`Turn off ${on.toLocaleString('en')}`, () => turn(fonts.filter((f) => f.is_on), false), { key: 'all off' }),
      can > on && button(`Turn on ${(can - on).toLocaleString('en')}`, () => turnMany(fonts.filter((f) => !f.is_on)), { key: 'all on', className: isPart || app.scope.type === 'collection' ? 'main' : '' })));
}

