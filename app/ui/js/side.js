/** The places on the left: everything, what is on, folders and collections. */

import { act, app, draw, pick } from './app.js';
import { ask, h, icon, iconButton, openMenu, redraw } from './dom.js';
import { newSet, openSet, setMenu } from './icons.js';
import { ago, count, tree } from './model.js';

const opened = new Set();
const nameOf = (path) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

export function drawSide(place, add) {
  const { library, scope, status } = app;
  const isHere = (s) => app.page === (s.type === 'icons' ? 'icons' : 'library') && s.type === scope.type && s.id === scope.id && (s.way ?? '') === (scope.way ?? '');
  const row = (s, symbol, title, number, more = {}) => h('div', { className: `place ${more.className ?? ''}`, css: { '--deep': more.deep ?? 0 }, data: { here: isHere(s) } },
    more.twist,
    h('button', { type: 'button', className: 'go', 'aria-current': isHere(s) ? 'page' : undefined, title: more.title, data: { key: `place ${s.type} ${s.id ?? ''} ${s.way ?? ''}` },
      onclick: more.open ?? (() => pick(s)), oncontextmenu: more.menu }, symbol && icon(symbol), h('span', { className: 'cut' }, title), h('span', { className: 'number' }, more.busy ?? number)),
    more.menu && iconButton(`More about ${title}`, 'more', more.menu, { className: 'small on-hover' }));

  const total = (has) => library.families.filter((f) => f.fonts.some(has)).length;
  const starred = new Set(library.starred);
  const folders = library.folders.flatMap((folder) => {
    const root = tree(library, folder.id);
    const isAway = folder.state !== 'here';
    const reading = status.reading.find((r) => r.folder === folder.id);
    const why = folder.state === 'away' ? `Its drive is away. Last here ${ago(folder.seen)}. Its fonts are kept.`
      : folder.state === 'empty' ? 'There is nothing in this folder now, so its drive is probably away. Its fonts are kept.' : folder.path;
    const twist = (key, node) => (node.inside.size
      ? iconButton(opened.has(key) ? 'Close' : 'Open', 'right', () => { if (!opened.delete(key)) opened.add(key); draw(); }, { className: `small twist ${opened.has(key) ? 'down' : ''}`, key: `twist ${key}` })
      : h('span', { className: 'twist' }));
    const menu = (event) => openMenu(event, [
      { title: 'Turn on whatever is put in it', on: folder.is_auto, act: () => act('set_auto', { id: folder.id, on: !folder.is_auto }) },
      { title: 'Read it again', act: () => act('read_again', { id: folder.id }) },
      null,
      { title: 'Take it out of the library…', act: () => forget(folder) },
    ]);
    const inside = (node, deep) => [...node.inside.values()].sort((a, b) => a.name.localeCompare(b.name)).flatMap((n) => {
      const key = `${folder.id}/${n.way}`;
      return [row({ type: 'folder', id: folder.id, way: n.way }, null, n.name, n.count.toLocaleString('en'), { deep, twist: twist(key, n), className: isAway ? 'away' : '' }),
        ...(opened.has(key) ? inside(n, deep + 1) : [])];
    });
    return [
      row({ type: 'folder', id: folder.id, way: '' }, isAway ? 'away' : folder.is_auto ? 'auto' : folder.can_leave ? 'server' : 'folder', nameOf(folder.path), root.count.toLocaleString('en'),
        { twist: twist(`${folder.id}`, root), menu, title: why, className: isAway ? 'away' : '', busy: reading && `${Math.floor((reading.done / Math.max(reading.total, 1)) * 100)}%` }),
      ...(isHere({ type: 'folder', id: folder.id, way: '' }) && isAway ? [h('p', { className: 'hint why' }, why)] : []),
      ...(opened.has(`${folder.id}`) ? inside(root, 1) : []),
    ];
  });

  redraw(place, h('div', { className: 'scroll', data: { scroll: 'side' } },
    row({ type: 'all' }, 'all', 'All fonts', library.families.length.toLocaleString('en')),
    row({ type: 'on' }, 'on', 'On now', total((f) => f.is_on).toLocaleString('en')),
    row({ type: 'starred' }, 'star', 'Starred', total((f) => starred.has(f.hash)).toLocaleString('en')),
    row({ type: 'google' }, 'google', 'Google Fonts', library.google?.length.toLocaleString('en') ?? ''),
    h('div', { className: 'head' }, h('h2', {}, 'Folders'), iconButton('Add fonts', 'plus', add, { className: 'small' })),
    folders,
    h('div', { className: 'head' }, h('h2', {}, 'Collections'), iconButton('New collection', 'plus', () => newCollection([]), { className: 'small' })),
    library.collections.map((c) => {
      const set = new Set(c.fonts);
      return row({ type: 'collection', id: c.id }, 'set', c.name, total((f) => set.has(f.hash)).toLocaleString('en'), { menu: (event) => openMenu(event, [
        { title: 'Rename…', act: () => rename(c) },
        { title: 'Take it apart…', act: () => apart(c) },
      ]) });
    }),
    !library.collections.length && h('p', { className: 'hint why' }, 'Fonts for one job, together, wherever their files are.'),
    h('div', { className: 'head' }, h('h2', {}, 'Icon fonts'), iconButton('Make a font of icons', 'plus', newSet, { className: 'small' })),
    library.icon_sets.map((s) => row({ type: 'icons', id: s.id }, 'icons', s.name, s.icons.length.toLocaleString('en'), { menu: setMenu(s), open: () => openSet(s.id) })),
    !library.icon_sets.length && h('p', { className: 'hint why' }, 'Drop SVG icons here, and they become a font.')));
}

async function forget(folder) {
  const isSure = await ask({ title: `Take ${nameOf(folder.path)} out of the library?`, action: 'Take it out',
    text: 'Its fonts are turned off and leave the library. The files stay where they are.' });
  if (isSure) act('forget_folder', { id: folder.id });
}

export async function newCollection(fonts) {
  const name = await ask({ title: 'New collection', value: 'Collection', action: 'Make it',
    text: fonts.length ? `With ${count(fonts.length, 'font')}.` : 'Empty for now. Add fonts to it from their menu.' });
  if (name) act('new_collection', { name, fonts });
}

async function rename(c) {
  const name = await ask({ title: 'Rename the collection', value: c.name, action: 'Rename' });
  if (name) act('rename_collection', { id: c.id, name });
}

async function apart(c) {
  const isSure = await ask({ title: `Take ${c.name} apart?`, text: 'The collection goes. Its fonts stay in the library, on or off as they are.', action: 'Take it apart' });
  if (isSure) act('forget_collection', { id: c.id });
}
