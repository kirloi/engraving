/** Fonts for the page itself. Only those in view are loaded, and the ones seen longest ago are let go. */

import { idOf } from './model.js';

let next = 0;

const KEEP = 240;
const loaded = new Map();

/** The app's own address for something it serves. */
export const address = (path) => window.__TAURI__.core.convertFileSrc(path, 'font').replaceAll('%2F', '/');
export const nameOf = (font) => `f${font.hash}-${font.index}`;
/** From Google come only the letters that are shown, so each text is a font of its own. */
const whole = (font, text) => (font.google ? `google/${encodeURIComponent(font.google)}/${font.index}/${encodeURIComponent(text)}` : idOf(font));
export const drawing = (font) => address(`drawing/${font.hash}`);

/** Resolves to whether the font can be shown. */
export function load(font, text) {
  const id = whole(font, text);
  const known = loaded.get(id);
  if (known) {
    // Last in line again.
    loaded.delete(id);
    loaded.set(id, known);
    return known.ready;
  }
  const face = new FontFace(font.google ? `g${(next += 1)}` : nameOf(font), `url("${font.google ? window.__TAURI__.core.convertFileSrc('', 'font') + id : address(id)}")`);
  document.fonts.add(face);
  const ready = face.load().then(() => true, () => false);
  loaded.set(id, { face, ready });
  if (loaded.size > KEEP) {
    const [oldest, { face: old }] = loaded.entries().next().value;
    document.fonts.delete(old);
    loaded.delete(oldest);
  }
  return ready;
}

/** Sets an element in a font: hidden until it is there, so that no other font is taken for it. */
export function setIn(element, font, fallback = () => {}, text = element.textContent) {
  if (font.is_away && !font.is_kept) { fallback('away'); return; }
  element.classList.add('loading');
  const show = () => {
    const ready = load(font, text);
    element.style.fontFamily = `"${font.google ? loaded.get(whole(font, text)).face.family : nameOf(font)}"`;
    ready.then((isThere) => {
      element.classList.remove('loading');
      if (isThere) return;
      element.style.fontFamily = '';
      fallback('damaged');
    });
  };
  // Rows that only fly by aren't worth asking Google for.
  if (font.google && !loaded.has(whole(font, text))) setTimeout(() => element.isConnected && show(), 180);
  else show();
}
