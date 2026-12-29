//! Text drawn with a font of the page's system until the kit's came (engine contract E9c). A test binary of
//! its own, in one test: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_fontbook::interim::EM;
use kition_note_fonts::{
    Family, PACKAGE, REGULAR, add_interim_glyphs, add_package_font, embolden, fonts_from_package, interim_text, metrics, outline, package_wants,
    revision, shape, upem,
};
use kurbo::Shape;

const INTER: &str = "inter/Inter-Variable.ttf";
const DROID: &str = "droid-sans-fallback/DroidSansFallbackFull.ttf";
const EMOJI: &str = "noto-color-emoji/Noto-COLRv1.ttf";

/// Each character as the page draws it: a box half an em high, half an em wide.
fn drawn(characters: &str) -> Vec<i32> {
    let half = EM / 2;
    characters.chars().flat_map(|c| [i32::try_from(u32::from(c)).unwrap(), half, 1, 4, 0, 0, 0, half, half, half, half, 0]).collect()
}

fn asked() -> Vec<(&'static str, u16, String)> {
    interim_text().into_iter().map(|text| (text.file, text.weight, text.characters)).collect()
}

#[test]
fn a_text_is_drawn_before_its_font_came() {
    fonts_from_package();
    let empty = |runs: &[kition_note_fonts::Run], weight| {
        runs.iter()
            .flat_map(|run| run.glyphs.iter().map(move |glyph| (run.face, glyph.id)))
            .all(|(face, id)| outline(face, weight, id).elements().is_empty())
    };
    let before = shape("Hi \u{4e09} \u{1F600}", Family::Sans, REGULAR);
    assert!(empty(&before, REGULAR));
    shape("\u{4e09}H", Family::Sans, 700);
    // A picture has its own colours, and waits for its font; Chinese has one weight.
    let wanted = [(INTER, 400, "Hi".to_owned()), (INTER, 700, "H".to_owned()), (DROID, 400, "\u{4e09}".to_owned())];
    assert_eq!(asked(), wanted);

    let was = revision();
    assert!(
        add_interim_glyphs(INTER, 400, &drawn("Hi"))
            && add_interim_glyphs(INTER, 700, &drawn("H"))
            && add_interim_glyphs(DROID, 400, &drawn("\u{4e09}"))
    );
    assert!(revision() > was, "what was laid out is laid out again");
    assert_eq!(asked(), []);
    assert_eq!(package_wants(), [INTER, DROID, EMOJI], "the files are wanted as before");

    let text = shape("Hi \u{4e09}", Family::Sans, REGULAR);
    let inter = PACKAGE.iter().find(|font| font.file == INTER).unwrap();
    for (glyph, c) in text[0].glyphs.iter().zip("Hi ".chars()) {
        assert_eq!(glyph.advance, f32::from(inter.advance(c, 400).unwrap()), "as wide as the font to come has {c:?}");
    }
    assert_eq!((text[0].upem, upem(text[0].face)), (2048.0, 2048.0));
    assert_eq!(text[1].glyphs[0].advance, text[1].upem, "Chinese fills its square");
    // The box fills the width of its character and half an em of height, y down.
    let half = outline(text[0].face, REGULAR, text[0].glyphs[0].id).bounding_box();
    assert_eq!((half.y0, half.y1, half.x1), (-1024.0, 0.0, f64::from(text[0].glyphs[0].advance)));
    // Bold is drawn bold by the page, and as wide as it will be; Chinese is made bold as with its file.
    let bold = shape("H\u{4e09}", Family::Sans, 700);
    assert_eq!(bold[0].glyphs[0].advance, f32::from(inter.advance('H', 700).unwrap()));
    assert!(!empty(&bold, 700));
    assert_eq!(embolden(bold[0].face, 700), 0.0);
    assert!(embolden(bold[1].face, 700) > 0.0);

    // What was not drawn has its room, and is asked for.
    let more = shape("Ho", Family::Sans, REGULAR);
    assert!(more[0].glyphs[1].advance > 0.0 && outline(more[0].face, REGULAR, more[0].glyphs[1].id).elements().is_empty());
    assert_eq!(asked(), [(INTER, 400, "o".to_owned())]);
    assert!(add_interim_glyphs(INTER, 400, &drawn("o")));
    assert_eq!(shape("Hi", Family::Sans, REGULAR)[0].glyphs, text[0].glyphs[..2], "the glyphs of before are where they were");

    // The lines stand where they will with the font itself.
    let line = metrics(Family::Sans);
    let checkout = std::env::var_os("KITION_RESOURCES_DIR")
        .map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources"), Into::into);
    let Ok(file) = std::fs::read(checkout.join("fonts").join(INTER)) else {
        eprintln!("skipped the rest: no kition-resources checkout (set KITION_RESOURCES_DIR)");
        return;
    };
    assert_eq!(add_package_font(INTER, file), 1);
    assert_eq!(metrics(Family::Sans), line);
    let real = shape("Hi", Family::Sans, REGULAR);
    assert_eq!(
        real[0].glyphs.iter().map(|glyph| glyph.advance).collect::<Vec<_>>(),
        text[0].glyphs[..2].iter().map(|glyph| glyph.advance).collect::<Vec<_>>()
    );
    assert_ne!(outline(real[0].face, REGULAR, real[0].glyphs[0].id).bounding_box(), half, "drawn with the font itself");
    assert!(!add_interim_glyphs(INTER, 400, &drawn("x")), "too late");
}
