//! Measures the letters themselves: how thick, how square, with or without serifs.
//!
//! What a font says about its own kind is mostly missing or wrong, so nothing here asks it.
//! A few letters are drawn small, black on white, and measured the way an eye would.

use serde::{Deserialize, Serialize};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::OutlinePen;
use skrifa::raw::FontRef;
use skrifa::raw::types::GlyphId;
use skrifa::{MetadataProvider, OutlineGlyphCollection};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Transform};

/// Everything is a share of the height of a capital, unless it says otherwise.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Measures {
    /// How many of a to z and A to Z it draws something for.
    pub letters: u8,
    /// Whether a to z are shapes of their own, and not capitals again.
    pub lower: bool,
    pub x_height: f32,
    /// How thick an upright stroke is.
    pub stem: f32,
    /// Upright strokes against lying ones. 1 is even, 3 is Bodoni.
    pub contrast: f32,
    /// How far the feet stand out beside a stem, both sides together.
    pub serif: f32,
    /// How thick those feet are.
    pub foot: f32,
    /// How much of its box a round letter fills. A circle 0.79, a square 1.
    pub square: f32,
    /// The usual width of a letter.
    pub width: f32,
    /// How different the widths of the capitals are. 0 is all alike.
    pub uneven: f32,
    /// Every letter takes the same room.
    pub mono: bool,
    /// How much of the box around a capital is ink.
    pub ink: f32,
    /// How many stems end in a half circle.
    pub ends: f32,
    pub slant: f32,
    /// How many letters touch the next one.
    pub joined: f32,
    /// How many letters are split, as if cut out of a sheet.
    pub split: f32,
    /// How many stems are hollow.
    pub hollow: f32,
    /// How many points it takes to draw a letter.
    pub points: f32,
    /// Only level and upright edges, even in A and V.
    pub steps: bool,
    /// How much its letters look like letters, and not like pictures in their places.
    pub reads: f32,
}

/// How tall a capital is drawn.
const TALL: f32 = 160.0;

#[derive(Default)]
pub struct Pen {
    path: PathBuilder,
    at: (f32, f32),
    pub points: usize,
    leaning: usize,
}

impl Pen {
    fn edge(&mut self, x: f32, y: f32) {
        let (dx, dy) = ((x - self.at.0).abs(), (y - self.at.1).abs());
        if dx.min(dy) > 0.004 * dx.max(dy) + 0.5 {
            self.leaning += 1;
        }
        self.at = (x, y);
        self.points += 1;
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(x, y);
        self.at = (x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.edge(x, y);
        self.path.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.edge(x, y);
        self.leaning += 1;
        self.path.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.edge(x, y);
        self.leaning += 1;
        self.path.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

pub fn outline(glyphs: &OutlineGlyphCollection, id: GlyphId) -> Option<(Path, Pen)> {
    let mut pen = Pen::default();
    glyphs.get(id)?.draw((Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
    let path = std::mem::take(&mut pen.path).finish()?;
    Some((path, pen))
}

/// A letter drawn small: only its ink, cut to its box.
struct Letter {
    wide: usize,
    tall: usize,
    ink: Vec<bool>,
    /// Room at both sides, as a share of a capital.
    room: (f32, f32),
    points: usize,
    leaning: usize,
}

impl Letter {
    /// `lean` is how far the font slants, so that it can be stood upright first.
    fn draw(font: &FontRef, letter: char, scale: f32, lean: f32) -> Option<Letter> {
        let id = font.charmap().map(letter).filter(|g| *g != GlyphId::NOTDEF)?;
        let (path, pen) = outline(&font.outline_glyphs(), id)?;
        let path = path.transform(Transform::from_row(1.0, 0.0, -lean, 1.0, 0.0, 0.0))?;
        let edge = path.bounds();
        let (wide, tall) = ((edge.width() * scale).ceil(), (edge.height() * scale).ceil());
        // Nothing to see, or something that is no letter.
        if !(2.0..=1200.0).contains(&wide) || !(2.0..=800.0).contains(&tall) {
            return None;
        }
        let mut mask = Mask::new(wide as u32, tall as u32)?;
        let place = Transform::from_row(scale, 0.0, 0.0, -scale, -edge.left() * scale, edge.bottom() * scale);
        mask.fill_path(&path, FillRule::Winding, false, place);
        let room = font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(id)?;
        Some(Letter {
            wide: wide as usize,
            tall: tall as usize,
            ink: mask.data().iter().map(|v| *v > 127).collect(),
            room: (edge.left() * scale / TALL, (room - edge.right()) * scale / TALL),
            points: pen.points,
            leaning: pen.leaning,
        })
    }

    fn at(&self, x: usize, y: usize) -> bool {
        self.ink[y * self.wide + x]
    }

    /// Where ink begins and ends in a row. `down` goes from 0 at the top to 1 at the foot.
    fn runs(&self, down: f32) -> Vec<(usize, usize)> {
        let y = ((down * self.tall as f32) as usize).min(self.tall - 1);
        runs((0..self.wide).map(|x| self.at(x, y)))
    }

    fn column(&self, across: f32) -> Vec<(usize, usize)> {
        let x = ((across * self.wide as f32) as usize).min(self.wide - 1);
        runs((0..self.tall).map(|y| self.at(x, y)))
    }

    /// Whether its left half is its right half, seen in a mirror.
    fn is_mirrored(&self) -> bool {
        let (mut same, mut any) = (0, 0);
        for y in 0..self.tall {
            for x in 0..self.wide / 2 {
                let (a, b) = (self.at(x, y), self.at(self.wide - 1 - x, y));
                same += usize::from(a && b);
                any += usize::from(a || b);
            }
        }
        // Letters in a box or a ball are the same all around, and only a little is the letter.
        same as f32 > any as f32 * 0.86 && self.share() < 0.55
    }

    fn share(&self) -> f32 {
        self.ink.iter().filter(|i| **i).count() as f32 / self.ink.len() as f32
    }

    /// How much of the box is inside the letter, counting its holes.
    fn filled(&self) -> f32 {
        let inside: usize = (0..self.tall)
            .filter_map(|y| {
                let row = &self.ink[y * self.wide..(y + 1) * self.wide];
                Some(row.iter().rposition(|i| *i)? + 1 - row.iter().position(|i| *i)?)
            })
            .sum();
        inside as f32 / self.ink.len() as f32
    }

    /// Pieces of ink, or holes in it, that are large enough to be meant: how large, and the box
    /// around each.
    fn parts(&self, ink: bool) -> Vec<(usize, [usize; 4])> {
        let mut seen: Vec<bool> = self.ink.iter().map(|i| *i != ink).collect();
        let least = (self.ink.len() / 250).max(6);
        let mut found = Vec::new();
        let mut todo = Vec::new();
        for start in 0..seen.len() {
            if seen[start] {
                continue;
            }
            let (mut size, mut open) = (0, false);
            let mut edge = [usize::MAX, usize::MAX, 0, 0];
            seen[start] = true;
            todo.push(start);
            while let Some(at) = todo.pop() {
                size += 1;
                let (x, y) = (at % self.wide, at / self.wide);
                edge = [edge[0].min(x), edge[1].min(y), edge[2].max(x), edge[3].max(y)];
                open |= x == 0 || y == 0 || x + 1 == self.wide || y + 1 == self.tall;
                let mut go = |next: usize| {
                    if !seen[next] {
                        seen[next] = true;
                        todo.push(next);
                    }
                };
                if x > 0 {
                    go(at - 1);
                }
                if x + 1 < self.wide {
                    go(at + 1);
                }
                if y > 0 {
                    go(at - self.wide);
                }
                if y + 1 < self.tall {
                    go(at + self.wide);
                }
            }
            if size >= least && (ink || !open) {
                found.push((size, edge));
            }
        }
        found
    }

    /// Pieces beside each other, as in a stencil. A shadow or an inner line is around or inside.
    fn is_split(&self) -> bool {
        let mut parts = self.parts(true);
        parts.sort_by_key(|p| std::cmp::Reverse(p.0));
        let [first, second, ..] = parts[..] else { return false };
        let ((size, a), (other, b)) = (first, second);
        // Allowing for ends that bend around the gap a little.
        let slack = self.tall / 12;
        let inside = |a: [usize; 4], b: [usize; 4]| {
            b[0] + slack >= a[0] && b[1] + slack >= a[1] && b[2] <= a[2] + slack && b[3] <= a[3] + slack
        };
        parts.len() <= 5 && other * 8 > size && !inside(a, b) && !inside(b, a)
    }

    /// A stem whose foot is a half circle: narrow at once, nearly full soon after.
    fn is_round(&self, last: bool) -> Option<bool> {
        let run = |up: f32| {
            let y = self.tall.checked_sub(1 + up as usize)?;
            let row = self.runs(y as f32 / self.tall as f32 + 0.0001);
            if last { row.last().copied() } else { row.first().copied() }.map(|(a, b)| (b - a) as f32)
        };
        let own = run(self.tall as f32 * 0.24)?;
        let radius = own / 2.0;
        if radius < 3.0 || radius > self.tall as f32 * 0.2 {
            return None;
        }
        let (tip, near, full) = (run(0.0)?, run(radius * 0.29)?, run(radius)?);
        Some(tip < own * 0.62 && near > own * 0.52 && near < own * 0.93 && (full - own).abs() < own * 0.12)
    }
}

fn runs(line: impl Iterator<Item = bool>) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = None;
    let mut last = 0;
    for (i, ink) in line.enumerate() {
        match (ink, from) {
            (true, None) => from = Some(i),
            (false, Some(start)) => {
                found.push((start, i));
                from = None;
            }
            _ => {}
        }
        last = i + 1;
    }
    found.extend(from.map(|start| (start, last)));
    found
}

fn middle(mut all: Vec<f32>) -> f32 {
    all.retain(|v| v.is_finite());
    if all.is_empty() {
        return 0.0;
    }
    all.sort_by(f32::total_cmp);
    all[all.len() / 2]
}

fn mean(all: &[f32]) -> f32 {
    if all.is_empty() { 0.0 } else { all.iter().sum::<f32>() / all.len() as f32 }
}

/// How far to the right a letter goes for each step up, from where the left stem of H stands.
fn lean(font: &FontRef, scale: f32) -> f32 {
    let Some(l) = Letter::draw(font, 'H', scale, 0.0).or_else(|| Letter::draw(font, 'n', scale, 0.0)) else {
        return 0.0;
    };
    let centre = |rows: [f32; 3]| {
        middle(rows.iter().filter_map(|r| l.runs(*r).first().map(|(a, b)| (a + b) as f32 / 2.0)).collect())
    };
    let (up, down) = (centre([0.2, 0.24, 0.28]), centre([0.72, 0.76, 0.8]));
    let lean = (up - down) / (0.52 * l.tall as f32);
    // Less is a trembling hand, more is a letter that is something else.
    if (0.05..0.7).contains(&lean) { lean } else { 0.0 }
}

/// Whether the letters are what they should be: O round a hole, T on one foot, and so on.
fn reads(draw: impl Fn(char) -> Option<Letter>, mono: bool) -> f32 {
    let wide = |c: char| draw(c).map(|l| l.wide as f32);
    let half = |l: &Letter, from: f32, to: f32| {
        let rows = (l.tall as f32 * from) as usize * l.wide..(l.tall as f32 * to) as usize * l.wide;
        l.ink[rows].iter().filter(|i| **i).count() as f32
    };
    let signs = [
        draw('O').map(|l| !l.parts(false).is_empty()),
        draw('o').map(|l| !l.parts(false).is_empty()),
        wide('I').zip(wide('H')).map(|(i, h)| mono || i < h * 0.8),
        wide('i').zip(wide('m')).map(|(i, m)| mono || i < m * 0.6),
        draw('T').map(|l| half(&l, 0.0, 0.25) > half(&l, 0.75, 1.0)),
        draw('L').map(|l| half(&l, 0.75, 1.0) > half(&l, 0.0, 0.25) * 1.1),
        draw('H').map(|l| l.runs(0.2).len() >= 2 && l.runs(0.8).len() >= 2),
        draw('U').map(|l| l.runs(0.25).len() >= 2 && half(&l, 0.75, 1.0) > half(&l, 0.0, 0.25)),
    ];
    let known: Vec<bool> = signs.into_iter().flatten().collect();
    let share = known.iter().filter(|k| **k).count() as f32 / known.len().max(1) as f32;
    // A star in the place of every letter gets through some of these. But none of these letters
    // is the same from both sides, and a star is.
    let sides: Vec<bool> = "FGLPRJ".chars().filter_map(draw).map(|l| l.is_mirrored()).collect();
    if sides.len() > 3 && sides.iter().filter(|s| **s).count() * 2 > sides.len() { 0.0 } else { share }
}

/// The stem on the left of a letter, halfway between its foot and its middle.
fn stem(letter: &Letter, rows: [f32; 5]) -> f32 {
    middle(rows.iter().filter_map(|r| letter.runs(*r).first().map(|(a, b)| (b - a) as f32)).collect())
}

const LOW: [f32; 5] = [0.68, 0.72, 0.76, 0.8, 0.84];

pub fn measure(font: &FontRef) -> Measures {
    let map = font.charmap();
    let glyphs = font.outline_glyphs();
    let has = |c: &char| map.map(*c).is_some_and(|g| g != GlyphId::NOTDEF);
    // A font of icons can have empty letters, for typing the names of the icons.
    let drawn = |c: &char| map.map(*c).is_some_and(|g| outline(&glyphs, g).is_some());
    let mut m =
        Measures { letters: ('a'..='z').chain('A'..='Z').filter(drawn).count() as u8, ..Default::default() };
    if m.letters == 0 {
        return m;
    }
    let tall = |c: char| {
        let (path, _) = outline(&glyphs, map.map(c)?)?;
        Some(path.bounds().height()).filter(|h| *h > 1.0)
    };
    let Some(capital) = ['H', 'I', 'E', 'T', 'x', 'n'].into_iter().find_map(tall) else { return m };
    let scale = TALL / capital;
    let lean = lean(font, scale);
    m.slant = lean.atan().to_degrees();
    let draw = |c: char| Letter::draw(font, c, scale, lean);
    let all = |letters: &str| letters.chars().filter_map(draw).collect::<Vec<_>>();

    let (h, n, o, big_o) = (draw('H'), draw('n'), draw('o'), draw('O'));
    let round: Vec<&Letter> = [&big_o, &o].into_iter().flatten().collect();
    m.x_height = tall('x').map_or(0.0, |x| x / capital);

    // Capitals again as small letters, as in many fonts for headlines.
    let same = [('a', 'A'), ('e', 'E'), ('g', 'G'), ('r', 'R')].into_iter().filter(|(small, large)| {
        let (Some(a), Some(b)) = (draw(*small), draw(*large)) else { return true };
        let (a_shape, b_shape) = (a.wide as f32 / a.tall as f32, b.wide as f32 / b.tall as f32);
        (a_shape - b_shape).abs() < 0.04
            && (a.share() - b.share()).abs() < 0.04
            && a.parts(false).len() == b.parts(false).len()
    });
    m.lower = has(&'a') && same.count() < 3;

    let stems = [h.as_ref().map(|l| stem(l, LOW)), n.as_ref().map(|l| stem(l, LOW))];
    let stem_px = middle(stems.iter().flatten().copied().collect()).max(1.0);
    m.stem = stem_px / TALL;

    let thick = |l: &&Letter| {
        let side = l.runs(0.5).first().map(|(a, b)| (b - a) as f32)?;
        let top = middle(
            [0.44, 0.5, 0.56]
                .iter()
                .filter_map(|x| l.column(*x).first().map(|(a, b)| (b - a) as f32))
                .collect(),
        );
        Some(side / top.max(1.0))
    };
    m.contrast = middle(round.iter().filter_map(thick).collect());
    m.square = mean(&round.iter().map(|l| l.filled()).collect::<Vec<_>>());

    // Feet: the rows at the very bottom against the stem above them. H has them on both ends.
    let mut serifs = Vec::new();
    let mut feet = Vec::new();
    if let Some(l) = h.as_ref().or(n.as_ref()) {
        let own = stem(l, LOW).max(1.0);
        let wide = |y: usize| {
            let row = l.runs(y as f32 / l.tall as f32);
            row.first().map_or(0.0, |(a, b)| (b - a) as f32)
        };
        let deep = (TALL * 0.16) as usize;
        let rows: Vec<f32> = (1..deep.min(l.tall / 3)).map(|up| wide(l.tall - up)).collect();
        let widest = rows.iter().copied().fold(0.0, f32::max);
        serifs.push((widest - own) / TALL);
        feet.push(rows.iter().filter(|w| **w > own + (widest - own) * 0.6).count() as f32 / TALL);
    }
    m.serif = serifs.iter().copied().fold(f32::INFINITY, f32::min).clamp(0.0, 4.0);
    m.foot = if m.serif > 0.03 { middle(feet) } else { 0.0 };
    let ends: Vec<bool> =
        [(&h, false), (&h, true), (&n, false), (&n, true), (&draw('l'), false), (&draw('i'), false)]
            .into_iter()
            .filter_map(|(l, last)| l.as_ref()?.is_round(last))
            .collect();
    m.ends = ends.iter().filter(|e| **e).count() as f32 / ends.len().max(3) as f32;

    let capitals = all("HEANSRBDGU");
    // One stray letter as wide as a word would spoil the measure.
    let widths: Vec<f32> = capitals.iter().map(|l| l.wide as f32 / TALL).filter(|w| *w < 4.0).collect();
    m.width = mean(&widths);
    let away = mean(&widths.iter().map(|w| (w - m.width).powi(2)).collect::<Vec<_>>()).sqrt();
    m.uneven = if m.width > 0.0 { away / m.width } else { 0.0 };
    m.ink = mean(&capitals.iter().map(Letter::share).collect::<Vec<_>>());

    let rooms = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let rooms: Vec<f32> = "iIlmMWa0H".chars().filter_map(|c| rooms.advance_width(map.map(c)?)).collect();
    let widest = rooms.iter().copied().fold(0.0, f32::max);
    m.mono = rooms.len() >= 5 && rooms.iter().all(|r| (r - widest).abs() <= widest * 0.012);

    m.reads = reads(draw, m.mono);

    let small = all("noaeumhi");
    if m.lower && small.len() >= 6 {
        // Nearly touching doesn't count: tight headlines do that too.
        let meets = small
            .iter()
            .filter(|l| l.room.0 + mean(&small.iter().map(|s| s.room.1).collect::<Vec<_>>()) < -0.005);
        m.joined = meets.count() as f32 / small.len() as f32;
    }

    let whole = all("ODPRabdepqonHN");
    m.split = whole.iter().filter(|l| l.is_split()).count() as f32 / whole.len().max(1) as f32;
    let stems = all("HIlTn");
    // The white inside must be worth its line, or every scratch would count.
    let is_hollow = |l: &&Letter| {
        let white: usize = l.parts(false).iter().map(|p| p.0).sum();
        white as f32 > l.share() * l.ink.len() as f32 * 0.3
    };
    m.hollow = stems.iter().filter(is_hollow).count() as f32 / stems.len().max(1) as f32;
    m.points = mean(&whole.iter().map(|l| l.points as f32).collect::<Vec<_>>());
    let slanting = all("AVXKMSO");
    m.steps = slanting.len() >= 5 && slanting.iter().all(|l| l.leaning == 0 && l.points >= 10);
    m
}
