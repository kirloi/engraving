//! A newer Engraving: asked about, downloaded, and put in this one's place as it closes.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use engraving_kit::update_check::{self, Release};
use engraving_kit::{now, update_install::Way};
use tauri::AppHandle;

use crate::state::{change, library, tell};

struct Found {
    newer: Option<Release>,
    /// The new version on this computer, whole.
    ready: Option<(Way, PathBuf)>,
    /// The user wants it now, and Engraving back after it.
    opens_again: bool,
}

static FOUND: Mutex<Found> = Mutex::new(Found { newer: None, ready: None, opens_again: false });

fn file(release: &Release) -> Option<(Way, update_check::Download)> {
    let way = Way::here()?;
    let name = way.file_name(&release.version);
    let file = release.files.iter().find(|f| f.name == name)?.clone();
    Some((way, file))
}

/// Engraving may stay open for days, so once an hour it sees whether a day has gone by.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let (is_on, last) = {
                let library = library(&app);
                (library.choices.settings.updates, library.choices.settings.last_check)
            };
            // A date in the future means the clock was changed.
            if is_on && !(0.0..86_400.0).contains(&(now() - last)) {
                check(&app);
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

/// Waits for GitHub, so never on the thread that draws.
pub fn check(app: &AppHandle) {
    let is_checking = tell(app, |s| std::mem::replace(&mut s.update.is_checking, true));
    if is_checking {
        return;
    }
    let current = env!("CARGO_PKG_VERSION");
    let latest = update_check::latest();
    let is_on = library(app).choices.settings.updates;
    let is_known = latest.is_some();
    let is_wanted = tell(app, |data| {
        data.update.is_checking = false;
        let Some(latest) = latest else {
            data.update.answer = Some("GitHub didn’t answer. Check your connection and try again.".into());
            return false;
        };
        let is_newer = update_check::is_newer(&latest.version, current);
        data.update.answer = (!is_newer).then(|| format!("Engraving {current} is the latest version."));
        data.update.available = is_newer.then(|| latest.version.clone());
        data.update.can_install = is_newer && file(&latest).is_some();
        FOUND.lock().unwrap().newer = is_newer.then_some(latest);
        is_on && data.update.can_install
    });
    if is_known {
        change(app, |l| l.choices.settings.last_check = now());
    }
    if is_wanted {
        download(app);
    }
}

/// Whether the new version is here now. Waits for all of it, as `check` does.
pub fn download(app: &AppHandle) -> bool {
    if tell(app, |s| std::mem::replace(&mut s.update.is_checking, true)) {
        return false;
    }
    let done = bring();
    tell(app, |data| {
        data.update.is_checking = false;
        data.update.is_ready = done.is_ok();
        // Seen where it was asked for. By itself, it is tried again the next day.
        data.update.answer = done.as_ref().err().cloned();
    });
    done.is_ok()
}

fn bring() -> Result<(), String> {
    let failed = |_| "The new version couldn’t be downloaded. Try again later.".to_string();
    let (way, to, file) = {
        let found = FOUND.lock().unwrap();
        let release = found.newer.as_ref().ok_or("There is no new version.")?;
        let (way, file) = file(release).ok_or("This Engraving can’t replace itself.")?;
        let to = way.waiting(&release.version).map_err(failed)?;
        (way, to, file)
    };
    update_check::download(&file, &to).map_err(failed)?;
    FOUND.lock().unwrap().ready = Some((way, to));
    Ok(())
}

pub fn open_again() {
    FOUND.lock().unwrap().opens_again = true;
}

/// The last thing Engraving does: the setup closes it if it is still there.
pub fn finish(app: &AppHandle) {
    let is_on = library(app).choices.settings.updates;
    let mut found = FOUND.lock().unwrap();
    if !(is_on || found.opens_again) {
        return;
    }
    if let Some((way, new)) = found.ready.take() {
        // Nobody is left to tell. The next check offers it again.
        let _ = way.install(&new, found.opens_again);
    }
}
