//! Fonts drawn from a few boxes and circles, so that no test needs a real one.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use engraving_kit::folder;
use engraving_kit::library::Library;
use engraving_kit::system::Desk;
use kurbo::{BezPath, Circle, Rect, RoundedRect, Shape};
use write_fonts::FontBuilder;
use write_fonts::tables::cmap::Cmap;
use write_fonts::tables::glyf::{GlyfLocaBuilder, Glyph, SimpleGlyph};
use write_fonts::tables::head::Head;
use write_fonts::tables::hhea::Hhea;
use write_fonts::tables::hmtx::{Hmtx, LongMetric};
use write_fonts::tables::maxp::Maxp;
use write_fonts::tables::name::{Name, NameRecord};
use write_fonts::tables::os2::{Os2, SelectionFlags};
use write_fonts::tables::post::Post;
use write_fonts::types::{GlyphId, NameId};

#[derive(Clone, Copy)]
pub struct Look {
    pub stem: f64,
    pub serif: f64,
    /// How thick the feet are.
    pub foot: f64,
    pub wide: f64,
    /// How round O is: 1 a circle's corner, 0 a square's.
    pub round: f64,
    pub mono: bool,
    pub weight: u16,
}

pub const SANS: Look =
    Look { stem: 90.0, serif: 0.0, foot: 30.0, wide: 520.0, round: 1.0, mono: false, weight: 400 };

fn letter(c: char, l: Look) -> (BezPath, f64) {
    let tall = if c.is_lowercase() && !"bdfhkl".contains(c) { 500.0 } else { 700.0 };
    let (s, w) = (l.stem, if c.is_lowercase() { l.wide * 0.85 } else { l.wide });
    let mut p = BezPath::new();
    let mut add = |r: Rect| p.extend(r.path_elements(0.5));
    let foot = |x: f64, y: f64| Rect::new(x - l.serif, y, x + s + l.serif, y + l.foot);
    let mut width = w;
    match c.to_ascii_uppercase() {
        'I' | 'L' if c.is_lowercase() || c == 'I' => {
            add(Rect::new(0.0, 0.0, s, tall));
            width = s;
        }
        'L' => {
            add(Rect::new(0.0, 0.0, s, tall));
            add(Rect::new(s, 0.0, w, s));
        }
        'T' => {
            add(Rect::new(0.0, tall - s, w, tall));
            add(Rect::new((w - s) / 2.0, 0.0, (w + s) / 2.0, tall - s));
        }
        'F' | 'P' | 'R' => {
            add(Rect::new(0.0, 0.0, s, tall));
            add(Rect::new(s, tall - s, w, tall));
            add(Rect::new(s, tall * 0.45, w, tall * 0.45 + s));
            if l.serif > 0.0 {
                add(foot(0.0, 0.0));
            }
        }
        'O' | 'C' | 'D' | 'G' | 'Q' | 'E' | 'A' | 'S' | 'B' if c != 'E' => {
            let ring = |inset: f64| {
                let r = (w.min(tall) / 2.0 - inset).max(0.0) * l.round;
                RoundedRect::new(inset, inset, w - inset, tall - inset, r).to_path(0.5)
            };
            p.extend(ring(0.0));
            p.extend(ring(s).reverse_subpaths());
        }
        'U' => {
            add(Rect::new(0.0, 0.0, s, tall));
            add(Rect::new(w - s, 0.0, w, tall));
            add(Rect::new(s, 0.0, w - s, s));
        }
        // Everything else stands on two legs, like H.
        _ => {
            for x in [0.0, w - s] {
                add(Rect::new(x, 0.0, x + s, tall));
                if l.serif > 0.0 {
                    add(foot(x, 0.0));
                    add(foot(x, tall - l.foot));
                }
            }
            add(Rect::new(s, tall * 0.45, w - s, tall * 0.45 + s));
        }
    }
    let side = 60.0 + l.serif;
    let room = if l.mono { l.wide + 160.0 } else { width + side * 2.0 };
    (kurbo::Affine::translate(((room - width) / 2.0, 0.0)) * p, room)
}

pub fn font(family: &str, style: &str, look: Look) -> Vec<u8> {
    write(family, style, look.weight, |c| letter(c, look))
}

/// A font with a star-like dot in the place of every letter.
pub fn pictures(family: &str) -> Vec<u8> {
    write(family, "Regular", 400, |c| {
        let size = 150.0 + (c as u32 % 7) as f64 * 30.0;
        (Circle::new((400.0, 350.0), size).to_path(0.5), 800.0)
    })
}

/// A font for Khmer, with a point and a comma, and none of our letters.
pub fn khmer(family: &str) -> Vec<u8> {
    let letters = ['!', ','].into_iter().chain('\u{1780}'..='\u{17b3}').collect();
    write_for(letters, family, "Regular", 400, |_| (Circle::new((300.0, 300.0), 200.0).to_path(0.5), 600.0))
}

fn write(family: &str, style: &str, weight: u16, draw: impl Fn(char) -> (BezPath, f64)) -> Vec<u8> {
    write_for(('A'..='Z').chain('a'..='z').chain('0'..='9').collect(), family, style, weight, draw)
}

fn write_for(
    letters: Vec<char>, family: &str, style: &str, weight: u16, draw: impl Fn(char) -> (BezPath, f64),
) -> Vec<u8> {
    let mut glyf = GlyfLocaBuilder::new();
    let mut rooms = vec![LongMetric::new(500, 0)];
    glyf.add_glyph(&Glyph::Empty).unwrap();
    let mut all = Rect::ZERO;
    for c in &letters {
        let (path, room) = draw(*c);
        all = all.union(path.bounding_box());
        // TrueType has no curves of the third degree.
        let flat = BezPath::from_vec(flat(&path));
        let glyph = SimpleGlyph::from_bezpath(&flat).unwrap();
        rooms.push(LongMetric::new(room as u16, path.bounding_box().x0 as i16));
        glyf.add_glyph(&glyph).unwrap();
    }
    let (glyf, loca, format) = glyf.build();
    let map = letters.iter().enumerate().map(|(i, c)| (*c, GlyphId::new(i as u32 + 1)));
    let name = |id: u16, text: String| NameRecord::new(3, 1, 0x409, NameId::new(id), text.into());
    let postscript = format!("{family}-{style}").replace(' ', "");
    let names = vec![
        name(1, family.into()),
        name(2, style.into()),
        name(3, format!("1;{postscript}")),
        name(4, format!("{family} {style}")),
        name(5, "Version 1.000".into()),
        name(6, postscript.clone()),
    ];
    let count = rooms.len() as u16;
    let mut font = FontBuilder::new();
    let head = Head {
        units_per_em: 1000,
        index_to_loc_format: format as i16,
        magic_number: 0x5F0F3CF5,
        x_min: all.x0 as i16,
        y_min: all.y0 as i16,
        x_max: all.x1 as i16,
        y_max: all.y1 as i16,
        lowest_rec_ppem: 6,
        ..Default::default()
    };
    font.add_table(&head).unwrap();
    let hhea = Hhea {
        ascender: 800.into(),
        descender: (-200).into(),
        number_of_h_metrics: count,
        advance_width_max: 1000.into(),
        x_max_extent: 1000.into(),
        caret_slope_rise: 1,
        ..Default::default()
    };
    font.add_table(&hhea).unwrap();
    font.add_table(&Hmtx::new(rooms, vec![])).unwrap();
    let maxp = Maxp {
        num_glyphs: count,
        max_points: Some(400),
        max_contours: Some(20),
        max_composite_points: Some(0),
        max_composite_contours: Some(0),
        max_zones: Some(1),
        max_twilight_points: Some(0),
        max_storage: Some(0),
        max_function_defs: Some(0),
        max_instruction_defs: Some(0),
        max_stack_elements: Some(0),
        max_size_of_instructions: Some(0),
        max_component_elements: Some(0),
        max_component_depth: Some(0),
    };
    font.add_table(&maxp).unwrap();
    font.add_table(&Cmap::from_mappings(map).unwrap()).unwrap();
    font.add_table(&Name::new(names)).unwrap();
    let os2 = Os2 {
        us_weight_class: weight,
        us_width_class: 5,
        s_typo_ascender: 800,
        s_typo_descender: -200,
        us_win_ascent: 900,
        us_win_descent: 250,
        x_avg_char_width: 500,
        us_first_char_index: 0x30,
        us_last_char_index: 0x7a,
        ul_unicode_range_1: 1,
        ul_code_page_range_1: Some(1),
        ul_code_page_range_2: Some(0),
        fs_selection: SelectionFlags::REGULAR,
        ..Default::default()
    };
    font.add_table(&os2).unwrap();
    let order: Vec<String> = std::iter::once(".notdef".into())
        .chain(letters.iter().map(|c| format!("uni{:04X}", *c as u32)))
        .collect();
    font.add_table(&Post::new_v2(order.iter().map(String::as_str))).unwrap();
    font.add_table(&glyf).unwrap();
    font.add_table(&loca).unwrap();
    font.build()
}

fn flat(path: &BezPath) -> Vec<kurbo::PathEl> {
    let mut out = Vec::new();
    kurbo::flatten(path, 0.5, |e| out.push(e));
    out
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A new folder for one test. It stays, in the build's own folder.
pub fn place(name: &str) -> PathBuf {
    let stamp = format!("{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(stamp);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// A list of fonts that is not the user's.
pub fn desk(at: &Path) -> Desk {
    let name = at.file_name().unwrap().to_string_lossy();
    if cfg!(windows) {
        Desk::trial(&format!(r"Software\Engraving tests\{name}"))
    } else {
        Desk::trial(&at.join("list").to_string_lossy())
    }
}

pub fn put(folder: &Path, name: &str, data: &[u8]) -> PathBuf {
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join(name);
    std::fs::write(&path, data).unwrap();
    path
}

pub fn scan(library: &mut Library, id: u32) {
    let path = library.folder(id).unwrap().path.clone();
    let known = library.files.get(&id).cloned().unwrap_or_default();
    let drawings = library.drawings_folder();
    let found = folder::scan(&path, known, Some(&drawings), |_, _| {});
    library.found(id, found);
}
