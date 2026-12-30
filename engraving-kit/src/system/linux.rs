//! Linux uses every font it finds in a few folders, so a font is turned on with a link in one of
//! them. Turned off, the link moves to a folder nobody looks in.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Desk, Installed, Origin};

pub const LIST: &str = "";

fn data() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share");
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(home)
}

fn links(desk: &Desk) -> PathBuf {
    if desk.is_live { data().join("fonts/engraving") } else { PathBuf::from(&desk.list) }
}

fn away(desk: &Desk) -> PathBuf {
    if desk.is_live {
        data().join("io.github.kirloi.engraving/off")
    } else {
        Path::new(&desk.list).with_extension("off")
    }
}

pub fn turn_on(desk: &Desk, file: &Path, name: &str) -> io::Result<String> {
    let folder = links(desk);
    std::fs::create_dir_all(&folder)?;
    // A new name each time, so that an old link is never written over.
    let stamp = (crate::now() * 1000.0) as u64;
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let entry = format!("{clean}-{stamp}.{}", crate::folder::extension(file));
    std::os::unix::fs::symlink(file, folder.join(&entry))?;
    Ok(entry)
}

pub fn turn_off(desk: &Desk, entry: &str, _: &Path) -> io::Result<()> {
    std::fs::create_dir_all(away(desk))?;
    match std::fs::rename(links(desk).join(entry), away(desk).join(entry)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub fn is_on(desk: &Desk, entry: &str, file: &Path) -> bool {
    std::fs::read_link(links(desk).join(entry)).is_ok_and(|to| to == file)
}

/// A font in one of the system's folders is on by being there. A link comes back.
pub fn restore(desk: &Desk, entry: &str, _: &Path) -> io::Result<()> {
    match std::fs::rename(away(desk).join(entry), links(desk).join(entry)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub fn announce() {
    // Apps look at the folders themselves; this only spares them the work.
    let _ = Command::new("fc-cache").arg(data().join("fonts")).status();
}

pub fn installed(desk: &Desk) -> Vec<Installed> {
    if !desk.is_live {
        return Vec::new();
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut out = crate::take::fonts_in(&data().join("fonts"), Origin::User);
    let ours = links(desk);
    for font in out.iter_mut().filter(|f| f.path.starts_with(&ours)) {
        font.origin = Origin::Ours;
    }
    out.extend(crate::take::fonts_in(&home.join(".fonts"), Origin::User));
    out.extend(crate::take::fonts_in(Path::new("/usr/local/share/fonts"), Origin::Everyone));
    out.extend(crate::take::fonts_in(Path::new("/usr/share/fonts"), Origin::System));
    out
}

pub fn can_leave(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return false };
    // SAFETY: a structure of numbers, filled in by the call.
    let mut about: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut about) } != 0 {
        // Not there now, so it is something that leaves.
        return true;
    }
    // NFS, SMB, CIFS, SMB2, FUSE (cloud drives among them) and AFS.
    const SERVERS: [u32; 6] = [0x6969, 0x517b, 0xff53_4d42, 0xfe53_4d42, 0x6573_5546, 0x5346_414f];
    SERVERS.contains(&(about.f_type as u32))
        || folder.starts_with("/media")
        || folder.starts_with("/run/media")
}

pub fn run_as_owner(_: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
