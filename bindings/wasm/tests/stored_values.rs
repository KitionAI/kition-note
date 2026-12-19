//! What a note stores is what its schema describes (`KitModel` M31): the content of a note using
//! every stored value, of the same note reopened on its stored KDM state and read again after a
//! change made in its file, of every committed Markdown file, and of the minimal file
//! `docs/format.md` shows conforms to the schema (`kition_kdm::testing::conformance`). The one
//! value the schema leaves undescribed is a comment thread's `anchor`, which keeps the reserved
//! definition `kition_kdm::comment::COMMENT_THREAD_TYPE_JSON` gives it (`{"kind": "json"}`, as
//! `kition-note-kdm`'s `the_schema_is_kit_note_v1_with_the_shared_comment_types` checks); every
//! stored anchor is checked against the shared `kdm.CommentAnchor` here instead.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kition_kit::kdm::KdmState;
use kition_kit::kdm::conformance::SharedTypes;
use kition_note_kit::{KitDocument, KitSessionDocument, NoteDocument, Origin};
use serde_json::{Value, json};

/// The values the schema leaves undescribed: a comment thread's `anchor` (see the module's text).
const UNDESCRIBED: &[&str] = &["CommentThread.anchor"];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn content(kdm_state: &KdmState) -> Value {
    let bytes = kdm_state.content_snapshot().unwrap_or_else(|error| panic!("content: {error}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("content: {error}"))
}

/// The stored objects of `content` of type `ty`.
fn objects_of<'a>(content: &'a Value, ty: &str) -> Vec<&'a Value> {
    content["objects"].as_object().into_iter().flatten().map(|(_, object)| object).filter(|object| object["$type"] == ty).collect()
}

/// Asserts that `kdm_state`'s content conforms to the schema: nothing undescribed but
/// [`UNDESCRIBED`], nothing unresolved, no violation; and that every comment thread's stored
/// anchor is a `kdm.CommentAnchor` as kition-sdk publishes it.
fn assert_conforms(what: &str, kdm_state: &KdmState) {
    let report = kition_kit::kdm::testing::conformance(kdm_state).unwrap_or_else(|error| panic!("{what}: conformance: {error}"));
    let clean = report.undescribed == UNDESCRIBED && report.unresolved.is_empty() && report.violations.is_empty();
    assert!(clean, "{what}:\n{report}");
    let shared = SharedTypes::published().unwrap_or_else(|error| panic!("shared types: {error}"));
    let stored = content(kdm_state);
    for thread in objects_of(&stored, "CommentThread") {
        let wrong = shared.check_type("kdm.CommentAnchor", &thread["anchor"]);
        assert!(wrong.is_empty(), "{what}: the anchor {} is not a kdm.CommentAnchor: {wrong:?}", thread["anchor"]);
    }
}

const ASSET: &str = "kition-asset:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

/// A note's file with a byte order mark, CRLF line ends, non-ASCII text, front matter, a task, a
/// table, a wikilink and a picture the host keeps.
fn file() -> String {
    let text = format!(
        "---\ntags: [plan]\n---\n# Plan \u{5b63}\u{5ea6}\n\nGoals for the quarter.\n\n- [ ] Draft the post\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\nSee [[Roadmap#Risks]].\n\n![shot]({ASSET})\n"
    );
    format!("\u{feff}{}", text.replace('\n', "\r\n"))
}

/// A note using every value the kit stores: the line style registers (`eol`, `bom`), the body
/// changed by edits, and comment threads: one on a quote with a reply, an edited comment, resolved
/// and moved; one on a heading's line; one given as KitCommon's anchor; one on the whole note
/// written by an agent without a display name or a date.
fn every_stored_value() -> NoteDocument {
    let mut doc = NoteDocument::open("plan.md", file().as_bytes()).unwrap();
    let added = doc
        .execute(
            "comment.add",
            json!({ "anchor": { "quote": "Goals" }, "body": "Which quarter?", "author": "person:ada", "name": "Ada", "created": "2026-12-06T10:00:00Z" }),
        )
        .unwrap();
    let reply = doc.execute("comment.reply", json!({ "id": added["id"], "body": "The next", "name": "Ada" })).unwrap();
    doc.execute("comment.edit", json!({ "id": reply["id"], "body": "The next one" })).unwrap();
    doc.execute("comment.resolve", json!({ "id": added["id"] })).unwrap();
    doc.execute("comment.move", json!({ "id": added["id"], "anchor": { "quote": "the quarter" } })).unwrap();
    // On the heading's line.
    doc.execute("comment.add", json!({ "anchor": { "quote": "# Plan \u{5b63}\u{5ea6}" }, "body": "A better title?" })).unwrap();
    doc.execute("comment.add", json!({ "anchor": { "ids": ["note"], "field": "body", "quote": "Draft the post" }, "body": "Who?" })).unwrap();
    doc.execute_as("comment.add", json!({ "anchor": { "ids": ["note"] }, "body": "From the agent" }), &Origin::agent("agent:helper")).unwrap();
    // An edit before the quotes moves their ranges (`carry_anchors`).
    doc.execute("text.insert", json!({ "at": 0, "text": "Intro.\n" })).unwrap();
    doc
}

#[test]
fn a_note_using_every_stored_value_conforms_to_the_schema() {
    let doc = every_stored_value();
    let kdm_state = doc.session().kdm_state();
    assert_conforms("a note using every stored value", kdm_state);
    let stored = content(kdm_state);
    let notes = objects_of(&stored, "Note");
    assert_eq!(notes.len(), 1, "{stored}");
    assert_eq!((&notes[0]["eol"], &notes[0]["bom"]), (&json!("crlf"), &json!(true)), "{stored}");
    let threads = objects_of(&stored, "CommentThread");
    assert_eq!(threads.len(), 4, "{threads:?}");
    for key in ["ids", "field", "range", "quote"] {
        assert!(threads.iter().any(|thread| thread["anchor"].get(key).is_some()), "an anchor with `{key}`: {threads:?}");
    }
    assert!(threads.iter().any(|thread| thread["anchor"].get("range").is_none()), "an anchor on the whole note: {threads:?}");
    assert!(threads.iter().any(|thread| thread["resolved"] == true), "a resolved thread: {threads:?}");
    assert_eq!(objects_of(&stored, "Comment").len(), 5, "{stored}");

    // The line style written again: the registers hold the new style.
    let mut restyled = every_stored_value();
    restyled.execute("file.setLineEndings", json!({ "eol": "lf", "bom": false })).unwrap();
    assert_conforms("the line style changed", restyled.session().kdm_state());
}

/// The KDM state the host stores beside the file, reopened with the file changed outside; and the
/// note read again after a change made in its file (`carry_kdm_state_objects`, `reconcile_reread`,
/// the calls kition-headless makes), which write the threads and their anchors again.
#[test]
fn a_note_reopened_and_read_again_conforms_to_the_schema() {
    let doc = every_stored_value();
    let snapshot = doc.session().snapshot().unwrap();
    let saved = String::from_utf8(doc.save(None).unwrap()).unwrap();
    let changed = saved.replace("Goals", "Aims and goals");
    let reopened = NoteDocument::open_with_kdm_state("plan.md", changed.as_bytes(), &snapshot, &[]).unwrap();
    assert_conforms("the stored KDM state reopened with a changed file", reopened.session().kdm_state());

    let mut open = every_stored_value();
    let mut fresh = NoteDocument::open("plan.md", changed.as_bytes()).unwrap();
    fresh.carry_kdm_state_objects(&open).unwrap();
    assert_conforms("the note read again, its threads carried", fresh.session().kdm_state());
    assert!(open.reconcile_reread(&fresh).unwrap());
    assert_conforms("the open note with the file's change taken in", open.session().kdm_state());

    let mixed = NoteDocument::open("mixed.md", b"one\r\ntwo\nthree\r\n").unwrap();
    assert_eq!(objects_of(&content(mixed.session().kdm_state()), "Note")[0]["eol"], "mixed");
    assert_conforms("a note with mixed line endings", mixed.session().kdm_state());
}

/// Every committed Markdown file of the kit (the conformance fixtures, the cases' inputs, the
/// editor's sample and test samples, the round-trip and view fixtures), opened as a note,
/// conforms to the schema.
#[test]
fn every_committed_note_conforms_to_the_schema() {
    let root = repo();
    let mut files = Vec::new();
    let mut folders: Vec<PathBuf> =
        ["conformance", "cases", "web/public", "web/tests/samples", "tools/xtask/round-trip", "crates/view/view/fixtures"]
            .iter()
            .map(|folder| root.join(folder))
            .collect();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display())) {
            let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md" || extension == "markdown") {
                files.push(path);
            }
        }
    }
    assert!(files.len() >= 100, "the committed notes: {files:?}");
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let name = file.file_name().and_then(|name| name.to_str()).unwrap_or("note.md");
        let doc = NoteDocument::open(name, &bytes).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        assert_conforms(&file.display().to_string(), doc.session().kdm_state());
    }
}

/// The JSON block of `docs/format.md`'s "A minimal file" section.
fn minimal_file_on_the_format_page() -> Value {
    let path = repo().join("docs/format.md");
    let page = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let section = page.split_once("## A minimal file").map_or("", |(_, rest)| rest);
    let block = section.split_once("```json\n").and_then(|(_, rest)| rest.split_once("\n```")).map(|(block, _)| block);
    let block = block.unwrap_or_else(|| panic!("docs/format.md: no ```json block under \"A minimal file\""));
    serde_json::from_str(block).unwrap_or_else(|error| panic!("docs/format.md: the minimal file is not JSON: {error}"))
}

/// The ids of `content`'s objects by type, for the types that have exactly one object.
fn ids_by_type(content: &Value) -> BTreeMap<String, Option<String>> {
    let mut out = BTreeMap::new();
    for (id, object) in content.get("objects").and_then(Value::as_object).into_iter().flatten() {
        let ty = object.get("$type").and_then(Value::as_str).unwrap_or_default().to_owned();
        out.entry(ty).and_modify(|seen| *seen = None).or_insert_with(|| Some(id.clone()));
    }
    out
}

/// The minimal file `docs/format.md` shows is literally the content of a note opened from a small
/// file with one comment thread, as the kit stores it, the ids it mints for every note aside (the
/// document's, the thread's and the comment's), and it conforms to the schema.
#[test]
fn the_minimal_file_on_the_format_page_is_what_the_kit_stores() {
    let mut doc = NoteDocument::open("Untitled note.md", b"# Plan\n\nGoals\n").unwrap();
    doc.execute(
        "comment.add",
        json!({ "anchor": { "quote": "Goals" }, "body": "Which quarter?", "author": "person:ada", "name": "Ada", "created": "2026-12-06T10:00:00Z" }),
    )
    .unwrap();
    let kdm_state = doc.session().kdm_state();
    let stored = content(kdm_state);
    let page = minimal_file_on_the_format_page();
    let mut text = stored.to_string();
    let theirs = ids_by_type(&page);
    for (ty, ours) in ids_by_type(&stored) {
        if let (Some(ours), Some(Some(theirs))) = (ours, theirs.get(&ty))
            && ours != *theirs
        {
            text = text.replace(&ours, theirs);
        }
    }
    if let (Some(ours), Some(theirs)) = (stored["docId"].as_str(), page["docId"].as_str()) {
        text = text.replace(ours, theirs);
    }
    let stored: Value = serde_json::from_str(&text).unwrap();
    let pretty = serde_json::to_string_pretty(&stored).unwrap_or_default();
    assert!(stored == page, "docs/format.md's minimal file is not what the kit stores; the kit stores:\n{pretty}");
    assert_conforms("the minimal file", kdm_state);
}
