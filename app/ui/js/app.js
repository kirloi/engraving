/** What the window knows, and the one way to change it. */

import { ORDERS, fromGoogle } from './model.js';

export const app = {
  library: null,
  status: { reading: [], getting: [], update: {}, notice: null },
  page: 'library',
  scope: { type: 'all' },
  search: '',
  kinds: new Set(),
  /** Families whose styles are shown under them. */
  open: new Set(),
  /** Families that are picked, by name, and the font the inspector is about. */
  picked: new Set(),
  font: null,
  /** Google's list, once it was asked for. */
  google: null,
  order: 'popular',
  isDragging: false,
  message: null,
};

export const call = (name, args) => window.__TAURI__.core.invoke(name, args);

let drawing = null, isWaiting = false;
export function onDraw(act) { drawing = act; }

/** Draws once, however often it is asked for before the next frame. */
export function draw() {
  if (isWaiting) return;
  isWaiting = true;
  requestAnimationFrame(() => { isWaiting = false; drawing(); });
}

export function say(message) {
  app.message = message === null ? null : String(message);
  draw();
}

/** Google's families know which of them are here, so they go with the library. */
export function link(library = app.library) {
  if (app.google) library.google = fromGoogle(app.google, library).sort(ORDERS[app.order]);
}

let now = null, next = null;
/** Resolves once the window knows everything that was true when this was called. Asked for
 *  while one is under way, it waits for one more, which all who ask meanwhile share. */
export function refresh() {
  if (!now) return (now = fetchAll().finally(() => { now = null; }));
  next ??= now.catch(() => {}).then(() => { next = null; return refresh(); });
  return next;
}

async function fetchAll() {
  const library = await call('everything');
  link(library);
  const { scope } = app;
  const isGone = scope.type === 'folder' && !library.folders.some((f) => f.id === scope.id)
    || scope.type === 'icons' && !library.icon_sets.some((s) => s.id === scope.id)
    || scope.type === 'collection' && !library.collections.some((c) => c.id === scope.id);
  // The settings here are the newest: they are sent, not fetched.
  if (app.library) library.settings = app.library.settings;
  app.library = library;
  if (isGone) {
    app.scope = { type: 'all' };
    if (app.page === 'icons') app.page = 'library';
  }
  draw();
}

/** Does something and says what went wrong with it, if anything did. */
export async function act(name, args) {
  // What was said is about something before this.
  app.message = null;
  try {
    const out = await call(name, args);
    if (out?.failed?.length) {
      const [first] = out.failed;
      say(out.failed.length === 1 ? `${first.name}: ${first.why}` : `${out.failed.length} fonts didn’t work. ${first.name}: ${first.why}`);
    }
    return out;
  } catch (error) {
    say(error);
    return null;
  }
}

/** Opens a place of the library. The kinds stay open: they mean the same everywhere. */
export function pick(scope) {
  app.scope = scope;
  app.page = 'library';
  app.picked.clear();
  document.getElementById('list').scrollTop = 0;
  draw();
}

/** Turns fonts on or off. A font can be on through another of its files, so off means all of them. */
export function turn(fonts, on) {
  const hashes = new Set(fonts.filter((f) => !f.is_web && !(on && f.is_away && !f.is_kept)).flatMap((f) => (on ? [f.hash] : [f.hash, ...f.others])));
  // Shown at once. What the system says comes right after.
  for (const family of app.library.families) for (const f of family.fonts) if (hashes.has(f.hash)) f.is_on = on;
  draw();
  return act('turn', { fonts: [...hashes], on });
}
