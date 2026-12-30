/** Which fonts are shown, and how many are in each compartment. Nothing here draws. */

export const KINDS = [
  ['sans', 'Sans'], ['serif', 'Serif'], ['slab', 'Slab'], ['script', 'Script'], ['blackletter', 'Blackletter'], ['mono', 'Mono'],
  ['display', 'Display'], ['block', 'Block'], ['scifi', 'Sci-fi'], ['rounded', 'Rounded'], ['condensed', 'Condensed'], ['pixel', 'Pixel'],
  ['stencil', 'Stencil'], ['outline', 'Outline'], ['symbols', 'Symbols'],
];
export const kindName = (kind) => KINDS.find(([key]) => key === kind)?.[1] ?? kind;

/** What a font is called when only part of a family is wanted. A file can hold several fonts. */
export const idOf = (font) => `${font.hash}/${font.index}`;

const isInFolder = (font, id, way) => font.places.some(([folder, at]) => folder === id && (!way || at === way || at.startsWith(`${way}/`)));

const WEIGHTS = { 100: 'Thin', 200: 'ExtraLight', 300: 'Light', 400: 'Regular', 500: 'Medium', 600: 'SemiBold', 700: 'Bold', 800: 'ExtraBold', 900: 'Black' };

/** Google's families, looking like those of the library. */
export function fromGoogle(list, library) {
  const here = new Set(library.families.map((f) => f.name.toLowerCase()));
  return list.map((f) => ({
    name: f.name, kinds: f.kinds, google: f, is_here: here.has(f.name.toLowerCase()),
    fonts: f.styles.map((s) => {
      const weight = parseInt(s, 10) || 400, italic = s.endsWith('i');
      return { google: f.name, hash: `google ${f.name}`, index: s, weight, italic, width: 5, style: `${WEIGHTS[weight] ?? weight}${italic ? ' Italic' : ''}`, scripts: ['Latin', ...f.designers],
        is_variable: f.axes.length > 0, places: [], others: [], own: '' };
    }),
  }));
}

export const ORDERS = {
  popular: (a, b) => a.google.popularity - b.google.popularity,
  new: (a, b) => b.google.added.localeCompare(a.google.added),
  name: (a, b) => a.name.localeCompare(b.name),
};

/** The families of a place, each with only the fonts that are in it. */
export function inScope(library, scope) {
  const sets = {
    starred: () => new Set(library.starred),
    collection: () => new Set(library.collections.find((c) => c.id === scope.id)?.fonts),
  };
  const set = sets[scope.type]?.();
  const has = {
    all: () => true,
    on: (f) => f.is_on,
    starred: (f) => set.has(f.hash),
    google: () => false,
    icons: () => false,
    collection: (f) => set.has(f.hash) || f.others.some((o) => set.has(o)),
    folder: (f) => isInFolder(f, scope.id, scope.way),
  }[scope.type];
  if (scope.type === 'all') return library.families;
  if (scope.type === 'google') return library.google ?? [];
  return library.families.map((family) => ({ ...family, fonts: family.fonts.filter(has) })).filter((family) => family.fonts.length);
}

const plain = (text) => text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '');

/** Every word must be in the family's name, one of its styles, its kinds or its writing systems. */
export function search(families, text) {
  const words = plain(text).split(/\s+/).filter(Boolean);
  if (!words.length) return families;
  return families.filter((family) => {
    family.words ??= plain([family.name, ...family.kinds.map(kindName), ...new Set(family.fonts.flatMap((f) => [f.style, ...f.scripts, f.is_variable ? 'variable' : '']))].join(' '));
    return words.every((word) => family.words.includes(word));
  });
}

export const ofKinds = (families, kinds) => (kinds.size ? families.filter((f) => [...kinds].every((k) => f.kinds.includes(k))) : families);

/** How many families each compartment would show, with the ones already open counted in. */
export function countKinds(families, open) {
  const counts = new Map();
  for (const family of ofKinds(families, open)) for (const kind of family.kinds) counts.set(kind, (counts.get(kind) ?? 0) + 1);
  return counts;
}

/** The font that stands for a family: upright, and nearest to Regular. */
export function usual(family) {
  const far = (f) => Math.abs(f.weight - 400) + (f.italic ? 500 : 0) + Math.abs(f.width - 5) * 100 + (f.is_away && !f.is_kept ? 2000 : 0)
    // Fill and Regular can have one weight.
    + (f.style === 'Regular' ? 0 : 0.5);
  return family.fonts.reduce((best, f) => (far(f) < far(best) ? f : best));
}

/** Fonts that the system can use now: not for the web, and not on a drive that is away without a copy. */
export const usable = (fonts) => [...new Set(fonts.filter((f) => !f.is_web && (f.is_on || !f.is_away || f.is_kept)).map((f) => f.hash))];

export function onState(fonts) {
  const can = fonts.filter((f) => !f.is_web);
  const on = can.filter((f) => f.is_on).length;
  return !can.length ? 'never' : on === 0 ? 'off' : on === can.length ? 'on' : 'some';
}

/** The folders inside each folder of the library, as a tree. */
export function tree(library, id) {
  const root = { name: '', way: '', inside: new Map(), count: 0 };
  for (const family of library.families) {
    const ways = new Set(family.fonts.flatMap((f) => f.places.filter(([folder]) => folder === id).map(([, way]) => way)));
    const seen = new Set();
    for (const way of ways) {
      let node = root, at = '';
      const count = (n) => { if (!seen.has(n)) { seen.add(n); n.count += 1; } };
      count(node);
      for (const name of way ? way.split('/') : []) {
        at = at ? `${at}/${name}` : name;
        if (!node.inside.has(name)) node.inside.set(name, { name, way: at, inside: new Map(), count: 0 });
        node = node.inside.get(name);
        count(node);
      }
    }
  }
  return root;
}

/** Rows of the list, with where each begins. Open families have a row for each style under them. */
export function rows(families, open, tall, small) {
  const out = [];
  let top = 0;
  for (const family of families) {
    out.push({ family, font: usual(family), top, tall });
    top += tall;
    if (!open.has(family.name)) continue;
    for (const font of family.fonts) {
      out.push({ family, font, isStyle: true, top, tall: small });
      top += small;
    }
  }
  return { rows: out, height: top };
}

/** The first row that reaches below a height. */
export function rowAt(rows, height) {
  let low = 0, high = rows.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (rows[middle].top + rows[middle].tall <= height) low = middle + 1; else high = middle;
  }
  return low;
}

export const count = (n, one, many = `${one}s`) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;

export function ago(seconds, now = Date.now() / 1000) {
  const minutes = Math.round((now - seconds) / 60);
  if (minutes < 2) return 'just now';
  if (minutes < 90) return `${minutes} minutes ago`;
  if (minutes < 60 * 36) return `${Math.round(minutes / 60)} hours ago`;
  return `${Math.round(minutes / 1440)} days ago`;
}

/** What to write in a style sheet to get the font as it is shown. */
export function css(family, font, size, axes, features) {
  const lines = [`font-family: "${family.name.replace(/["\\]/g, '\\$&')}";`, `font-weight: ${axes.wght ?? font.weight};`];
  if (font.italic) lines.push('font-style: italic;');
  lines.push(`font-size: ${size}px;`);
  const settings = Object.entries(axes).filter(([tag]) => tag !== 'wght').map(([tag, value]) => `"${tag}" ${value}`);
  if (settings.length) lines.push(`font-variation-settings: ${settings.join(', ')};`);
  const on = Object.entries(features).map(([tag, isOn]) => `"${tag}" ${isOn ? 1 : 0}`);
  if (on.length) lines.push(`font-feature-settings: ${on.join(', ')};`);
  return lines.join('\n');
}
