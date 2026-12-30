//! macOS registers a font where it is, for this user, and remembers it after a restart.

use std::ffi::{c_long, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null;

use super::{Desk, Installed, Origin};

pub const LIST: &str = "";

type Ref = *const c_void;
/// kCTFontManagerScopeUser: every app of this user, now and after signing in again.
const FOR_USER: u32 = 2;
/// kCTFontManagerErrorAlreadyRegistered and kCTFontManagerErrorNotRegistered.
const ALREADY: c_long = 105;
const NOT_REGISTERED: c_long = 201;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(
        allocator: Ref, bytes: *const u8, size: c_long, folder: u8,
    ) -> Ref;
    fn CFURLGetFileSystemRepresentation(url: Ref, absolute: u8, bytes: *mut u8, room: c_long) -> u8;
    fn CFArrayGetCount(array: Ref) -> c_long;
    fn CFArrayGetValueAtIndex(array: Ref, at: c_long) -> Ref;
    fn CFErrorGetCode(error: Ref) -> c_long;
    fn CFRelease(what: Ref);
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontManagerRegisterFontsForURL(url: Ref, scope: u32, error: *mut Ref) -> bool;
    fn CTFontManagerUnregisterFontsForURL(url: Ref, scope: u32, error: *mut Ref) -> bool;
    fn CTFontManagerGetScopeForURL(url: Ref) -> u32;
    fn CTFontManagerCopyAvailableFontURLs() -> Ref;
}

fn with_url<T>(file: &Path, act: impl FnOnce(Ref) -> T) -> io::Result<T> {
    let bytes = file.as_os_str().as_bytes();
    // SAFETY: the size is that of `bytes`. What is made here is released here.
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(null(), bytes.as_ptr(), bytes.len() as c_long, 0);
        if url.is_null() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let out = act(url);
        CFRelease(url);
        Ok(out)
    }
}

fn change(
    file: &Path, act: unsafe extern "C" fn(Ref, u32, *mut Ref) -> bool, fine: c_long,
) -> io::Result<()> {
    with_url(file, |url| {
        let mut error = null();
        // SAFETY: `url` is alive, and an error is given to us to release.
        unsafe {
            if act(url, FOR_USER, &mut error) {
                return Ok(());
            }
            let code = if error.is_null() { 0 } else { CFErrorGetCode(error) };
            if !error.is_null() {
                CFRelease(error);
            }
            if code == fine {
                Ok(())
            } else {
                Err(io::Error::other(format!("macOS doesn’t accept this font ({code})")))
            }
        }
    })?
}

/// A trial keeps a folder with a note for each font, so that tests see what would be on.
fn note(desk: &Desk, entry: &str) -> PathBuf {
    Path::new(&desk.list).join(entry)
}

pub fn turn_on(desk: &Desk, file: &Path, name: &str) -> io::Result<String> {
    if desk.is_live {
        change(file, CTFontManagerRegisterFontsForURL, ALREADY)?;
    } else {
        std::fs::create_dir_all(&desk.list)?;
        std::fs::write(note(desk, name), file.as_os_str().as_bytes())?;
    }
    Ok(name.to_string())
}

pub fn turn_off(desk: &Desk, entry: &str, file: &Path) -> io::Result<()> {
    if desk.is_live {
        return change(file, CTFontManagerUnregisterFontsForURL, NOT_REGISTERED);
    }
    std::fs::write(note(desk, entry), b"")
}

pub fn is_on(desk: &Desk, entry: &str, file: &Path) -> bool {
    if !desk.is_live {
        return std::fs::read(note(desk, entry)).is_ok_and(|p| p == file.as_os_str().as_bytes());
    }
    // SAFETY: `url` is alive during the call.
    with_url(file, |url| unsafe { CTFontManagerGetScopeForURL(url) } == FOR_USER).unwrap_or(false)
}

/// This user's own folder of fonts.
fn own() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Fonts")
}

/// A font in this user's folder is on by being there. One from elsewhere has to be registered.
pub fn restore(desk: &Desk, entry: &str, file: &Path) -> io::Result<()> {
    if !desk.is_live {
        return std::fs::write(note(desk, entry), file.as_os_str().as_bytes());
    }
    if file.starts_with(own()) { Ok(()) } else { change(file, CTFontManagerRegisterFontsForURL, ALREADY) }
}

/// macOS tells the apps itself.
pub fn announce() {}

/// The file of every font that apps can use now. A file with many fonts comes once.
fn available() -> std::collections::BTreeSet<PathBuf> {
    let mut out = std::collections::BTreeSet::new();
    // SAFETY: the array is ours to release, and what is in it lives as long as it does. The size
    // given is that of `bytes`, which ends with a zero when the call succeeds.
    unsafe {
        let all = CTFontManagerCopyAvailableFontURLs();
        if all.is_null() {
            return out;
        }
        for at in 0..CFArrayGetCount(all) {
            let mut bytes = [0u8; 4096];
            let url = CFArrayGetValueAtIndex(all, at);
            if CFURLGetFileSystemRepresentation(url, 1, bytes.as_mut_ptr(), bytes.len() as c_long) != 0 {
                let size = bytes.iter().position(|b| *b == 0).unwrap_or(0);
                out.insert(PathBuf::from(std::ffi::OsStr::from_bytes(&bytes[..size])));
            }
        }
        CFRelease(all);
    }
    out
}

pub fn installed(desk: &Desk) -> Vec<Installed> {
    if !desk.is_live {
        return Vec::new();
    }
    let mut out = super::super::take::fonts_in(&own(), Origin::User);
    out.extend(super::super::take::fonts_in(Path::new("/Library/Fonts"), Origin::Everyone));
    out.extend(super::super::take::fonts_in(Path::new("/System/Library/Fonts"), Origin::System));
    // What is on without being in one of those folders was turned on where it is.
    let system = [own(), "/Library".into(), "/System".into(), "/Network".into()];
    let others = available().into_iter().filter(|p| !system.iter().any(|s| p.starts_with(s)));
    out.extend(others.map(|path| Installed {
        entry: path.to_string_lossy().into_owned(),
        path,
        origin: Origin::Manager,
        who: None,
    }));
    out
}

pub fn can_leave(folder: &Path) -> bool {
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return false };
    // SAFETY: a structure of numbers, filled in by the call.
    let mut about: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut about) } != 0 {
        // Not there now, so it is something that leaves.
        return true;
    }
    about.f_flags & libc::MNT_LOCAL as u32 == 0 || folder.starts_with("/Volumes")
}

pub fn run_as_owner(_: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
