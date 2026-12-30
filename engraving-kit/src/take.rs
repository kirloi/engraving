//! Taking over fonts that were installed some other way, so that one place turns fonts on and
//! off. Nothing is lost by it: each file is moved to a folder of the library, what was done is
//! written down, and it can be put back.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::folder::{self, FontFile};
use crate::library::{Failure, Library, Outcome, title};
use crate::saved_file;
use crate::system::{self, Desk, Installed, Origin};

/// A font that was taken over, and how to put it back.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Taken {
    pub name: String,
    pub hash: String,
    pub was: Installed,
    /// Where the file is now. The same as before when it wasn't in a folder of the system.
    pub file: PathBuf,
    /// An app had the old file open, so it is still there, unused, until it can be moved.
    #[serde(default)]
    pub is_left: bool,
    pub when: f64,
}

/// An installed font as the window shows it.
#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub font: Installed,
    pub hash: String,
    pub family: String,
    pub style: String,
    pub weight: u16,
    pub italic: bool,
    pub in_library: bool,
    /// Why it can't be taken over, when it can't.
    pub refused: Option<String>,
}

pub fn fonts_in(folder: &Path, origin: Origin) -> Vec<Installed> {
    let files = walkdir::WalkDir::new(folder).into_iter().filter_map(Result::ok);
    let files = files
        .filter(|e| e.file_type().is_file() || e.path_is_symlink())
        .filter(|e| folder::is_font(e.path()));
    files
        .map(|e| Installed {
            entry: e.file_name().to_string_lossy().into_owned(),
            path: e.into_path(),
            origin,
            who: None,
        })
        .collect()
}

/// What is installed, with the files that Engraving itself turned on marked as such: a Mac
/// doesn't say who turned a font on.
pub fn installed(desk: &Desk, ours: &BTreeSet<PathBuf>) -> Vec<Installed> {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let ours: BTreeSet<PathBuf> = ours.iter().map(|p| real(p)).collect();
    let mut out = desk.installed();
    if cfg!(target_os = "macos") {
        let others = out.iter_mut().filter(|f| f.origin == Origin::Manager);
        others.filter(|f| ours.contains(&real(&f.path))).for_each(|f| f.origin = Origin::Ours);
    }
    out
}

/// Reads every installed font. What the system came with is only counted.
pub fn read(installed: Vec<Installed>) -> (Vec<(Installed, FontFile)>, usize) {
    use rayon::prelude::*;
    let (systems, others): (Vec<_>, Vec<_>) = installed.into_iter().partition(|f| f.origin == Origin::System);
    let read = others
        .into_par_iter()
        .filter(|f| f.origin != Origin::Ours)
        .filter_map(|font| {
            let file = folder::read(&font.path, 0, 0, None)?;
            Some((font, file))
        })
        .collect();
    (read, systems.len())
}

pub fn shown(library: &Library, read: &[(Installed, FontFile)]) -> Vec<Shown> {
    let known: BTreeSet<&str> = library.all().map(|f| f.hash.as_str()).collect();
    let mut out: Vec<Shown> = read
        .iter()
        .map(|(font, file)| {
            let face = file.faces.first();
            let refused = if font.origin == Origin::Everyone && !cfg!(windows) {
                Some("It is installed for everyone. Take it out with the system’s own font app, or its packages.")
            } else if font.origin == Origin::User && !cfg!(windows) && font.path.is_symlink() {
                // A link that points from where it is would lead nowhere from another folder.
                Some("It is a link to a file somewhere else. Add the folder of that file to the library instead.")
            } else if cfg!(target_os = "macos")
                && font.origin == Origin::Manager
                && !library.desk.is_on(&font.entry, &font.path)
            {
                Some("Another app keeps it on until that app is closed. Turn it off there.")
            } else if face.is_none() {
                Some("It is an old kind of font that Engraving can’t read.")
            } else {
                None
            };
            Shown {
                font: font.clone(),
                hash: file.hash.clone(),
                family: face.map_or_else(|| title(file), |f| f.family.clone()),
                style: face.map(|f| f.style.clone()).unwrap_or_default(),
                weight: face.map_or(400, |f| f.weight),
                italic: face.is_some_and(|f| f.italic),
                in_library: known.contains(file.hash.as_str()),
                refused: refused.map(str::to_string),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        let key = |s: &Shown| (s.family.to_lowercase(), s.weight, s.italic);
        key(a).cmp(&key(b))
    });
    out
}

/// What the administrator's half is asked to do, and what it answers.
#[derive(Debug, Serialize, Deserialize)]
pub struct Job {
    pub entry: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub is_back: bool,
    /// `None` until it was tried. Then whether the file could be moved, or why not.
    pub done: Option<Result<bool, String>>,
}

/// Does the jobs in a file and writes there how each went. Runs as an administrator.
pub fn work(file: &Path) -> io::Result<()> {
    let (jobs, _) = saved_file::load::<Vec<Job>>(file);
    let mut jobs = jobs.ok_or(io::ErrorKind::InvalidData)?;
    for job in &mut jobs {
        job.done = Some(for_everyone(job).map_err(|e| e.to_string()));
    }
    saved_file::save(&jobs, file)
}

#[cfg(windows)]
fn for_everyone(job: &Job) -> io::Result<bool> {
    if job.is_back {
        return system::restore_for_everyone(&job.entry, &job.from, &job.to).map(|()| true);
    }
    system::take_for_everyone(&job.entry, &job.from, &job.to)
}

#[cfg(not(windows))]
fn for_everyone(_: &Job) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}

/// A name in the folder that nothing has yet.
pub fn free(folder: &Path, name: &Path) -> PathBuf {
    let stem = name.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let end = folder::extension(name);
    let names = std::iter::once(format!("{stem}.{end}")).chain((2..).map(|n| format!("{stem} {n}.{end}")));
    names.map(|n| folder.join(n)).find(|p| !p.exists()).unwrap()
}

impl Library {
    /// Takes fonts over: they leave the system's list and join the library, on or off.
    /// `home` is the folder that files leaving one of the system's own folders move to.
    pub fn take(
        &mut self, fonts: Vec<(Installed, FontFile)>, home: &Path, keep_on: bool, jobs: &Path,
    ) -> Outcome {
        let mut out = Outcome::default();
        let mut taken = Vec::new();
        let mut asks = Vec::new();
        let mut asked = Vec::new();
        if let Err(e) = fs::create_dir_all(home) {
            out.failed.push(Failure { name: home.display().to_string(), why: format!("{e}.") });
            return out;
        }
        for (was, file) in fonts {
            let name = title(&file);
            let fail = |why: String| Failure { name: name.clone(), why };
            match was.origin {
                Origin::Ours | Origin::System => out.failed.push(fail("The system needs it.".into())),
                Origin::Everyone => {
                    let to = self.place_for(&was.path, &file, home, &asks);
                    asks.push(Job {
                        entry: was.entry.clone(),
                        from: was.path.clone(),
                        to,
                        is_back: false,
                        done: None,
                    });
                    asked.push((name, was, file));
                }
                Origin::Manager => {
                    if let Err(e) = self.desk.turn_off(&was.entry, &was.path) {
                        out.failed.push(fail(format!("{e}.")));
                        continue;
                    }
                    // It is already where its owner keeps it. Only when that isn't in the library
                    // does the library need a copy.
                    let mut now = was.path.clone();
                    if self.places(&file.hash).is_empty() {
                        now = free(home, &was.path);
                        if let Err(e) = fs::copy(&was.path, &now) {
                            let _ = self.desk.restore(&was.entry, &was.path);
                            out.failed.push(fail(format!("{e}.")));
                            continue;
                        }
                    }
                    taken.push(Taken {
                        name,
                        hash: file.hash,
                        was,
                        file: now,
                        is_left: false,
                        when: crate::now(),
                    });
                }
                Origin::User => {
                    if let Err(e) = self.desk.turn_off(&was.entry, &was.path) {
                        out.failed.push(fail(format!("{e}.")));
                        continue;
                    }
                    let to = free(home, &was.path);
                    match system::move_file(&was.path, &to) {
                        Ok(is_moved) => {
                            let when = crate::now();
                            taken.push(Taken {
                                name,
                                hash: file.hash,
                                was,
                                file: to,
                                is_left: !is_moved,
                                when,
                            });
                        }
                        Err(e) => {
                            let _ = self.desk.restore(&was.entry, &was.path);
                            out.failed.push(fail(format!("{e}.")));
                        }
                    }
                }
            }
        }
        if !asks.is_empty() {
            match ask(&asks, jobs) {
                Ok(done) => {
                    for (job, (name, was, file)) in done.into_iter().zip(asked) {
                        match job.done {
                            Some(Ok(is_moved)) => taken.push(Taken {
                                name,
                                hash: file.hash,
                                was,
                                file: job.to,
                                is_left: !is_moved,
                                when: crate::now(),
                            }),
                            Some(Err(why)) => out.failed.push(Failure { name, why: format!("{why}.") }),
                            None => out.failed.push(Failure { name, why: "It wasn’t tried.".into() }),
                        }
                    }
                }
                Err(_) => out.failed.extend(asked.into_iter().map(|(name, ..)| {
                    Failure {
                        name,
                        why: "It is installed for everyone, and the administrator’s permission wasn’t given."
                            .into(),
                    }
                })),
            }
        }
        out.done = taken.len();
        // Written down before anything else can go wrong.
        self.choices.taken.extend(taken.iter().cloned());
        let _ = self.save();
        // The library has to know the files before it can turn them on.
        if taken.iter().any(|t| t.file.starts_with(home)) {
            let around = self.choices.folders.iter().find(|f| home.starts_with(&f.path)).map(|f| f.id);
            if let Some(id) = around.or_else(|| self.add_folder(home.to_path_buf()).ok()) {
                let path = self.folder(id).unwrap().path.clone();
                let found =
                    folder::scan(&path, self.files.get(&id).cloned().unwrap_or_default(), None, |_, _| {});
                self.found(id, found);
            }
        }
        if keep_on {
            let hashes: Vec<String> = taken.iter().map(|t| t.hash.clone()).collect();
            out.failed.extend(self.turn_on(&hashes).failed);
        }
        self.desk.announce();
        out
    }

    fn place_for(&self, from: &Path, _: &FontFile, home: &Path, asks: &[Job]) -> PathBuf {
        let mut to = free(home, from);
        let mut n = 2;
        // Two of them may ask for the same name before either is there.
        while asks.iter().any(|j| j.to == to) {
            let stem = from.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            to = home.join(format!("{stem} ({n}).{}", folder::extension(from)));
            n += 1;
        }
        to
    }

    /// Puts a font back as it was installed before.
    pub fn put_back(&mut self, hash: &str, entry: &str, jobs: &Path) -> Result<(), String> {
        let at = self.choices.taken.iter().position(|t| t.hash == hash && t.was.entry == entry);
        let at = at.ok_or("Engraving didn’t take this font over.")?;
        let taken = self.choices.taken[at].clone();
        self.turn_off(&[hash.to_string()]);
        let (was, words) = (&taken.was, |e: io::Error| format!("{} couldn’t be put back: {e}.", taken.name));
        match was.origin {
            Origin::Everyone => {
                let job = Job {
                    entry: was.entry.clone(),
                    from: taken.file.clone(),
                    to: was.path.clone(),
                    is_back: true,
                    done: None,
                };
                match ask(&[job], jobs).map_err(words)?.pop().and_then(|j| j.done) {
                    Some(Ok(_)) => {}
                    Some(Err(why)) => return Err(format!("{} couldn’t be put back: {why}.", taken.name)),
                    None => return Err(format!("{} couldn’t be put back.", taken.name)),
                }
            }
            _ => {
                if !was.path.exists() {
                    if let Some(folder) = was.path.parent() {
                        fs::create_dir_all(folder).map_err(words)?;
                    }
                    system::move_file(&taken.file, &was.path).map_err(words)?;
                }
                self.desk.restore(&was.entry, &was.path).map_err(words)?;
            }
        }
        self.choices.taken.remove(at);
        self.desk.announce();
        Ok(())
    }

    /// Tries again to move the files an app had open. The copy in the library has the same
    /// bytes, so the old file simply takes its place.
    pub fn clear_leftovers(&mut self) -> usize {
        let mut count = 0;
        for taken in self.choices.taken.iter_mut().filter(|t| t.is_left && t.was.origin == Origin::User) {
            let is_same = || Some(fs::read(&taken.was.path).ok()? == fs::read(&taken.file).ok()?);
            if !taken.was.path.exists()
                || is_same() == Some(true) && fs::rename(&taken.was.path, &taken.file).is_ok()
            {
                taken.is_left = false;
                count += 1;
            }
        }
        count
    }
}

fn ask(jobs: &[Job], file: &Path) -> io::Result<Vec<Job>> {
    saved_file::save(&jobs, file)?;
    system::run_as_owner(&format!("--fonts \"{}\"", file.display()))?;
    saved_file::load(file).0.ok_or_else(|| io::ErrorKind::InvalidData.into())
}
