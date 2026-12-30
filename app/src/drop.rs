//! What is dropped on the window. The page only hears what kind of things they are, and says
//! where they should go: the paths themselves stay on this side.

use std::path::{Path, PathBuf};

use engraving_kit::folder;
use engraving_kit::icons::{self, safe};
use engraving_kit::library::{Failure, Outcome};
use serde::Serialize;
use tauri::{AppHandle, DragDropEvent, Emitter};

use crate::commands::Answer;
use crate::state::{self, change, library, shared};
use crate::watch;

#[derive(Clone, Default, Serialize)]
pub struct Dropped {
    folders: usize,
    /// Folders with fonts in them, and font files.
    fonts: usize,
    /// Folders with icons in them, and SVG files.
    icons: usize,
    /// A name for a font made of the icons.
    name: String,
}

pub fn happened(app: &AppHandle, event: &DragDropEvent) {
    match event {
        DragDropEvent::Enter { .. } => drop(app.emit("dragging", true)),
        DragDropEvent::Leave => drop(app.emit("dragging", false)),
        DragDropEvent::Drop { paths, .. } => {
            let _ = app.emit("dragging", false);
            let (app, paths) = (app.clone(), paths.clone());
            // Looking into a folder takes a while when it is on a server.
            tauri::async_runtime::spawn_blocking(move || {
                let what = look(&paths);
                *shared(&app).dropped.lock().unwrap() = paths;
                let _ = app.emit("dropped", what);
            });
        }
        _ => {}
    }
}

fn is_svg(path: &Path) -> bool {
    folder::extension(path) == "svg"
}

/// Whether a folder has fonts, and whether it has icons.
fn holds(path: &Path) -> (bool, bool) {
    let (mut fonts, mut svgs) = (false, false);
    // The first few thousand files say what a folder is for.
    let files = walkdir::WalkDir::new(path).into_iter().filter_map(Result::ok).take(5000);
    for file in files.filter(|e| e.file_type().is_file()) {
        fonts |= folder::is_font(file.path());
        svgs |= is_svg(file.path());
        if fonts && svgs {
            break;
        }
    }
    (fonts, svgs)
}

fn look(paths: &[PathBuf]) -> Dropped {
    let mut out = Dropped::default();
    for path in paths {
        if path.is_dir() {
            out.folders += 1;
            let (fonts, svgs) = holds(path);
            out.fonts += usize::from(fonts);
            out.icons += usize::from(svgs);
        } else {
            out.fonts += usize::from(folder::is_font(path));
            out.icons += usize::from(is_svg(path));
        }
    }
    let first = paths.iter().find(|p| p.is_dir());
    let name = first.and_then(|p| p.file_name()).map(|n| safe(&n.to_string_lossy()));
    out.name = name
        .filter(|n| !["svg", "icons", "svgs"].contains(&n.to_lowercase().as_str()))
        .unwrap_or("My icons".into());
    out
}

#[derive(Default, Serialize)]
pub struct Joined {
    folder: Option<u32>,
    fonts: Vec<String>,
    #[serde(flatten)]
    outcome: Outcome,
}

/// Folders join the library, and single fonts are copied into it.
pub fn join(app: &AppHandle, paths: Vec<PathBuf>, collection: Option<u32>) -> Answer<Joined> {
    let (folders, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
    let mut out = Joined::default();
    let mut icons = Vec::new();
    for path in folders {
        if holds(&path) == (false, true) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            icons.push(Failure {
                name,
                why: "It holds icons and no fonts. Drop it on its own to make a font of it.".into(),
            });
            continue;
        }
        let id = change(app, |l| l.add_folder(path))?;
        watch::read(app, id);
        out.folder = Some(id);
    }
    let files: Vec<PathBuf> = files.into_iter().filter(|p| folder::is_font(p)).collect();
    if !files.is_empty() {
        let home = shared(app).home.clone();
        (out.fonts, out.outcome) = change(app, |l| {
            let joined = l.join(&files, &home);
            if let Some(c) = l.choices.collections.iter_mut().find(|c| Some(c.id) == collection) {
                c.fonts.extend(joined.0.iter().cloned());
            }
            joined
        });
        let _ = library(app).save_index();
    }
    out.outcome.failed.extend(icons);
    Ok(out)
}

fn taken(app: &AppHandle) -> Vec<PathBuf> {
    std::mem::take(&mut *shared(app).dropped.lock().unwrap())
}

#[tauri::command(async)]
pub fn dropped_fonts(app: AppHandle, collection: Option<u32>) -> Answer<Joined> {
    join(&app, taken(&app), collection)
}

/// Drops something without a mouse. Only in a trial: otherwise the page must not name files.
#[tauri::command(async)]
pub fn try_drop(app: AppHandle, paths: Vec<PathBuf>) -> Answer<()> {
    if std::env::var_os("ENGRAVING_TRIAL").is_none() {
        return Err("Only in a trial.".into());
    }
    happened(&app, &DragDropEvent::Drop { paths, position: Default::default() });
    Ok(())
}

#[derive(Serialize)]
pub struct IconsAdded {
    set: u32,
    #[serde(flatten)]
    outcome: Outcome,
}

pub fn add_icons(app: &AppHandle, paths: &[PathBuf], set: Option<u32>, name: &str) -> IconsAdded {
    state::tell(app, |s| s.is_working = true);
    let found = icons::gather(paths);
    let (set, outcome) = change(app, |l| l.add_icons(set, name, found));
    state::tell(app, |s| s.is_working = false);
    IconsAdded { set, outcome }
}

#[tauri::command(async)]
pub fn dropped_icons(app: AppHandle, set: Option<u32>, name: String) -> IconsAdded {
    add_icons(&app, &taken(&app), set, &name)
}
