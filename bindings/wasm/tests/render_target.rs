//! `file.render` draws a `target`: every target `note_check` gives on the conformance fixtures, as it
//! gives it, and an object by the id the inspect lists (KHP A24, A39). Its own test binary, because
//! it lends files to the engine through `kition_kit::host`, which is process-wide.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use base64::Engine as _;
use kition_kit::KitDocument;
use kition_note_kit::NoteDocument;
use serde_json::{Value, json};

const NOTE: &str = "# Plan\n\nIntro.\n\n## Tasks\n\n- [ ] One\n- [ ] Two\n\n### Later\n\nMore text.\n\n## End\n\nLast.\n";

fn draw(doc: &mut NoteDocument, params: Value) -> image::RgbaImage {
    let answer = doc.execute("file.render", params.clone()).unwrap_or_else(|error| panic!("{params}: {error}"));
    let png = base64::engine::general_purpose::STANDARD.decode(answer["png"].as_str().unwrap()).unwrap();
    image::load_from_memory(&png).unwrap().to_rgba8()
}

#[test]
fn every_check_target_is_drawn_and_a_line_is_less_than_the_note() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance").canonicalize().unwrap();
    let catalogue: Value = serde_json::from_str(include_str!("../../../agent/checks.json")).unwrap();
    kition_kit::host::set_root(Some(root.clone()));
    kition_kit::host::set_folder("");
    let mut lines = 0;
    for entry in catalogue.as_array().unwrap() {
        let fixture = entry["fixture"].as_str().unwrap();
        let mut doc = NoteDocument::open(fixture, &std::fs::read(root.join(fixture)).unwrap()).unwrap();
        let schema = doc.commands().into_iter().find(|command| command.id == "file.render").and_then(|command| command.schema).unwrap();
        let whole = draw(&mut doc, json!({}));
        for found in doc.check() {
            let params = json!({ "target": found.target });
            let errors = kition_kit::schema::param_errors(&schema, params.as_object().unwrap());
            assert!(errors.is_empty(), "{fixture} {params}: {errors:?}");
            let part = draw(&mut doc, params.clone());
            assert_eq!(part.width(), whole.width(), "{fixture} {params}: the column's width");
            if found.target.path.is_some() {
                assert!(part.height() < whole.height(), "{fixture} {params}: {} of {}", part.height(), whole.height());
                lines += 1;
            } else {
                assert_eq!(part, whole, "{fixture} {params}: a target of the whole note is the note");
            }
        }
    }
    kition_kit::host::set_root(None);
    assert!(lines > 10, "{lines} targets name a line");
}

#[test]
fn an_object_is_drawn_by_the_id_the_inspect_lists() {
    let mut doc = NoteDocument::open("note.md", NOTE.as_bytes()).unwrap();
    let whole = draw(&mut doc, json!({}));
    let mut height = |id: &str| draw(&mut doc, json!({ "target": { "id": id } })).height();
    let (plan, tasks, later, task) = (height("section:1"), height("section:2"), height("section:3"), height("task:1"));
    assert!(task < later && later < tasks && tasks < plan && plan <= whole.height(), "a section has its subsections: {task} {later} {tasks} {plan}");
    let one = draw(&mut doc, json!({ "target": { "id": "task:1" } }));
    let two = draw(&mut doc, json!({ "target": { "objectId": "task:2" } }));
    assert_ne!(one, two, "each task is drawn, not the same place");
    // The picture is cut out of the note's: the same pixels.
    let top = (0..whole.height() - one.height()).find(|top| image::imageops::crop_imm(&whole, 0, *top, one.width(), one.height()).to_image() == one);
    assert!(top.is_some_and(|top| top > 0), "the task's lines as the note shows them");
    let double = draw(&mut doc, json!({ "target": { "id": "task:1" }, "scale": 2 }));
    assert_eq!(double.dimensions(), (one.width() * 2, one.height() * 2));
}

#[test]
fn a_target_that_names_nothing_is_refused_naming_the_member() {
    let mut doc = NoteDocument::open("note.md", NOTE.as_bytes()).unwrap();
    for (target, starts, member) in [
        (json!({}), "invalid-params", "`target`"),
        (json!({ "id": "note", "objectId": "note" }), "invalid-params", "`target`"),
        (json!({ "id": 3 }), "invalid-params", "`target.id`"),
        (json!({ "id": "section:99" }), "not-found", "section:99"),
        (json!({ "objectId": "page:1" }), "invalid-params", "`target.objectId`"),
        (json!({ "id": "note", "path": "body:1:1" }), "invalid-params", "`target.path`"),
        (json!({ "objectId": "note", "path": "body:0:1" }), "invalid-params", "`target.path`"),
        (json!({ "objectId": "note", "path": "line 3" }), "invalid-params", "`target.path`"),
        (json!({ "objectId": "note", "path": "body:999:1" }), "not-found", "line 999"),
    ] {
        let error = doc.execute("file.render", json!({ "target": target })).unwrap_err();
        assert!(error.starts_with(starts) && error.contains(member), "{target}: {error}");
    }
    assert!(doc.execute("file.render", json!({ "target": { "id": "note", "other": 1 } })).is_err(), "a member it does not take");
}

#[test]
fn a_line_far_down_a_large_note_is_drawn_where_it_is() {
    let mut text = "A paragraph long enough to wrap in the column when it is written a few times over. ".repeat(6);
    text.push_str("\n\n");
    let mut text = text.repeat(4000);
    text.push_str("# The end\n");
    let line = text.lines().count();
    let mut doc = NoteDocument::open("note.md", text.as_bytes()).unwrap();
    let end = draw(&mut doc, json!({ "target": { "objectId": "note", "path": format!("body:{line}:1") } }));
    let mut alone = NoteDocument::open("note.md", b"A line.\n\n# The end\n").unwrap();
    let dark = |picture: &image::RgbaImage| picture.pixels().filter(|pixel| pixel.0[0] < 128 && pixel.0[3] > 128).count();
    let title = draw(&mut alone, json!({ "target": { "id": "section:1" } }));
    assert!(dark(&title) > 0 && dark(&end) >= dark(&title), "the heading is in the picture: {} {}", dark(&end), dark(&title));
}
