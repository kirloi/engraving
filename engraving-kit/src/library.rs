//! Everything Engraving knows and was told: folders, fonts, what is on, and what someone chose.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::folder::{self, FontFile, Found, State};
use crate::icons::IconSet;
use crate::saved_file;
use crate::sort::Kind;
use crate::system::Desk;
use crate::take::{Taken, free};

/// What was decided by hand. Small, and the only part that can't be worked out again.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub folders: Vec<Folder>,
    /// Fonts that are on, by the fingerprint of their file: it stays the same when a file moves.
    pub on: BTreeMap<String, On>,
    pub starred: BTreeSet<String>,
    pub collections: Vec<Collection>,
    /// Families that were put in other compartments by hand.
    pub kinds: BTreeMap<String, Vec<Kind>>,
    pub taken: Vec<Taken>,
    pub icon_sets: Vec<IconSet>,
    pub settings: Settings,
    pub next: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Folder {
    pub id: u32,
    pub path: PathBuf,
    /// Whatever is put in it is turned on.
    #[serde(default)]
    pub is_auto: bool,
    #[serde(default)]
    pub can_leave: bool,
    #[serde(default = "here")]
    pub state: State,
    /// When it last answered.
    #[serde(default)]
    pub seen: f64,
}

fn here() -> State {
    State::Here
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct On {
    pub entry: String,
    /// The file the system uses: the font itself, or a copy when its drive can leave.
    pub file: PathBuf,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Collection {
    pub id: u32,
    pub name: String,
    pub fonts: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub sample: String,
    pub size: u32,
    pub updates: bool,
    pub last_check: f64,
    /// Google Fonts was opened once, so it may be asked.
    pub google: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            theme: "system".into(),
            sample: String::new(),
            size: 40,
            updates: false,
            last_check: 0.0,
            google: false,
        }
    }
}

/// Raised when what is measured changes, so that every font is measured again.
const MEASURED: u32 = 3;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    measured: u32,
    files: HashMap<u32, Vec<FontFile>>,
}

pub struct Library {
    data: PathBuf,
    pub desk: Desk,
    pub choices: Choices,
    pub files: HashMap<u32, Vec<FontFile>>,
    /// What couldn't be read and was set aside, to say so.
    pub set_aside: Option<PathBuf>,
}

/// What came of turning fonts on or off.
#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    pub done: usize,
    pub failed: Vec<Failure>,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub name: String,
    pub why: String,
}

impl Library {
    pub fn open(data: PathBuf, desk: Desk) -> Library {
        let (choices, set_aside) = saved_file::load::<Choices>(&data.join("library.json"));
        let (index, _) = saved_file::load::<Index>(&data.join("fonts.json"));
        // Fonts on a drive that is away can't be measured again, so what is known stays until
        // they can: only the date is forgotten, and the next scan reads them.
        let mut index = index.unwrap_or_default();
        if index.measured != MEASURED {
            index.files.values_mut().flatten().for_each(|f| f.written = 0);
        }
        Library { data, desk, choices: choices.unwrap_or_default(), files: index.files, set_aside }
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn save(&self) -> io::Result<()> {
        saved_file::save(&self.choices, &self.data.join("library.json"))
    }

    pub fn save_index(&self) -> io::Result<()> {
        #[derive(Serialize)]
        struct Index<'a> {
            measured: u32,
            files: &'a HashMap<u32, Vec<FontFile>>,
        }
        saved_file::save(&Index { measured: MEASURED, files: &self.files }, &self.data.join("fonts.json"))
    }

    pub fn new_id(&mut self) -> u32 {
        self.choices.next += 1;
        self.choices.next
    }

    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.choices.folders.iter().find(|f| f.id == id)
    }

    /// Adds a folder, unless it or one around it is there already.
    pub fn add_folder(&mut self, path: PathBuf) -> Result<u32, String> {
        if let Some(around) = self.choices.folders.iter().find(|f| path.starts_with(&f.path)) {
            return Err(if around.path == path {
                "This folder is already in the library.".into()
            } else {
                format!("This folder is already in the library, inside {}.", around.path.display())
            });
        }
        // What was inside it is now found through it. Keeping both would show everything twice.
        let inside: Vec<u32> =
            self.choices.folders.iter().filter(|f| f.path.starts_with(&path)).map(|f| f.id).collect();
        let mut known = Vec::new();
        for id in inside {
            self.choices.folders.retain(|f| f.id != id);
            known.extend(self.files.remove(&id).unwrap_or_default());
        }
        let id = self.new_id();
        let can_leave = folder::can_leave(&path);
        self.choices.folders.push(Folder {
            id,
            path,
            is_auto: false,
            can_leave,
            state: State::Here,
            seen: crate::now(),
        });
        self.files.insert(id, known);
        Ok(id)
    }

    /// Reads the folder for files that Engraving itself puts somewhere. It joins the library the
    /// first time there is something in it.
    pub fn look_at_home(&mut self, home: &Path) -> Result<Outcome, String> {
        fs::create_dir_all(home).map_err(|e| format!("{} couldn’t be made: {e}.", home.display()))?;
        let around = self.choices.folders.iter().find(|f| home.starts_with(&f.path)).map(|f| f.id);
        let id = around.map_or_else(|| self.add_folder(home.into()), Ok)?;
        let path = self.folder(id).map(|f| f.path.clone()).unwrap_or_default();
        let known = self.files.get(&id).cloned().unwrap_or_default();
        Ok(self.found(id, folder::scan(&path, known, None, |_, _| {})))
    }

    /// Copies single fonts into the library, unless they are in it. Returns the fingerprints of
    /// all of them, and what went wrong.
    pub fn join(&mut self, paths: &[PathBuf], home: &Path) -> (Vec<String>, Outcome) {
        let mut out = Outcome::default();
        let mut hashes = Vec::new();
        let to = home.join("Added");
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let font = folder::read(path, 0, 0, None);
            let why = match &font {
                None => Some("It can’t be opened now.".to_string()),
                Some(f) if f.faces.is_empty() => Some("The file is damaged, or it isn’t a font.".to_string()),
                Some(f) if self.places(&f.hash).is_empty() => {
                    let copied = fs::create_dir_all(&to).and_then(|()| fs::copy(path, free(&to, path)));
                    out.done += usize::from(copied.is_ok());
                    copied.err().map(|e| format!("It couldn’t be copied: {e}."))
                }
                Some(_) => None,
            };
            match (why, font) {
                (Some(why), _) => out.failed.push(Failure { name, why }),
                (None, font) => hashes.extend(font.map(|f| f.hash)),
            }
        }
        if out.done > 0 {
            match self.look_at_home(home) {
                Ok(seen) => out.failed.extend(seen.failed),
                Err(why) => out.failed.push(Failure { name: home.display().to_string(), why }),
            }
        }
        (hashes, out)
    }

    /// Forgets a folder. The files stay where they are, and its fonts are turned off.
    pub fn forget_folder(&mut self, id: u32) -> Outcome {
        let gone: BTreeSet<String> =
            self.files.remove(&id).unwrap_or_default().into_iter().map(|f| f.hash).collect();
        self.choices.folders.retain(|f| f.id != id);
        let left: BTreeSet<&str> = self.all().map(|f| f.hash.as_str()).collect();
        let off: Vec<String> = gone.into_iter().filter(|h| !left.contains(h.as_str())).collect();
        self.turn_off(&off)
    }

    pub fn all(&self) -> impl Iterator<Item = &FontFile> {
        self.files.values().flatten()
    }

    /// Every place the same font is in, the ones that answer first.
    pub fn places(&self, hash: &str) -> Vec<&FontFile> {
        let mut found: Vec<(bool, &FontFile)> = self
            .choices
            .folders
            .iter()
            .flat_map(|folder| {
                let files = self.files.get(&folder.id).into_iter().flatten();
                files.filter(|f| f.hash == hash).map(|f| (folder.state != State::Here || folder.can_leave, f))
            })
            .collect();
        found.sort_by_key(|(away, _)| *away);
        found.into_iter().map(|(_, f)| f).collect()
    }

    fn is_from_away(&self, file: &Path) -> bool {
        self.choices.folders.iter().any(|f| f.can_leave && file.starts_with(&f.path))
    }

    fn copy_of(&self, font: &FontFile) -> PathBuf {
        self.data.join("copies").join(format!("{}.{}", font.hash, font.extension()))
    }

    /// The font's bytes, from wherever they can be had now.
    pub fn bytes(&self, hash: &str) -> Option<Vec<u8>> {
        let places = self.places(hash);
        let copy = self.copy_of(places.first()?);
        if copy.is_file() {
            return fs::read(copy).ok();
        }
        let here = |f: &&&FontFile| {
            self.choices.folders.iter().any(|d| f.path.starts_with(&d.path) && d.state == State::Here)
        };
        fs::read(&places.iter().find(here)?.path).ok()
    }

    pub fn turn_on(&mut self, hashes: &[String]) -> Outcome {
        let mut out = Outcome::default();
        for hash in hashes {
            if self.choices.on.contains_key(hash) {
                continue;
            }
            let Some(font) = self.places(hash).first().map(|f| (*f).clone()) else { continue };
            match self.start(&font) {
                Ok(on) => {
                    self.choices.on.insert(hash.clone(), on);
                    out.done += 1;
                }
                Err(why) => out.failed.push(Failure { name: title(&font), why }),
            }
        }
        if out.done > 0 {
            self.desk.announce();
        }
        out
    }

    fn start(&self, font: &FontFile) -> Result<On, String> {
        if font.is_web() {
            return Err("It is a web font, made for browsers only.".into());
        }
        if font.faces.is_empty() {
            return Err("The file is damaged.".into());
        }
        let mut file = font.path.clone();
        // A font on a drive that leaves would vanish from open documents, or keep the drive
        // from being let go, so the system gets a copy that stays.
        if self.is_from_away(&file) {
            let copy = self.copy_of(font);
            if !copy.is_file() {
                let away = |_| "Its drive is away, and there is no copy on this computer yet.".to_string();
                let data = fs::read(&file).map_err(away)?;
                saved_file::write(&copy, &data)
                    .map_err(|e| format!("It couldn’t be copied to this computer: {e}."))?;
            }
            file = copy;
        } else if !file.is_file() {
            return Err("The file isn’t where it was.".into());
        }
        // The fingerprint tells two fonts of the same name apart.
        let name = format!("{} {}", title(font), &font.hash[..6]);
        let entry = self.desk.turn_on(&file, &name).map_err(|e| format!("{e}."))?;
        Ok(On { entry, file })
    }

    pub fn turn_off(&mut self, hashes: &[String]) -> Outcome {
        let mut out = Outcome::default();
        for hash in hashes {
            let Some(on) = self.choices.on.get(hash) else { continue };
            match self.desk.turn_off(&on.entry, &on.file) {
                Ok(()) => {
                    self.choices.on.remove(hash);
                    out.done += 1;
                }
                Err(e) => out.failed.push(Failure { name: on.entry.clone(), why: format!("{e}.") }),
            }
        }
        if out.done > 0 {
            self.desk.announce();
        }
        out
    }

    /// Takes in what a scan found, and puts right whatever that changes.
    pub fn found(&mut self, id: u32, found: Found) -> Outcome {
        let Some(folder) = self.choices.folders.iter_mut().find(|f| f.id == id) else {
            return Outcome::default();
        };
        folder.state = found.state;
        if found.state == State::Here {
            folder.seen = crate::now();
            // Unplugged and back, it can say again what it is.
            folder.can_leave = folder::can_leave(&folder.path);
        }
        let is_auto = folder.is_auto && found.state == State::Here;
        let before: BTreeSet<String> =
            self.files.get(&id).into_iter().flatten().map(|f| f.hash.clone()).collect();
        let new: Vec<String> = found
            .files
            .iter()
            .filter(|f| !f.is_web() && !f.faces.is_empty() && !before.contains(&f.hash))
            .map(|f| f.hash.clone())
            .collect();
        self.files.insert(id, found.files);
        let mut out = self.settle();
        if is_auto {
            let on = self.turn_on(&new);
            out.done += on.done;
            out.failed.extend(on.failed);
        }
        out
    }

    /// Makes the system agree with what should be on: fonts whose file moved, that something
    /// else turned off, or that are gone for good.
    pub fn settle(&mut self) -> Outcome {
        let mut out = Outcome::default();
        for (hash, on) in self.choices.on.clone() {
            let places = self.places(&hash);
            let is_known =
                places.iter().any(|f| f.path == on.file) || !places.is_empty() && self.copy_is(&on.file);
            if is_known && (on.file.is_file() || self.is_away(&on.file)) {
                // Another font manager, or a cleaner, may have thrown it out of the system's list.
                if on.file.is_file()
                    && !self.desk.is_on(&on.entry, &on.file)
                    && let Some(font) = places.first().map(|f| (*f).clone())
                    && let Ok(new) = self.start(&font)
                {
                    self.choices.on.insert(hash, new);
                    out.done += 1;
                }
                continue;
            }
            let font = places.first().map(|f| (*f).clone());
            let _ = self.desk.turn_off(&on.entry, &on.file);
            self.choices.on.remove(&hash);
            out.done += 1;
            match font.map(|f| (self.start(&f), title(&f))) {
                Some((Ok(new), _)) => {
                    self.choices.on.insert(hash, new);
                }
                Some((Err(why), name)) => out.failed.push(Failure { name, why }),
                None => {}
            }
        }
        if out.done > 0 {
            self.desk.announce();
        }
        out
    }

    fn copy_is(&self, file: &Path) -> bool {
        file.starts_with(self.data.join("copies"))
    }

    fn is_away(&self, file: &Path) -> bool {
        self.choices.folders.iter().any(|f| f.state != State::Here && file.starts_with(&f.path))
    }

    pub fn set_auto(&mut self, id: u32, is_auto: bool) -> Outcome {
        let Some(folder) = self.choices.folders.iter_mut().find(|f| f.id == id) else {
            return Outcome::default();
        };
        folder.is_auto = is_auto;
        if !is_auto {
            return Outcome::default();
        }
        let files = self.files.get(&id).into_iter().flatten();
        let all: Vec<String> =
            files.filter(|f| !f.is_web() && !f.faces.is_empty()).map(|f| f.hash.clone()).collect();
        self.turn_on(&all)
    }
}

pub fn title(font: &FontFile) -> String {
    match font.faces.first() {
        Some(face) => format!("{} {}", face.family, face.style),
        None => font.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
    }
}

impl Library {
    /// Which fonts have a copy on this computer.
    pub fn copies(&self) -> BTreeSet<String> {
        let files = fs::read_dir(self.data.join("copies")).into_iter().flatten().filter_map(Result::ok);
        files.filter_map(|e| Some(e.path().file_stem()?.to_string_lossy().into_owned())).collect()
    }

    pub fn copies_folder(&self) -> PathBuf {
        self.data.join("copies")
    }

    pub fn drawings_folder(&self) -> PathBuf {
        self.data.join("drawings")
    }
}
