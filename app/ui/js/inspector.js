/** The right side: one font, from near. */

import { act, app, call, draw, say, turn } from './app.js';
import { button, choices, h, hint, icon, iconButton, redraw, switchRow } from './dom.js';
import { drawing, nameOf, setIn } from './fonts.js';
import { getIt, isGetting } from './google.js';
import { KINDS, count, css, idOf, kindName, onState } from './model.js';

/** What the most common features do. Any other goes by its four letters. */
const FEATURES = { liga: 'Ligatures', dlig: 'Rare ligatures', calt: 'Letters that fit each other', smcp: 'Small capitals', c2sc: 'Capitals to small capitals', case: 'For capitals', onum: 'Old-style figures', lnum: 'Lining figures',
  tnum: 'Figures of one width', pnum: 'Figures of their own width', zero: 'Slashed zero', frac: 'Fractions', ordn: 'Ordinals', sups: 'Superscript', subs: 'Subscript', swsh: 'Swashes', salt: 'Other forms', titl: 'Titling', hist: 'Historical forms', kern: 'Kerning' };
/** On unless turned off. */
const USUAL = new Set(['liga', 'calt', 'kern']);
const isForPeople = (tag) => tag in FEATURES || /^(ss|cv)\d\d$/.test(tag);

let tab = 'look';
let isSorting = false;
/** What was asked about a font, and how it is set here. It starts again with another font. */
let now = { id: null };

function about(font) {
  const id = idOf(font);
  if (now.id === id) return now;
  now = { id, facts: null, axes: {}, features: {}, shown: 400 };
  // Not with `act`: looking at a font must not take away what was just said.
  call('facts', { hash: font.hash, index: font.index }).then((facts) => {
    if (now.id !== id || !facts) return;
    now.facts = facts;
    for (const axis of facts.axes) now.axes[axis.tag] = axis.default;
    draw();
  }).catch(say);
  return now;
}

function look(element, mine) {
  const { axes, features } = mine;
  const tags = Object.entries(axes);
  element.style.fontVariationSettings = tags.length ? tags.map(([t, v]) => `"${t}" ${v}`).join(', ') : '';
  const set = Object.entries(features);
  element.style.fontFeatureSettings = set.length ? set.map(([t, on]) => `"${t}" ${on ? 1 : 0}`).join(', ') : '';
}

export function drawInspector(place) {
  const from = app.scope.type === 'google' ? app.library.google ?? [] : app.library.families;
  const family = from.find((f) => f.name === app.font?.family);
  const font = family?.fonts.find((f) => idOf(f) === app.font.id) ?? family?.fonts[0];
  if (!font) { redraw(place, h('p', { className: 'hint empty' }, 'Pick a font to see it from near.')); return; }
  if (family.google) { drawGoogle(place, family, font); return; }
  const mine = about(font);
  const isGone = font.is_away && !font.is_kept;
  const large = h('div', { className: 'large' }, font.own ? [...font.own].slice(0, 2).join('') : 'Rag');
  look(large, mine);
  setIn(large, font, (why) => {
    large.classList.add('missing');
    large.replaceChildren(why === 'away' ? h('img', { src: drawing(font), alt: '', onerror: () => large.replaceChildren('?') }) : '?');
  });
  const state = onState(family.fonts);
  redraw(place,
    h('div', { className: 'plate' }, large),
    h('div', { className: 'who' }, h('h2', { title: family.name }, family.name),
      h('p', { className: 'hint' }, state === 'never' ? 'Web fonts, for browsers only' : state === 'off' ? 'Off' : state === 'on' ? 'On' : `${count(family.fonts.filter((f) => f.is_on).length, 'style')} on`)),
    drawKinds(family),
    family.fonts.length > 1 && drawStyles(family, font),
    h('div', { className: 'tabs' }, choices('Part', [['look', 'Look'], ['letters', 'Letters'], ['facts', 'Facts']], tab, (t) => { tab = t; draw(); })),
    h('div', { className: 'scroll part', data: { scroll: `part ${tab} ${mine.id}` } },
      isGone && hint('Its drive is away. This is what is known about it.'),
      !mine.facts ? hint('Reading…') : { look: drawLook, letters: drawLetters, facts: drawFacts }[tab](family, font, mine)));
}

function drawGoogle(place, family, font) {
  const { google } = family;
  const large = h('div', { className: 'large' }, 'Rag');
  setIn(large, font, () => { large.classList.add('missing'); large.replaceChildren('?'); });
  const isBusy = isGetting(family.name);
  const isBoth = google.axes.length > 0 && family.fonts.length > 1;
  const row = (title, value) => value && h('div', { className: 'fact' }, h('dt', {}, title), h('dd', {}, value));
  redraw(place,
    h('div', { className: 'plate' }, large),
    h('div', { className: 'who' }, h('h2', { title: family.name }, family.name), h('p', { className: 'hint' }, family.is_here ? 'In your library' : 'At Google Fonts')),
    h('div', { className: 'chips' }, family.kinds.map((k) => h('span', { className: 'chip' }, kindName(k)))),
    family.fonts.length > 1 && drawStyles(family, font),
    h('div', { className: 'scroll part', data: { scroll: `google ${family.name}` } },
      !family.is_here && h('div', { className: 'stack' },
        button(isBusy || (isBoth ? 'Get it as one variable font' : 'Get it'), () => getIt(family.name), { className: 'main', disabled: Boolean(isBusy), key: 'get' }),
        isBoth && button('Get a file for each style', () => getIt(family.name, true), { disabled: Boolean(isBusy) }),
        isBoth && hint('Some apps, such as older versions of Office, need a file for each style.')),
      h('dl', {}, row('Designer', google.designers.join(', ')), row('Styles', family.fonts.map((f) => f.style).join(', ')), row('Added', google.added && new Date(google.added).toLocaleDateString('en', { dateStyle: 'long' })),
        row('Licence', 'Open source. Its text comes with the font.'))));
}

function drawKinds(family) {
  if (!isSorting) {
    return h('div', { className: 'chips' }, family.kinds.map((k) => h('span', { className: 'chip' }, kindName(k))),
      iconButton('Sort it by hand', 'kinds', () => { isSorting = true; draw(); }, { className: 'small' }));
  }
  const set = (kinds) => act('set_kinds', { family: family.name, kinds });
  return h('div', { className: 'sorting' }, h('div', { className: 'chips' }, KINDS.map(([kind, title]) => {
    const isIn = family.kinds.includes(kind);
    return h('button', { type: 'button', className: 'chip', 'aria-pressed': String(isIn), data: { key: `sort ${kind}` },
      onclick: () => set(isIn ? family.kinds.filter((k) => k !== kind) : [...family.kinds, kind]) }, title);
  })), h('div', { className: 'row' }, family.is_corrected && button('As its shapes say', () => set(null)), button('Done', () => { isSorting = false; draw(); }, { className: 'ink' })));
}

function drawStyles(family, font) {
  return h('div', { className: 'styles', data: { scroll: 'styles' } }, family.fonts.map((f) => {
    const letter = h('span', { className: 'letter', 'aria-hidden': 'true' }, f.own ? [...f.own][0] : 'a');
    setIn(letter, f, () => { letter.style.opacity = 0.3; });
    return h('button', { type: 'button', className: 'cut-style', title: f.style, 'aria-pressed': String(f === font), data: { key: `style ${idOf(f)}`, on: f.is_on },
      onclick: () => { app.font = { family: family.name, id: idOf(f) }; draw(); }, ondblclick: () => !f.google && turn([f], !f.is_on) }, letter, h('small', { className: 'cut' }, f.style));
  }));
}

function drawLook(family, font, mine) {
  const { facts, axes, features } = mine;
  const known = Object.keys(FEATURES);
  const place = (tag) => (known.indexOf(tag) + known.length + 1) % (known.length + 1);
  const tags = facts.features.filter(isForPeople).sort((a, b) => place(a) - place(b) || a.localeCompare(b));
  const text = css(family, font, app.library.settings.size, axes, features);
  return [
    ...facts.axes.map((axis) => h('label', { className: 'axis' }, h('span', { className: 'row' }, h('span', { className: 'grow' }, axis.name), h('output', {}, String(Math.round(axes[axis.tag] * 10) / 10))),
      h('input', { type: 'range', min: axis.min, max: axis.max, step: (axis.max - axis.min) / 200 || 1, value: axes[axis.tag], data: { key: `axis ${axis.tag}` },
        oninput: (e) => { axes[axis.tag] = Number(e.target.value); draw(); } }))),
    tags.length > 0 && h('h3', {}, 'What it can do'),
    ...tags.map((tag) => switchRow(FEATURES[tag] ?? `${tag.startsWith('ss') ? 'Set' : 'Letter'} ${Number(tag.slice(2))}`, features[tag] ?? USUAL.has(tag), (on) => { features[tag] = on; draw(); })),
    h('h3', {}, 'For a style sheet'),
    h('pre', { className: 'code' }, text),
    h('div', { className: 'row' }, button('Copy', () => copy(text, 'The style is copied.'), {}, 'copy')),
  ];
}

async function copy(text, done) {
  try { await navigator.clipboard.writeText(text); say(done); } catch { say('It couldn’t be copied.'); }
}

function drawLetters(family, font, mine) {
  const { facts, shown } = mine;
  const grid = h('div', { className: 'letters', css: { 'font-family': `"${nameOf(font)}"` } }, facts.characters.slice(0, shown).map((c) => {
    const letter = String.fromCodePoint(c);
    const code = `U+${c.toString(16).toUpperCase().padStart(4, '0')}`;
    return h('button', { type: 'button', title: code, tabIndex: -1, onclick: () => copy(letter, `${letter} is copied (${code}).`) }, letter);
  }));
  look(grid, mine);
  return [hint(`${count(facts.character_count, 'character')}. Click one to copy it.`), grid,
    facts.characters.length > shown && h('div', { className: 'row' }, button('Show more', () => { mine.shown += 800; draw(); }))];
}

function drawFacts(family, font, mine) {
  const { facts } = mine;
  const row = (title, value) => value && h('div', { className: 'fact' }, h('dt', {}, title), h('dd', {}, value));
  const copies = facts.paths.length + font.others.length;
  return [
    h('dl', {}, row('Designer', facts.designer), row('Maker', facts.maker), row('Version', facts.version), row('Writes', font.scripts.join(', ')),
      row('Glyphs', facts.glyphs.toLocaleString('en')), row('In documents', facts.embedding), row('Copyright', facts.copyright), row('Licence', facts.licence),
      row('File', `${font.extension.toUpperCase()}, ${Math.max(1, Math.round(facts.size / 1024)).toLocaleString('en')} KB`), ...facts.paths.map((p) => row('Where', p)),
      copies > 1 && row('Copies', `${count(copies, 'file')} hold this style.`)),
    h('div', { className: 'row' }, button('Show the file', () => act('reveal', { hash: font.hash }), { disabled: font.is_away }, 'reveal'),
      facts.licence_url && button('Read the licence', () => act('open_link', { hash: font.hash, index: font.index }))),
  ];
}
