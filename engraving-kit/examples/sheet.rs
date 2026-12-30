//! Reads a folder of fonts and draws a sheet for each kind, to see with the eye whether the
//! sorting is right. Nothing in the folder is touched.
//!
//! cargo run --release --example sheet -- <fonts> <where to put the sheets> [how many each]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use engraving_kit::face::{self, Face};
use engraving_kit::measure;
use engraving_kit::sort::{self, KINDS, Kind};
use rayon::prelude::*;
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::FontRef;
use tiny_skia::{Color, FillRule, Paint, Pixmap, Transform};

fn write(map: &mut Pixmap, font: &FontRef, text: &str, x: f32, y: f32, size: f32, wide: f32) {
    let glyphs = font.outline_glyphs();
    let rooms = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let em = font.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f32;
    let mut at = 0.0;
    let mut paint = Paint::default();
    paint.set_color(Color::BLACK);
    for c in text.chars() {
        let Some(id) = font.charmap().map(c) else { continue };
        if at * size / em > wide {
            break;
        }
        if let Some((path, _)) = measure::outline(&glyphs, id) {
            let place = Transform::from_row(size / em, 0.0, 0.0, -size / em, x + at * size / em, y);
            map.fill_path(&path, &paint, FillRule::Winding, place, None);
        }
        at += rooms.advance_width(id).unwrap_or(0.0);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &args[..2] else { panic!("sheet <fonts> <sheets> [how many]") };
    let many: usize = args.get(2).map_or(60, |n| n.parse().unwrap());
    std::fs::create_dir_all(to).unwrap();
    let files: Vec<PathBuf> = walkdir::WalkDir::new(from)
        .into_iter()
        .filter_map(Result::ok)
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| ["ttf", "otf", "ttc"].contains(&e.to_string_lossy().to_lowercase().as_str()))
        })
        .collect();
    let start = Instant::now();
    let read: Vec<(PathBuf, Face)> = files
        .par_iter()
        .filter_map(|path| {
            let data = std::fs::read(path).ok()?;
            let made = std::panic::catch_unwind(|| face::fonts(&data).first().and_then(face::face));
            if made.is_err() {
                println!("PANIC {}", path.display());
            }
            Some((path.clone(), made.ok()??))
        })
        .collect();
    println!("{} files, {} fonts, {:.1?}", files.len(), read.len(), start.elapsed());
    let mut families: BTreeMap<String, Vec<(PathBuf, Face, Vec<Kind>)>> = BTreeMap::new();
    for (path, face) in read {
        let kinds = sort::kinds(&face);
        families.entry(face.family.clone()).or_default().push((path, face, kinds));
    }
    println!("{} families", families.len());
    let label = std::fs::read("../gutenberg/crates/gutenberg-app/assets/Inter-Medium.otf").unwrap();
    let label = FontRef::new(&label).unwrap();
    let mut table = String::from("kinds\tfamily\tpath\tmeasures\n");
    let mut by_kind: BTreeMap<Kind, Vec<(&String, &Path, &Face)>> = BTreeMap::new();
    for (name, all) in &families {
        let near =
            all.iter().min_by_key(|f| f.1.weight.abs_diff(400) + if f.1.italic { 500 } else { 0 }).unwrap();
        let kinds = sort::family(all.iter().map(|f| f.2.as_slice()), &near.2);
        table += &format!("{kinds:?}\t{name}\t{}\t{:?}\n", near.0.display(), near.1.measures);
        for kind in kinds {
            by_kind.entry(kind).or_default().push((name, &near.0, &near.1));
        }
    }
    std::fs::write(Path::new(to).join("table.tsv"), table).unwrap();
    for kind in KINDS {
        let Some(all) = by_kind.get(&kind) else {
            println!("{kind:?}: 0");
            continue;
        };
        println!("{kind:?}: {}", all.len());
        let step = (all.len() as f32 / many as f32).max(1.0);
        let shown: Vec<_> = (0..many.min(all.len())).map(|i| all[(i as f32 * step) as usize]).collect();
        let (columns, wide, tall) = (4, 460, 58);
        let mut map = Pixmap::new(columns * wide, (shown.len() as u32).div_ceil(columns) * tall).unwrap();
        map.fill(Color::WHITE);
        for (i, (name, path, _)) in shown.iter().enumerate() {
            let (x, y) = ((i as u32 % columns * wide) as f32 + 8.0, (i as u32 / columns * tall) as f32);
            write(&mut map, &label, name, x, y + 12.0, 11.0, 430.0);
            let data = std::fs::read(path).unwrap();
            if let Some(font) = face::fonts(&data).first() {
                write(&mut map, font, "Hamburg AGORS 247", x, y + 45.0, 30.0, 420.0);
            }
        }
        map.save_png(Path::new(to).join(format!("{kind:?}.png"))).unwrap();
    }
}
