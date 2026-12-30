mod common;

use std::fs;

use common::{SANS, desk, font, place, put, scan};
use engraving_kit::library::Library;
use engraving_kit::system::{Installed, Origin};
use engraving_kit::take::{Job, read, work};

#[test]
fn an_installed_font_moves_to_the_library_and_can_go_back() {
    let at = place("take");
    let mut lib = Library::open(at.join("data"), desk(&at));
    let old = put(&at.join("system"), "Alpha.ttf", &font("Alpha", "Regular", SANS));
    let entry = lib.desk.turn_on(&old, "Alpha Regular").unwrap();
    let was = Installed { entry: entry.clone(), path: old.clone(), origin: Origin::User, who: None };
    let home = at.join("home");
    let (fonts, _) = read(vec![was]);
    let out = lib.take(fonts, &home, true, &at.join("jobs.json"));
    assert_eq!((out.done, out.failed.len()), (1, 0));
    assert!(!old.exists() && home.join("Alpha.ttf").is_file());
    assert!(!lib.desk.is_on(&entry, &old));
    let (hash, on) = lib.choices.on.iter().next().map(|(h, o)| (h.clone(), o.clone())).unwrap();
    assert!(on.file == home.join("Alpha.ttf") && lib.desk.is_on(&on.entry, &on.file));

    lib.put_back(&hash, &entry, &at.join("jobs.json")).unwrap();
    assert!(old.is_file() && lib.desk.is_on(&entry, &old));
    assert!(lib.choices.on.is_empty() && lib.choices.taken.is_empty());
}

#[test]
fn another_managers_font_stays_where_it_is() {
    let at = place("manager");
    let mut lib = Library::open(at.join("data"), desk(&at));
    let theirs = put(&at.join("theirs"), "Beta.ttf", &font("Beta", "Regular", SANS));
    let id = lib.add_folder(at.join("theirs")).unwrap();
    scan(&mut lib, id);
    let entry = lib.desk.turn_on(&theirs, "Beta theirs").unwrap();
    let was = Installed { entry: entry.clone(), path: theirs.clone(), origin: Origin::Manager, who: None };
    let (fonts, _) = read(vec![was]);
    let out = lib.take(fonts, &at.join("home"), true, &at.join("jobs.json"));
    assert_eq!((out.done, out.failed.len()), (1, 0));
    assert!(theirs.is_file() && !lib.desk.is_on(&entry, &theirs));
    assert_eq!(lib.choices.on.values().next().unwrap().file, theirs);
    // Nothing had to move, so no folder was added either.
    assert_eq!(lib.choices.folders.len(), 1);
}

#[test]
fn two_files_with_one_name_both_arrive() {
    let at = place("names");
    let mut lib = Library::open(at.join("data"), desk(&at));
    let mut all = Vec::new();
    for (folder, family) in [("one", "Alpha"), ("two", "Beta")] {
        let path = put(&at.join(folder), "font.ttf", &font(family, "Regular", SANS));
        let entry = lib.desk.turn_on(&path, family).unwrap();
        all.push(Installed { entry, path, origin: Origin::User, who: None });
    }
    let out = lib.take(read(all).0, &at.join("home"), false, &at.join("jobs.json"));
    assert_eq!((out.done, lib.all().count(), lib.choices.on.len()), (2, 2, 0));
}

#[test]
fn what_the_system_came_with_is_never_taken() {
    let at = place("system");
    let mut lib = Library::open(at.join("data"), desk(&at));
    let path = put(&at.join("system"), "Own.ttf", &font("Own", "Regular", SANS));
    let was = |origin| Installed { entry: "Own".into(), path: path.clone(), origin, who: None };
    assert_eq!(read(vec![was(Origin::System)]).1, 1);
    let mut fonts = read(vec![was(Origin::User)]).0;
    fonts[0].0.origin = Origin::System;
    let out = lib.take(fonts, &at.join("home"), true, &at.join("jobs.json"));
    assert!(out.done == 0 && out.failed.len() == 1 && path.is_file());
}

/// The part that runs as an administrator only takes fonts out of the system's own folder,
/// whatever it is asked.
#[test]
fn the_administrators_half_refuses_everything_else() {
    let at = place("jobs");
    let file = put(&at, "Mine.ttf", &font("Mine", "Regular", SANS));
    let job = |from: &std::path::Path, to: &std::path::Path, is_back| Job {
        entry: "Mine".into(),
        from: from.into(),
        to: to.into(),
        is_back,
        done: None,
    };
    let jobs = vec![job(&file, &at.join("out.ttf"), false), job(&file, &at.join("in.ttf"), true)];
    let list = at.join("jobs.json");
    fs::write(&list, serde_json::to_vec(&jobs).unwrap()).unwrap();
    work(&list).unwrap();
    let done: Vec<Job> = serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
    assert!(done.iter().all(|j| matches!(j.done, Some(Err(_)))));
    assert!(file.is_file() && !at.join("out.ttf").exists() && !at.join("in.ttf").exists());
}
