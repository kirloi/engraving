//! Sets of icons that are kept, so that a font made of them can be changed and made again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::icon_font::{self, FIRST_CODE, LAST_CODE, Letter, Shape};
use crate::library::{Failure, Library, Outcome};
use crate::{folder, saved_file};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IconSet {
    pub id: u32,
    pub name: String,
    pub icons: Vec<Icon>,
    /// Make Light and Bold too, from the thickness of the lines.
    #[serde(default)]
    pub weights: bool,
    /// The next code to give. Never one that was given before: pages and documents use them.
    pub next: u32,
    /// The files of the font, as last made.
    #[serde(default)]
    pub made: Vec<PathBuf>,
    #[serde(default)]
    pub when: f64,
    /// Changed since the font was last made.
    #[serde(default)]
    pub is_changed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Icon {
    pub name: String,
    pub code: u32,
    /// By style. Most sets have only Regular.
    pub drawings: BTreeMap<String, Drawing>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    /// The fingerprint of its SVG, which is kept: the one it came from may go.
    pub svg: String,
    pub is_lines: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// An SVG that was found, with the name and style that its own name and folder give it.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    pub style: Option<String>,
}

const REGULAR: &str = "Regular";
const LIGHTER: (&str, f32) = ("Light", 0.62);
const BOLDER: (&str, f32) = ("Bold", 1.55);
/// More than any set has. A whole disk dropped by mistake stops here.
const MANY: usize = LAST_CODE as usize - FIRST_CODE as usize + 1;

fn style_of(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "thin" => "Thin",
        "light" => "Light",
        "regular" | "outline" | "outlined" | "line" => REGULAR,
        "medium" => "Medium",
        "semibold" => "Semibold",
        "bold" => "Bold",
        "black" => "Black",
        "fill" | "filled" | "solid" => "Fill",
        "duotone" => "Duotone",
        _ => return None,
    })
}

/// A name that can be typed and used in a style sheet.
pub fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            'A'..='Z' => out.push(c.to_ascii_lowercase()),
            'a'..='z' | '0'..='9' | '_' => out.push(c),
            _ if !out.is_empty() && !out.ends_with('-') => out.push('-'),
            _ => {}
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() { "icon".into() } else { out.chars().take(60).collect() }
}

/// A name that every system can give a folder or a file.
pub fn safe(name: &str) -> String {
    let out: String =
        name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '-' } else { c }).collect();
    let out = out.trim().trim_end_matches('.').trim();
    if out.is_empty() { "Icons".into() } else { out.chars().take(80).collect() }
}

/// Every SVG in what was dropped or chosen. Ones in folders called bold or fill are styles of
/// the others, and so are "heart-fill" and "heart-bold" beside "heart".
pub fn gather(paths: &[PathBuf]) -> Vec<Found> {
    let is_svg = |p: &Path| {
        folder::extension(p) == "svg" && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("._"))
    };
    let mut files: Vec<PathBuf> = paths
        .iter()
        .flat_map(|p| walkdir::WalkDir::new(p).into_iter().filter_map(Result::ok))
        .filter(|e| e.file_type().is_file() && is_svg(e.path()))
        .map(walkdir::DirEntry::into_path)
        .take(MANY)
        .collect();
    files.sort();
    let stem = |p: &Path| plain(&p.file_stem().unwrap_or_default().to_string_lossy());
    let stems: HashSet<String> = files.iter().map(|f| stem(f)).collect();
    let mut out: Vec<Found> = files
        .into_iter()
        .map(|path| {
            let mut name = stem(&path);
            let around = path.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy();
            let mut style = style_of(&around);
            if let Some((base, end)) = name.rsplit_once('-')
                && let Some(own) = style_of(end)
                && !base.is_empty()
                && (style == Some(own) || style.is_none() && stems.contains(base))
            {
                style = Some(own);
                name = base.to_string();
            }
            Found { path, name, style: style.map(str::to_string) }
        })
        .collect();
    out.sort_by(|a, b| (&a.name, &a.style).cmp(&(&b.name, &b.style)));
    // One style alone needs no name.
    let styles: BTreeSet<&Option<String>> = out.iter().map(|f| &f.style).collect();
    if styles.len() == 1 {
        out.iter_mut().for_each(|f| f.style = None);
    }
    out
}

impl IconSet {
    /// Its styles and how much thicker each one's lines are, from thin to thick.
    pub fn styles(&self) -> Vec<(String, f32)> {
        let own: BTreeSet<&String> = self.icons.iter().flat_map(|i| i.drawings.keys()).collect();
        let mut out: Vec<(String, f32)> = own.iter().map(|s| (s.to_string(), 1.0)).collect();
        if self.weights && self.can_have_weights() {
            for (style, thicker) in [LIGHTER, BOLDER] {
                if !out.iter().any(|(s, _)| s == style) {
                    out.push((style.into(), thicker));
                }
            }
        }
        out.sort_by_key(|(s, _)| (icon_font::weight(s), s != REGULAR));
        out
    }

    /// Only lines have a thickness that can be changed.
    pub fn can_have_weights(&self) -> bool {
        !self.icons.is_empty() && self.icons.iter().all(|i| i.regular().is_some_and(|d| d.is_lines))
    }
}

impl Icon {
    pub fn regular(&self) -> Option<&Drawing> {
        self.drawings.get(REGULAR).or_else(|| self.drawings.values().next())
    }
}

impl Library {
    pub fn icons_folder(&self) -> PathBuf {
        self.data().join("icons")
    }

    pub fn icon_svg(&self, hash: &str) -> Option<Vec<u8>> {
        fs::read(self.icons_folder().join(format!("{hash}.svg"))).ok()
    }

    pub fn icon_set(&mut self, id: u32) -> Option<&mut IconSet> {
        self.choices.icon_sets.iter_mut().find(|s| s.id == id)
    }

    /// Puts icons in a set, or in a new one. An icon whose name is there already is drawn anew
    /// and keeps its code.
    pub fn add_icons(&mut self, id: Option<u32>, name: &str, found: Vec<Found>) -> (u32, Outcome) {
        let mut out = Outcome::default();
        let id = id.filter(|id| self.icon_set(*id).is_some()).unwrap_or_else(|| {
            let id = self.new_id();
            self.choices.icon_sets.push(IconSet {
                id,
                name: name.into(),
                icons: Vec::new(),
                weights: false,
                next: FIRST_CODE,
                made: Vec::new(),
                when: 0.0,
                is_changed: true,
            });
            id
        });
        let folder = self.icons_folder();
        let read: Vec<(Found, Result<Drawing, String>)> = found
            .into_par_iter()
            .map(|f| {
                let drawing = drawing(&f.path, &folder);
                (f, drawing)
            })
            .collect();
        let Some(set) = self.icon_set(id) else { return (id, out) };
        let mut places: HashMap<String, usize> =
            set.icons.iter().enumerate().map(|(i, icon)| (icon.name.clone(), i)).collect();
        for (found, drawing) in read {
            let drawing = match drawing {
                Ok(drawing) => drawing,
                Err(why) => {
                    out.failed.push(Failure { name: found.name, why });
                    continue;
                }
            };
            let style = found.style.unwrap_or_else(|| REGULAR.into());
            let at = *places.entry(found.name.clone()).or_insert(set.icons.len());
            if at == set.icons.len() {
                if set.next > LAST_CODE {
                    let why = "The set is full: a font has room for 6,400 icons.".into();
                    places.remove(&found.name);
                    out.failed.push(Failure { name: found.name, why });
                    continue;
                }
                set.icons.push(Icon { name: found.name, code: set.next, drawings: BTreeMap::new() });
                set.next += 1;
            }
            set.icons[at].drawings.insert(style, drawing);
            set.is_changed = true;
            out.done += 1;
        }
        // Nothing came of it, so there is nothing to keep.
        if out.done == 0 {
            self.choices.icon_sets.retain(|s| s.id != id || !s.icons.is_empty());
        }
        (id, out)
    }

    /// Writes the set's font into the library, one file for each style, and turns it on.
    pub fn make_icons(&mut self, id: u32, home: &Path) -> Result<Outcome, String> {
        let set = self.icon_set(id).ok_or("This set isn’t here any more.")?.clone();
        if set.icons.is_empty() {
            return Err("The set is empty. Drop some SVG icons on it first.".into());
        }
        let family = safe(&set.name);
        let to = home.join("Icon fonts").join(&family);
        // Everything is made before anything is changed.
        let fonts: Vec<(PathBuf, Vec<u8>)> = set
            .styles()
            .into_iter()
            .map(|(style, thicker)| {
                let shapes: Vec<(&Icon, Shape)> = set
                    .icons
                    .par_iter()
                    .map(|icon| {
                        let drawing = icon.drawings.get(&style).or_else(|| icon.regular());
                        let svg = drawing.and_then(|d| self.icon_svg(&d.svg));
                        let svg = svg
                            .ok_or_else(|| format!("The drawing of {} is gone. Add it again.", icon.name))?;
                        let shape =
                            icon_font::shape(&svg, thicker).map_err(|e| format!("{}: {e}", icon.name))?;
                        Ok((icon, shape))
                    })
                    .collect::<Result<_, String>>()?;
                let letters: Vec<Letter> =
                    shapes.iter().map(|(i, shape)| Letter { name: &i.name, code: i.code, shape }).collect();
                let font = icon_font::write(&set.name, &style, &letters)?;
                Ok((to.join(format!("{family}-{style}.ttf")), font))
            })
            .collect::<Result<_, String>>()?;

        let mut old: Vec<String> = Vec::new();
        for file in self.all().filter(|f| set.made.contains(&f.path)) {
            old.push(file.hash.clone());
        }
        let was_on = old.is_empty() || old.iter().any(|h| self.choices.on.contains_key(h));
        let mut out = self.turn_off(&old);
        out.done = 0;
        // What it was before is kept once, in case the new one is a mistake.
        let before = self.icons_folder().join("before").join(id.to_string());
        fs::create_dir_all(&before).map_err(|e| format!("{e}."))?;
        for file in set.made.iter().filter(|f| f.is_file()) {
            let kept = before.join(file.file_name().unwrap_or_default());
            fs::rename(file, kept).map_err(|_| {
                format!("{} is in use. Close the apps that show it, and make the font again.", file.display())
            })?;
        }
        let mut made = Vec::new();
        for (path, data) in &fonts {
            saved_file::write(path, data).map_err(|e| format!("The font couldn’t be saved: {e}."))?;
            made.push(path.clone());
        }
        saved_file::write(&to.join(format!("{family}.css")), css(&set, &made).as_bytes())
            .map_err(|e| format!("The style sheet couldn’t be saved: {e}."))?;
        if let Some(set) = self.icon_set(id) {
            set.made = made.clone();
            set.when = crate::now();
            set.is_changed = false;
        }
        let seen = self.look_at_home(home)?;
        out.failed.extend(seen.failed);
        if was_on {
            let new: Vec<String> = made
                .iter()
                .filter_map(|m| self.all().find(|f| f.path == *m))
                .map(|f| f.hash.clone())
                .collect();
            let on = self.turn_on(&new);
            out.failed.extend(on.failed);
        }
        out.done = made.len();
        Ok(out)
    }
}

/// Reads an icon and keeps its SVG.
fn drawing(path: &Path, folder: &Path) -> Result<Drawing, String> {
    // The largest icons are a few hundred kilobytes. Bigger is a poster, or a trick.
    if fs::metadata(path).is_ok_and(|m| m.len() > 8 << 20) {
        return Err("It is too big for an icon.".into());
    }
    let svg = fs::read(path).map_err(|_| "It can’t be opened now.")?;
    let shape = std::panic::catch_unwind(|| icon_font::shape(&svg, 1.0))
        .unwrap_or_else(|_| Err("This SVG can’t be read.".into()))?;
    let hash = crate::hash(&svg);
    let kept = folder.join(format!("{hash}.svg"));
    if !kept.is_file() {
        saved_file::write(&kept, &svg).map_err(|e| format!("It couldn’t be kept: {e}."))?;
    }
    let left_out = shape.left_out.iter().map(|s| s.to_string()).collect();
    Ok(Drawing { svg: hash, is_lines: shape.is_lines, left_out })
}

fn css(set: &IconSet, made: &[PathBuf]) -> String {
    let class = plain(&set.name);
    let family = set.name.replace(['"', '\\', '\n'], "");
    let mut out = String::new();
    for ((style, _), file) in set.styles().iter().zip(made) {
        let file = file.file_name().unwrap_or_default().to_string_lossy().replace(' ', "%20");
        // A style that isn't a weight is a family of its own to a browser.
        let is_weight = style_of(style).is_some() && !matches!(style.as_str(), "Fill" | "Duotone");
        let own = if is_weight { family.clone() } else { format!("{family} {style}") };
        out += &format!(
            "@font-face {{\n  font-family: \"{own}\";\n  font-weight: {};\n  src: url(\"{file}\") format(\"truetype\");\n}}\n",
            icon_font::weight(style)
        );
    }
    out += &format!(
        ".{class} {{\n  font-family: \"{family}\";\n  font-style: normal;\n  line-height: 1;\n  display: inline-block;\n}}\n"
    );
    for (style, _) in set.styles().iter().filter(|(s, _)| matches!(s.as_str(), "Fill" | "Duotone")) {
        out += &format!(".{class}.{} {{ font-family: \"{family} {style}\"; }}\n", style.to_lowercase());
    }
    for icon in &set.icons {
        out += &format!(".{class}-{}::before {{ content: \"\\{:x}\"; }}\n", icon.name, icon.code);
    }
    out
}
