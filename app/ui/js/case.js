/** The type case: a compartment for each kind, with a letter from the fonts that are in it now. */

import { app, draw } from './app.js';
import { h, icon, redraw } from './dom.js';
import { setIn } from './fonts.js';
import { KINDS, countKinds, inScope, kindName, search, usual } from './model.js';

/** The letters that show best what a kind is. */
const LETTERS = { scifi: 'Rs', block: 'Bg', mono: 'il', script: 'Aa', symbols: '&', pixel: 'Rg', stencil: 'Re', outline: 'Rg' };

/** The plainest of its kind: in the fewest other compartments, then with the most styles. It must be there to be shown. */
function example(families, kind) {
  const rank = (f) => f.kinds.length * 20 - Math.min(f.fonts.length, 19) + (usual(f).is_away && !usual(f).is_kept ? 1000 : 0)
    + (kind !== 'symbols' && (f.kinds.includes('symbols') || /icon|symbol|ornament|dingbat|extras|pict/i.test(f.name)) ? 100 : 0);
  const of = families.filter((f) => f.kinds.includes(kind) && (kind === 'symbols' || usual(f).scripts.includes('Latin')));
  return of.length ? of.reduce((best, f) => (rank(f) < rank(best) ? f : best)) : null;
}

export function drawCase(place) {
  const families = search(inScope(app.library, app.scope), app.search);
  const counts = countKinds(families, app.kinds);
  const shown = KINDS.filter(([kind]) => counts.get(kind) || app.kinds.has(kind));
  const letters = [];
  redraw(place, shown.map(([kind]) => {
    const family = example(families, kind);
    const isPlain = !(app.scope.type === 'google' && kind === 'symbols');
    const letter = h('span', { className: 'letter', 'aria-hidden': 'true' }, LETTERS[kind] ?? 'Ag');
    if (family && isPlain) letters.push([letter, usual(family)]);
    return h('button', { type: 'button', className: 'compartment', 'aria-pressed': String(app.kinds.has(kind)), data: { key: `kind ${kind}` },
      onclick: () => {
        if (!app.kinds.delete(kind)) app.kinds.add(kind);
        document.getElementById('list').scrollTop = 0;
        draw();
      } }, letter, h('span', { className: 'name' }, kindName(kind)), h('span', { className: 'number' }, (counts.get(kind) ?? 0).toLocaleString('en')));
  }), app.kinds.size > 0 && h('button', { type: 'button', className: 'compartment clear', data: { key: 'all kinds' }, onclick: () => { app.kinds.clear(); draw(); } },
    icon('close'), h('span', { className: 'name' }, 'All kinds')));
  for (const [letter, font] of letters) {
    // A font of symbols shows one of its own.
    if (font.own) letter.textContent = [...font.own][0];
    setIn(letter, font, () => { letter.style.opacity = 0.25; });
  }
}
