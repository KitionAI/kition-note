//! The commands every kit answers (KitCommon 1.0, section 3) as the note answers them:
//! `cases/note.platform.common/commands`. `file.export` takes `format` and refuses a parameter of
//! the other format; `file.print` answers the pages as a PDF; `file.properties` reads the facts and
//! changes nothing; `file.inspect` reads the structure; `file.render` answers a picture;
//! `edit.find` answers `{ count, current }` and selects the match (a new query from the selection's
//! start, the same one on, `backward` back); `edit.replace` replaces the match shown and shows the
//! next, or every match, one undo step each; comments take KitCommon's anchor and thread `id`, are
//! listed with it (`orphaned` once their text is gone), edited by their author, deleted whole, and
//! shown by `comment.goto`, `comment.next` and `comment.previous`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use base64::Engine as _;
use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use kition_note_kit::NoteDocument;
use serde_json::{Value, json};

const NOTE: &str = "---\ntitle: beta\n---\n# Plan\n\nalpha beta alpha Beta gamma beta\n\n- [ ] a task\n";

fn open(text: &str) -> NoteDocument {
    NoteDocument::open("note.md", text.as_bytes()).unwrap()
}

fn run(doc: &mut NoteDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// Where `part` starts in the note, in Unicode characters, from its `nth` occurrence (from 0).
fn at(doc: &NoteDocument, part: &str, nth: usize) -> u64 {
    let text = doc.text();
    let byte = text.match_indices(part).nth(nth).unwrap().0;
    text[..byte].chars().count() as u64
}

fn selected(doc: &mut NoteDocument) -> (u64, u64) {
    let selection = run(doc, "select.get", json!({}));
    (selection["start"].as_u64().unwrap(), selection["end"].as_u64().unwrap())
}

#[test]
fn common_commands() {
    let mut doc = open(NOTE);

    // file.export: one format, its own parameters only.
    let html = run(&mut doc, "file.export", json!({ "format": "html", "standalone": false }));
    assert_eq!((html["format"].clone(), html["mime"].clone()), (json!("html"), json!("text/html")));
    let error = doc.execute("file.export", json!({ "format": "html", "paper": "a4" })).unwrap_err();
    assert!(error.starts_with("invalid-params") && error.contains("paper"), "{error}");
    let error = doc.execute("file.export", json!({ "format": "pdf", "standalone": true })).unwrap_err();
    assert!(error.starts_with("invalid-params") && error.contains("standalone"), "{error}");
    assert!(doc.execute("file.export", json!({})).is_err(), "format is required");

    // file.print: the pages as one PDF, as file.export answers it.
    let printed = run(&mut doc, "file.print", json!({ "paper": "a4" }));
    let bytes = base64::engine::general_purpose::STANDARD.decode(printed["data"].as_str().unwrap()).unwrap();
    assert!(bytes.starts_with(b"%PDF-"), "a PDF");
    assert_eq!(printed["pages"], json!(1));

    // file.properties: facts, no metadata, no change.
    let revision = doc.revision();
    let properties = run(&mut doc, "file.properties", json!({}));
    let fact = |key: &str| properties["facts"].as_array().unwrap().iter().find(|fact| fact["key"] == key).map(|fact| fact["value"].clone());
    assert_eq!(fact("title"), Some(json!("Plan")));
    assert_eq!(fact("characters"), Some(json!(NOTE.chars().count().to_string())));
    assert_eq!(properties["metadata"], json!({}));
    assert_eq!(doc.revision(), revision, "reading the properties changes nothing");

    // file.inspect: the structure.
    let inspected = run(&mut doc, "file.inspect", json!({}));
    assert_eq!(inspected["title"], json!("Plan"));
    assert_eq!(inspected["outline"], json!([{ "id": "section:1", "path": ["Plan"], "level": 1, "line": 4 }]));
    assert_eq!(inspected["tasks"], json!({ "open": 1, "done": 0 }));

    // file.render: a PNG, as large as maxSize asks.
    let picture = run(&mut doc, "file.render", json!({ "maxSize": 64 }));
    let png = base64::engine::general_purpose::STANDARD.decode(picture["png"].as_str().unwrap()).unwrap();
    assert!(png.starts_with(b"\x89PNG"), "a PNG");
    assert!(picture["pixelWidth"].as_u64().unwrap() <= 64 && picture["pixelHeight"].as_u64().unwrap() <= 64, "{picture}");
    assert!(doc.execute("file.render", json!({ "scale": 3 })).is_err(), "scale is at most 2");

    // edit.find: from the selection's start; the same query on; backward back; the front matter's
    // "beta" is not the body's.
    let first = at(&doc, "beta", 1);
    run(&mut doc, "select.set", json!({ "anchor": first, "focus": first + 4 }));
    let found = run(&mut doc, "edit.find", json!({ "text": "beta" }));
    assert_eq!(found, json!({ "count": 3, "current": 1, "start": first, "end": first + 4 }));
    let found = run(&mut doc, "edit.find", json!({ "text": "beta" }));
    assert_eq!((found["current"].clone(), found["start"].clone()), (json!(2), json!(at(&doc, "Beta", 0))));
    assert_eq!(selected(&mut doc), (at(&doc, "Beta", 0), at(&doc, "Beta", 0) + 4), "the match is selected");
    let found = run(&mut doc, "edit.find", json!({ "text": "beta", "backward": true }));
    assert_eq!(found["current"], json!(1));
    assert_eq!(run(&mut doc, "edit.find", json!({ "text": "beta", "matchCase": true }))["count"], json!(2));
    assert_eq!(run(&mut doc, "edit.find", json!({ "text": "bet", "wholeWord": true }))["count"], json!(0));

    // edit.replace: the match shown, then the next one shown; all; each one undo step.
    let mut doc = open(NOTE);
    let first = at(&doc, "beta", 1);
    run(&mut doc, "select.set", json!({ "anchor": first, "focus": first + 4 }));
    let replaced = run(&mut doc, "edit.replace", json!({ "text": "beta", "replacement": "B" }));
    assert_eq!((replaced["replaced"].clone(), replaced["count"].clone(), replaced["current"].clone()), (json!(1), json!(2), json!(1)));
    assert!(doc.text().contains("alpha B alpha Beta gamma beta"), "{}", doc.text());
    assert_eq!(selected(&mut doc), (at(&doc, "Beta", 0), at(&doc, "Beta", 0) + 4), "the next match is shown");
    let all = run(&mut doc, "edit.replace", json!({ "text": "beta", "replacement": "B", "all": true }));
    assert_eq!((all["replaced"].clone(), all["count"].clone()), (json!(2), json!(0)));
    assert!(doc.text().contains("alpha B alpha B gamma B") && doc.text().contains("title: beta"), "{}", doc.text());
    run(&mut doc, "edit.undo", json!({}));
    assert!(doc.text().contains("alpha B alpha Beta gamma beta"), "one undo takes back Replace All: {}", doc.text());
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(doc.text(), NOTE, "and one more the single replace");

    // Comments: KitCommon's anchor and thread ids.
    let mut doc = open(NOTE);
    let start = at(&doc, "gamma", 0);
    let before = doc.inspect().unwrap()["commentsKey"].as_str().unwrap().to_owned();
    run(&mut doc, "select.set", json!({ "anchor": start }));
    assert_eq!(doc.inspect().unwrap()["commentsKey"], before, "moving the caret keeps the frame's comment list current");
    let added = run(
        &mut doc,
        "comment.add",
        json!({ "body": "Which?", "anchor": { "ids": ["note"], "field": "body", "range": { "start": start, "end": start + 5 }, "quote": "gamma" } }),
    );
    let thread = added["id"].as_str().unwrap().to_owned();
    let comment = run(&mut doc, "comment.list", json!({}))["threads"][0]["comments"][0]["id"].as_str().unwrap().to_owned();
    let after_add = doc.inspect().unwrap()["commentsKey"].clone();
    assert_ne!(after_add, before, "a new thread refreshes the list");
    let stale = doc
        .execute("comment.add", json!({ "body": "x", "anchor": { "range": { "start": start, "end": start + 5 }, "quote": "delta" } }))
        .unwrap_err();
    assert!(stale.starts_with("stale"), "{stale}");
    assert!(doc.execute("comment.add", json!({ "body": "x", "anchor": { "ids": ["elsewhere"] } })).unwrap_err().starts_with("invalid-params"));
    // A text range is spelled one way, as the stored anchor has it: a top-level start/end is
    // refused, and the refusal says where they go.
    for (command, params) in [
        ("comment.add", json!({ "body": "x", "start": start, "end": start + 5 })),
        ("comment.move", json!({ "id": "thread:x", "start": start, "end": start + 5 })),
    ] {
        let refused = doc.execute(command, params).unwrap_err();
        assert!(refused.starts_with("invalid-params") && refused.contains("anchor: {range: {start, end}}"), "{refused}");
    }
    let listed = run(&mut doc, "comment.list", json!({}));
    assert_eq!(
        listed["threads"][0]["anchor"],
        json!({ "ids": ["note"], "field": "body", "range": { "start": start, "end": start + 5 }, "quote": "gamma" })
    );
    assert_eq!(listed["threads"][0]["orphaned"], Value::Null);
    assert_eq!(run(&mut doc, "comment.list", json!({ "resolved": true }))["threads"], json!([]));

    // Edited by its author only.
    run(&mut doc, "comment.edit", json!({ "id": comment, "body": "Which gamma?" }));
    let after_edit = doc.inspect().unwrap()["commentsKey"].clone();
    assert_ne!(after_edit, after_add, "editing a comment refreshes the list even when its count stays the same");
    assert_eq!(run(&mut doc, "comment.list", json!({}))["threads"][0]["comments"][0]["body"], json!("Which gamma?"));
    let refused = doc.execute_as("comment.edit", json!({ "id": comment, "body": "Mine now" }), &Origin::agent("agent:other")).unwrap_err();
    assert!(refused.starts_with("invalid-params") && refused.contains("only its author changes it"), "{refused}");

    // Shown: goto selects its text; next and previous go round the open threads.
    run(&mut doc, "select.set", json!({ "anchor": 0 }));
    assert_eq!(run(&mut doc, "comment.goto", json!({ "id": thread })), json!({ "thread": thread }));
    assert_eq!(selected(&mut doc), (start, start + 5));
    assert_eq!(run(&mut doc, "comment.next", json!({})), json!({ "thread": thread }), "the only open thread, wrapping around");
    assert_eq!(run(&mut doc, "comment.previous", json!({ "id": thread })), json!({ "thread": thread }));
    assert_eq!(run(&mut doc, "view.comments", json!({})), json!({ "value": true }));

    // Its text gone, the thread stays, orphaned, with its quote.
    run(&mut doc, "text.replace", json!({ "start": start, "end": start + 5, "text": "delta" }));
    assert_ne!(doc.inspect().unwrap()["commentsKey"], after_edit, "a change to the anchored text refreshes the list");
    let listed = run(&mut doc, "comment.list", json!({}));
    assert_eq!((listed["threads"][0]["orphaned"].clone(), listed["threads"][0]["anchor"]["quote"].clone()), (json!(true), json!("gamma")));

    // Deleted whole without `comment`.
    run(&mut doc, "comment.reply", json!({ "id": thread, "body": "Delta now." }));
    run(&mut doc, "comment.delete", json!({ "id": thread }));
    assert_eq!(run(&mut doc, "comment.list", json!({}))["threads"], json!([]));
}

#[test]
fn regex_replace_respects_words_front_matter_and_capture_groups() {
    let source = "---\ntitle: A1\n---\nxA2 A3 a4";
    let mut doc = open(source);
    let found = run(&mut doc, "edit.find", json!({ "text": "a([0-9])", "regex": true, "wholeWord": true }));
    assert_eq!((found["count"].clone(), found["current"].clone()), (json!(2), json!(1)));
    let answer = run(&mut doc, "edit.replace", json!({ "text": "a([0-9])", "replacement": "$1", "regex": true, "wholeWord": true, "all": true }));
    assert_eq!(answer["replaced"], 2);
    assert_eq!(doc.text(), "---\ntitle: A1\n---\nxA2 3 4");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(doc.text(), source);
    assert!(doc.execute("edit.replace", json!({ "text": "(", "replacement": "", "regex": true, "all": true })).is_err());
    assert_eq!(doc.text(), source);
}
