import assert from 'node:assert/strict';
import test from 'node:test';
import { ORDERS, ago, countKinds, css, fromGoogle, inScope, ofKinds, onState, rowAt, rows, search, tree, usable, usual } from '../ui/js/model.js';

const font = (hash, more = {}) => ({ hash, index: 0, style: 'Regular', weight: 400, width: 5, italic: false, is_on: false, is_away: false, is_kept: false,
  is_web: false, is_variable: false, places: [[1, '']], others: [], scripts: ['Latin'], ...more });
const library = {
  starred: ['b'],
  collections: [{ id: 9, name: 'Job', fonts: ['a2'] }],
  families: [
    { name: 'Alpha', kinds: ['sans', 'mono'], fonts: [font('a1', { places: [[1, 'Work/One']] }), font('a2', { style: 'Bold', weight: 700, is_on: true, places: [[1, 'Workshop']] })] },
    { name: 'Órbita', kinds: ['sans', 'scifi'], fonts: [font('b', { places: [[1, 'Work'], [2, '']] })] },
  ],
};
const names = (families) => families.map((f) => `${f.name} ${f.fonts.length}`);

test('a place shows only the fonts that are in it', () => {
  assert.deepEqual(names(inScope(library, { type: 'folder', id: 1, way: 'Work' })), ['Alpha 1', 'Órbita 1']);
  assert.deepEqual(names(inScope(library, { type: 'folder', id: 2, way: '' })), ['Órbita 1']);
  assert.deepEqual(names(inScope(library, { type: 'on' })), ['Alpha 1']);
  assert.deepEqual(names(inScope(library, { type: 'starred' })), ['Órbita 1']);
  assert.deepEqual(names(inScope(library, { type: 'collection', id: 9 })), ['Alpha 1']);
});

test('kinds are counted for the place, and together with those already open', () => {
  assert.deepEqual([...countKinds(library.families, new Set())], [['sans', 2], ['mono', 1], ['scifi', 1]]);
  assert.deepEqual([...countKinds(library.families, new Set(['mono']))], [['sans', 1], ['mono', 1]]);
  assert.equal(ofKinds(library.families, new Set(['mono', 'scifi'])).length, 0);
});

test('search ignores accents and finds kinds and styles', () => {
  assert.deepEqual(names(search(library.families, 'orbita')), ['Órbita 1']);
  assert.deepEqual(names(search(library.families, 'sci-fi')), ['Órbita 1']);
  assert.deepEqual(names(search(library.families, 'alpha BOLD')), ['Alpha 2']);
  assert.equal(search(library.families, '  ').length, 2);
});

test('folders are counted once for each family', () => {
  const root = tree(library, 1);
  assert.equal(root.count, 2);
  assert.deepEqual([...root.inside.values()].map((n) => [n.name, n.count]), [['Work', 2], ['Workshop', 1]]);
});

test('switches know on, off, some and never', () => {
  const [a, b] = library.families;
  assert.deepEqual([onState(a.fonts), onState(b.fonts), onState([font('w', { is_web: true })])], ['some', 'off', 'never']);
  assert.deepEqual(usable([...a.fonts, font('w', { is_web: true })]), ['a1', 'a2']);
  assert.deepEqual(usable([font('x', { is_away: true }), font('y', { is_away: true, is_kept: true })]), ['y']);
  assert.equal(usual(a).hash, 'a1');
});

test('the row at any height is found', () => {
  const { rows: all, height } = rows(library.families, new Set(['Alpha']), 100, 40);
  assert.deepEqual(all.map((r) => r.top), [0, 100, 140, 180]);
  assert.equal(height, 280);
  assert.deepEqual([-300, 0, 99, 100, 179, 180, 900].map((at) => rowAt(all, at)), [0, 0, 0, 1, 2, 3, 4]);
});

test('a style sheet gets what is shown', () => {
  assert.equal(css({ name: 'A "B"' }, font('x', { italic: true }), 40, { wght: 650, wdth: 80 }, { ss01: true, liga: false }),
    'font-family: "A \\"B\\"";\nfont-weight: 650;\nfont-style: italic;\nfont-size: 40px;\nfont-variation-settings: "wdth" 80;\nfont-feature-settings: "ss01" 1, "liga" 0;');
});

test('time is said as people do', () => {
  assert.deepEqual([10, 600, 7200, 86400 * 3].map((s) => ago(0, s)), ['just now', '10 minutes ago', '2 hours ago', '3 days ago']);
});

test('Google’s families look like the others and know which are here', () => {
  const list = [{ name: 'Alpha', kinds: ['sans'], styles: ['300', '400', '700i'], axes: [], designers: ['A B'], popularity: 2, added: '2020-01-01' },
    { name: 'New One', kinds: ['serif'], styles: ['400'], axes: ['wght'], designers: [], popularity: 9, added: '2025-01-01' }];
  const all = fromGoogle(list, library);
  assert.deepEqual(all.map((f) => [f.name, f.is_here, f.fonts.length]), [['Alpha', true, 3], ['New One', false, 1]]);
  assert.equal(all[0].fonts[2].style, 'Bold Italic');
  assert.equal(usual(all[0]).index, '400');
  assert.equal(search(all, 'a b')[0].name, 'Alpha');
  assert.deepEqual([...all].sort(ORDERS.new).map((f) => f.name), ['New One', 'Alpha']);
});
