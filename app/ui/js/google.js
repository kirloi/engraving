/** Google Fonts, in the same list as everything else. */

import { act, app, call, draw, link, say } from './app.js';
import { button, h } from './dom.js';

let isAsking = false, problem = null;

/** Asks for the list, once it was said that this goes online. */
export async function openGoogle() {
  const { settings } = app.library;
  if (app.google || isAsking) return;
  isAsking = true;
  problem = null;
  draw();
  try {
    app.google = await call('google_list');
    link();
    if (!settings.google) { settings.google = true; call('set', { patch: { google: true } }).catch(say); }
  } catch (error) { problem = String(error); }
  isAsking = false;
  draw();
}

/** What the place shows before the list is here. */
export function googleDoor() {
  if (app.library.settings.google && !isAsking && !problem) openGoogle();
  if (isAsking) return h('p', { className: 'nothing' }, 'Asking Google for its list…');
  return h('div', { className: 'nothing' },
    h('p', {}, problem ?? 'Around 1,900 free families. Engraving asks Google for the list, and for each font that you look at.'),
    button(problem ? 'Try again' : 'Open Google Fonts', openGoogle, { className: 'main' }));
}

/** What to write on the button while it is coming, or nothing. */
export function isGetting(name) {
  const now = app.status.getting.find((g) => g.name === name);
  return now ? (now.total > 1 ? `${now.done + 1} of ${now.total}` : 'Getting it…') : asked.has(name) && 'Getting it…';
}

const asked = new Set();
export async function getIt(name, each = false) {
  if (asked.has(name)) return;
  asked.add(name);
  draw();
  const out = await act('google_get', { name, each });
  asked.delete(name);
  if (out && !out.failed.length) say(`${name} is in your library, and on.`);
  draw();
}
