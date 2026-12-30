//! Google Fonts: the list, how each one looks, and getting one. Goes online, and only when the
//! window asks for it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::icons::safe;
use crate::saved_file;
use crate::sort::Kind;

const LIST: &str = "https://fonts.google.com/metadata/fonts";
const FILES: &str = "https://fonts.google.com/download/list?family=";
const STYLES: &str = "https://fonts.googleapis.com/css2?family=";
/// Where the fonts themselves are. An address anywhere else is not taken.
const FONTS: &str = "https://fonts.gstatic.com/";
/// The list changes a few times a week.
const FRESH: f64 = 3.0 * 24.0 * 3600.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Family {
    pub name: String,
    pub kinds: Vec<Kind>,
    /// "400", "700i" and so on, as Google writes them.
    pub styles: Vec<String>,
    pub axes: Vec<String>,
    pub designers: Vec<String>,
    /// 1 is the most used.
    pub popularity: u32,
    pub added: String,
}

fn ask(url: &str, most: u64) -> Result<Vec<u8>, String> {
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        // Browsers are sent packed fonts. For a name it doesn't know, Google sends plain ones.
        .user_agent("Engraving")
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .new_agent();
    let answer = agent.get(url).call().map_err(|_| "Google Fonts can’t be reached. Check the connection.")?;
    if answer.status() != 200 {
        return Err(format!("Google Fonts answered with an error ({}). Try again later.", answer.status()));
    }
    let mut data = Vec::new();
    answer
        .into_body()
        .into_reader()
        .take(most + 1)
        .read_to_end(&mut data)
        .map_err(|_| "The connection was lost.")?;
    if data.len() as u64 > most {
        return Err("What Google Fonts sent is too big.".into());
    }
    Ok(data)
}

/// Google puts a few signs before its JSON, against other sites reading it.
fn json(data: &[u8]) -> Option<Value> {
    let start = data.iter().position(|b| *b == b'{')?;
    serde_json::from_slice(&data[start..]).ok()
}

/// Every family there is, from this computer when it was asked for lately.
pub fn list(cache: &Path) -> Result<Vec<Family>, String> {
    let (kept, _) = saved_file::load::<(f64, Vec<Family>)>(cache);
    if let Some((when, families)) = &kept
        && crate::now() - when < FRESH
    {
        return Ok(families.clone());
    }
    let fresh =
        ask(LIST, 40 << 20).and_then(|d| families(&d).ok_or("Google Fonts’ list can’t be read.".into()));
    match (fresh, kept) {
        (Ok(families), _) => {
            let _ = saved_file::save(&(crate::now(), &families), cache);
            Ok(families)
        }
        // An old list is better than none.
        (Err(_), Some((_, families))) => Ok(families),
        (Err(why), None) => Err(why),
    }
}

pub fn families(answer: &[u8]) -> Option<Vec<Family>> {
    let answer = json(answer)?;
    let list = answer.get("familyMetadataList")?.as_array()?;
    let words = |v: &Value, key: &str| -> Vec<String> {
        let all = v.get(key).and_then(Value::as_array).into_iter().flatten();
        all.filter_map(|w| w.as_str().map(str::to_string)).collect()
    };
    let mut out: Vec<Family> = list
        .iter()
        .filter(|f| f.get("isOpenSource").and_then(Value::as_bool).unwrap_or(true))
        .filter_map(|f| {
            let name = f.get("family")?.as_str()?.to_string();
            let mut said = words(f, "classifications");
            said.push(f.get("category")?.as_str()?.to_string());
            said.extend(f.get("stroke").and_then(Value::as_str).map(str::to_string));
            let mut styles: Vec<String> = f.get("fonts")?.as_object()?.keys().cloned().collect();
            styles.sort_by_key(|s| (s.ends_with('i'), s.trim_end_matches('i').parse::<u32>().unwrap_or(400)));
            let axes = f.get("axes").and_then(Value::as_array).into_iter().flatten();
            Some(Family {
                kinds: kinds(&name, &said),
                styles,
                axes: axes.filter_map(|a| a.get("tag")?.as_str().map(str::to_string)).collect(),
                designers: words(f, "designers"),
                popularity: f.get("popularity").and_then(Value::as_u64).unwrap_or(9999) as u32,
                added: f.get("dateAdded").and_then(Value::as_str).unwrap_or_default().into(),
                name,
            })
        })
        .collect();
    out.sort_by_key(|f| f.popularity);
    (!out.is_empty()).then_some(out)
}

/// Google's own words for them. Once here, a font is measured like any other.
fn kinds(name: &str, said: &[String]) -> Vec<Kind> {
    let mut out: Vec<Kind> = said
        .iter()
        .filter_map(|w| {
            Some(match w.as_str() {
                "Sans Serif" => Kind::Sans,
                "Serif" => Kind::Serif,
                "Slab Serif" => Kind::Slab,
                "Display" => Kind::Display,
                "Handwriting" => Kind::Script,
                "Monospace" => Kind::Mono,
                "Symbols" => Kind::Symbols,
                _ => return None,
            })
        })
        .collect();
    let has = |w: &str| name.split(' ').any(|n| n == w);
    for (word, kind) in [
        ("Condensed", Kind::Condensed),
        ("Rounded", Kind::Rounded),
        ("Stencil", Kind::Stencil),
        ("Pixel", Kind::Pixel),
        ("Outline", Kind::Outline),
        ("Fraktur", Kind::Blackletter),
        ("Blackletter", Kind::Blackletter),
    ] {
        if has(word) {
            out.push(kind);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn written(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// A font with only the letters of `text`, to show it: a few kilobytes.
pub fn look(family: &str, style: &str, text: &str) -> Result<Vec<u8>, String> {
    let is_italic = style.ends_with('i');
    let weight: u32 = style.trim_end_matches('i').parse().unwrap_or(400);
    let axis = if is_italic { format!("ital,wght@1,{weight}") } else { format!("wght@{weight}") };
    let sheet = ask(&format!("{STYLES}{}:{axis}&text={}", written(family), written(text)), 1 << 20)?;
    let url = address(&String::from_utf8_lossy(&sheet)).ok_or("This font has no preview.")?;
    ask(&url, 20 << 20)
}

/// The address of the font in a style sheet of Google's.
pub fn address(sheet: &str) -> Option<String> {
    let url = sheet.split_once("url(")?.1.split_once(')')?.0.trim_matches(['"', '\'']);
    url.starts_with(FONTS).then(|| url.to_string())
}

/// What a family is made of, and which files to get.
#[derive(Debug, Default, PartialEq)]
pub struct Parts {
    /// Addresses, by file name.
    pub fonts: Vec<(String, String)>,
    pub texts: Vec<(String, String)>,
}

/// Many families come twice: as one variable font, and as a file for each style. `each` asks for
/// the second. Both at once would be the same family twice in every menu.
pub fn parts(answer: &[u8], each: bool) -> Option<Parts> {
    let answer = json(answer)?;
    let manifest = answer.get("manifest")?;
    let of = |key: &str, value: &str| -> Vec<(String, String)> {
        let all = manifest.get(key).and_then(Value::as_array).into_iter().flatten();
        all.filter_map(|f| Some((f.get("filename")?.as_str()?.into(), f.get(value)?.as_str()?.into())))
            .collect()
    };
    let is_font = |name: &str| crate::folder::is_font(Path::new(name));
    let all: Vec<(String, String)> = of("fileRefs", "url")
        .into_iter()
        .filter(|(name, url)| is_font(name) && url.starts_with(FONTS))
        .collect();
    let (each_style, variable): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|(name, _)| name.starts_with("static/"));
    let is_each = variable.is_empty() || each && !each_style.is_empty();
    // Only the last part of a name: it must not lead out of its folder.
    let last =
        |(name, rest): (String, String)| (safe(name.rsplit(['/', '\\']).next().unwrap_or("font")), rest);
    let fonts: Vec<_> = if is_each { each_style } else { variable }.into_iter().map(last).collect();
    let texts = of("files", "contents").into_iter().filter(|(n, _)| n.ends_with(".txt")).map(last).collect();
    (!fonts.is_empty()).then_some(Parts { fonts, texts })
}

/// Gets a family into a folder of its own, with its licence. Nothing is written until all of it
/// is here.
pub fn get(family: &str, each: bool, to: &Path, tell: impl Fn(usize, usize)) -> Result<Vec<PathBuf>, String> {
    let answer = ask(&format!("{FILES}{}", written(family)), 20 << 20)?;
    let parts = parts(&answer, each).ok_or("Google Fonts has no files for this font.")?;
    let mut fonts = Vec::new();
    for (n, (name, url)) in parts.fonts.iter().enumerate() {
        tell(n, parts.fonts.len());
        let data = ask(url, 200 << 20)?;
        if crate::face::fonts(&data).is_empty() {
            return Err(format!("{name} arrived damaged. Try again."));
        }
        fonts.push((name, data));
    }
    let folder = to.join(safe(family));
    let failed = |e: std::io::Error| format!("The font couldn’t be saved: {e}.");
    for (name, text) in &parts.texts {
        saved_file::write(&folder.join(name), text.as_bytes()).map_err(failed)?;
    }
    let mut out = Vec::new();
    for (name, data) in fonts {
        let path = folder.join(name);
        saved_file::write(&path, &data).map_err(failed)?;
        out.push(path);
    }
    Ok(out)
}
