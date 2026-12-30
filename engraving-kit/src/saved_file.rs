//! The JSON files Engraving keeps.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Nothing when there is no file. An unreadable one is set aside, never overwritten.
pub fn load<T: DeserializeOwned>(path: &Path) -> (Option<T>, Option<PathBuf>) {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return (None, None),
        // Set aside too: saving over what can't be read now could lose it.
        Err(_) => Vec::new(),
    };
    if let Ok(value) = serde_json::from_slice(&data) {
        return (Some(value), None);
    }
    let aside = path.with_extension(format!("unreadable-{}.json", chrono::Utc::now().timestamp()));
    let _ = fs::rename(path, &aside);
    (None, Some(aside))
}

/// Written beside the file and moved over it, so a crash halfway leaves the old one whole.
pub fn save<T: Serialize>(value: &T, path: &Path) -> io::Result<()> {
    write(path, &serde_json::to_vec(value)?)
}

pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let mut name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?.to_os_string();
    name.push(".new");
    let beside = path.with_file_name(name);
    let mut file = fs::File::create(&beside)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&beside, path)
}
