//! The library as the window shows it: families, with their fonts under them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::folder::State;
use crate::library::Library;
use crate::sort::{self, Kind};

#[derive(Debug, Serialize)]
pub struct Family {
    pub name: String,
    pub kinds: Vec<Kind>,
    /// Whether someone put it in other compartments than its shapes say.
    pub is_corrected: bool,
    pub fonts: Vec<Font>,
}

/// One style. The same style in several files, as OTF and TTF or in two folders, is one font
/// here, with the best file first.
#[derive(Debug, Serialize)]
pub struct Font {
    pub hash: String,
    /// Which one, in a file that holds several.
    pub index: usize,
    pub style: String,
    pub weight: u16,
    pub width: u16,
    pub italic: bool,
    pub is_on: bool,
    /// The drive it is on is away.
    pub is_away: bool,
    /// Away, but there is a copy here, so it works all the same.
    pub is_kept: bool,
    pub is_web: bool,
    pub extension: String,
    pub is_variable: bool,
    /// Every folder it is in: which folder of the library, and the way from there.
    pub places: BTreeSet<(u32, String)>,
    /// The fingerprints of its other files.
    pub others: Vec<String>,
    pub scripts: Vec<String>,
    pub own: String,
}

/// Words that name a style and not a family. Old fonts have them in the family's name, because
/// a family could hold only four styles.
const STYLES: &[&str] = &[
    "thin",
    "hairline",
    "ultralight",
    "extralight",
    "light",
    "book",
    "regular",
    "roman",
    "normal",
    "medium",
    "demi",
    "semibold",
    "demibold",
    "semi",
    "bold",
    "extrabold",
    "ultrabold",
    "heavy",
    "black",
    "ultra",
    "extra",
    "italic",
    "oblique",
    "condensed",
    "cond",
    "cnd",
    "narrow",
    "compressed",
    "extended",
    "expanded",
    "wide",
    "lt",
    "md",
    "bd",
    "blk",
    "it",
    "bk",
    "rg",
];

/// A family's name without the style at its end, and that style.
fn parted(name: &str) -> (&str, &str) {
    let mut end = name.len();
    while let Some(at) = name[..end].rfind([' ', '-', '_']) {
        if at == 0 || !STYLES.contains(&name[at + 1..end].to_lowercase().as_str()) {
            break;
        }
        end = name[..at].trim_end_matches([' ', '-', '_']).len();
    }
    (&name[..end], name[end..].trim_matches([' ', '-', '_']))
}

struct Seen<'a> {
    font: Font,
    kinds: Vec<Kind>,
    size: usize,
    family: &'a str,
}

pub fn families(library: &Library) -> Vec<Family> {
    // Which names come apart: "Futura Light" and "Futura Bold" are one family, but "Cooper Black"
    // alone keeps its name.
    let mut roots: HashMap<String, BTreeSet<&str>> = HashMap::new();
    for face in library.all().flat_map(|f| &f.faces) {
        roots.entry(parted(&face.family).0.to_lowercase()).or_default().insert(&face.family);
    }
    let copies = library.copies();
    let mut families: BTreeMap<String, Vec<Seen>> = BTreeMap::new();
    for folder in &library.choices.folders {
        for file in library.files.get(&folder.id).into_iter().flatten() {
            let way = file.path.parent().and_then(|p| p.strip_prefix(&folder.path).ok());
            let way = way.map(|w| w.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            for (index, face) in file.faces.iter().enumerate() {
                let (root, end) = parted(&face.family);
                let is_joined = !end.is_empty() && roots[&root.to_lowercase()].len() > 1;
                let family = if is_joined { root } else { &face.family };
                let plain = face.style.eq_ignore_ascii_case("regular");
                let style = match (is_joined, plain) {
                    // It holds every weight, and "Regular" beside the real Regular says nothing.
                    _ if face.axes.iter().any(|a| a.tag == "wght") => {
                        (if face.italic { "Variable Italic" } else { "Variable" }).to_string()
                    }
                    (true, true) => end.to_string(),
                    (true, false) if !end.eq_ignore_ascii_case(&face.style) => {
                        format!("{end} {}", face.style)
                    }
                    _ => face.style.clone(),
                };
                let is_away = folder.state != State::Here;
                let font = Font {
                    hash: file.hash.clone(),
                    index,
                    style,
                    weight: face.weight,
                    width: face.width,
                    italic: face.italic,
                    is_on: library.choices.on.contains_key(&file.hash),
                    is_away,
                    is_kept: is_away && copies.contains(&file.hash),
                    is_web: file.is_web(),
                    extension: file.extension(),
                    is_variable: !face.axes.is_empty(),
                    places: BTreeSet::from([(folder.id, way.clone())]),
                    others: Vec::new(),
                    scripts: face.scripts.clone(),
                    own: face.own.clone(),
                };
                let seen = Seen { font, kinds: sort::kinds(face), size: face.glyphs as usize, family };
                families.entry(family.to_lowercase()).or_default().push(seen);
            }
        }
    }
    let mut families: Vec<Family> = families.into_values().map(|all| family(library, all)).collect();
    // ".SF NS" and "_" are names nobody looks for first.
    families.sort_by_key(|f| !f.name.starts_with(char::is_alphanumeric));
    families
}

fn family(library: &Library, mut all: Vec<Seen>) -> Family {
    let name = all[0].family.to_string();
    // The best file of each style comes first: one that is on, here, not for the web, and OTF.
    all.sort_by_key(|s| {
        let f = &s.font;
        let format = ["otf", "ttf", "otc", "ttc", "woff2", "woff"].iter().position(|e| *e == f.extension);
        (!f.is_on, f.is_away, f.is_web, format, usize::MAX - s.size)
    });
    let near = |f: &Font| f.weight.abs_diff(400) + if f.italic { 500 } else { 0 } + f.width.abs_diff(5) * 100;
    // Slanted letters are harder to measure, so where there are upright ones they decide.
    let upright = all.iter().any(|s| !s.font.italic);
    let votes = all.iter().filter(|s| !s.font.italic || !upright).map(|s| s.kinds.as_slice());
    let usual = all.iter().min_by_key(|s| near(&s.font)).map(|s| s.kinds.clone()).unwrap_or_default();
    let sorted = sort::family(votes, &usual);
    let mut fonts: Vec<Font> = Vec::new();
    let mut by_style: HashMap<(String, u16, u16, bool, bool), usize> = HashMap::new();
    for Seen { font, .. } in all {
        let style: String = font.style.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let key = (style, font.weight, font.width, font.italic, font.is_variable);
        match by_style.get(&key) {
            Some(at) => {
                let first = &mut fonts[*at];
                if first.hash != font.hash && !first.others.contains(&font.hash) {
                    first.others.push(font.hash);
                }
                first.places.extend(font.places);
            }
            None => {
                by_style.insert(key, fonts.len());
                fonts.push(font);
            }
        }
    }
    fonts.sort_by(|a, b| {
        let key = |f: &Font| (f.width, f.weight, f.italic, f.style.clone());
        key(a).cmp(&key(b))
    });
    let corrected = library.choices.kinds.get(&name.to_lowercase());
    Family { kinds: corrected.cloned().unwrap_or(sorted), is_corrected: corrected.is_some(), name, fonts }
}
