//! The page has the kit's fonts as files (engine contract E9c): a note is drawn as with every one of
//! them in memory, and loads only those its text needs. A test binary of its own, in one test: fonts
//! are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_note_kit::NoteDocument;
use serde_json::json;

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for NoteDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    NoteDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

fn read(file: &str) -> Option<Vec<u8>> {
    let checkout = std::env::var_os("KITION_RESOURCES_DIR")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-resources"), PathBuf::from);
    std::fs::read(checkout.join("fonts").join(file)).ok()
}

/// Gives the engine what it asks for until it needs nothing new, as the editor does before it shows
/// a note: the files of each time it asked.
fn settle(note: &NoteDocument) -> Vec<Vec<String>> {
    let mut rounds = Vec::new();
    loop {
        let files = note.fonts_wanted();
        if files.is_empty() {
            return rounds;
        }
        for file in &files {
            assert!(give_font(file, read(file).unwrap()), "{file}");
        }
        rounds.push(files);
    }
}

fn picture(note: &NoteDocument) -> Vec<u8> {
    note.render(0.0, 0.0, 1.0, 816, 900).unwrap()
}

#[test]
fn a_note_loads_the_fonts_its_text_needs_and_looks_as_with_all_of_them() {
    if kition_note_fonts::PACKAGE.iter().any(|font| read(font.file).is_none()) {
        eprintln!("skipped: no kition-resources checkout (set KITION_RESOURCES_DIR)");
        return;
    }
    kition_note_fonts::fonts_from_package();
    let open = |text: &str| NoteDocument::open("Plan.md", text.as_bytes()).unwrap();

    let mut english = open("# Plan\n\nSales grew by 12%, *twice* as fast.\n\n- one\n- [ ] two\n");
    let blank = picture(&english);
    assert_eq!(settle(&english), [["inter/Inter-Variable.ttf"]]);
    assert!(picture(&english) != blank, "the text is drawn once its font is here");

    // Written later: the font comes, and the note is drawn with it.
    let (text, revision) = (picture(&english), english.revision());
    english.execute("text.insert", json!({ "text": "计划 ", "at": 2 })).unwrap();
    assert_eq!(settle(&english), [["droid-sans-fallback/DroidSansFallbackFull.ttf"]]);
    assert!(english.revision() > revision && picture(&english) != text);

    // Code, an emoji and Korean at once: one round, so the note is laid out once.
    let mixed = open("Run `make` \u{1F600}\n\n한국어\n\n```\nlet x = 1;\n```\n");
    assert_eq!(
        settle(&mixed),
        [["jetbrains-mono/JetBrainsMono-Variable.ttf", "nanum-gothic/NanumGothic-Regular.ttf", "noto-color-emoji/Noto-COLRv1.ttf"]]
    );
    assert!(settle(&english).is_empty());
}
