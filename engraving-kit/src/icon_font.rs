//! Makes fonts out of icons: reads what an SVG draws, and writes a font with one letter for each.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _};
use skrifa::raw::types::{GlyphId, GlyphId16, NameId, Tag};
use usvg::tiny_skia_path::{Path, PathSegment};
use usvg::{Group, Node, Paint, Tree};
use write_fonts::FontBuilder;
use write_fonts::tables::cmap::Cmap;
use write_fonts::tables::glyf::{GlyfLocaBuilder, Glyph, SimpleGlyph};
use write_fonts::tables::gsub::{
    Gsub, Ligature, LigatureSet, LigatureSubst, LigatureSubstFormat1, SubstitutionLookup,
    SubstitutionLookupList,
};
use write_fonts::tables::head::{Head, MacStyle};
use write_fonts::tables::hhea::Hhea;
use write_fonts::tables::hmtx::{Hmtx, LongMetric};
use write_fonts::tables::layout::{
    CoverageTable, Feature, FeatureList, FeatureRecord, LangSys, Lookup, LookupFlag, Script, ScriptList,
    ScriptRecord,
};
use write_fonts::tables::maxp::Maxp;
use write_fonts::tables::name::{Name, NameRecord};
use write_fonts::tables::os2::{Os2, SelectionFlags};
use write_fonts::tables::post::Post;

/// An icon is as tall as the font's size, and sits a little under the line, so that it is in the
/// middle of the capitals beside it.
const EM: f64 = 1000.0;
const UP: f64 = 850.0;
const DOWN: f64 = EM - UP;
/// The first code of the part of Unicode that is free for anyone's own signs.
pub const FIRST_CODE: u32 = 0xE000;
pub const LAST_CODE: u32 = 0xF8FF;

/// One icon, as a letter of the font.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub path: BezPath,
    pub width: f64,
    /// Drawn with lines only, so it can be made lighter and bolder.
    pub is_lines: bool,
    /// What an icon font can't hold, in words.
    pub left_out: BTreeSet<&'static str>,
}

struct Pen<'a> {
    to_font: Affine,
    thicker: f32,
    /// Whether white means a hole: it does as soon as something isn't white.
    cuts: bool,
    shape: &'a mut Shape,
    fills: usize,
    lines: usize,
}

/// Reads an icon. `thicker` makes its lines thicker or thinner.
pub fn shape(svg: &[u8], thicker: f32) -> Result<Shape, String> {
    // An icon has no business opening other files.
    let closed = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = Tree::from_data(svg, &usvg::Options::default(), &closed)
        .map_err(|_| "This isn’t an SVG that can be read.")?;
    let (wide, tall) = (tree.size().width() as f64, tree.size().height() as f64);
    let scale = EM / tall;
    let mut shape = Shape { width: (wide * scale).round().clamp(1.0, 16000.0), ..Default::default() };
    let to_font = Affine::new([scale, 0.0, 0.0, -scale, 0.0, UP]);
    let cuts = has_ink(tree.root());
    let mut pen = Pen { to_font, thicker, cuts, shape: &mut shape, fills: 0, lines: 0 };
    pen.group(tree.root(), None);
    let is_lines = pen.lines > 0 && pen.fills == 0;
    shape.is_lines = is_lines;
    let has = |word: &[u8]| svg.windows(word.len()).any(|w| w == word);
    // Text needs the font it was written in, and pictures aren't shapes.
    for (word, name) in [(&b"<text"[..], "text"), (&b"<image"[..], "a picture")] {
        if has(word) {
            shape.left_out.insert(name);
        }
    }
    if shape.path.is_empty() {
        return Err(if shape.left_out.is_empty() {
            "There is nothing drawn in it.".into()
        } else {
            let list: Vec<&str> = shape.left_out.iter().copied().collect();
            format!("It has only {}, which a font can’t hold.", list.join(" and "))
        });
    }
    Ok(shape)
}

fn is_white(paint: &Paint) -> bool {
    let Paint::Color(c) = paint else { return false };
    0.299 * c.red as f32 + 0.587 * c.green as f32 + 0.114 * c.blue as f32 > 240.0
}

fn has_ink(group: &Group) -> bool {
    group.children().iter().any(|node| match node {
        Node::Group(g) => has_ink(g),
        Node::Path(p) => {
            p.fill().is_some_and(|f| !is_white(f.paint())) || p.stroke().is_some_and(|s| !is_white(s.paint()))
        }
        _ => false,
    })
}

impl Pen<'_> {
    fn group(&mut self, group: &Group, clip: Option<&BezPath>) {
        if group.mask().is_some() {
            self.shape.left_out.insert("a mask");
        }
        // Drawing programs clip every icon to its own page, which cuts nothing.
        let own = group.clip_path().and_then(|c| self.clip(c, group));
        let both = match (own, clip) {
            (Some(own), Some(clip)) => Some(joined(&own, clip, Join::Both)),
            (own, clip) => own.or(clip.cloned()),
        };
        for node in group.children() {
            match node {
                Node::Group(g) => self.group(g, both.as_ref()),
                Node::Path(p) if p.is_visible() => self.path(p, both.as_ref()),
                _ => {}
            }
        }
    }

    fn clip(&self, clip: &usvg::ClipPath, group: &Group) -> Option<BezPath> {
        let mut path = BezPath::new();
        let place = group.abs_transform().pre_concat(clip.transform());
        fn all(group: &Group, place: usvg::Transform, out: &mut BezPath, to_font: Affine) {
            for node in group.children() {
                match node {
                    Node::Group(g) => all(g, place, out, to_font),
                    Node::Path(p) => {
                        let is_even = p.fill().is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd);
                        if let Some(d) = p.data().clone().transform(place.pre_concat(p.abs_transform())) {
                            out.extend(turned(to_font * bez(&d), is_even));
                        }
                    }
                    _ => {}
                }
            }
        }
        all(clip.root(), place, &mut path, self.to_font);
        // What is in the group before it is clipped.
        let Some(bounds) = group.abs_stroke_bounding_box() else { return Some(path) };
        let ink = Rect::new(
            bounds.left() as f64,
            bounds.top() as f64,
            bounds.right() as f64,
            bounds.bottom() as f64,
        );
        let ink = self.to_font.transform_rect_bbox(ink);
        let is_box = path.elements().iter().all(|e| !matches!(e, PathEl::CurveTo(..) | PathEl::QuadTo(..)))
            && path.elements().len() <= 6;
        let covers = is_box
            && path.bounding_box().inflate(1.0, 1.0).union(ink) == path.bounding_box().inflate(1.0, 1.0);
        (!covers).then_some(path)
    }

    fn path(&mut self, path: &usvg::Path, clip: Option<&BezPath>) {
        let fill = path.fill().map(|f| {
            self.fills += 1;
            let is_even = f.rule() == usvg::FillRule::EvenOdd;
            (Some(path.data().clone()), is_even, is_white(f.paint()), f.opacity().get(), f.paint())
        });
        let line = path.stroke().map(|s| {
            self.lines += 1;
            let mut stroke = s.to_tiny_skia();
            stroke.width *= self.thicker;
            let data = match &stroke.dash {
                Some(dash) => path.data().dash(dash, 1.0),
                None => Some(path.data().clone()),
            };
            (
                data.and_then(|d| d.stroke(&stroke, 8.0)),
                false,
                is_white(s.paint()),
                s.opacity().get(),
                s.paint(),
            )
        });
        let mut parts = [fill, line];
        if path.paint_order() == usvg::PaintOrder::StrokeAndFill {
            parts.reverse();
        }
        for (data, is_even, is_white, opacity, paint) in parts.into_iter().flatten() {
            if matches!(paint, Paint::Pattern(_)) {
                self.shape.left_out.insert("a pattern");
                continue;
            }
            // The pale half of a two-tone icon would hide the other half.
            if opacity < 0.5 {
                self.shape.left_out.insert("pale parts");
                continue;
            }
            let Some(data) = data.and_then(|d| d.transform(path.abs_transform())) else { continue };
            let mut drawn = turned(self.to_font * bez(&data), is_even);
            if let Some(clip) = clip {
                drawn = joined(&drawn, clip, Join::Both);
            }
            if !(self.cuts && is_white) {
                self.shape.path.extend(drawn);
            } else if meets(&self.shape.path, &drawn) {
                self.shape.path = joined(&self.shape.path, &drawn, Join::Cut);
            }
        }
    }
}

fn meets(a: &BezPath, b: &BezPath) -> bool {
    !a.is_empty() && !b.is_empty() && a.bounding_box().overlaps(b.bounding_box())
}

fn bez(path: &Path) -> BezPath {
    let at = |p: usvg::tiny_skia_path::Point| Point::new(p.x as f64, p.y as f64);
    let mut out = BezPath::new();
    for part in path.segments() {
        match part {
            PathSegment::MoveTo(p) => out.move_to(at(p)),
            PathSegment::LineTo(p) => out.line_to(at(p)),
            PathSegment::QuadTo(a, p) => out.quad_to(at(a), at(p)),
            PathSegment::CubicTo(a, b, p) => out.curve_to(at(a), at(b), at(p)),
            PathSegment::Close => out.close_path(),
        }
    }
    out
}

fn loops(path: &BezPath) -> Vec<BezPath> {
    let mut out: Vec<BezPath> = Vec::new();
    for part in path.elements() {
        if matches!(part, PathEl::MoveTo(_)) {
            out.push(BezPath::new());
        }
        if let Some(last) = out.last_mut() {
            last.push(*part);
        }
    }
    out.retain(|l| l.elements().len() > 2);
    // A shape that was left open is closed where it is filled.
    out.iter_mut()
        .filter(|l| !matches!(l.elements().last(), Some(PathEl::ClosePath)))
        .for_each(|l| l.close_path());
    out
}

/// Turns every loop the way fonts want it: ink clockwise, and holes against it. `is_even` means
/// that every second loop inside another is a hole, however it was drawn.
fn turned(path: BezPath, is_even: bool) -> BezPath {
    let all = loops(&path);
    let flat: Vec<Vec<Point>> = all.iter().map(points).collect();
    let areas: Vec<f64> = flat.iter().map(|f| area(f)).collect();
    // Points on a shared edge can fall either way, so most of them decide.
    let is_in = |a: usize, b: usize| {
        a != b && areas[a].abs() < areas[b].abs() && {
            let step = (flat[a].len() / 7).max(1);
            let some: Vec<bool> = flat[a].iter().step_by(step).map(|p| contains(&flat[b], *p)).collect();
            some.iter().filter(|s| **s).count() * 2 > some.len()
        }
    };
    let mut out = BezPath::new();
    for (i, own) in all.iter().enumerate() {
        let around: Vec<usize> = (0..all.len()).filter(|b| is_in(i, *b)).collect();
        let is_ink = if is_even {
            around.len().is_multiple_of(2)
        } else {
            // The outermost loop is ink, and whatever turns with it is too.
            let outer = around.iter().copied().max_by(|a, b| areas[*a].abs().total_cmp(&areas[*b].abs()));
            outer.is_none_or(|o| (areas[o] > 0.0) == (areas[i] > 0.0))
        };
        // Up is positive in a font, so clockwise is a negative area.
        let is_right = (areas[i] < 0.0) == is_ink;
        out.extend(if is_right { own.clone() } else { own.reverse_subpaths() });
    }
    out
}

fn points(path: &BezPath) -> Vec<Point> {
    let mut out = Vec::new();
    kurbo::flatten(path, 0.25, |part| {
        if let PathEl::MoveTo(p) | PathEl::LineTo(p) = part {
            out.push(p);
        }
    });
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

fn area(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
}

fn contains(points: &[Point], p: Point) -> bool {
    let next = points.iter().cycle().skip(1);
    let crossings = points
        .iter()
        .zip(next)
        .filter(|(a, b)| (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x);
    crossings.count() % 2 == 1
}

enum Join {
    Cut,
    Both,
}

/// Cuts one shape with another. This turns curves into many short lines, so it is only done
/// where it changes something.
fn joined(a: &BezPath, b: &BezPath, how: Join) -> BezPath {
    use i_overlay::core::fill_rule::FillRule;
    use i_overlay::core::overlay_rule::OverlayRule;
    use i_overlay::float::single::SingleFloatOverlay;
    let flat = |p: &BezPath| -> Vec<Vec<[f64; 2]>> {
        loops(p).iter().map(|l| points(l).iter().map(|p| [p.x, p.y]).collect()).collect()
    };
    let rule = match how {
        Join::Cut => OverlayRule::Difference,
        Join::Both => OverlayRule::Intersect,
    };
    let mut out = BezPath::new();
    for own in flat(a).overlay(&flat(b), rule, FillRule::NonZero).into_iter().flatten() {
        let mut own = own.into_iter().map(|p| Point::new(p[0], p[1]));
        out.extend(own.next().map(PathEl::MoveTo));
        out.extend(own.map(PathEl::LineTo));
        out.close_path();
    }
    turned(out, false)
}

/// TrueType's curves have one handle, so each curve with two becomes a few of those.
fn quads(path: &BezPath) -> BezPath {
    let round = |p: Point| p.round();
    let mut out = BezPath::new();
    let mut at = Point::ZERO;
    for part in path.elements() {
        match *part {
            PathEl::MoveTo(p) => out.move_to(round(p)),
            PathEl::LineTo(p) => out.line_to(round(p)),
            PathEl::QuadTo(a, p) => out.quad_to(round(a), round(p)),
            PathEl::CurveTo(a, b, p) => {
                for (_, _, q) in kurbo::CubicBez::new(at, a, b, p).to_quads(0.6) {
                    out.quad_to(round(q.p1), round(q.p2));
                }
            }
            PathEl::ClosePath => out.close_path(),
        }
        at = part.end_point().unwrap_or(at);
    }
    out
}

/// A style of the family, and what it is in numbers.
pub fn weight(style: &str) -> u16 {
    match style {
        "Thin" => 100,
        "Light" => 300,
        "Medium" => 500,
        "Semibold" => 600,
        "Bold" => 700,
        "Black" => 900,
        _ => 400,
    }
}

pub struct Letter<'a> {
    pub name: &'a str,
    pub code: u32,
    pub shape: &'a Shape,
}

/// The letters that names of icons are made of, so that a typed name turns into its icon.
fn letters() -> impl Iterator<Item = char> {
    ('a'..='z').chain('0'..='9').chain(['-', '_'])
}

pub fn write(family: &str, style: &str, icons: &[Letter]) -> Result<Vec<u8>, String> {
    let failed = |e: &dyn std::fmt::Display| format!("The font couldn’t be written: {e}.");
    let mut glyf = GlyfLocaBuilder::new();
    let mut rooms = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut map: Vec<(char, GlyphId)> = Vec::new();
    let mut all: Option<Rect> = None;
    let mut most = (0, 0);

    let mut missing = Rect::new(80.0, 0.0, 420.0, 700.0).to_path(0.1);
    missing.extend(Rect::new(130.0, 50.0, 370.0, 650.0).to_path(0.1).reverse_subpaths());
    let missing = Shape { path: turned(missing, false), width: 500.0, ..Default::default() };
    let blank = Shape { width: 280.0, ..Default::default() };
    let lines = std::iter::once((".notdef".to_string(), None, &missing))
        .chain(std::iter::once(("space".to_string(), Some(' '), &blank)))
        .chain(letters().map(|c| (format!("uni{:04X}", c as u32), Some(c), &blank)))
        .chain(icons.iter().map(|i| (i.name.to_string(), char::from_u32(i.code), i.shape)));
    for (id, (name, code, shape)) in lines.enumerate() {
        let path = quads(&shape.path);
        let mut left = 0.0;
        if path.is_empty() {
            glyf.add_glyph(&Glyph::Empty).map_err(|e| failed(&e))?;
        } else {
            let own = path.bounding_box();
            left = own.x0.floor();
            all = Some(all.map_or(own, |a| a.union(own)));
            let count =
                path.elements().iter().map(|e| if matches!(e, PathEl::QuadTo(..)) { 2 } else { 1 }).sum();
            most = (most.0.max(count), most.1.max(loops(&path).len()));
            let glyph =
                SimpleGlyph::from_bezpath(&path).map_err(|e| format!("{name} couldn’t be drawn: {e:?}."))?;
            glyf.add_glyph(&glyph).map_err(|e| format!("{name}: {}", failed(&e)))?;
        }
        rooms.push(LongMetric::new(shape.width as u16, left as i16));
        map.extend(code.map(|c| (c, GlyphId::new(id as u32))));
        names.push(name);
    }
    let (glyf, loca, format) = glyf.build();
    let count = u16::try_from(rooms.len()).map_err(|_| "A font holds at most 65,000 icons.")?;
    let widest = rooms.iter().map(|r| r.advance).max().unwrap_or(0);
    let mean = rooms.iter().map(|r| r.advance as u64).sum::<u64>() / count.max(1) as u64;
    let all = all.unwrap_or_default();
    let is_bold = style == "Bold";

    let mut font = FontBuilder::new();
    let head = Head {
        units_per_em: EM as u16,
        index_to_loc_format: format as i16,
        magic_number: 0x5F0F_3CF5,
        x_min: all.x0.floor() as i16,
        y_min: all.y0.floor() as i16,
        x_max: all.x1.ceil() as i16,
        y_max: all.y1.ceil() as i16,
        mac_style: if is_bold { MacStyle::BOLD } else { MacStyle::empty() },
        lowest_rec_ppem: 8,
        ..Default::default()
    };
    font.add_table(&head).map_err(|e| failed(&e))?;
    let hhea = Hhea {
        ascender: (UP as i16).into(),
        descender: (-DOWN as i16).into(),
        number_of_h_metrics: count,
        advance_width_max: widest.into(),
        x_max_extent: (all.x1.ceil() as i16).into(),
        caret_slope_rise: 1,
        ..Default::default()
    };
    font.add_table(&hhea).map_err(|e| failed(&e))?;
    font.add_table(&Hmtx::new(rooms, vec![])).map_err(|e| failed(&e))?;
    let maxp = Maxp {
        num_glyphs: count,
        max_points: Some(most.0 as u16),
        max_contours: Some(most.1 as u16),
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
    font.add_table(&maxp).map_err(|e| failed(&e))?;
    font.add_table(&Cmap::from_mappings(map.iter().copied()).map_err(|e| failed(&e))?)
        .map_err(|e| failed(&e))?;
    font.add_table(&naming(family, style)).map_err(|e| failed(&e))?;
    let codes = || icons.iter().map(|i| i.code);
    let selection = match style {
        "Regular" => SelectionFlags::REGULAR,
        "Bold" => SelectionFlags::BOLD,
        _ => SelectionFlags::empty(),
    };
    let os2 = Os2 {
        us_weight_class: weight(style),
        us_width_class: 5,
        // It may be embedded anywhere: it is made of the owner's own icons.
        s_typo_ascender: UP as i16,
        s_typo_descender: -DOWN as i16,
        us_win_ascent: all.y1.max(UP).ceil() as u16,
        us_win_descent: (-all.y0).max(DOWN).ceil() as u16,
        x_avg_char_width: mean as i16,
        us_first_char_index: 0x20,
        us_last_char_index: codes().max().unwrap_or(0x7A).min(0xFFFF) as u16,
        // The private part of Unicode, bit 60, and plain Latin for the names.
        ul_unicode_range_1: 1,
        ul_unicode_range_2: 1 << 28,
        ul_code_page_range_1: Some(1),
        ul_code_page_range_2: Some(0),
        fs_selection: selection | SelectionFlags::USE_TYPO_METRICS,
        ..Default::default()
    };
    font.add_table(&os2).map_err(|e| failed(&e))?;
    font.add_table(&Post::new_v2(names.iter().map(String::as_str))).map_err(|e| failed(&e))?;
    font.add_table(&typed(icons, &map)).map_err(|e| failed(&e))?;
    font.add_table(&glyf).map_err(|e| failed(&e))?;
    font.add_table(&loca).map_err(|e| failed(&e))?;
    Ok(font.build())
}

fn naming(family: &str, style: &str) -> Name {
    let mut records: Vec<NameRecord> = Vec::new();
    let mut add = |id: u16, text: String| {
        records.push(NameRecord::new(3, 1, 0x409, NameId::new(id), text.into()));
    };
    let bare: String = family.chars().filter(char::is_ascii_alphanumeric).collect();
    let postscript = format!("{}-{style}", if bare.is_empty() { "Icons" } else { &bare });
    // Older apps know only four styles in a family, so the others are families to them.
    let is_known = matches!(style, "Regular" | "Bold");
    add(1, if is_known { family.into() } else { format!("{family} {style}") });
    add(2, if is_known { style.into() } else { "Regular".into() });
    add(3, format!("1.000;{postscript}"));
    add(4, format!("{family} {style}"));
    add(5, "Version 1.000".into());
    add(6, postscript);
    if !is_known {
        add(16, family.into());
        add(17, style.into());
    }
    Name::new(records)
}

/// Ligatures: a name typed in this font turns into its icon.
fn typed(icons: &[Letter], map: &[(char, GlyphId)]) -> Gsub {
    let ids: BTreeMap<char, GlyphId16> =
        map.iter().map(|(c, id)| (*c, GlyphId16::new(id.to_u32() as u16))).collect();
    let mut sets: BTreeMap<GlyphId16, Vec<(Vec<GlyphId16>, GlyphId16)>> = BTreeMap::new();
    for icon in icons {
        let spelled: Option<Vec<GlyphId16>> = icon.name.chars().map(|c| ids.get(&c).copied()).collect();
        let own = char::from_u32(icon.code).and_then(|c| ids.get(&c));
        if let (Some(spelled), Some(own)) = (spelled, own)
            && spelled.len() > 1
        {
            sets.entry(spelled[0]).or_default().push((spelled[1..].to_vec(), *own));
        }
    }
    let coverage: CoverageTable = sets.keys().copied().collect();
    let sets = sets.into_values().map(|mut all| {
        // The first that fits is taken, so "arrow-left" has to come before "arrow".
        all.sort_by_key(|(rest, _)| std::cmp::Reverse(rest.len()));
        LigatureSet::new(all.into_iter().map(|(rest, own)| Ligature::new(own, rest)).collect())
    });
    let lookup = LigatureSubstFormat1::new(coverage, sets.collect());
    let feature = FeatureRecord::new(Tag::new(b"liga"), Feature::new(None, vec![0]));
    let script = |tag| ScriptRecord::new(Tag::new(tag), Script::new(Some(LangSys::new(vec![0])), vec![]));
    Gsub::new(
        ScriptList::new(vec![script(b"DFLT"), script(b"latn")]),
        FeatureList::new(vec![feature]),
        SubstitutionLookupList::new(vec![SubstitutionLookup::Ligature(Lookup::new(
            LookupFlag::empty(),
            vec![LigatureSubst::Format1(lookup)],
        ))]),
    )
}

/// The icon as it will be in the font, as a drawing.
pub fn drawing(shape: &Shape) -> String {
    let path = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, UP]) * quads(&shape.path);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {EM}"><path d="{}"/></svg>"#,
        shape.width,
        path.to_svg()
    )
}
