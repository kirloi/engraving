//! What the window and the threads share.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use engraving_kit::folder::FontFile;
use engraving_kit::library::Library;
use engraving_kit::system::{Desk, Installed};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

pub struct Shared {
    library: Mutex<Library>,
    status: Mutex<Status>,
    /// Folders that are being read now, so that none is read twice at once.
    pub busy: Mutex<BTreeSet<u32>>,
    /// The installed fonts as last looked at. What the window asks to take is looked up here.
    pub installed: Mutex<Vec<(Installed, FontFile)>>,
    /// Where files go that leave the system's own folders.
    pub home: PathBuf,
    pub data: PathBuf,
    /// What was dropped last, until the window says where it goes.
    pub dropped: Mutex<Vec<PathBuf>>,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    /// How many of how many fonts are read, for each folder that is being read.
    pub reading: Vec<Reading>,
    pub update: Update,
    /// Families that are coming from Google.
    pub getting: Vec<Getting>,
    /// Icons are being read, or a font is being made of them.
    pub is_working: bool,
    /// Something to say that nobody asked for.
    pub notice: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Reading {
    pub folder: u32,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Serialize)]
pub struct Getting {
    pub name: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Default, Serialize)]
pub struct Update {
    pub is_checking: bool,
    pub available: Option<String>,
    pub can_install: bool,
    pub is_ready: bool,
    pub answer: Option<String>,
}

impl Shared {
    pub fn open(app: &AppHandle) -> tauri::Result<Shared> {
        // Trying it out must never touch the real fonts: a folder of its own and a list of its own.
        let (data, home, desk) = match std::env::var_os("ENGRAVING_TRIAL").map(PathBuf::from) {
            Some(trial) => {
                let list = if cfg!(windows) {
                    r"Software\Engraving tests\trial".to_string()
                } else {
                    trial.join("list").to_string_lossy().into_owned()
                };
                (trial.join("data"), trial.join("Engraving fonts"), Desk::trial(&list))
            }
            None => {
                let paths = app.path();
                let documents = paths.document_dir().or_else(|_| paths.home_dir())?;
                (paths.app_data_dir()?, documents.join("Engraving fonts"), Desk::default())
            }
        };
        let mut library = Library::open(data.clone(), desk);
        let mut status = Status::default();
        if let Some(aside) = &library.set_aside {
            status.notice = Some(format!(
                "Your folders and collections couldn’t be read, so Engraving starts empty. The old file is kept as {}.",
                aside.display()
            ));
        }
        library.clear_leftovers();
        Ok(Shared {
            library: Mutex::new(library),
            status: Mutex::new(status),
            busy: Mutex::default(),
            installed: Mutex::default(),
            home,
            data,
            dropped: Mutex::default(),
        })
    }
}

pub fn shared(app: &AppHandle) -> &Shared {
    app.state::<Shared>().inner()
}

pub fn library(app: &AppHandle) -> MutexGuard<'_, Library> {
    // A panic elsewhere leaves the library as it was before the change, which is still good.
    shared(app).library.lock().unwrap_or_else(|e| e.into_inner())
}

/// Changes the library, saves what was chosen, and tells the window.
pub fn change<T>(app: &AppHandle, act: impl FnOnce(&mut Library) -> T) -> T {
    let (out, saved) = {
        let mut library = library(app);
        let out = act(&mut library);
        (out, library.save())
    };
    if let Err(e) = saved {
        tell(app, |s| s.notice = Some(format!("Your changes couldn’t be saved: {e}.")));
    }
    let _ = app.emit("library", ());
    out
}

pub fn status(app: &AppHandle) -> Status {
    shared(app).status.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn tell<T>(app: &AppHandle, act: impl FnOnce(&mut Status) -> T) -> T {
    let (out, now) = {
        let mut status = shared(app).status.lock().unwrap_or_else(|e| e.into_inner());
        (act(&mut status), status.clone())
    };
    let _ = app.emit("status", now);
    out
}
