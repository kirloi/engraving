mod common;

use std::fs;

use common::{Look, SANS, desk, font, place, put, scan};
use engraving_kit::folder::State;
use engraving_kit::library::Library;
use engraving_kit::sort::Kind;
use engraving_kit::view::families;

#[test]
fn what_mac_leaves_behind_is_no_font_and_damage_stops_nothing() {
    let at = place("read");
    put(&at.join("fonts"), "a.ttf", &font("Alpha", "Regular", SANS));
    put(&at.join("fonts"), "._a.ttf", b"Mac OS X");
    put(&at.join("fonts"), "broken.otf", b"OTTO and then nothing");
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(at.join("fonts")).unwrap();
    scan(&mut lib, id);
    assert_eq!(lib.files[&id].len(), 2);
    assert_eq!(families(&lib).len(), 1);
    let broken = lib.all().find(|f| f.faces.is_empty()).unwrap().hash.clone();
    assert_eq!(lib.turn_on(&[broken]).failed.len(), 1);
}

#[test]
fn a_drive_that_is_away_loses_nothing() {
    let at = place("away");
    let drive = at.join("drive");
    put(&drive.join("Alpha"), "a.ttf", &font("Alpha", "Regular", SANS));
    put(&drive, "b.ttf", &font("Beta", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(drive.clone()).unwrap();
    scan(&mut lib, id);
    lib.choices.folders[0].can_leave = true;
    let hash = |lib: &Library, name: &str| lib.all().find(|f| f.path.ends_with(name)).unwrap().hash.clone();
    let (a, b) = (hash(&lib, "a.ttf"), hash(&lib, "b.ttf"));
    assert_eq!(lib.turn_on(std::slice::from_ref(&a)).done, 1);
    // The system uses a copy, so the drive can go.
    let on = lib.choices.on[&a].clone();
    assert!(on.file.starts_with(at.join("data")) && on.file.is_file());

    fs::rename(&drive, at.join("unplugged")).unwrap();
    scan(&mut lib, id);
    assert_eq!(lib.folder(id).unwrap().state, State::Away);
    assert_eq!(lib.files[&id].len(), 2);
    assert!(lib.desk.is_on(&on.entry, &on.file));
    assert!(lib.bytes(&a).is_some() && lib.bytes(&b).is_none());
    // Beta can't be opened, but there is still a drawing of its name.
    assert!(fs::read_to_string(lib.drawings_folder().join(format!("{b}.svg"))).unwrap().starts_with("<svg"));
    let seen = families(&lib);
    assert!(seen[0].fonts[0].is_kept && seen[1].fonts[0].is_away && !seen[1].fonts[0].is_kept);
    // One that was never copied says why it can't be turned on.
    assert!(lib.turn_on(std::slice::from_ref(&b)).failed[0].why.contains("drive is away"));

    // Where a drive appears there is often an empty folder while it is gone.
    fs::create_dir(&drive).unwrap();
    scan(&mut lib, id);
    assert_eq!((lib.folder(id).unwrap().state, lib.files[&id].len()), (State::Empty, 2));

    fs::rename(&drive, at.join("empty")).unwrap();
    fs::rename(at.join("unplugged"), &drive).unwrap();
    scan(&mut lib, id);
    assert_eq!((lib.folder(id).unwrap().state, lib.files[&id].len()), (State::Here, 2));
    assert!(lib.choices.on.contains_key(&a));
}

#[test]
fn a_font_that_moves_stays_on_and_one_that_is_gone_goes_off() {
    let at = place("move");
    let fonts = at.join("fonts");
    let old = put(&fonts, "a.ttf", &font("Alpha", "Regular", SANS));
    put(&fonts, "b.ttf", &font("Beta", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(fonts.clone()).unwrap();
    scan(&mut lib, id);
    let hash = lib.all().find(|f| f.path == old).unwrap().hash.clone();
    lib.turn_on(std::slice::from_ref(&hash));
    fs::create_dir(fonts.join("sorted")).unwrap();
    fs::rename(&old, fonts.join("sorted/new.ttf")).unwrap();
    scan(&mut lib, id);
    let on = lib.choices.on[&hash].clone();
    assert!(on.file.ends_with("new.ttf") && lib.desk.is_on(&on.entry, &on.file));

    fs::rename(fonts.join("sorted/new.ttf"), at.join("elsewhere.ttf")).unwrap();
    scan(&mut lib, id);
    assert!(lib.choices.on.is_empty() && !lib.desk.is_on(&on.entry, &on.file));
}

#[test]
fn what_another_program_turned_off_comes_back_on() {
    let at = place("settle");
    put(&at.join("fonts"), "a.ttf", &font("Alpha", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(at.join("fonts")).unwrap();
    scan(&mut lib, id);
    let hash = lib.all().next().unwrap().hash.clone();
    lib.turn_on(std::slice::from_ref(&hash));
    let on = lib.choices.on[&hash].clone();
    lib.desk.turn_off(&on.entry, &on.file).unwrap();
    lib.settle();
    let on = &lib.choices.on[&hash];
    assert!(lib.desk.is_on(&on.entry, &on.file));
}

#[test]
fn choices_and_fonts_are_there_the_next_time() {
    let at = place("saved");
    put(&at.join("fonts"), "a.ttf", &font("Alpha", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(at.join("fonts")).unwrap();
    scan(&mut lib, id);
    let hash = lib.all().next().unwrap().hash.clone();
    lib.turn_on(&[hash]);
    lib.choices.kinds.insert("alpha".into(), vec![Kind::Scifi]);
    lib.save().unwrap();
    lib.save_index().unwrap();
    let again = Library::open(at.join("data"), desk(&at));
    assert_eq!((again.choices.on.len(), again.all().count()), (1, 1));
    let seen = families(&again);
    assert!(seen[0].is_corrected && seen[0].kinds == [Kind::Scifi] && seen[0].fonts[0].is_on);
}

#[test]
fn folders_that_turn_on_by_themselves_only_do_so_for_new_fonts() {
    let at = place("auto");
    let fonts = at.join("fonts");
    put(&fonts, "a.ttf", &font("Alpha", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(fonts.clone()).unwrap();
    scan(&mut lib, id);
    assert!(lib.choices.on.is_empty());
    lib.set_auto(id, true);
    let a = lib.choices.on.keys().next().unwrap().clone();
    lib.turn_off(&[a]);
    put(&fonts, "b.ttf", &font("Beta", "Regular", SANS));
    scan(&mut lib, id);
    // Beta came in. Alpha was turned off by hand, and stays off.
    assert_eq!(lib.choices.on.len(), 1);
}

#[test]
fn a_folder_inside_another_is_not_shown_twice() {
    let at = place("inside");
    put(&at.join("all/one"), "a.ttf", &font("Alpha", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let one = lib.add_folder(at.join("all/one")).unwrap();
    scan(&mut lib, one);
    let all = lib.add_folder(at.join("all")).unwrap();
    scan(&mut lib, all);
    assert_eq!((lib.choices.folders.len(), lib.all().count()), (1, 1));
    assert!(lib.add_folder(at.join("all/one")).is_err());
}

#[test]
fn styles_in_family_names_join_only_when_there_is_something_to_join() {
    let at = place("names");
    let fonts = at.join("fonts");
    put(&fonts, "1.ttf", &font("Future", "Regular", SANS));
    put(&fonts, "2.ttf", &font("Future Light", "Regular", Look { stem: 40.0, weight: 300, ..SANS }));
    put(&fonts, "3.ttf", &font("Cooper Black", "Regular", SANS));
    // The same font again, as another file.
    put(&fonts.join("copy"), "4.ttf", &font("Future", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), desk(&at));
    let id = lib.add_folder(fonts).unwrap();
    scan(&mut lib, id);
    let seen = families(&lib);
    let names: Vec<_> = seen.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Cooper Black", "Future"]);
    let styles: Vec<_> = seen[1].fonts.iter().map(|f| (f.style.as_str(), f.places.len())).collect();
    assert_eq!(styles, [("Light", 1), ("Regular", 2)]);
}
