//! A note is readable before the kit's fonts came: the page draws its characters with a font of its system
//! (engine contract E9c). A test binary of its own, in one test: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_note_kit::NoteDocument;

#[test]
fn a_note_shows_its_text_before_its_fonts_came() {
    kition_note_fonts::fonts_from_package();
    let note = NoteDocument::open("Text.md", "# Word \u{4e00}\u{4e8c}\n\nAbcde\n".as_bytes()).unwrap();
    let picture = || note.render(0.0, 0.0, 1.0, 816, 300).unwrap();
    let (blank, revision, wanted) = (picture(), note.revision(), note.package_resources());
    assert_eq!(wanted, ["fonts/inter/Inter-Variable.ttf", "fonts/droid-sans-fallback/DroidSansFallbackFull.ttf"]);

    let texts = note.interim_text();
    let said: Vec<_> = texts.iter().map(|text| (text.path.as_str(), text.weight >= 600, text.characters.as_str())).collect();
    assert_eq!(said, [(wanted[0].as_str(), false, "Abcde"), (wanted[0].as_str(), true, "Word"), (wanted[1].as_str(), false, "\u{4e00}\u{4e8c}")]);
    for text in &texts {
        let boxes: Vec<i32> =
            text.characters.chars().flat_map(|c| [i32::try_from(u32::from(c)).unwrap(), 1024, 1, 4, 0, 0, 0, 1024, 900, 1024, 900, 0]).collect();
        assert!(NoteDocument::add_interim_glyphs(&text.path, text.weight, &boxes));
        assert!(!NoteDocument::add_interim_glyphs("instruments/piano.opus", 400, &boxes));
    }
    assert!(note.interim_text().is_empty());
    assert!(picture() != blank, "the text is there");
    assert!(note.revision() > revision, "and the page draws it again");
    assert_eq!(note.package_resources(), wanted, "its fonts are still wanted");
}
