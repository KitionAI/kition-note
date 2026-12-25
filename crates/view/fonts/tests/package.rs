//! The fonts of the package, before their files are here (engine contract E9c). A test binary of its
//! own, in one test: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_fontbook::packaged::describe;
use kition_note_fonts::{
    Family, PACKAGE, REGULAR, add_package_font, color_steps, fonts_from_package, metrics, need_for, outline, package_wants, revision, shape,
};

const INTER: &str = "inter/Inter-Variable.ttf";
const DROID: &str = "droid-sans-fallback/DroidSansFallbackFull.ttf";
const NANUM: &str = "nanum-gothic/NanumGothic-Regular.ttf";
const EMOJI: &str = "noto-color-emoji/Noto-COLRv1.ttf";

fn read(file: &str) -> Option<Vec<u8>> {
    let checkout = std::env::var_os("KITION_RESOURCES_DIR")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources"), PathBuf::from);
    std::fs::read(checkout.join("fonts").join(file)).ok()
}

#[test]
fn a_file_is_asked_for_once_a_text_needs_it() {
    if PACKAGE.iter().any(|font| read(font.file).is_none()) {
        eprintln!("skipped: no kition-resources checkout (set KITION_RESOURCES_DIR)");
        return;
    }
    let files: Vec<&str> = PACKAGE.iter().map(|font| font.file).collect();
    for font in PACKAGE {
        assert!(describe(font.file, &read(font.file).unwrap()).unwrap() == **font, "{} is described as it is", font.file);
    }

    fonts_from_package();
    assert!(package_wants().is_empty(), "nothing is laid out");
    need_for("A plan, 2026");
    assert_eq!(package_wants(), [INTER]);

    // Text whose face is not here has room and is not drawn; the face it is in is the one it
    // will be in.
    let before = shape("Hello 世界 한국 \u{1F600}", Family::Sans, REGULAR);
    assert_eq!(before.iter().map(|run| run.glyphs.len()).sum::<usize>(), "Hello 世界 한국 \u{1F600}".chars().count());
    assert!(
        before.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.advance > 0.0 && outline(run.face, REGULAR, glyph.id).elements().is_empty()))
    );
    assert_eq!(package_wants(), [INTER, DROID, NANUM, EMOJI]);
    shape("let x = 1;", Family::Mono, REGULAR);
    assert_eq!(package_wants(), files);

    // The files in another order than the package's: each takes its place.
    let guessed = metrics(Family::Sans);
    for file in files.iter().rev().filter(|file| **file != NANUM) {
        let was = revision();
        assert_eq!(add_package_font(file, read(file).unwrap()), 1);
        assert!(revision() > was, "what was laid out is laid out again");
        assert_eq!(add_package_font(file, read(file).unwrap()), 0, "once");
    }
    assert_ne!(metrics(Family::Sans), guessed);
    // One that cannot be read leaves its text to the others.
    assert_eq!(add_package_font(NANUM, Vec::new()), 0);
    assert_eq!(add_package_font("Arial.ttf", Vec::new()), 0, "no file of the package");
    assert!(package_wants().is_empty());
    let after = shape("Hello 世界 \u{1F600}", Family::Sans, REGULAR);
    assert_eq!(after.iter().map(|run| run.face).collect::<Vec<_>>(), [before[0].face, before[1].face, before[3].face]);
    assert!(after.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.id != 0)));
    for (room, glyph) in before[1].glyphs.iter().zip(&after[1].glyphs).take(2) {
        assert_eq!(room.advance / before[1].upem, glyph.advance / after[1].upem, "Chinese had the room it takes");
    }
    assert!(color_steps(after[2].face, after[2].glyphs[0].id).is_some());
    let korean = shape("한", Family::Sans, REGULAR);
    assert_eq!(korean[0].face, after[0].face, "drawn as a character no face has");
    assert!(package_wants().is_empty(), "and not asked for again");
}
