mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use common::{desk, place, put};
use engraving_kit::icon_font::{Shape, shape};
use engraving_kit::icons::{gather, plain, safe};
use engraving_kit::library::Library;
use engraving_kit::sort::Kind;
use engraving_kit::{face, view};
use kurbo::{Point, Shape as _};

fn svg(inside: &str) -> Vec<u8> {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20">{inside}</svg>"#).into_bytes()
}

fn read(inside: &str) -> Shape {
    shape(&svg(inside), 1.0).unwrap()
}

/// Whether there is ink at a place of the icon's own 20 by 20 page.
fn ink(shape: &Shape, x: f64, y: f64) -> bool {
    shape.path.winding(Point::new(x * 50.0, 850.0 - y * 50.0)) != 0
}

const RING: &str = "M2 2H18V18H2Z M6 6H14V14H6Z";
const BACKWARDS: &str = "M2 2V18H18V2Z M6 6H14V14H6Z";

#[test]
fn holes_stay_holes_however_they_are_drawn() {
    for (path, rule, is_hole) in [
        (RING, "evenodd", true),
        (BACKWARDS, "evenodd", true),
        (BACKWARDS, "nonzero", true),
        (RING, "nonzero", false),
    ] {
        let s = read(&format!(r#"<path fill-rule="{rule}" d="{path}"/>"#));
        assert!(ink(&s, 4.0, 10.0), "{path} {rule}");
        assert_eq!(ink(&s, 10.0, 10.0), !is_hole, "{path} {rule}");
        assert!(!ink(&s, 1.0, 1.0));
        assert_eq!(s.width, 1000.0);
    }
}

#[test]
fn lines_become_shapes_and_can_be_thicker() {
    let line = r#"<path d="M4 10H16" stroke="currentColor" stroke-width="2" fill="none"/>"#;
    let s = read(line);
    assert!(s.is_lines && ink(&s, 10.0, 10.8) && !ink(&s, 10.0, 11.3));
    let bold = shape(&svg(line), 1.5).unwrap();
    assert!(ink(&bold, 10.0, 11.3) && !ink(&bold, 10.0, 11.7));
    assert!(!read(r#"<path d="M2 2h9v9h-9z"/>"#).is_lines);
}

#[test]
fn white_on_a_colour_is_a_hole_and_alone_it_is_the_icon() {
    let s = read(r##"<circle cx="10" cy="10" r="9" fill="#d00"/><path fill="#fff" d="M8 8h4v4h-4z"/>"##);
    assert!(ink(&s, 10.0, 3.0) && !ink(&s, 10.0, 10.0));
    let s = read(r##"<path fill="#fff" d="M8 8h4v4h-4z"/>"##);
    assert!(ink(&s, 10.0, 10.0));
}

#[test]
fn a_page_around_the_icon_changes_nothing_but_a_real_clip_cuts() {
    let with = |clip: &str| {
        read(&format!(
            r#"<defs><clipPath id="c">{clip}</clipPath></defs><g clip-path="url(#c)"><circle cx="10" cy="10" r="8"/></g>"#
        ))
    };
    let page = with(r#"<rect width="20" height="20" fill="white"/>"#);
    let free = read(r#"<circle cx="10" cy="10" r="8"/>"#);
    assert_eq!(page.path, free.path);
    let half = with(r#"<rect width="10" height="20"/>"#);
    assert!(ink(&half, 6.0, 10.0) && !ink(&half, 14.0, 10.0));
}

#[test]
fn what_a_font_cannot_hold_is_said() {
    let why = shape(&svg(r#"<text x="2" y="9">Hi</text>"#), 1.0).unwrap_err();
    assert!(why.contains("text"), "{why}");
    assert!(shape(b"hello", 1.0).is_err());
    assert!(shape(&svg(""), 1.0).unwrap_err().contains("nothing"));
    let s = read(r#"<path opacity=".2" fill-opacity=".2" d="M0 0h20v20H0z"/><path d="M8 8h4v4H8z"/>"#);
    assert!(s.left_out.contains("pale parts") && !ink(&s, 2.0, 2.0) && ink(&s, 10.0, 10.0));
}

fn box_of(size: u32) -> Vec<u8> {
    svg(&format!(r#"<path d="M1 1h{size}v{size}H1z"/>"#))
}

#[test]
fn names_and_styles_come_from_files_and_folders() {
    let at = place("gather");
    put(&at.join("one"), "Heart.svg", &box_of(4));
    put(&at.join("one"), "heart-fill.svg", &box_of(5));
    put(&at.join("one"), "oil-fill.svg", &box_of(6));
    put(&at.join("one"), "._heart.svg", b"mac");
    put(&at.join("one"), "note.txt", b"no");
    let found = gather(&[at.join("one")]);
    let names: BTreeSet<(String, Option<String>)> = found.into_iter().map(|f| (f.name, f.style)).collect();
    let own = |n: &str, s: Option<&str>| (n.to_string(), s.map(str::to_string));
    assert_eq!(
        names,
        BTreeSet::from([own("heart", None), own("heart", Some("Fill")), own("oil-fill", None)])
    );

    put(&at.join("two/bold"), "sun-bold.svg", &box_of(4));
    put(&at.join("two/thin"), "sun-thin.svg", &box_of(3));
    let found = gather(&[at.join("two")]);
    let names: Vec<(String, Option<String>)> = found.into_iter().map(|f| (f.name, f.style)).collect();
    assert_eq!(names, [own("sun", Some("Bold")), own("sun", Some("Thin"))]);
    // The same folder alone is simply the icons.
    assert_eq!(gather(&[at.join("two/bold")])[0].style, None);
    assert_eq!((plain("Árrow Left (2)"), plain("***")), ("rrow-left-2".into(), "icon".into()));
    assert_eq!((safe("a/b: c."), safe("..")), ("a-b- c".into(), "Icons".into()));
}

fn library(at: &std::path::Path) -> Library {
    Library::open(at.join("data"), desk(at))
}

#[test]
fn a_font_is_made_kept_and_made_again() {
    let at = place("make");
    let home = at.join("home");
    let icons: Vec<PathBuf> = ["star", "arrow", "arrow-left"]
        .iter()
        .enumerate()
        .map(|(i, n)| put(&at.join("svg"), &format!("{n}.svg"), &box_of(6 + i as u32)))
        .collect();
    let mut lib = library(&at);
    let (id, out) = lib.add_icons(None, "My icons", gather(&icons));
    assert_eq!((out.done, out.failed.len()), (3, 0));
    let out = lib.make_icons(id, &home).unwrap();
    assert!(out.failed.is_empty() && out.done == 1, "{out:?}");

    let path = home.join("Icon fonts/My icons/My icons-Regular.ttf");
    let data = std::fs::read(&path).unwrap();
    let fonts = face::fonts(&data);
    let facts = face::facts(&fonts[0]);
    assert!(facts.features.contains(&"liga".to_string()));
    let families = view::families(&lib);
    let own = families.iter().find(|f| f.name == "My icons").unwrap();
    assert_eq!(own.kinds, [Kind::Symbols]);
    assert!(own.fonts[0].is_on);
    assert_eq!(own.fonts[0].own, "\u{e000}\u{e001}\u{e002}");
    let css = std::fs::read_to_string(path.with_file_name("My icons.css")).unwrap();
    assert!(css.contains(r#".my-icons-arrow-left::before { content: "\e001"; }"#), "{css}");

    // One leaves, one is drawn anew, one is new. No code changes hands.
    let set = lib.icon_set(id).unwrap();
    set.icons.retain(|i| i.name != "arrow");
    set.name = "Signs".into();
    put(&at.join("svg"), "star.svg", &box_of(15));
    let more = [put(&at.join("svg"), "moon.svg", &box_of(3)), at.join("svg/star.svg")];
    lib.add_icons(Some(id), "", gather(&more));
    let codes: Vec<(String, u32)> =
        lib.icon_set(id).unwrap().icons.iter().map(|i| (i.name.clone(), i.code)).collect();
    assert_eq!(codes, [("arrow-left".into(), 0xe001), ("star".into(), 0xe002), ("moon".into(), 0xe003)]);
    lib.make_icons(id, &home).unwrap();
    let families = view::families(&lib);
    let names: Vec<(&str, bool)> = families.iter().map(|f| (f.name.as_str(), f.fonts[0].is_on)).collect();
    assert_eq!(names, [("Signs", true)]);
    assert!(at.join(format!("data/icons/before/{id}/My icons-Regular.ttf")).is_file());

    // Turned off by hand, it stays off when it is made again.
    let on: Vec<String> = lib.choices.on.keys().cloned().collect();
    lib.turn_off(&on);
    lib.icon_set(id).unwrap().icons.pop();
    lib.make_icons(id, &home).unwrap();
    assert!(lib.choices.on.is_empty());
}

#[test]
fn icons_of_lines_get_three_weights() {
    let at = place("weights");
    let line = svg(r#"<path d="M4 10H16" stroke="black" stroke-width="2" fill="none"/>"#);
    let icon = put(&at.join("svg"), "minus.svg", &line);
    let mut lib = library(&at);
    let (id, _) = lib.add_icons(None, "Lines", gather(&[icon]));
    lib.icon_set(id).unwrap().weights = true;
    assert_eq!(lib.make_icons(id, &at.join("home")).unwrap().done, 3);
    let family = view::families(&lib).pop().unwrap();
    let styles: Vec<(&str, u16)> = family.fonts.iter().map(|f| (f.style.as_str(), f.weight)).collect();
    assert_eq!(styles, [("Light", 300), ("Regular", 400), ("Bold", 700)]);
}

#[test]
fn single_fonts_join_once() {
    let at = place("join");
    let font = put(&at.join("downloads"), "Alpha.ttf", &common::font("Alpha", "Regular", common::SANS));
    let bad = put(&at.join("downloads"), "Bad.ttf", b"nothing");
    let mut lib = library(&at);
    let (hashes, out) = lib.join(&[font.clone(), bad], &at.join("home"));
    assert_eq!((hashes.len(), out.done, out.failed.len()), (1, 1, 1));
    assert!(at.join("home/Added/Alpha.ttf").is_file() && font.is_file());
    let (again, out) = lib.join(&[font], &at.join("home"));
    assert_eq!((again, out.done), (hashes, 0));
}
