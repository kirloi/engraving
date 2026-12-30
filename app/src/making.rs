//! Fonts that come from somewhere else than a folder: Google's, and those made of icons.

use std::path::PathBuf;

use engraving_kit::google;
use engraving_kit::icons::{IconSet, plain, safe};
use engraving_kit::library::Outcome;
use engraving_kit::{icon_font, saved_file};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::commands::Answer;
use crate::drop::{IconsAdded, add_icons};
use crate::state::{self, change, library, shared};

#[tauri::command(async)]
pub fn google_list(app: AppHandle) -> Answer<Vec<google::Family>> {
    google::list(&shared(&app).data.join("google").join("list.json"))
}

/// Gets a family and turns it on.
#[tauri::command(async)]
pub fn google_get(app: AppHandle, name: String, each: bool) -> Answer<Outcome> {
    let home = shared(&app).home.clone();
    let got = google::get(&name, each, &home.join("Google Fonts"), |done, total| {
        state::tell(&app, |s| {
            s.getting.retain(|g| g.name != name);
            s.getting.push(state::Getting { name: name.clone(), done, total });
        });
    });
    state::tell(&app, |s| s.getting.retain(|g| g.name != name));
    let files = got?;
    let out = change(&app, |l| {
        let mut out = l.look_at_home(&home)?;
        let new: Vec<String> = l.all().filter(|f| files.contains(&f.path)).map(|f| f.hash.clone()).collect();
        let on = l.turn_on(&new);
        out.done = files.len();
        out.failed.extend(on.failed);
        Ok(out)
    });
    let _ = library(&app).save_index();
    out
}

/// The few letters of a font that is shown. The usual ones are kept, so that scrolling through
/// the list again asks Google nothing.
pub fn google_look(app: &AppHandle, name: &str, style: &str, text: &str) -> Option<Vec<u8>> {
    let is_usual = text.chars().count() <= 3 || text == "Hamburgefonstiv 0123";
    let file = engraving_kit::hash(format!("{name}\n{style}\n{text}").as_bytes());
    let file = shared(app).data.join("google").join("looks").join(format!("{file}.ttf"));
    if is_usual && let Ok(data) = std::fs::read(&file) {
        return Some(data);
    }
    let data = google::look(name, style, text).ok()?;
    if is_usual {
        let _ = saved_file::write(&file, &data);
    }
    Some(data)
}

/// An icon as it will be in the font, with its lines thicker or thinner by so many percent.
pub fn icon_look(app: &AppHandle, hash: &str, percent: f32) -> Option<Vec<u8>> {
    let svg = library(app).icon_svg(hash)?;
    let shape = icon_font::shape(&svg, (percent / 100.0).clamp(0.1, 5.0)).ok()?;
    Some(icon_font::drawing(&shape).into_bytes())
}

/// A set as the page shows it.
#[derive(Serialize)]
pub struct Shown {
    #[serde(flatten)]
    set: IconSet,
    styles: Vec<(String, f32)>,
    can_have_weights: bool,
}

pub fn shown(sets: &[IconSet]) -> Vec<Shown> {
    let show =
        |s: &IconSet| Shown { styles: s.styles(), can_have_weights: s.can_have_weights(), set: s.clone() };
    sets.iter().map(show).collect()
}

fn set(app: &AppHandle, id: u32, act: impl FnOnce(&mut IconSet)) {
    change(app, |l| {
        if let Some(set) = l.icon_set(id) {
            act(set);
            set.is_changed = true;
        }
    });
}

#[tauri::command(async)]
pub fn icons_choose(app: AppHandle, id: Option<u32>, folder: bool) -> Answer<Option<IconsAdded>> {
    let window = app.get_webview_window("main").ok_or("The window is gone.")?;
    let dialog = app.dialog().file().set_parent(&window);
    let paths = if folder {
        dialog.blocking_pick_folders()
    } else {
        dialog.add_filter("SVG", &["svg"]).blocking_pick_files()
    };
    let Some(paths) = paths else { return Ok(None) };
    let paths: Vec<PathBuf> = paths.into_iter().filter_map(|p| p.into_path().ok()).collect();
    Ok(Some(add_icons(&app, &paths, id, "My icons")))
}

#[tauri::command(async)]
pub fn icons_rename(app: AppHandle, id: u32, name: String) {
    set(&app, id, |s| s.name = safe(&name));
}

#[tauri::command(async)]
pub fn icons_weights(app: AppHandle, id: u32, on: bool) {
    set(&app, id, |s| s.weights = on);
}

#[tauri::command(async)]
pub fn icon_rename(app: AppHandle, id: u32, code: u32, name: String) -> Answer<()> {
    let name = plain(&name);
    let is_free =
        library(&app).icon_set(id).is_some_and(|s| !s.icons.iter().any(|i| i.name == name && i.code != code));
    if !is_free {
        return Err(format!("Another icon is already called {name}. Give this one a different name."));
    }
    set(&app, id, |s| s.icons.iter_mut().filter(|i| i.code == code).for_each(|i| i.name = name.clone()));
    Ok(())
}

#[tauri::command(async)]
pub fn icon_remove(app: AppHandle, id: u32, codes: Vec<u32>) {
    set(&app, id, |s| s.icons.retain(|i| !codes.contains(&i.code)));
}

/// The set goes. A font that was made of it stays in the library.
#[tauri::command(async)]
pub fn icons_forget(app: AppHandle, id: u32) {
    change(&app, |l| l.choices.icon_sets.retain(|s| s.id != id));
}

#[tauri::command(async)]
pub fn icons_make(app: AppHandle, id: u32) -> Answer<Outcome> {
    let home = shared(&app).home.clone();
    state::tell(&app, |s| s.is_working = true);
    let out = change(&app, |l| l.make_icons(id, &home));
    state::tell(&app, |s| s.is_working = false);
    let _ = library(&app).save_index();
    out
}

#[tauri::command(async)]
pub fn icons_reveal(app: AppHandle, id: u32) -> Answer<()> {
    let path = library(&app).icon_set(id).and_then(|s| s.made.first().cloned());
    let path = path.ok_or("Make the font first.")?;
    app.opener().reveal_item_in_dir(path).map_err(|_| "Its folder can’t be opened now.".into())
}
