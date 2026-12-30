//! Keeps up with the folders: hears about changes on this computer's own disks, and asks drives
//! that can leave whether they are there, because those don't tell reliably.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use engraving_kit::folder::{self, State};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tauri::AppHandle;

use crate::state::{Reading, change, library, shared, tell};

/// How often a drive is asked whether it is there, and how often it is read through.
const ASK: Duration = Duration::from_secs(15);
const READ: Duration = Duration::from_secs(15 * 60);
/// Copying in a hundred fonts is one change, not a hundred.
const CALM: Duration = Duration::from_secs(2);

static TELL: Mutex<Option<Sender<Vec<PathBuf>>>> = Mutex::new(None);

pub fn start(app: &AppHandle) {
    let (send, hear) = channel::<Vec<PathBuf>>();
    *TELL.lock().unwrap() = Some(send.clone());
    let ids: Vec<u32> = library(app).choices.folders.iter().map(|f| f.id).collect();
    for id in ids {
        read(app, id);
    }
    let for_changes = app.clone();
    std::thread::spawn(move || {
        let app = for_changes;
        let mut watcher = make_watcher(&send);
        let mut watched: Vec<PathBuf> = Vec::new();
        let mut waiting: Vec<PathBuf> = Vec::new();
        loop {
            let wanted: Vec<PathBuf> = {
                let library = library(&app);
                let near = library.choices.folders.iter().filter(|f| !f.can_leave && f.state == State::Here);
                near.map(|f| f.path.clone()).collect()
            };
            if let Some(watcher) = &mut watcher
                && wanted != watched
            {
                watched.iter().filter(|p| !wanted.contains(p)).for_each(|p| drop(watcher.unwatch(p)));
                wanted.iter().filter(|p| !watched.contains(p)).for_each(|p| {
                    let _ = watcher.watch(p, RecursiveMode::Recursive);
                });
                watched = wanted;
            }
            match hear.recv_timeout(CALM) {
                Ok(paths) => waiting.extend(paths),
                Err(RecvTimeoutError::Timeout) if !waiting.is_empty() => {
                    let changed = std::mem::take(&mut waiting);
                    let ids: Vec<u32> = {
                        let library = library(&app);
                        let hit = |f: &&engraving_kit::library::Folder| {
                            changed.iter().any(|p| p.starts_with(&f.path))
                        };
                        library.choices.folders.iter().filter(hit).map(|f| f.id).collect()
                    };
                    ids.into_iter().for_each(|id| read(&app, id));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last = Instant::now();
        loop {
            std::thread::sleep(ASK);
            let is_time = last.elapsed() > READ;
            if is_time {
                last = Instant::now();
            }
            let folders = library(&app).choices.folders.clone();
            for f in folders.iter().filter(|f| f.can_leave || f.state != State::Here) {
                let is_here = folder::answers(&f.path);
                // One that answers with nothing in it is read again each time: it is quick.
                if is_time && is_here || is_here != (f.state == State::Here) {
                    read(&app, f.id);
                }
            }
        }
    });
}

fn make_watcher(send: &Sender<Vec<PathBuf>>) -> Option<RecommendedWatcher> {
    let send = send.clone();
    notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && !event.kind.is_access()
        {
            let _ = send.send(event.paths);
        }
    })
    .ok()
}

/// Reads a folder in the background, and once more if that was asked for meanwhile.
pub fn read(app: &AppHandle, id: u32) {
    if !shared(app).busy.lock().unwrap().insert(id) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        scan(&app, id);
        shared(&app).busy.lock().unwrap().remove(&id);
    });
}

fn scan(app: &AppHandle, id: u32) {
    let (path, known, drawings, before) = {
        let library = library(app);
        let Some(folder) = library.folder(id) else { return };
        let known = library.files.get(&id).cloned().unwrap_or_default();
        let drawings =
            (folder.can_leave || folder::can_leave(&folder.path)).then(|| library.drawings_folder());
        (folder.path.clone(), known, drawings, folder.state)
    };
    let old = known.clone();
    let shown = AtomicU64::new(0);
    let start = Instant::now();
    let found = folder::scan(&path, known, drawings.as_deref(), |done, total| {
        // Ten times a second is all that can be seen.
        let now = start.elapsed().as_millis() as u64 / 100 + 1;
        if shown.swap(now, Ordering::Relaxed) != now {
            tell(app, |s| {
                s.reading.retain(|r| r.folder != id);
                s.reading.push(Reading { folder: id, done, total });
            });
        }
    });
    let is_new = found.files != old || found.state != before;
    let out = {
        let mut library = library(app);
        let out = library.found(id, found);
        if is_new {
            let _ = library.save_index();
        }
        out
    };
    tell(app, |s| {
        s.reading.retain(|r| r.folder != id);
        if let Some(first) = out.failed.first() {
            s.notice = Some(match out.failed.len() {
                1 => format!("{} couldn’t be turned on. {}", first.name, first.why),
                n => format!("{n} fonts couldn’t be turned on. {}: {}", first.name, first.why),
            });
        }
    });
    if is_new || out.done > 0 {
        change(app, |_| ());
    }
}
