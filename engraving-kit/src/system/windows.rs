//! Windows keeps a list of fonts in the registry, one for everyone and one for each user, and
//! loads both when someone signs in. A user's own list may point at files anywhere, so a font
//! is turned on where it is, without copying it and without an administrator.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::Graphics::Gdi::{AddFontResourceExW, RemoveFontResourceExW};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::OWNER_SECURITY_INFORMATION;
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SW_HIDE, SendNotifyMessageW, WM_FONTCHANGE,
};

use super::{Desk, Installed, Origin};

pub const LIST: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
const MARK: &str = " (Engraving)";
/// Who owns what Windows itself put there.
const TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn check(code: u32) -> io::Result<()> {
    if code == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(code as i32)) }
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by `open` or `make`, and closed only here.
        unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    fn open(root: HKEY, path: &str, rights: u32) -> io::Result<Key> {
        let mut key = null_mut();
        // SAFETY: the path ends in a zero and `key` outlives the call.
        check(unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, rights, &mut key) })?;
        Ok(Key(key))
    }

    fn make(desk: &Desk) -> io::Result<Key> {
        let mut key = null_mut();
        // SAFETY: as in `open`; what isn't wanted is null.
        check(unsafe {
            let path = wide(&desk.list);
            let all = KEY_READ | KEY_WRITE;
            // Windows forgets a trial's list when the user signs out.
            let keeps = if desk.is_live { REG_OPTION_NON_VOLATILE } else { REG_OPTION_VOLATILE };
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                null(),
                keeps,
                all,
                null(),
                &mut key,
                null_mut(),
            )
        })?;
        Ok(Key(key))
    }

    fn set(&self, name: &str, value: &Path) -> io::Result<()> {
        let value = wide(value);
        // SAFETY: the size given is that of `value`, in bytes, with its zero.
        check(unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                value.len() as u32 * 2,
            )
        })
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        // SAFETY: the name ends in a zero.
        check(unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) })
    }

    fn all(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for i in 0.. {
            let mut name = vec![0u16; 16_384];
            let mut value = vec![0u16; 32_768];
            let (mut name_size, mut size, mut kind) = (name.len() as u32, value.len() as u32 * 2, 0);
            // SAFETY: both sizes say how much room there is, and come back as how much was used.
            let code = unsafe {
                let to = value.as_mut_ptr().cast();
                RegEnumValueW(self.0, i, name.as_mut_ptr(), &mut name_size, null(), &mut kind, to, &mut size)
            };
            match code {
                ERROR_SUCCESS if kind == REG_SZ => {
                    name.truncate(name_size as usize);
                    value.truncate(size as usize / 2);
                    let value = String::from_utf16_lossy(&value).trim_end_matches('\0').to_string();
                    out.push((String::from_utf16_lossy(&name), value));
                }
                ERROR_SUCCESS => {}
                ERROR_NO_MORE_ITEMS => break,
                _ => break,
            }
        }
        out
    }
}

fn load(file: &Path) -> bool {
    // SAFETY: the path ends in a zero.
    unsafe { AddFontResourceExW(wide(file).as_ptr(), 0, null()) > 0 }
}

/// Windows counts how often a font was loaded, so it is let go as often.
fn unload(file: &Path) {
    let file = wide(file);
    for _ in 0..16 {
        // SAFETY: the path ends in a zero.
        if unsafe { RemoveFontResourceExW(file.as_ptr(), 0, null()) } == 0 {
            break;
        }
    }
}

pub fn turn_on(desk: &Desk, file: &Path, name: &str) -> io::Result<String> {
    if desk.is_live && !load(file) {
        return Err(io::Error::other("Windows doesn’t accept this font"));
    }
    let entry = format!("{name}{MARK}");
    let kept = Key::make(desk).and_then(|key| key.set(&entry, file));
    if kept.is_err() && desk.is_live {
        unload(file);
    }
    kept.map(|()| entry)
}

pub fn turn_off(desk: &Desk, entry: &str, file: &Path) -> io::Result<()> {
    if desk.is_live {
        unload(file);
    }
    match Key::open(HKEY_CURRENT_USER, &desk.list, KEY_SET_VALUE)?.remove(entry) {
        // Someone else already did it.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub fn is_on(desk: &Desk, entry: &str, file: &Path) -> bool {
    let Ok(key) = Key::open(HKEY_CURRENT_USER, &desk.list, KEY_READ) else { return false };
    let mut value = vec![0u16; 32_768];
    let mut size = value.len() as u32 * 2;
    // SAFETY: the size says how much room there is.
    let code = unsafe {
        let to = value.as_mut_ptr().cast();
        RegQueryValueExW(key.0, wide(entry).as_ptr(), null(), null_mut(), to, &mut size)
    };
    value.truncate(size as usize / 2);
    code == ERROR_SUCCESS && Path::new(String::from_utf16_lossy(&value).trim_end_matches('\0')) == file
}

pub fn restore(desk: &Desk, entry: &str, file: &Path) -> io::Result<()> {
    Key::make(desk)?.set(entry, file)?;
    if desk.is_live {
        load(file);
    }
    Ok(())
}

pub fn announce() {
    // SAFETY: only tells; nobody has to answer, so a hung app holds nothing up.
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_FONTCHANGE, 0, 0) };
}

fn windows_fonts() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts")
}

fn user_fonts() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Fonts")
}

/// "Inter Bold (TrueType)" and "Inter Bold (FontBase)": what stands at the end. FontBase puts a
/// line break after it.
fn ending(entry: &str) -> Option<&str> {
    entry.trim_end().strip_suffix(')')?.rsplit_once('(').map(|(_, end)| end)
}

pub fn installed(desk: &Desk) -> Vec<Installed> {
    let (ours, everyones) = (user_fonts(), windows_fonts());
    let mut out = Vec::new();
    if let Ok(key) = Key::open(HKEY_CURRENT_USER, &desk.list, KEY_READ) {
        for (entry, value) in key.all() {
            // A bare name is in the user's own folder of fonts.
            let path = ours.join(value);
            let end = ending(&entry).filter(|e| !matches!(*e, "TrueType" | "OpenType" | "All res"));
            let (origin, who) = if entry.ends_with(MARK) {
                (Origin::Ours, None)
            } else if path.starts_with(&ours) {
                (Origin::User, None)
            } else {
                (Origin::Manager, end.map(str::to_string))
            };
            out.push(Installed { path, origin, who, entry });
        }
    }
    if desk.is_live
        && let Ok(key) = Key::open(HKEY_LOCAL_MACHINE, LIST, KEY_READ)
    {
        for (entry, value) in key.all() {
            let path = everyones.join(value);
            let origin = if is_systems(&path) { Origin::System } else { Origin::Everyone };
            out.push(Installed { path, origin, who: None, entry });
        }
    }
    out
}

/// Whether Windows put it there itself. When that can't be known, it counts as if it did.
fn is_systems(file: &Path) -> bool {
    let mut owner = null_mut();
    let mut about = null_mut();
    let mut text = null_mut();
    // SAFETY: what comes back is freed below; `owner` points into `about`, so it isn't.
    unsafe {
        let name = wide(file);
        let ask = OWNER_SECURITY_INFORMATION;
        let code = GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            ask,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut about,
        );
        if code != ERROR_SUCCESS || ConvertSidToStringSidW(owner, &mut text) == 0 {
            LocalFree(about.cast());
            return true;
        }
        let size = (0..).take_while(|i| *text.add(*i) != 0).count();
        let owner = String::from_utf16_lossy(std::slice::from_raw_parts(text, size));
        LocalFree(text.cast());
        LocalFree(about.cast());
        owner == TRUSTED_INSTALLER
    }
}

pub fn can_leave(folder: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = folder.components().next() else { return false };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            // SAFETY: the path ends in a zero. 0 and 1 are a drive that isn't there now, 2 one
            // that can be pulled out, 4 a server's, 5 a disc.
            let kind = unsafe { GetDriveTypeW(wide(format!("{}:\\", letter as char)).as_ptr()) };
            kind != 3 && kind != 6
        }
        _ => false,
    }
}

/// Opens this program again as an administrator, with Windows asking first, and waits for it.
pub fn run_as_owner(args: &str) -> io::Result<()> {
    let program = wide(std::env::current_exe()?);
    let (verb, args) = (wide("runas"), wide(args));
    // SAFETY: a structure of numbers and pointers, for which zeros mean "nothing".
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = program.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_HIDE;
    // SAFETY: every text ends in a zero and outlives the call; the process is waited for.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        windows_sys::Win32::Foundation::CloseHandle(info.hProcess);
    }
    Ok(())
}

/// The administrator's half of taking a font out for everyone: only out of the list for
/// everyone, only files in Windows' own folder of fonts, and never what Windows put there.
pub fn take_for_everyone(entry: &str, file: &Path, to: &Path) -> io::Result<bool> {
    if file.parent() != Some(&windows_fonts()) || !crate::folder::is_font(file) || is_systems(file) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let key = Key::open(HKEY_LOCAL_MACHINE, LIST, KEY_READ | KEY_WRITE)?;
    let name = file.file_name().unwrap_or_default();
    if !key.all().iter().any(|(e, v)| e == entry && windows_fonts().join(v).file_name() == Some(name)) {
        return Err(io::ErrorKind::NotFound.into());
    }
    unload(file);
    let is_moved = super::move_file(file, to)?;
    key.remove(entry)?;
    Ok(is_moved)
}

/// And of putting it back.
pub fn restore_for_everyone(entry: &str, file: &Path, to: &Path) -> io::Result<()> {
    if to.parent() != Some(&windows_fonts()) || !crate::folder::is_font(file) || !crate::folder::is_font(to) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // It may never have left, if an app was using it.
    if !to.exists() {
        std::fs::copy(file, to)?;
    }
    Key::open(HKEY_LOCAL_MACHINE, LIST, KEY_WRITE)?
        .set(entry, Path::new(to.file_name().unwrap_or_default()))?;
    load(to);
    Ok(())
}
