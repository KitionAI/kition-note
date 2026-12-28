//! Regression: the page shows the note's own text and nothing else. The file's name was drawn above the
//! first line like a heading of the note, so a note that starts with its title had two. A test binary of
//! its own: fonts are the process's.
#![allow(clippy::unwrap_used)]

use kition_kit::KitDocument;
use kition_note_kit::NoteDocument;
use serde_json::{Value, json};

fn fonts() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-resources");
    let dir = std::env::var_os("KITION_RESOURCES_DIR").map_or(dir, std::path::PathBuf::from);
    assert!(kition_note_fonts::register_dir(&dir) > 0, "needs the fonts: set KITION_RESOURCES_DIR (README, Fonts)");
}

/// What the page shows, its height and where its first line starts.
fn page(doc: &mut NoteDocument) -> (Vec<u8>, u32, Option<f64>) {
    let first = doc.execute("select.where", json!({ "at": 0 })).unwrap();
    (doc.render(0.0, 0.0, 1.0, doc.width(), 400).unwrap(), doc.height(), first.get("y").and_then(Value::as_f64))
}

#[test]
fn an_opened_note_starts_where_a_new_one_does() {
    fonts();
    // A new note has no file yet, and so no name to show.
    let mut new = NoteDocument::create("untitled", 0, 0).unwrap();
    let mut opened = NoteDocument::open("Plan for spring.md", b"").unwrap();
    let (new, opened) = (page(&mut new), page(&mut opened));
    assert!(new.2.is_some(), "the first line has a place");
    assert_eq!((opened.1, opened.2), (new.1, new.2), "the page's height and its first line's top");
    assert!(opened.0 == new.0, "an empty note's page is empty");
}

#[test]
fn a_files_name_changes_nothing_on_the_page() {
    fonts();
    for text in ["# Plan\n\nGoals\n", "Goals\n", "---\nstatus: draft\n---\n\n# Plan\n"] {
        let mut short = NoteDocument::open("Plan.md", text.as_bytes()).unwrap();
        let mut long = NoteDocument::open("notes/A plan with a longer name.md", text.as_bytes()).unwrap();
        assert!(page(&mut short) == page(&mut long), "{text:?}");
    }
}
