//! What a font file says about itself.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use skrifa::raw::types::{GlyphId, Tag};
use skrifa::raw::{FileRef, FontRef, TableProvider};
use skrifa::string::StringId;
use skrifa::{MetadataProvider, attribute::Style};

use crate::measure::Measures;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub family: String,
    pub style: String,
    pub postscript: String,
    pub weight: u16,
    /// 5 is normal, 1 the narrowest and 9 the widest.
    pub width: u16,
    pub italic: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axes: Vec<Axis>,
    pub glyphs: u32,
    /// The writing systems it can set, by name.
    pub scripts: Vec<String>,
    /// What kind it says it is: 2 text, 3 handwriting, 4 decorative, 5 symbols. Often wrong.
    #[serde(default)]
    pub panose: u8,
    pub measures: Measures,
    /// Some of its signs, for a font that has no letters to show itself with.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub own: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    pub tag: String,
    pub name: String,
    pub min: f32,
    pub default: f32,
    pub max: f32,
}

/// What is only read when someone looks at one font.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Facts {
    pub designer: String,
    pub maker: String,
    pub version: String,
    pub copyright: String,
    pub licence: String,
    pub licence_url: String,
    /// What the font itself says about being embedded in documents.
    pub embedding: String,
    pub features: Vec<String>,
    /// Every character it has, for the letters page. The first few thousand.
    pub characters: Vec<u32>,
    pub character_count: usize,
}

const MANY: usize = 4000;

/// A letter from each writing system that a font must have to count as setting it.
const SCRIPTS: [(&str, &[char]); 11] = [
    ("Latin", &['a', 'n', 'S']),
    ("Greek", &['α', 'Ω', 'λ']),
    ("Cyrillic", &['д', 'Ж', 'я']),
    ("Japanese", &['あ', 'カ', 'の']),
    ("Chinese", &['们', '国', '说']),
    ("Korean", &['한', '글', '가']),
    ("Arabic", &['ا', 'ب', 'ع']),
    ("Hebrew", &['א', 'ש', 'ת']),
    ("Thai", &['ก', 'ท', 'า']),
    ("Devanagari", &['अ', 'क', 'ि']),
    ("Vietnamese", &['ạ', 'ơ', 'ữ']),
];

/// Every font in a file: one, or several in a collection.
pub fn fonts(data: &[u8]) -> Vec<FontRef<'_>> {
    match FileRef::new(data) {
        Ok(FileRef::Font(font)) => vec![font],
        Ok(FileRef::Collection(all)) => all.iter().filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    }
}

/// The font as apps read it. Web fonts are packed, so they are unpacked first.
pub fn unpacked(data: Vec<u8>) -> Option<Vec<u8>> {
    match data.get(..4)? {
        b"wOFF" => wuff::decompress_woff1(&data).ok(),
        b"wOF2" => wuff::decompress_woff2(&data).ok(),
        _ => Some(data),
    }
}

fn name(font: &FontRef, id: StringId) -> String {
    let text: String =
        font.localized_strings(id).english_or_first().map(|s| s.chars().collect()).unwrap_or_default();
    text.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

fn first(font: &FontRef, ids: &[StringId]) -> String {
    ids.iter().map(|id| name(font, *id)).find(|n| !n.is_empty()).unwrap_or_default()
}

pub fn face(font: &FontRef) -> Option<Face> {
    let family =
        first(font, &[StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME, StringId::FULL_NAME]);
    if family.is_empty() {
        return None;
    }
    let style = first(font, &[StringId::TYPOGRAPHIC_SUBFAMILY_NAME, StringId::SUBFAMILY_NAME]);
    let about = font.attributes();
    let map = font.charmap();
    let has = |c: char| map.map(c).is_some_and(|g| g != GlyphId::NOTDEF);
    let scripts = SCRIPTS.iter().filter(|(_, letters)| letters.iter().all(|c| has(*c)));
    let axes = font.axes().iter().filter(|a| !a.is_hidden()).map(|a| Axis {
        tag: a.tag().to_string(),
        name: Some(name(font, a.name_id())).filter(|n| !n.is_empty()).unwrap_or_else(|| a.tag().to_string()),
        min: a.min_value(),
        default: a.default_value(),
        max: a.max_value(),
    });
    let mut weight = about.weight.value().round() as u16;
    // Old fonts count from 1 to 9.
    if (1..=9).contains(&weight) {
        weight *= 100;
    }
    let measures = crate::measure::measure(font);
    Some(Face {
        own: if measures.letters < 20 { own(font) } else { String::new() },
        style: if style.is_empty() { "Regular".into() } else { style },
        postscript: name(font, StringId::POSTSCRIPT_NAME),
        weight: weight.clamp(1, 1000),
        width: font.os2().map(|t| t.us_width_class()).unwrap_or(5).clamp(1, 9),
        italic: about.style != Style::Normal,
        axes: axes.collect(),
        glyphs: font.maxp().map(|t| t.num_glyphs() as u32).unwrap_or(0),
        scripts: scripts.map(|(name, _)| name.to_string()).collect(),
        panose: font.os2().ok().and_then(|t| t.panose_10().first().copied()).unwrap_or(0),
        measures,
        family,
    })
}

/// Whether a sign is a letter of a writing system other than ours.
pub fn is_foreign(c: char) -> bool {
    c > '\u{24f}' && c.is_alphabetic() && !('\u{2000}'..'\u{2c00}').contains(&c)
}

/// The first signs of a font that something is drawn for: letters, when it is made for another
/// writing system, and before anything else than points and commas.
fn own(font: &FontRef) -> String {
    let glyphs = font.outline_glyphs();
    let mut all: Vec<(u32, GlyphId)> = font.charmap().mappings().filter(|(c, _)| *c > 0x20).collect();
    all.sort_unstable();
    all.dedup_by_key(|(_, g)| *g);
    let is = |c: u32, what: fn(char) -> bool| char::from_u32(c).is_some_and(what);
    if all.iter().filter(|(c, _)| is(*c, is_foreign)).count() >= 20 {
        all.retain(|(c, _)| is(*c, is_foreign));
    } else {
        all.sort_by_key(|(c, _)| is(*c, |c| c.is_ascii_punctuation()));
    }
    let drawn = all.into_iter().filter(|(_, g)| crate::measure::outline(&glyphs, *g).is_some());
    drawn.filter_map(|(c, _)| char::from_u32(c)).filter(|c| !c.is_whitespace()).take(14).collect()
}

pub fn facts(font: &FontRef) -> Facts {
    let mut features = BTreeSet::new();
    let mut take = |tags: Vec<Tag>| features.extend(tags.iter().map(|t| t.to_string()));
    if let Ok(list) = font.gsub().and_then(|t| t.feature_list()) {
        take(list.feature_records().iter().map(|r| r.feature_tag()).collect());
    }
    if let Ok(list) = font.gpos().and_then(|t| t.feature_list()) {
        take(list.feature_records().iter().map(|r| r.feature_tag()).collect());
    }
    let mut characters: Vec<u32> = font
        .charmap()
        .mappings()
        .filter(|(c, g)| {
            *g != GlyphId::NOTDEF && char::from_u32(*c).is_some_and(|c| !c.is_control() && !c.is_whitespace())
        })
        .map(|(c, _)| c)
        .collect();
    characters.sort_unstable();
    characters.dedup();
    let character_count = characters.len();
    characters.truncate(MANY);
    let bits = font.os2().map(|t| t.fs_type()).unwrap_or(0);
    let embedding = match bits & 0xf {
        0 => "Installable",
        n if n & 8 != 0 => "Editable",
        n if n & 4 != 0 => "Print and preview only",
        n if n & 2 != 0 => "Not allowed",
        _ => "Unknown",
    };
    Facts {
        designer: name(font, StringId::DESIGNER),
        maker: name(font, StringId::MANUFACTURER),
        version: name(font, StringId::VERSION_STRING).trim_start_matches("Version ").to_string(),
        copyright: name(font, StringId::COPYRIGHT_NOTICE),
        licence: name(font, StringId::LICENSE_DESCRIPTION),
        licence_url: Some(name(font, StringId::LICENSE_URL))
            .filter(|u| u.starts_with("http"))
            .unwrap_or_default(),
        embedding: embedding.into(),
        features: features.into_iter().collect(),
        characters,
        character_count,
    }
}

/// One font of a collection as a file of its own, because browsers only open the first.
pub fn alone(data: &[u8], index: usize) -> Option<Vec<u8>> {
    if !data.starts_with(b"ttcf") {
        return (index == 0).then(|| data.to_vec());
    }
    let number = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    let start = number(12 + index * 4)?;
    let head = data.get(start..start + 12)?;
    let count = u16::from_be_bytes([head[4], head[5]]) as usize;
    let mut out = head.to_vec();
    let mut body = Vec::new();
    for i in 0..count {
        let record = start + 12 + i * 16;
        let (from, size) = (number(record + 8)?, number(record + 12)?);
        out.extend(data.get(record..record + 8)?);
        out.extend(((12 + count * 16 + body.len()) as u32).to_be_bytes());
        out.extend((size as u32).to_be_bytes());
        body.extend(data.get(from..from.checked_add(size)?)?);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend(body);
    Some(out)
}
