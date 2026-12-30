//! Which compartments a font belongs in, from what was measured.
//!
//! A font has one skeleton (sans, serif, slab, script, blackletter or symbols) and any number of
//! characters beside it: a mono can be a slab too. Names only tip the scale where shapes can't tell.

use serde::{Deserialize, Serialize};

use crate::face::Face;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Sans,
    Serif,
    Slab,
    Script,
    Blackletter,
    Mono,
    Display,
    Block,
    Scifi,
    Rounded,
    Condensed,
    Pixel,
    Stencil,
    Outline,
    Symbols,
}

pub const KINDS: [Kind; 15] = {
    use Kind::*;
    [
        Sans,
        Serif,
        Slab,
        Script,
        Blackletter,
        Mono,
        Display,
        Block,
        Scifi,
        Rounded,
        Condensed,
        Pixel,
        Stencil,
        Outline,
        Symbols,
    ]
};

/// Whole words in a family's name. Anything that also turns up in ordinary names is left out.
const SCRIPT: &[&str] = &[
    "script",
    "hand",
    "handwriting",
    "handwritten",
    "handwrite",
    "brush",
    "signature",
    "calligraphy",
    "cursive",
    "marker",
    "handdrawn",
    "scribble",
    "scrawl",
    "lettering",
    "chalk",
    "pen",
    "pencil",
    "crayon",
];
const BLACKLETTER: &[&str] =
    &["blackletter", "fraktur", "gothique", "textura", "schwabacher", "rotunda", "uncial"];
const SCIFI: &[&str] = &[
    "cyber",
    "space",
    "spaceship",
    "futurist",
    "galaxy",
    "galactic",
    "orbit",
    "orbitron",
    "robot",
    "robotic",
    "robotica",
    "tech",
    "techno",
    "scifi",
    "sci",
    "future",
    "futuristic",
    "android",
    "alien",
    "laser",
    "matrix",
    "neon",
    "nasa",
    "star",
    "stars",
    "starship",
    "cosmos",
    "cosmic",
    "astro",
    "astronaut",
    "planet",
    "lunar",
    "digital",
    "electro",
    "cyberpunk",
    "mecha",
    "droid",
    "hyper",
    "quantum",
    "nova",
    "sonic",
    "terminal",
    "neuro",
    "nebula",
];
const DISPLAY: &[&str] = &[
    "display",
    "poster",
    "headline",
    "decorative",
    "deco",
    "grunge",
    "comic",
    "horror",
    "western",
    "circus",
    "retro",
];
const SYMBOLS: &[&str] =
    &["icons", "icon", "dingbats", "symbols", "symbol", "ornaments", "wingdings", "webdings", "emoji"];

fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = ' ';
    for c in name.chars() {
        let begins = c.is_uppercase() && last.is_lowercase() || c.is_ascii_digit() != last.is_ascii_digit();
        if out.is_empty() || begins || !last.is_alphanumeric() {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().unwrap().extend(c.to_lowercase());
        }
        last = c;
    }
    out.retain(|w| !w.is_empty());
    out
}

fn says(words: &[String], list: &[&str]) -> bool {
    words.iter().any(|w| list.contains(&w.as_str()))
}

/// The kinds of one font.
pub fn kinds(face: &Face) -> Vec<Kind> {
    let m = &face.measures;
    let words = words(&face.family);
    let mut out = Vec::new();
    // Too few letters to be written with, or made of pictures.
    if m.letters < 20 || m.reads < 0.45 || says(&words, SYMBOLS) {
        // A font for another writing system is not a font of symbols.
        let is_foreign = face.own.chars().next().is_some_and(crate::face::is_foreign);
        if m.letters < 20 && is_foreign && !says(&words, SYMBOLS) {
            return vec![if says(&words, &["serif"]) { Kind::Serif } else { Kind::Sans }];
        }
        return vec![Kind::Symbols];
    }
    let hollow = m.hollow >= 0.7;
    let uneven_edges = m.points > 90.0;
    let has_feet = m.serif > 0.075 && m.serif > m.stem * 0.28 && !hollow;
    // Letters that run into each other, as handwriting does, or a pen that says so itself.
    let is_script = m.joined > 0.6 && !m.steps && !hollow
        || says(&words, SCRIPT) && !m.mono
        || face.panose == 3 && !has_feet;
    if says(&words, BLACKLETTER) {
        out.push(Kind::Blackletter);
    } else if is_script {
        out.push(Kind::Script);
    } else if has_feet && !m.steps {
        // A slab's foot is nearly as thick as its stem, and its strokes are even.
        out.push(if m.contrast < 1.45 && m.foot > m.stem * 0.55 { Kind::Slab } else { Kind::Serif });
    } else {
        out.push(Kind::Sans);
    }
    let bare = out[0] == Kind::Sans;
    if m.mono {
        out.push(Kind::Mono);
    }
    if m.steps {
        out.push(Kind::Pixel);
    }
    if hollow {
        out.push(Kind::Outline);
    }
    if m.split > 0.5 && !hollow && !m.steps && m.points < 60.0 {
        out.push(Kind::Stencil);
    }
    if bare && !hollow && m.ends > 0.6 && m.points < 60.0 {
        out.push(Kind::Rounded);
    }
    if m.width > 0.0 && m.width < 0.48 && !m.mono {
        out.push(Kind::Condensed);
    }
    // Thick, filling its box, and every letter about as wide as the next.
    let is_block = (bare || out[0] == Kind::Slab)
        && !hollow
        && !uneven_edges
        // Where every letter has the same room, thin ones are drawn wide, with more white in them.
        && m.stem > if m.mono { 0.25 } else { 0.265 }
        && m.ink > if m.mono { 0.6 } else { 0.64 }
        && m.uneven < 0.135
        && m.width > 0.5;
    if is_block {
        out.push(Kind::Block);
    }
    // Round letters gone square, even strokes, no feet: how the future has looked since Eurostile.
    let squared = m.square > 0.915;
    let is_scifi = bare
        && !m.steps
        && m.points < 60.0
        && m.stem < 0.45
        && m.contrast < 2.1
        && (squared && m.width > 0.62
            || m.square > 0.87 && says(&words, SCIFI)
            // Or very wide, even, and capitals only, as on the side of a rocket.
            || !m.lower && !m.mono && m.square > 0.81 && m.width > 1.0 && m.contrast < 1.35);
    if is_scifi {
        out.push(Kind::Scifi);
    }
    // Made to be seen large: too thin, too thick or too odd to read a page in.
    let is_display = is_block
        || is_scifi
        || m.steps
        || hollow
        || uneven_edges
        || out.contains(&Kind::Stencil)
        || out[0] == Kind::Blackletter
        || !m.lower && !m.mono
        || m.stem > 0.27
        || m.contrast > 5.0
        || m.width > 1.05
        || m.width < 0.36
        || says(&words, DISPLAY);
    if is_display && !(m.mono && !is_block) {
        out.push(Kind::Display);
    }
    out.sort();
    out
}

/// The kinds of a family: what at least half of its fonts are. `usual` are those of the font
/// nearest to Regular, which alone says whether it is a block: heavy weights are always thick.
pub fn family<'a>(faces: impl Iterator<Item = &'a [Kind]> + Clone, usual: &[Kind]) -> Vec<Kind> {
    let count = faces.clone().count();
    let shares = |kind: Kind| faces.clone().filter(|f| f.contains(&kind)).count();
    let mut out: Vec<Kind> = KINDS.into_iter().filter(|k| shares(*k) * 2 >= count.max(1)).collect();
    out.retain(|k| *k != Kind::Block || usual.contains(k));
    // One skeleton: the one most of them have.
    let skeleton = [Kind::Sans, Kind::Serif, Kind::Slab, Kind::Script, Kind::Blackletter, Kind::Symbols];
    // When it is a tie, what the usual one is.
    let most = skeleton.into_iter().rev().max_by_key(|k| (shares(*k), usual.contains(k)));
    out.retain(|k| !skeleton.contains(k));
    out.extend(most);
    out.sort();
    out
}
