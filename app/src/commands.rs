//! What the window can ask for. It names fonts by their fingerprints and folders by their
//! numbers, so it can't point at any other file.

use std::collections::BTreeSet;

use engraving_kit::face::{self, Facts};
use engraving_kit::library::{Collection, Folder, Outcome, Settings};
use engraving_kit::sort::Kind;
use engraving_kit::take::{self, Shown, Taken};
use engraving_kit::view::{self, Family};
use serde::{Deserialize, Serialize};
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::drop::{self, Joined};
use crate::state::{self, Status, change, library, shared};
use crate::{making, updates, watch};

pub type Answer<T> = Result<T, String>;

#[derive(Serialize)]
pub struct Everything {
    folders: Vec<Folder>,
    families: Vec<Family>,
    starred: BTreeSet<String>,
    collections: Vec<Collection>,
    taken: Vec<Taken>,
    icon_sets: Vec<making::Shown>,
    settings: Settings,
    version: &'static str,
    system: &'static str,
}

#[tauri::command(async)]
pub fn everything(app: AppHandle) -> Everything {
    let library = library(&app);
    let choices = &library.choices;
    Everything {
        folders: choices.folders.clone(),
        families: view::families(&library),
        starred: choices.starred.clone(),
        collections: choices.collections.clone(),
        taken: choices.taken.clone(),
        icon_sets: making::shown(&choices.icon_sets),
        settings: choices.settings.clone(),
        version: env!("CARGO_PKG_VERSION"),
        system: std::env::consts::OS,
    }
}

#[tauri::command(async)]
pub fn status(app: AppHandle) -> Status {
    state::status(&app)
}

#[tauri::command(async)]
pub fn add_folder(app: AppHandle) -> Answer<Option<u32>> {
    let window = app.get_webview_window("main").ok_or("The window is gone.")?;
    let Some(paths) = app.dialog().file().set_parent(&window).blocking_pick_folders() else {
        return Ok(None);
    };
    let mut last = None;
    for path in paths {
        let path = path.into_path().map_err(|_| "This folder can’t be used.")?;
        let id = change(&app, |l| l.add_folder(path))?;
        watch::read(&app, id);
        last = Some(id);
    }
    Ok(last)
}

#[tauri::command(async)]
pub fn add_files(app: AppHandle, collection: Option<u32>) -> Answer<Option<Joined>> {
    let window = app.get_webview_window("main").ok_or("The window is gone.")?;
    let dialog = app.dialog().file().set_parent(&window);
    let kinds = ["ttf", "otf", "ttc", "otc", "woff", "woff2"];
    let Some(paths) = dialog.add_filter("Fonts", &kinds).blocking_pick_files() else { return Ok(None) };
    let paths = paths.into_iter().filter_map(|p| p.into_path().ok()).collect();
    drop::join(&app, paths, collection).map(Some)
}

#[tauri::command(async)]
pub fn forget_folder(app: AppHandle, id: u32) -> Outcome {
    let out = change(&app, |l| l.forget_folder(id));
    let _ = library(&app).save_index();
    out
}

#[tauri::command(async)]
pub fn set_auto(app: AppHandle, id: u32, on: bool) -> Outcome {
    change(&app, |l| l.set_auto(id, on))
}

#[tauri::command(async)]
pub fn read_again(app: AppHandle, id: u32) {
    watch::read(&app, id);
}

#[tauri::command(async)]
pub fn turn(app: AppHandle, fonts: Vec<String>, on: bool) -> Outcome {
    change(&app, |l| if on { l.turn_on(&fonts) } else { l.turn_off(&fonts) })
}

fn put(set: &mut BTreeSet<String>, fonts: Vec<String>, is_in: bool) {
    for font in fonts {
        if is_in {
            set.insert(font);
        } else {
            set.remove(&font);
        }
    }
}

#[tauri::command(async)]
pub fn star(app: AppHandle, fonts: Vec<String>, on: bool) {
    change(&app, |l| put(&mut l.choices.starred, fonts, on));
}

#[tauri::command(async)]
pub fn new_collection(app: AppHandle, name: String, fonts: Vec<String>) -> u32 {
    change(&app, |l| {
        let id = l.new_id();
        l.choices.collections.push(Collection { id, name, fonts: fonts.into_iter().collect() });
        id
    })
}

fn collection(app: &AppHandle, id: u32, act: impl FnOnce(&mut Collection)) {
    change(app, |l| {
        if let Some(c) = l.choices.collections.iter_mut().find(|c| c.id == id) {
            act(c);
        }
    });
}

#[tauri::command(async)]
pub fn rename_collection(app: AppHandle, id: u32, name: String) {
    collection(&app, id, |c| c.name = name);
}

#[tauri::command(async)]
pub fn forget_collection(app: AppHandle, id: u32) {
    change(&app, |l| l.choices.collections.retain(|c| c.id != id));
}

#[tauri::command(async)]
pub fn put_in(app: AppHandle, id: u32, fonts: Vec<String>, on: bool) {
    collection(&app, id, |c| put(&mut c.fonts, fonts, on));
}

/// Without kinds the family goes back to where its shapes put it.
#[tauri::command(async)]
pub fn set_kinds(app: AppHandle, family: String, kinds: Option<Vec<Kind>>) {
    let family = family.to_lowercase();
    change(&app, |l| match kinds {
        Some(kinds) => drop(l.choices.kinds.insert(family, kinds)),
        None => drop(l.choices.kinds.remove(&family)),
    });
}

#[derive(Serialize)]
pub struct About {
    #[serde(flatten)]
    facts: Facts,
    axes: Vec<face::Axis>,
    paths: Vec<String>,
    size: u64,
    glyphs: u32,
}

#[tauri::command(async)]
pub fn facts(app: AppHandle, hash: String, index: usize) -> Answer<About> {
    let (data, mut about) = {
        let library = library(&app);
        let places = library.places(&hash);
        let file = places.first().ok_or("This font isn’t in the library any more.")?;
        let face = file.faces.get(index);
        let about = About {
            facts: Facts::default(),
            axes: face.map(|f| f.axes.clone()).unwrap_or_default(),
            paths: places.iter().map(|f| f.path.display().to_string()).collect(),
            size: file.size,
            glyphs: face.map_or(0, |f| f.glyphs),
        };
        (library.bytes(&hash), about)
    };
    // Away without a copy, what is known is still worth showing.
    if let Some(data) = data.and_then(face::unpacked)
        && let Some(font) = face::fonts(&data).get(index)
    {
        about.facts = face::facts(font);
    }
    Ok(about)
}

#[tauri::command(async)]
pub fn reveal(app: AppHandle, hash: String) -> Answer<()> {
    let path = library(&app).places(&hash).first().map(|f| f.path.clone());
    let path = path.ok_or("This font isn’t in the library any more.")?;
    app.opener().reveal_item_in_dir(path).map_err(|_| "Its folder can’t be opened now.".into())
}

#[tauri::command(async)]
pub fn open_copies(app: AppHandle) -> Answer<()> {
    let folder = library(&app).copies_folder();
    std::fs::create_dir_all(&folder).map_err(|e| format!("{e}."))?;
    app.opener().open_path(folder.to_string_lossy(), None::<&str>).map_err(|e| format!("{e}."))
}

/// Only the address of a licence, as the font itself gives it.
#[tauri::command(async)]
pub fn open_link(app: AppHandle, hash: String, index: usize) -> Answer<()> {
    let url = facts(app.clone(), hash, index)?.facts.licence_url;
    app.opener().open_url(url, None::<&str>).map_err(|_| "The address can’t be opened.".into())
}

#[derive(Serialize)]
pub struct InstalledFonts {
    fonts: Vec<Shown>,
    /// How many came with the system. They stay.
    systems: usize,
    home: String,
}

#[tauri::command(async)]
pub fn installed(app: AppHandle) -> InstalledFonts {
    let (desk, ours) = {
        let library = library(&app);
        (library.desk.clone(), library.choices.on.values().map(|o| o.file.clone()).collect())
    };
    let (read, systems) = take::read(take::installed(&desk, &ours));
    let fonts = take::shown(&library(&app), &read);
    *shared(&app).installed.lock().unwrap() = read;
    InstalledFonts { fonts, systems, home: shared(&app).home.display().to_string() }
}

#[tauri::command(async)]
pub fn take(app: AppHandle, entries: Vec<String>, keep_on: bool) -> Outcome {
    let shared = shared(&app);
    let wanted: BTreeSet<String> = entries.into_iter().collect();
    let fonts = {
        let installed = shared.installed.lock().unwrap();
        installed.iter().filter(|(font, _)| wanted.contains(&font.entry)).cloned().collect()
    };
    let jobs = shared.data.join("administrator.json");
    let out = change(&app, |l| l.take(fonts, &shared.home, keep_on, &jobs));
    let _ = library(&app).save_index();
    out
}

#[tauri::command(async)]
pub fn put_back(app: AppHandle, hash: String, entry: String) -> Answer<()> {
    let jobs = shared(&app).data.join("administrator.json");
    let out = change(&app, |l| l.put_back(&hash, &entry, &jobs));
    let ids: Vec<u32> = library(&app).choices.folders.iter().filter(|f| !f.can_leave).map(|f| f.id).collect();
    ids.into_iter().for_each(|id| watch::read(&app, id));
    out
}

#[derive(Deserialize)]
pub struct Patch {
    theme: Option<String>,
    sample: Option<String>,
    size: Option<u32>,
    updates: Option<bool>,
    google: Option<bool>,
}

#[tauri::command(async)]
pub fn set(app: AppHandle, patch: Patch) -> Answer<()> {
    // Nothing that is shown elsewhere changes, so the window isn't sent everything again.
    let mut library = library(&app);
    let settings = &mut library.choices.settings;
    settings.theme = patch.theme.unwrap_or(std::mem::take(&mut settings.theme));
    settings.sample = patch.sample.unwrap_or(std::mem::take(&mut settings.sample));
    settings.size = patch.size.unwrap_or(settings.size).clamp(12, 160);
    settings.google = patch.google.unwrap_or(settings.google);
    settings.updates = patch.updates.unwrap_or(settings.updates);
    library.save().map_err(|e| format!("Your settings couldn’t be saved: {e}."))
}

#[tauri::command(async)]
pub fn check_updates(app: AppHandle) {
    updates::check(&app);
}

#[tauri::command(async)]
pub fn update_now(app: AppHandle) {
    let is_ready = state::status(&app).update.is_ready;
    if is_ready || updates::download(&app) {
        updates::open_again();
        app.exit(0);
    }
}

/// Undoes what an address does to signs that aren't plain letters.
fn unescaped(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        let hex = |b: Option<u8>| b.and_then(|b| (b as char).to_digit(16));
        out.push(match b {
            b'%' => match (hex(bytes.next()), hex(bytes.next())) {
                (Some(a), Some(b)) => (a * 16 + b) as u8,
                _ => b'?',
            },
            b => b,
        });
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Fonts and drawings for the page: `/<fingerprint>/<number>`, `/drawing/<fingerprint>`,
/// `/icon/<fingerprint>/<percent>` and `/google/<family>/<style>/<text>`.
pub fn serve(app: &AppHandle, path: &str) -> Response<Vec<u8>> {
    let mut parts = path.trim_matches('/').split('/');
    let is_plain = |h: &str| h.bytes().all(|b| b.is_ascii_hexdigit());
    let found = match (parts.next(), parts.next()) {
        (Some("google"), Some(name)) => {
            let style = parts.next().unwrap_or("400");
            let text = unescaped(parts.next().unwrap_or("Ag"));
            making::google_look(app, &unescaped(name), style, &text).map(|d| (d, "application/octet-stream"))
        }
        (Some("icon"), Some(hash)) if is_plain(hash) => {
            let percent = parts.next().and_then(|p| p.parse().ok()).unwrap_or(100.0);
            making::icon_look(app, hash, percent).map(|d| (d, "image/svg+xml"))
        }
        (Some("drawing"), Some(hash)) if is_plain(hash) => {
            let folder = library(app).drawings_folder();
            std::fs::read(folder.join(format!("{hash}.svg"))).ok().map(|d| (d, "image/svg+xml"))
        }
        (Some(hash), Some(index)) => {
            let data = library(app).bytes(hash);
            let index = index.parse().unwrap_or(0);
            data.and_then(|d| face::alone(&d, index)).map(|d| (d, "application/octet-stream"))
        }
        _ => None,
    };
    let (status, (data, kind)) = match found {
        Some(found) => (StatusCode::OK, found),
        None => (StatusCode::NOT_FOUND, (Vec::new(), "text/plain")),
    };
    // The page has another address than the fonts, and browsers ask for permission for fonts.
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, kind)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .body(data)
        .unwrap()
}
