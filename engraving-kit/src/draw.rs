//! A word set in a font, as a drawing that needs no font.

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::FontRef;
use tiny_skia::{PathSegment, Transform};

/// None when the font lacks a letter of it: half a name would be worse than plain letters.
pub fn word(font: &FontRef, text: &str) -> Option<String> {
    let em = font.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f32;
    let scale = 100.0 / em;
    let (map, glyphs) = (font.charmap(), font.outline_glyphs());
    let rooms = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let mut at = 0.0;
    let mut path = String::new();
    let n = |v: f32| (v * 10.0).round() / 10.0;
    for c in text.chars().take(40) {
        let id = map.map(c)?;
        if let Some((shape, _)) = crate::measure::outline(&glyphs, id) {
            let shape = shape.transform(Transform::from_row(scale, 0.0, 0.0, -scale, at, 100.0))?;
            for part in shape.segments() {
                path += &match part {
                    PathSegment::MoveTo(p) => format!("M{} {}", n(p.x), n(p.y)),
                    PathSegment::LineTo(p) => format!("L{} {}", n(p.x), n(p.y)),
                    PathSegment::QuadTo(a, p) => format!("Q{} {} {} {}", n(a.x), n(a.y), n(p.x), n(p.y)),
                    PathSegment::CubicTo(a, b, p) => {
                        format!("C{} {} {} {} {} {}", n(a.x), n(a.y), n(b.x), n(b.y), n(p.x), n(p.y))
                    }
                    PathSegment::Close => "Z".into(),
                };
            }
        }
        at += rooms.advance_width(id)? * scale;
    }
    let wide = at.ceil().max(1.0);
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {wide} 140"><path d="{path}"/></svg>"#
    ))
}
