//! What the system knows about fonts: which are installed, and turning them on and off.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod here;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod here;
#[cfg(windows)]
#[path = "windows.rs"]
mod here;

pub use here::{can_leave, run_as_owner};
#[cfg(windows)]
pub(crate) use here::{restore_for_everyone, take_for_everyone};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Turned on by Engraving.
    Ours,
    /// Turned on by another font manager, from wherever the file is.
    Manager,
    /// Installed by this user.
    User,
    /// Installed for everyone on this computer. Taking it out needs an administrator.
    Everyone,
    /// Came with the system. It is never touched.
    System,
}

/// A font that apps can use now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    /// What the system calls it. On Windows, the name of its registry value.
    pub entry: String,
    pub path: PathBuf,
    pub origin: Origin,
    /// Which font manager, when it is known.
    pub who: Option<String>,
}

/// Where fonts are turned on. A trial one leaves the real ones alone.
#[derive(Clone, Debug)]
pub struct Desk {
    /// Where the system keeps this user's list: a registry key, or a folder.
    pub(crate) list: String,
    /// Whether running apps are told. Off in tests.
    pub(crate) is_live: bool,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk { list: here::LIST.into(), is_live: true }
    }
}

impl Desk {
    /// One that keeps its own list, under a name of its own, and tells no app about it.
    pub fn trial(list: &str) -> Desk {
        Desk { list: list.into(), is_live: false }
    }

    pub fn is_trial(&self) -> bool {
        !self.is_live
    }

    /// Lets every app use the font. Gives back what the system calls it from now on.
    pub fn turn_on(&self, file: &Path, name: &str) -> io::Result<String> {
        here::turn_on(self, file, name)
    }

    pub fn turn_off(&self, entry: &str, file: &Path) -> io::Result<()> {
        here::turn_off(self, entry, file)
    }

    /// Whether the system still has it on.
    pub fn is_on(&self, entry: &str, file: &Path) -> bool {
        here::is_on(self, entry, file)
    }

    /// Tells the apps that are open. Once after many changes, because it is slow.
    pub fn announce(&self) {
        if self.is_live {
            here::announce();
        }
    }

    pub fn installed(&self) -> Vec<Installed> {
        here::installed(self)
    }

    /// Puts back what `take` took out, under the name it had.
    pub(crate) fn restore(&self, entry: &str, file: &Path) -> io::Result<()> {
        here::restore(self, entry, file)
    }
}

/// Moves a file. When it can't be moved, because it is on another disk or an app has it open, it
/// is copied, the copy is compared, and `false` says that the old one is still there too.
pub fn move_file(from: &Path, to: &Path) -> io::Result<bool> {
    if to.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(true);
    }
    std::fs::copy(from, to)?;
    if std::fs::read(from)? != std::fs::read(to)? {
        return Err(io::Error::other("the copy came out different"));
    }
    Ok(false)
}
