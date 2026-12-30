//! Looking into folders, wherever they are.
//!
//! A drive that is away looks a lot like a folder that was emptied. Taking one for the other
//! would lose a whole library, so here anything that can't be read counts as still there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, UNIX_EPOCH};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::face::{self, Face};

/// How long a drive may take to answer before it counts as away. Windows itself can take
/// half a minute to say that a server is gone.
const PATIENCE: Duration = Duration::from_secs(6);

pub const KINDS: [&str; 6] = ["otf", "ttf", "ttc", "otc", "woff2", "woff"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FontFile {
    pub path: PathBuf,
    pub size: u64,
    /// When it was last written, in seconds since 1970.
    pub written: u64,
    pub hash: String,
    /// Empty when the file is damaged, or is no font after all.
    pub faces: Vec<Face>,
}

impl FontFile {
    pub fn extension(&self) -> String {
        extension(&self.path)
    }

    /// Web fonts are for browsers: no system lets other apps use them.
    pub fn is_web(&self) -> bool {
        self.extension().starts_with("woff")
    }
}

pub fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_font(path: &Path) -> bool {
    // macOS leaves a "._" file beside every file it writes on other systems' disks.
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    !name.starts_with("._") && KINDS.contains(&extension(path).as_str())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Here,
    /// Its drive or server doesn't answer.
    Away,
    /// It answers, but with nothing in it, where there were fonts before: most likely the place
    /// where a drive appears, without its drive.
    Empty,
}

/// Asks from another thread, because a server that is gone can hold up whoever asks.
pub fn answers(folder: &Path) -> bool {
    let (tell, told) = mpsc::channel();
    let folder = folder.to_path_buf();
    std::thread::spawn(move || tell.send(std::fs::read_dir(folder).is_ok()));
    told.recv_timeout(PATIENCE).unwrap_or(false)
}

/// Whether the folder is on something that comes and goes: a server, a cloud drive, a USB stick.
pub fn can_leave(folder: &Path) -> bool {
    // A trial can call any folder a drive, to see what happens when it goes, without a server.
    let trial = std::env::var_os("ENGRAVING_TRIAL_DRIVE");
    trial.is_some_and(|d| folder.starts_with(d)) || crate::system::can_leave(folder)
}

pub struct Found {
    pub state: State,
    pub files: Vec<FontFile>,
}

/// Reads a folder again. Only what is new or was changed is opened; the rest comes from `known`.
/// `tell` hears how many of how many are read.
///
/// `drawings` is where each font's own name is kept as a drawing, for when its drive is away.
pub fn scan(
    folder: &Path, known: Vec<FontFile>, drawings: Option<&Path>, tell: impl Fn(usize, usize) + Sync,
) -> Found {
    if !answers(folder) {
        return Found { state: State::Away, files: known };
    }
    let mut seen = Vec::new();
    let mut unread: Vec<PathBuf> = Vec::new();
    for entry in walkdir::WalkDir::new(folder).follow_links(true) {
        match entry {
            Ok(entry) if entry.file_type().is_file() && is_font(entry.path()) => match entry.metadata() {
                Ok(about) => {
                    let written = about.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                    seen.push((entry.into_path(), about.len(), written.map_or(0, |t| t.as_secs())));
                }
                Err(_) => unread.push(entry.into_path()),
            },
            Ok(_) => {}
            Err(error) => unread.extend(error.path().map(Path::to_path_buf)),
        }
    }
    // It left while it was being read.
    if !unread.is_empty() && !answers(folder) {
        return Found { state: State::Away, files: known };
    }
    if seen.is_empty() && !known.is_empty() {
        return Found { state: State::Empty, files: known };
    }
    let mut known: HashMap<PathBuf, FontFile> = known.into_iter().map(|f| (f.path.clone(), f)).collect();
    let mut files = Vec::new();
    let mut fresh = Vec::new();
    for (path, size, written) in seen {
        match known.remove(&path) {
            Some(file) if file.size == size && file.written == written => files.push(file),
            old => fresh.push((path, size, written, old)),
        }
    }
    // What is left wasn't seen. Under a folder that couldn't be read it may well be there.
    files.extend(known.into_values().filter(|f| unread.iter().any(|u| f.path.starts_with(u))));

    let count = fresh.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let read = |(path, size, written, old): (PathBuf, u64, u64, Option<FontFile>)| {
        let file = read(&path, size, written, drawings).or(old);
        tell(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, count);
        file
    };
    // A server answers a few questions at once, not one from every core.
    let threads = if can_leave(folder) { 4 } else { 0 };
    files.extend(match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
        Ok(pool) => pool.install(|| fresh.into_par_iter().filter_map(read).collect::<Vec<_>>()),
        Err(_) => fresh.into_iter().filter_map(read).collect(),
    });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Found { state: State::Here, files }
}

/// None when it can't be read now, so that what was known about it is kept.
pub fn read(path: &Path, size: u64, written: u64, drawings: Option<&Path>) -> Option<FontFile> {
    let data = std::fs::read(path).ok()?;
    let hash = crate::hash(&data);
    // One damaged font must not stop the others.
    let faces = std::panic::catch_unwind(|| {
        let data = face::unpacked(data)?;
        let fonts = face::fonts(&data);
        let faces: Vec<Face> = fonts.iter().filter_map(face::face).collect();
        if let (Some(to), Some(face)) = (drawings, faces.first())
            && let Some(drawing) = crate::draw::word(&fonts[0], &face.family)
        {
            // Only for looks: without it, the name is shown in plain letters.
            let _ = std::fs::create_dir_all(to);
            let _ = std::fs::write(to.join(format!("{hash}.svg")), drawing);
        }
        Some(faces)
    });
    Some(FontFile { path: path.into(), size, written, hash, faces: faces.ok().flatten().unwrap_or_default() })
}
