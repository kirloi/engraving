mod common;

use common::{Look, SANS, font, khmer, pictures};
use engraving_kit::face::{face, fonts};
use engraving_kit::sort::{Kind, family, kinds};

fn of(data: Vec<u8>) -> Vec<Kind> {
    kinds(&face(&fonts(&data)[0]).unwrap())
}

#[test]
fn each_shape_finds_its_compartment() {
    use Kind::*;
    assert_eq!(of(font("Plain", "Regular", SANS)), [Sans]);
    assert_eq!(of(font("Feet", "Regular", Look { serif: 70.0, ..SANS })), [Serif]);
    assert_eq!(of(font("Boots", "Regular", Look { serif: 70.0, foot: 80.0, ..SANS })), [Slab]);
    assert_eq!(of(font("Code", "Regular", Look { mono: true, ..SANS })), [Sans, Mono]);
    let block =
        of(font("Brick", "Regular", Look { stem: 210.0, wide: 560.0, round: 0.3, weight: 900, ..SANS }));
    assert!(block.contains(&Block) && block.contains(&Display), "{block:?}");
    let ship = of(font("Ship", "Regular", Look { wide: 720.0, round: 0.25, ..SANS }));
    assert!(ship.contains(&Scifi) && !ship.contains(&Block), "{ship:?}");
    assert_eq!(of(pictures("Dots")), [Symbols]);
}

#[test]
fn a_font_for_another_script_is_no_font_of_symbols() {
    let data = khmer("Angkor");
    let read = face(&fonts(&data)[0]).unwrap();
    assert_eq!(kinds(&read), [Kind::Sans]);
    // It shows itself with its letters, not with its points and commas.
    assert_eq!(read.own.chars().next(), Some('\u{1780}'));
    assert_eq!(of(khmer("Angkor Serif")), [Kind::Serif]);
}

#[test]
fn a_heavy_weight_makes_no_block_of_a_text_family() {
    let light = [Kind::Sans];
    let heavy = [Kind::Sans, Kind::Display, Kind::Block];
    let all: [&[Kind]; 3] = [&light, &heavy, &heavy];
    assert!(!family(all.into_iter(), &light).contains(&Kind::Block));
    assert!(family(all.into_iter(), &heavy).contains(&Kind::Block));
}

#[test]
fn a_name_only_counts_as_a_whole_word() {
    // "Handel" is not a hand, "Startling" no star.
    assert_eq!(of(font("Handel", "Regular", SANS)), [Kind::Sans]);
    assert!(of(font("Anna Handwriting", "Regular", SANS)).contains(&Kind::Script));
}
