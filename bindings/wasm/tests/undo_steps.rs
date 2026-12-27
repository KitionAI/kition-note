//! What an undo leaves: nothing unsaved when the note is again what was saved (engine contract E4), and
//! one step of the person's taken back alone, for a value another takes the place of (E14b).
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::kdm::comments_part::{CommentsRole, KitionComments};
use kition_kit::session::KitSessionDocument;
use kition_note_kit::NoteDocument;
use serde_json::{Value, json};

const NOTE: &str = "# Plan\n\nGoals for the quarter\n";

fn note() -> NoteDocument {
    NoteDocument::open("Plan.md", NOTE.as_bytes()).unwrap()
}

fn insert(doc: &mut NoteDocument, at: usize, text: &str, by: &Origin) {
    doc.execute_as("text.replace", json!({ "start": at, "end": at, "text": text }), by).unwrap();
}

fn step(doc: &mut NoteDocument, command: &str, scope: &str) -> Value {
    doc.execute(command, json!({ "scope": scope })).unwrap()["done"].clone()
}

// regressions/issue-failed-run-undo
#[test]
fn an_undo_back_to_the_save_leaves_nothing_unsaved() {
    let (mut doc, agent) = (note(), Origin::agent("agent:test"));
    insert(&mut doc, 6, " ahead", &agent);
    assert!(doc.dirty());
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());

    // A second step that is taken back, as a failed run is: the first is still the agent's to undo.
    insert(&mut doc, 0, "Draft\n\n", &agent);
    assert!(doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "agent"), true);
    assert!(!doc.dirty(), "the note is what its file holds");
    assert_eq!(step(&mut doc, "edit.redo", "agent"), true);
    assert!(doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "agent"), true);
    assert!(!doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "agent"), true, "the step before the save");
    assert!(doc.dirty(), "the file holds what was undone");
    assert_eq!(step(&mut doc, "edit.redo", "agent"), true);
    assert!(!doc.dirty());

    // A comment is of the note too, though not of its file.
    doc.execute("comment.add", json!({ "anchor": { "ids": ["note"] }, "body": "Which quarter?" })).unwrap();
    assert!(doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "person"), true);
    assert!(!doc.dirty());
}

/// A save whose write failed is no save: the text it gave is not what the file holds.
#[test]
fn a_save_that_failed_leaves_the_file_as_it_was() {
    let (mut doc, person) = (note(), Origin::person("person:local"));
    insert(&mut doc, 6, " ahead", &person);
    doc.save(None).unwrap();
    doc.save_dropped();
    assert!(doc.dirty());
    insert(&mut doc, 0, "Draft\n\n", &person);
    assert_eq!(step(&mut doc, "edit.undo", "person"), true);
    assert!(doc.dirty(), "the file does not hold what the failed save gave");
    assert_eq!(step(&mut doc, "edit.undo", "person"), true);
    assert!(!doc.dirty(), "the file holds the text before both");
}

/// The comments the host stored are no edit of the note they come into.
#[test]
fn comments_the_host_stored_are_no_edit() {
    let part: KitionComments = {
        let mut doc = note();
        doc.execute("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?" })).unwrap();
        KitionComments::from_list(CommentsRole::Home, &"0".repeat(64), &doc.execute("comment.list", json!({})).unwrap()).unwrap()
    };
    let mut doc = note();
    KitSessionDocument::reconcile_comments(&mut doc, &part).unwrap();
    assert!(!doc.dirty());
    insert(&mut doc, 6, " ahead", &Origin::person("person:local"));
    assert!(doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "person"), true);
    assert!(!doc.dirty());
    // An edit made before they came is still unsaved.
    insert(&mut doc, 6, " ahead", &Origin::person("person:local"));
    KitSessionDocument::reconcile_comments(&mut doc, &part).unwrap();
    assert!(doc.dirty());
}

/// A file another program changed is merged beside an edit made here: an undo of the edit leaves that
/// change in the note.
#[test]
fn an_undo_after_a_merge_leaves_the_file_s_change() {
    let (mut doc, outside) = (note(), "# Plan\n\nGoals for the whole quarter\n");
    insert(&mut doc, 6, " ahead", &Origin::person("person:local"));
    doc.merge_file(outside.as_bytes()).unwrap();
    assert!(doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "person"), true);
    assert_eq!(doc.body(), outside);
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
}

/// Takes characters out as whoever does it can: the editor's command is not an agent's.
fn delete(doc: &mut NoteDocument, start: usize, end: usize, by: &Origin) {
    doc.execute_as("text.replace", json!({ "start": start, "end": end, "text": "" }), by).unwrap();
}

/// A deletion made here takes in one another program made in the file: an undo brings back the text but for
/// that, a person's undo and an agent's. The note said then that it was what its file holds.
#[test]
fn what_another_program_deleted_does_not_come_back_with_an_undo() {
    for scope in ["person", "agent"] {
        let by = if scope == "agent" { Origin::agent("agent:test") } else { Origin::person("person:local") };
        let mut doc = NoteDocument::open("a.md", b"abc\n").unwrap();
        delete(&mut doc, 1, 3, &by);
        doc.merge_file(b"ac\n").unwrap();
        assert_eq!(doc.body(), "a\n");
        for _ in 0..2 {
            assert_eq!(step(&mut doc, "edit.undo", scope), true);
            assert_eq!(doc.body(), "ac\n", "{scope}");
            assert_eq!(step(&mut doc, "edit.redo", scope), true);
            assert_eq!(doc.body(), "a\n", "{scope}");
        }
    }
    let mut doc = NoteDocument::open("a.md", b"abc\n").unwrap();
    doc.execute("text.delete", json!({ "start": 1, "end": 3 })).unwrap();
    let last = doc.undo_step().unwrap();
    doc.merge_file(b"ac\n").unwrap();
    assert!(doc.take_back_step(last).unwrap());
    assert_eq!(doc.body(), "ac\n");
}

/// What the person writes after the file changed is theirs, also when its words are those another program
/// took out: an undo of its deletion brings it back.
#[test]
fn a_word_written_again_after_the_file_lost_it_comes_back_with_an_undo() {
    for scope in ["person", "agent"] {
        let by = if scope == "agent" { Origin::agent("agent:test") } else { Origin::person("person:local") };
        let mut doc = NoteDocument::open("a.md", b"abc\n").unwrap();
        delete(&mut doc, 1, 3, &by);
        doc.merge_file(b"ac\n").unwrap();
        assert_eq!(step(&mut doc, "edit.undo", scope), true);
        assert_eq!(doc.body(), "ac\n", "{scope}");
        insert(&mut doc, 1, "b", &by);
        assert_eq!(doc.body(), "abc\n", "{scope}");
        doc.save(None).unwrap();
        doc.mark_saved();
        delete(&mut doc, 1, 2, &by);
        assert_eq!(step(&mut doc, "edit.undo", scope), true);
        assert_eq!(doc.body(), "abc\n", "{scope}: the word is the writer's");
        assert!(!doc.dirty(), "{scope}: it is what was saved");
    }
}

/// A save the host answers after the note was changed is the text it gave: a later change of the file is
/// merged against that, and what was typed since stays.
#[test]
fn what_is_typed_while_a_save_is_written_stays_when_the_file_changes() {
    let mut doc = NoteDocument::open("a.md", b"A\n").unwrap();
    insert(&mut doc, 1, "B", &Origin::person("person:local"));
    doc.save(None).unwrap();
    insert(&mut doc, 2, "C", &Origin::person("person:local"));
    doc.mark_saved();
    assert!(doc.dirty(), "C is in no file");
    doc.merge_file(b"A\n").unwrap();
    assert_eq!(doc.body(), "AC\n");
}

/// The threads the host keeps are those of its part, also when it came in beside unsaved text: one deleted
/// here since is something to save, whatever the file's text is.
#[test]
fn a_stored_thread_deleted_here_is_unsaved_after_a_merge() {
    let part: KitionComments = {
        let mut doc = note();
        doc.execute("comment.add", json!({ "anchor": { "ids": ["note"] }, "body": "Which quarter?" })).unwrap();
        let listed = doc.execute("comment.list", json!({})).unwrap();
        KitionComments::from_list(CommentsRole::Home, &"0".repeat(64), &listed).unwrap()
    };
    let mut doc = note();
    insert(&mut doc, 6, " ahead", &Origin::person("person:local"));
    KitSessionDocument::reconcile_comments(&mut doc, &part).unwrap();
    let thread = doc.execute("comment.list", json!({})).unwrap()["threads"][0]["id"].clone();
    doc.execute("comment.delete", json!({ "id": thread })).unwrap();
    let text = doc.body().to_owned();
    doc.merge_file(text.as_bytes()).unwrap();
    assert!(doc.dirty(), "the host still keeps the thread");
}

/// The file says nothing of the comments: one the host does not keep yet is unsaved, also when the note's
/// text is the file's.
#[test]
fn a_comment_not_kept_yet_is_unsaved_after_a_merge() {
    let mut doc = note();
    doc.execute("comment.add", json!({ "anchor": { "ids": ["note"] }, "body": "Which quarter?" })).unwrap();
    doc.merge_file(b"# Plan\n\nGoals for the quarter\n\nMore.\n").unwrap();
    assert_eq!(doc.body(), "# Plan\n\nGoals for the quarter\n\nMore.\n");
    assert!(doc.dirty(), "the comment is kept nowhere");
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
    doc.merge_file(b"# Plan\n\nGoals for the quarter\n").unwrap();
    assert!(!doc.dirty(), "the host keeps it now");
}

/// The comments part the host stored comes in after the note opened: an undo goes back to the note with
/// its threads.
#[test]
fn an_undo_back_to_the_note_with_its_stored_comments_leaves_nothing_unsaved() {
    let part: KitionComments = {
        let mut doc = note();
        doc.execute("comment.add", json!({ "anchor": { "ids": ["note"] }, "body": "Which quarter?" })).unwrap();
        let listed = doc.execute("comment.list", json!({})).unwrap();
        KitionComments::from_list(CommentsRole::Home, &"0".repeat(64), &listed).unwrap()
    };
    let mut doc = note();
    KitSessionDocument::reconcile_comments(&mut doc, &part).unwrap();
    insert(&mut doc, 6, " ahead", &Origin::person("person:local"));
    assert!(doc.dirty());
    assert_eq!(step(&mut doc, "edit.undo", "person"), true);
    assert!(!doc.dirty());
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()["threads"].as_array().unwrap().len(), 1);
}

#[test]
fn the_last_value_of_a_gesture_is_taken_back_alone() {
    let mut doc = note();
    let run = |doc: &mut NoteDocument, at: usize, text: &str| doc.execute("text.insert", json!({ "at": at, "text": text })).map(|_| ());
    kition_kit::testing::check_take_back(&mut doc, |doc| run(doc, 6, " ahead"), |doc| run(doc, 0, "Draft\n\n")).unwrap();
}
