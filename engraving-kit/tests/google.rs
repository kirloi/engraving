//! What Google sends, without asking it.

use engraving_kit::google::{address, families, parts};
use engraving_kit::sort::Kind;

const LIST: &str = r#")]}'
{"familyMetadataList":[
 {"family":"Later","category":"Handwriting","fonts":{"400":{}},"axes":[],"designers":["A B"],"popularity":9,"dateAdded":"2020-01-01"},
 {"family":"Roboto Slab","category":"Serif","stroke":"Slab Serif","classifications":["Display"],"fonts":{"700":{},"400i":{},"400":{}},"axes":[{"tag":"wght"}],"designers":[],"popularity":2},
 {"family":"Closed","category":"Serif","fonts":{"400":{}},"isOpenSource":false}]}"#;

#[test]
fn the_list_is_read_most_used_first() {
    let list = families(LIST.as_bytes()).unwrap();
    let names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Roboto Slab", "Later"]);
    assert_eq!(list[0].kinds, [Kind::Serif, Kind::Slab, Kind::Display]);
    assert_eq!(list[0].styles, ["400", "700", "400i"]);
    assert_eq!(list[1].kinds, [Kind::Script]);
    assert!(families(b"<html>").is_none() && families(b"{}").is_none());
}

const FILES: &str = r#")]}'
{"manifest":{"files":[{"filename":"OFL.txt","contents":"Free"},{"filename":"run.exe","contents":"x"}],
"fileRefs":[{"filename":"static/A-Bold.ttf","url":"https://fonts.gstatic.com/s/b.ttf"},
{"filename":"../../A[wght].ttf","url":"https://fonts.gstatic.com/s/v.ttf"},
{"filename":"Evil.ttf","url":"https://example.com/e.ttf"}]}}"#;

#[test]
fn a_family_comes_once_and_only_from_google() {
    let one = parts(FILES.as_bytes(), false).unwrap();
    assert_eq!(one.fonts, [("A[wght].ttf".into(), "https://fonts.gstatic.com/s/v.ttf".into())]);
    assert_eq!(one.texts, [("OFL.txt".into(), "Free".into())]);
    let each = parts(FILES.as_bytes(), true).unwrap();
    assert_eq!(each.fonts, [("A-Bold.ttf".into(), "https://fonts.gstatic.com/s/b.ttf".into())]);
    assert_eq!(
        address("src: url(https://fonts.gstatic.com/l/x) f"),
        Some("https://fonts.gstatic.com/l/x".into())
    );
    assert_eq!(address("src: url(https://example.com/x)"), None);
}

/// Asks the real one. By hand: cargo test --test google -- --ignored
#[test]
#[ignore]
fn google_still_answers_like_this() {
    let at = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("google-{}", std::process::id()));
    let list = engraving_kit::google::list(&at.join("list.json")).unwrap();
    assert!(list.len() > 1500);
    // Every tenth of the most used, and the odd ones: only one weight, italics, spaces.
    for family in list.iter().step_by(150) {
        let data = engraving_kit::google::look(&family.name, &family.styles[0], "Ag é").unwrap();
        assert!(!engraving_kit::face::fonts(&data).is_empty(), "{}", family.name);
    }
    for (name, each) in [("Space Grotesk", false), ("Space Grotesk", true), ("Lobster", false)] {
        let files = engraving_kit::google::get(name, each, &at.join(each.to_string()), |_, _| {}).unwrap();
        assert!(files.iter().all(|f| f.is_file()), "{name}");
        println!("{name} {each}: {files:?}");
    }
}
