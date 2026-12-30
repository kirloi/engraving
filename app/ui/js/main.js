import { act, app, call, draw, onDraw, pick, refresh, say } from './app.js';
import { button, choices, h, hint, icon, iconButton, menuKeys, openMenu, redraw, switchRow } from './dom.js';
import { drawCase } from './case.js';
import { drawInspector } from './inspector.js';
import { added, current, drawIcons } from './icons.js';
import { drawInstalled } from './installed.js';
import { drawFoot, drawList, keys, reach } from './list.js';
import { drawSide } from './side.js';
import { count } from './model.js';

const at = (id) => document.getElementById(id);

function drawTop() {
  const { page, library } = app;
  const tab = (name, symbol, title) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(page === name || name === 'library' && page === 'icons'), data: { key: `page ${name}` },
    onclick: () => { app.page = name; if (name === 'library' && app.scope.type === 'icons') app.scope = { type: 'all' }; draw(); } }, icon(symbol), title);
  redraw(at('top'),
    h('div', { className: 'row' }, iconButton('Add fonts', 'addfolder', add)),
    h('div', { className: 'pages', role: 'tablist' }, tab('library', 'library', 'Library'), tab('installed', 'installed', 'Installed'), tab('settings', 'settings', 'Settings')),
    h('label', { className: 'search' }, icon('search'),
      h('input', { type: 'search', value: app.search, placeholder: 'Search', 'aria-label': 'Search fonts', data: { key: 'search' }, disabled: page !== 'library' || !library.families.length && app.scope.type !== 'google',
        oninput: (e) => { app.search = e.target.value; draw(); } })));
}

const collection = () => (app.page === 'library' && app.scope.type === 'collection' ? app.scope.id : null);

/** Shows what has just joined. */
function joined(out) {
  if (!out) return;
  app.page = 'library';
  if (out.folder) { pick({ type: 'folder', id: out.folder, way: '' }); return; }
  const names = new Set(app.library.families.filter((f) => f.fonts.some((x) => out.fonts.includes(x.hash) || x.others.some((o) => out.fonts.includes(o)))).map((f) => f.name));
  if (!names.size) return;
  if (!collection()) pick({ type: 'all' });
  app.search = '';
  app.kinds.clear();
  app.picked = names;
  const [first] = names;
  app.font = { family: first, id: '' };
  reach(first);
  if (!out.failed.length) say(out.done ? `${count(out.done, 'font')} added. The files were copied into your library, so the ones you dropped can go.` : 'You already had this in your library.');
}

async function addFiles() {
  const out = await act('add_files', { collection: collection() });
  await refresh();
  joined(out);
}

function add(event) {
  openMenu(event, [{ title: 'Add a folder…', act: addFolder }, { title: 'Add font files…', act: addFiles }]);
}

/** Fonts and folders join the library. Icons become a font, or join the one that is open. */
async function dropped({ fonts, icons, folders, name }) {
  const isIcons = icons > 0 && (app.page === 'icons' || !fonts);
  if (isIcons) added(await act('dropped_icons', { set: app.page === 'icons' ? current()?.id ?? null : null, name }));
  else if (fonts || folders) {
    const out = await act('dropped_fonts', { collection: collection() });
    await refresh();
    joined(out);
  } else say('Drop fonts, a folder of fonts, or SVG icons. Anything packed in a ZIP has to be unpacked first.');
}

export async function addFolder() {
  const id = await act('add_folder');
  if (id) { app.page = 'library'; pick({ type: 'folder', id, way: '' }); }
}

function drawNotices() {
  const { status } = app;
  const { update } = status;
  const banner = (text, ...more) => h('div', { className: 'banner' }, h('p', {}, text), ...more);
  at('notices').replaceChildren(...[
    app.message && banner(app.message, iconButton('Close', 'close', () => say(null), { className: 'small' })),
    status.notice && status.notice !== app.seenNotice && banner(status.notice, iconButton('Close', 'close', () => { app.seenNotice = status.notice; draw(); }, { className: 'small' })),
    update.available && app.page !== 'settings' && banner(`Engraving ${update.available} is here.`,
      update.can_install && button('Install and Restart', () => call('update_now'), { className: 'main' })),
  ].filter(Boolean));
}

function drawSettings() {
  const { settings, version } = app.library;
  const { update } = app.status;
  const set = (patch) => { Object.assign(settings, patch); call('set', { patch }).catch(say); draw(); };
  const card = (title, symbol, ...children) => h('section', { className: 'card' }, h('h2', {}, icon(symbol), title), ...children);
  return h('div', { className: 'column' },
    card('Look', 'theme', choices('Theme', [['system', 'As the system'], ['light', 'Light'], ['dark', 'Dark']], settings.theme, (theme) => set({ theme }))),
    card('Drives that come and go', 'server',
      hint('A font from a network drive, a cloud drive or a USB stick is copied to this computer when you turn it on. It keeps working when the drive is away.'),
      h('div', { className: 'row' }, button('Show the copies', () => act('open_copies'), {}, 'reveal'))),
    card('Updates', 'update',
      switchRow('Keep Engraving up to date', settings.updates, (updates) => { set({ updates }); if (updates) call('check_updates'); }),
      hint('Asks GitHub once a day for the latest version. Apart from this, Engraving only goes online when you open Google Fonts.'),
      h('div', { className: 'row' }, button(update.is_checking ? 'Checking…' : 'Check now', () => call('check_updates'), { disabled: update.is_checking }),
        update.can_install && button('Install and Restart', () => call('update_now'), { className: 'main' }),
        h('span', { className: 'hint' }, update.available ? `Engraving ${update.available} is here.` : update.answer ?? `This is ${version}.`))));
}

onDraw(() => {
  const { library, page } = app;
  if (!library) return;
  document.documentElement.dataset.theme = library.settings.theme;
  document.body.dataset.page = page;
  const isShown = library.folders.length > 0 || app.scope.type === 'google';
  document.body.classList.toggle('empty', !isShown);
  document.body.classList.toggle('dragging', app.isDragging);
  drawTop();
  drawNotices();
  drawSide(at('side'), add);
  const isLibrary = page === 'library';
  at('case').hidden = at('list').hidden = at('foot').hidden = !isLibrary || !isShown;
  at('inspector').hidden = !isLibrary || !isShown;
  at('page').hidden = isLibrary && isShown;
  if (isLibrary && isShown) {
    drawCase(at('case'));
    drawList();
    drawFoot(at('foot'));
    drawInspector(at('inspector'));
  } else if (isLibrary) {
    redraw(at('page'), h('div', { className: 'welcome' }, h('p', { className: 'hello', 'aria-hidden': 'true' }, 'Aa'),
      h('h1', {}, 'Where are your fonts?'),
      h('p', {}, 'Choose a folder, or drop fonts here. A folder can be on this computer or on a network drive. The files stay where they are, and Engraving sorts them by the shapes of their letters.'),
      button('Add a folder', addFolder, { className: 'main' }, 'addfolder')));
  } else if (page === 'installed') drawInstalled(at('page'));
  else if (page === 'icons') drawIcons(at('page'));
  else redraw(at('page'), drawSettings());
});

const { event } = window.__TAURI__;
event.listen('library', refresh);
event.listen('dragging', ({ payload }) => { app.isDragging = payload; draw(); });
event.listen('dropped', ({ payload }) => dropped(payload));
event.listen('status', ({ payload }) => { app.status = payload; draw(); });
menuKeys(at('menu'));
document.addEventListener('contextmenu', (e) => { if (!e.target.matches('input')) e.preventDefault(); });
document.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key === 'f') { e.preventDefault(); document.querySelector('[data-key="search"]')?.focus(); }
});
at('list').addEventListener('keydown', keys);
app.status = await call('status');
await refresh();
