use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::kdm::live_port::LiveRequest;
use kition_kit::session::KitSessionDocument;
use kition_kit::session::model::{Exchange, KdmStatePort};
use serde_json::json;

use crate::NoteDocument;

const PLAN: &str = "# Plan\n\nGoals \u{1F600} here\n";

fn plan() -> NoteDocument {
    NoteDocument::open("plan.md", PLAN.as_bytes()).unwrap()
}

#[test]
fn opens_edits_and_saves_only_the_edit() {
    let mut doc = plan();
    assert!(!doc.dirty());
    assert_eq!(doc.save(None).unwrap(), PLAN.as_bytes());
    doc.execute("text.insert", json!({ "at": 6, "text": " ahead" })).unwrap();
    assert!(doc.dirty());
    assert_eq!(doc.save(Some("plan.md")).unwrap(), "# Plan ahead\n\nGoals \u{1F600} here\n".as_bytes());
    doc.mark_saved();
    assert!(!doc.dirty());
}

#[test]
fn positions_count_unicode_characters() {
    let mut doc = plan();
    // "here" starts after the emoji: scalar 16.
    let scalar = doc.execute("text.read", json!({ "start": 16, "end": 20 })).unwrap();
    assert_eq!(scalar["text"], "here");
}

#[test]
fn a_stale_range_is_refused_and_changes_nothing() {
    let mut doc = plan();
    let error = doc.execute("text.delete", json!({ "start": 0, "end": 6, "expected": "# Goal" })).unwrap_err();
    assert!(error.starts_with("stale"), "{error}");
    assert_eq!(doc.text(), PLAN);
    assert_eq!(doc.revision(), 0);
}

#[test]
fn empty_and_bad_params_are_typed_errors() {
    let mut doc = plan();
    for command in ["text.insert", "text.delete", "text.replace"] {
        let error = doc.execute(command, json!({})).unwrap_err();
        assert!(error.starts_with("invalid-params"), "{command}: {error}");
    }
    assert!(doc.execute("text.read", json!([1])).unwrap_err().starts_with("invalid-params"));
    assert!(doc.execute("text.read", json!({ "unit": "bytes" })).unwrap_err().starts_with("invalid-params"));
    assert!(doc.execute("text.delete", json!({ "start": 5, "end": 2 })).is_err());
    assert_eq!(doc.text(), PLAN);
}

#[test]
fn undo_and_redo_step_the_kdm_state() {
    let mut doc = plan();
    // Undo stays enabled (the editor also undoes merged drafts); with nothing to undo it does nothing.
    assert!(!doc.disabled_commands().contains(&"edit.undo".to_owned()));
    assert_eq!(doc.inspect().unwrap()["canUndo"], false);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], false);
    doc.execute("text.insert", json!({ "at": 0, "text": "x" })).unwrap();
    assert_eq!(doc.inspect().unwrap()["canUndo"], true);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), PLAN);
    doc.execute("edit.redo", json!({})).unwrap();
    assert!(doc.text().starts_with("x# Plan"));
}

#[test]
fn undo_takes_back_only_its_own_scope() {
    // KitModel 1.1 M12a, E14a: the person's Undo keeps the agent's step, the agent's takes back only its own.
    let mut doc = plan();
    let agent = Origin::agent("agent:test");
    doc.execute_as("text.replace", json!({ "start": 0, "end": 0, "text": "A" }), &agent).unwrap();
    doc.execute("text.insert", json!({ "at": PLAN.chars().count() + 1, "text": "P" })).unwrap();
    assert_eq!(doc.text(), format!("A{PLAN}P"));

    let revision = doc.revision();
    assert_eq!(doc.execute("edit.undo", json!({ "scope": "agent" })).unwrap()["done"], true);
    assert_eq!(doc.text(), format!("{PLAN}P"), "the agent's undo keeps the person's later typing");
    assert!(doc.revision() > revision, "an undo in the agent's scope is a new revision");
    assert_eq!(doc.execute("edit.redo", json!({ "scope": "agent" })).unwrap()["done"], true);
    assert_eq!(doc.text(), format!("A{PLAN}P"));

    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), format!("A{PLAN}"), "the person's Undo keeps the agent's step");
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], false, "the person has no other step");
    assert_eq!(doc.text(), format!("A{PLAN}"));

    // Run as the agent, with no scope: the agent's own.
    assert_eq!(doc.execute_as("edit.undo", json!({}), &agent).unwrap()["done"], true);
    assert_eq!(doc.text(), PLAN);
    assert!(doc.execute("edit.undo", json!({ "scope": "robot" })).unwrap_err().starts_with("invalid-params"));
}

#[test]
fn a_stored_kdm_state_takes_the_file_as_one_import() {
    let a = plan();
    let snapshot = kition_kit::session::__snapshot(&a).unwrap();
    let changed = "# Plan\n\nGoals \u{1F600} here\nAnd more\n";
    let b = NoteDocument::open_with_kdm_state("plan.md", changed.as_bytes(), &snapshot, &[]).unwrap();
    assert_eq!(b.text(), changed);
    assert_eq!(b.doc_id(), a.doc_id());
    assert!(!b.session.can_undo(), "the import is not the person's undo step");
    // A damaged KDM state falls back to the file; without a file it is an error.
    assert_eq!(NoteDocument::open_with_kdm_state("plan.md", changed.as_bytes(), b"junk", &[]).unwrap().text(), changed);
    assert!(NoteDocument::open_with_kdm_state("plan.md", &[], b"junk", &[]).is_err());
    assert!(NoteDocument::open_with_kdm_state("plan.md", &[], &snapshot, b"x").is_err());
}

#[test]
fn an_unchanged_note_saves_its_bytes_and_reopens_with_the_same_ids() {
    let mut doc = plan();
    let added =
        doc.execute("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?", "created": "2026-11-24T10:00:00Z" })).unwrap();
    let thread = added["id"].as_str().unwrap().to_owned();
    let saved = doc.save(None).unwrap();
    assert_eq!(saved, PLAN.as_bytes(), "the comment stays out of the file");
    assert_eq!(doc.save(None).unwrap(), saved, "saving again writes the same bytes");
    let snapshot = kition_kit::session::__snapshot(&doc).unwrap();
    let mut reopened = NoteDocument::open_with_kdm_state("plan.md", &saved, &snapshot, &[]).unwrap();
    assert_eq!(reopened.save(None).unwrap(), saved);
    assert_eq!(reopened.doc_id(), doc.doc_id());
    assert_eq!(kition_kit::session::__version(&reopened), kition_kit::session::__version(&doc), "the same file is no import change");
    assert_eq!(reopened.session.state_hash().unwrap(), doc.session.state_hash().unwrap());
    let threads = reopened.execute("comment.list", json!({})).unwrap();
    assert_eq!(threads["threads"][0]["id"], json!(thread));
    assert_eq!(threads["threads"][0]["comments"][0]["id"], doc.execute("comment.list", json!({})).unwrap()["threads"][0]["comments"][0]["id"]);
}

#[test]
fn a_merged_draft_is_taken_in_and_one_undo_of_the_person_takes_it_back() {
    let mut doc = plan();
    // `doc.editor_text()` is read first so a stale editor would show the old text.
    assert_eq!(doc.editor_text().as_ref(), PLAN);
    let snapshot = kition_kit::session::__snapshot(&doc).unwrap();
    let since = kition_kit::session::__version(&doc);
    let mut draft = NoteDocument::open_with_kdm_state("plan.md", &[], &snapshot, &[]).unwrap();
    draft.execute("text.insert", json!({ "at": 6, "text": " ahead" })).unwrap();
    let changes = kition_kit::session::__export_changes(&draft, &since).unwrap();
    let revision = doc.revision();
    let agent = Origin::agent("agent:test");
    let (scope, damage) = KitSessionDocument::merge_changes(&mut doc, &changes, &agent).unwrap();
    assert_eq!(scope, Some(kition_kit::kdm::UndoScope::Person));
    assert_ne!(damage, kition_kit::session::Damage::None);
    let merged = "# Plan ahead\n\nGoals \u{1F600} here\n";
    assert_eq!(doc.text(), merged);
    assert_eq!(doc.editor_text().as_ref(), merged, "the editor shows the merged draft");
    assert!(doc.revision() > revision);
    assert!(doc.dirty());
    // The person approved the draft: the merge is one step of the person's Undo, never the
    // agent's (kition-sdk `KdmState::merge_changes`, M12a).
    assert_eq!(doc.execute("edit.undo", json!({ "scope": "agent" })).unwrap()["done"], false);
    assert_eq!(doc.text(), merged);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), PLAN, "one Undo takes the merged draft back");
    assert_eq!(doc.editor_text().as_ref(), PLAN);
}

const GOALS: &str = "# Plan\n\nGoals here\n";

/// A note with the caret after "Goals" and " x" typed there, the typing run still open.
fn typed_note() -> NoteDocument {
    let mut doc = NoteDocument::open("plan.md", GOALS.as_bytes()).unwrap();
    doc.execute("select.set", json!({ "anchor": 13, "focus": 13 })).unwrap();
    for typed in [" ", "x"] {
        kition_kit::tools::KitTools::text(&mut doc, typed, 1.0).unwrap();
    }
    assert_eq!(doc.text(), "# Plan\n\nGoals x here\n");
    assert_eq!((doc.editor.anchor, doc.editor.focus), (15, 15));
    assert!(doc.editor.typing(), "the typing run is open");
    doc
}

#[test]
fn a_draft_merged_while_the_person_types_is_one_undo_step_and_the_caret_follows_it() {
    let mut doc = typed_note();
    let typed = doc.text().to_owned();
    let before = doc.session.state_hash().unwrap();
    // The agent's draft, made on the note as it is now, writes before the caret and after it.
    let since = kition_kit::session::__version(&doc);
    let mut draft = NoteDocument::open_with_kdm_state("plan.md", &[], &kition_kit::session::__snapshot(&doc).unwrap(), &[]).unwrap();
    draft.execute("text.insert", json!({ "at": 6, "text": " ahead" })).unwrap();
    draft.execute("text.insert", json!({ "at": 27, "text": "Done.\n" })).unwrap();
    let changes = kition_kit::session::__export_changes(&draft, &since).unwrap();
    let agent = Origin::agent("agent:test");
    let revision = doc.revision();
    KitSessionDocument::merge_changes(&mut doc, &changes, &agent).unwrap();
    let merged = "# Plan ahead\n\nGoals x here\nDone.\n";
    assert_eq!(doc.text(), merged, "the typed text is kept");
    assert_eq!(doc.editor_text().as_ref(), merged);
    assert!(doc.revision() > revision);
    // The caret stays after the typed "x": moved by the text the draft put before it, not by
    // what it put after it (the draft's change is two places, not one span).
    assert_eq!((doc.editor.anchor, doc.editor.focus), (21, 21));
    assert!(!doc.editor.typing(), "the merge ended the typing run");
    let after = doc.session.state_hash().unwrap();

    // The person's one Undo takes back the merge only, exactly; the agent's takes back nothing.
    assert_eq!(doc.execute("edit.undo", json!({ "scope": "agent" })).unwrap()["done"], false);
    assert_eq!(doc.text(), merged);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), typed);
    assert_eq!(doc.editor_text().as_ref(), typed);
    assert_eq!(doc.session.state_hash().unwrap(), before, "the state before the merge, exactly");
    assert_eq!((doc.editor.anchor, doc.editor.focus), (15, 15), "the selection from before the merge");
    // Redo brings the merge back exactly, with the selection after it.
    assert_eq!(doc.execute("edit.redo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), merged);
    assert_eq!(doc.session.state_hash().unwrap(), after);
    assert_eq!((doc.editor.anchor, doc.editor.focus), (21, 21));
    // Then Undo takes back the merge, and the next one the typing run, with its selection.
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), typed);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), GOALS);
    assert_eq!((doc.editor.anchor, doc.editor.focus), (13, 13));
}

#[test]
fn a_draft_made_before_the_person_typed_merges_with_the_typing_and_undoes_alone() {
    // The agent's draft opens a comment thread on the note as it was; meanwhile the person types,
    // the run still open. Both are there after the merge, and one Undo takes back the thread only.
    let mut doc = NoteDocument::open("plan.md", GOALS.as_bytes()).unwrap();
    let since = kition_kit::session::__version(&doc);
    let mut draft = NoteDocument::open_with_kdm_state("plan.md", &[], &kition_kit::session::__snapshot(&doc).unwrap(), &[]).unwrap();
    let agent = Origin::agent("agent:test");
    draft.execute_as("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?" }), &agent).unwrap();
    let changes = kition_kit::session::__export_changes(&draft, &since).unwrap();
    doc.execute("select.set", json!({ "anchor": 13, "focus": 13 })).unwrap();
    for typed in [" ", "x"] {
        kition_kit::tools::KitTools::text(&mut doc, typed, 1.0).unwrap();
    }
    let typed = "# Plan\n\nGoals x here\n";
    assert_eq!(doc.text(), typed);
    assert!(doc.editor.typing(), "the typing run is open");
    let before = doc.session.state_hash().unwrap();
    KitSessionDocument::merge_changes(&mut doc, &changes, &agent).unwrap();
    assert_eq!(doc.text(), typed, "the typed text is kept");
    assert_eq!((doc.editor.anchor, doc.editor.focus), (15, 15), "the merge leaves the text and the caret");
    let threads = doc.execute("comment.list", json!({})).unwrap();
    assert_eq!(threads["threads"].as_array().map(Vec::len), Some(1));
    assert_eq!(threads["threads"][0]["comments"][0]["body"], "Which ones?");

    assert_eq!(doc.execute("edit.undo", json!({ "scope": "agent" })).unwrap()["done"], false);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()["threads"], json!([]));
    assert_eq!(doc.text(), typed, "Undo takes back the merge, not the typing");
    assert_eq!(doc.session.state_hash().unwrap(), before);
    assert_eq!((doc.editor.anchor, doc.editor.focus), (15, 15));
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), GOALS);
    assert_eq!((doc.editor.anchor, doc.editor.focus), (13, 13));
}

#[test]
fn a_thread_the_merge_empties_is_deleted_in_the_merge_step_and_one_undo_brings_it_back() {
    // An agent's draft deletes one comment of a two-comment thread while the person deletes the
    // other: the merge takes both removals in and the repair deletes the thread left with none,
    // inside the merge's one step (kition-sdk `KitSession::merge_changes`, data model 6.6 D9).
    // The person's one Undo gives back the exact state before the merge (the thread with the
    // comment the person kept), the next one the person's deletion; Redo the repaired state.
    let mut doc = plan();
    let added =
        doc.execute("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?", "created": "2026-11-25T10:00:00Z" })).unwrap();
    let thread = added["id"].as_str().unwrap().to_owned();
    let first = doc.execute("comment.list", json!({})).unwrap()["threads"][0]["comments"][0]["id"].as_str().unwrap().to_owned();
    let replied = doc.execute("comment.reply", json!({ "id": thread, "body": "These.", "created": "2026-11-25T10:01:00Z" })).unwrap();
    let second = replied["id"].as_str().unwrap().to_owned();
    let both = doc.execute("comment.list", json!({})).unwrap();
    let both_state = doc.session.state_hash().unwrap();
    let since = kition_kit::session::__version(&doc);
    let mut draft = NoteDocument::open_with_kdm_state("plan.md", &[], &kition_kit::session::__snapshot(&doc).unwrap(), &[]).unwrap();
    let agent = Origin::agent("agent:test");
    // (Deleting a comment is a person's command: the draft's deletion is made by its editor.)
    draft.execute("comment.delete", json!({ "id": first })).unwrap();
    let changes = kition_kit::session::__export_changes(&draft, &since).unwrap();
    doc.execute("comment.delete", json!({ "id": second })).unwrap();
    let one = doc.execute("comment.list", json!({})).unwrap();
    assert_eq!(one["threads"][0]["id"], json!(thread), "the person's delete leaves the thread");
    assert_eq!(one["threads"][0]["comments"].as_array().map(Vec::len), Some(1));
    let before = doc.session.state_hash().unwrap();

    let (scope, damage) = KitSessionDocument::merge_changes(&mut doc, &changes, &agent).unwrap();
    assert_eq!(scope, Some(kition_kit::kdm::UndoScope::Person));
    assert_ne!(damage, kition_kit::session::Damage::None);
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()["threads"], json!([]), "no empty thread");
    assert_eq!(doc.text(), PLAN);
    let merged = doc.session.state_hash().unwrap();

    assert_eq!(doc.execute("edit.undo", json!({ "scope": "agent" })).unwrap()["done"], false);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.session.state_hash().unwrap(), before, "one Undo: exactly the state before the merge");
    assert_eq!(doc.execute("comment.list", json!({})).unwrap(), one, "the thread is back with the comment the person kept");
    assert_eq!(doc.execute("edit.redo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.session.state_hash().unwrap(), merged, "Redo: exactly the repaired merge");
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()["threads"], json!([]));
    // Undo again, then the person's own deletion is the next step.
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.session.state_hash().unwrap(), before);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.session.state_hash().unwrap(), both_state);
    assert_eq!(doc.execute("comment.list", json!({})).unwrap(), both);
}

#[test]
fn a_merge_that_changes_nothing_records_no_step_and_undo_takes_back_the_persons_deletion() {
    // The person deletes a comment while an agent's draft deletes the same one: the merge takes
    // nothing in (data model 6.6 D6, D8: both removing one item, both deleting one object, are
    // the same change) and the repair writes nothing, so it records nothing (kition-sdk 6a57d68):
    // no scope, no damage, the state, the version, the undo depth, the revision and the editor's
    // undo records stay. The person's next Undo takes back their own deletion: the comment is back
    // and the selection is the one the deletion's step leaves (a comment command keeps no editor
    // record, so the selection stays where the person had it). Before, a merge that changed
    // nothing was a step of its own, and the editor took its record for the step below. (The note's
    // repair cannot take back a draft whole: a draft replying to a thread the person deleted is
    // refused by the merge, D8, so the draft here cancels against the person's own deletion.)
    let mut doc = plan();
    let added =
        doc.execute("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?", "created": "2026-11-25T10:00:00Z" })).unwrap();
    let thread = added["id"].as_str().unwrap().to_owned();
    let replied = doc.execute("comment.reply", json!({ "id": thread, "body": "These.", "created": "2026-11-25T10:01:00Z" })).unwrap();
    let second = replied["id"].as_str().unwrap().to_owned();
    doc.execute("select.set", json!({ "anchor": 8, "focus": 13 })).unwrap();
    let both = doc.execute("comment.list", json!({})).unwrap();
    let both_state = doc.session.state_hash().unwrap();
    let since = kition_kit::session::__version(&doc);
    let mut draft = NoteDocument::open_with_kdm_state("plan.md", &[], &kition_kit::session::__snapshot(&doc).unwrap(), &[]).unwrap();
    let agent = Origin::agent("agent:test");
    // (Deleting a comment is a person's command: the draft's deletion is made by its editor.)
    draft.execute("comment.delete", json!({ "id": second })).unwrap();
    let changes = kition_kit::session::__export_changes(&draft, &since).unwrap();

    doc.execute("comment.delete", json!({ "id": second })).unwrap();
    let one = doc.execute("comment.list", json!({})).unwrap();
    assert_eq!(one["threads"][0]["comments"].as_array().map(Vec::len), Some(1));
    let selection = (doc.editor.anchor, doc.editor.focus);
    let (deleted, version, revision) = (doc.session.state_hash().unwrap(), doc.session.version(), doc.revision());
    let depth = doc.session.undo_depth(kition_kit::kdm::UndoScope::Person);
    let records = (doc.editor.done.len(), doc.editor.undone.len(), doc.next_record(true).is_some());

    let (scope, damage) = KitSessionDocument::merge_changes(&mut doc, &changes, &agent).unwrap();
    assert_eq!(scope, None, "no step was recorded");
    assert_eq!(damage, kition_kit::session::Damage::None);
    assert_eq!(doc.session.state_hash().unwrap(), deleted, "the merge changes nothing");
    assert_eq!(doc.session.version(), version, "no change is logged");
    assert_eq!(doc.session.undo_depth(kition_kit::kdm::UndoScope::Person), depth, "the merge records no step");
    assert_eq!(doc.revision(), revision);
    assert_eq!((doc.editor.done.len(), doc.editor.undone.len(), doc.next_record(true).is_some()), records, "the editor records no step either");
    assert_eq!((doc.editor.anchor, doc.editor.focus), selection);
    assert_eq!(doc.execute("comment.list", json!({})).unwrap(), one);

    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true, "the person's Undo takes back their deletion");
    assert_eq!(doc.session.state_hash().unwrap(), both_state, "exactly the state before the deletion");
    assert_eq!(doc.execute("comment.list", json!({})).unwrap(), both, "the deleted comment is back");
    assert_eq!((doc.editor.anchor, doc.editor.focus), selection, "the selection the deletion's step leaves");
    assert_eq!(doc.text(), PLAN);
    assert_eq!(doc.execute("edit.redo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.session.state_hash().unwrap(), deleted, "Redo deletes the comment again");
}

#[test]
fn a_restored_state_is_taken_in_and_one_undo_takes_it_back() {
    let mut doc = plan();
    let earlier = kition_kit::session::__snapshot(&doc).unwrap();
    doc.execute("text.insert", json!({ "at": 0, "text": "Draft. " })).unwrap();
    let edited = doc.text().to_owned();
    assert_eq!(doc.editor_text().as_ref(), edited);
    let revision = doc.revision();
    KitSessionDocument::restore_state(&mut doc, &earlier, &Origin::person("user:test")).unwrap();
    assert_eq!(doc.text(), PLAN);
    assert_eq!(doc.editor_text().as_ref(), PLAN, "the editor shows the restored state");
    assert!(doc.revision() > revision);
    assert_eq!(doc.execute("edit.undo", json!({})).unwrap()["done"], true);
    assert_eq!(doc.text(), edited, "one Undo takes the restore back");
    // Another document's state is refused, changing nothing.
    let other = kition_kit::session::__snapshot(&plan()).unwrap();
    assert!(KitSessionDocument::restore_state(&mut doc, &other, &Origin::person("user:test")).is_err());
    assert_eq!(doc.text(), edited);
}

/// A note whose file is not valid UTF-8 saves the bytes it was read from: whatever a draft, an
/// earlier version or a script wrote into it was shown, answered as done, and in no file.
#[test]
fn a_read_only_note_takes_no_draft_no_earlier_version_and_no_batch() {
    let bytes = b"# Note\n\xFF broken\n";
    let mut doc = NoteDocument::open("broken.md", bytes).unwrap();
    assert!(doc.is_read_only());
    let (text, revision, since) = (doc.text().to_owned(), doc.revision(), kition_kit::session::__version(&doc));
    // The draft has the note's KDM state alone, without the file, so it can be changed.
    let snapshot = kition_kit::session::__snapshot(&doc).unwrap();
    let mut draft = NoteDocument::open_with_kdm_state("broken.md", &[], &snapshot, &[]).unwrap();
    draft.execute("text.insert", json!({ "at": 6, "text": " ahead" })).unwrap();
    let changes = kition_kit::session::__export_changes(&draft, &since).unwrap();
    let other = kition_kit::session::__snapshot(&draft).unwrap();

    let merged = KitSessionDocument::merge_changes(&mut doc, &changes, &Origin::agent("agent:test")).unwrap_err();
    assert_eq!(merged, "read-only: the file is not valid UTF-8, so a draft cannot change it");
    let restored = KitSessionDocument::restore_state(&mut doc, &other, &Origin::person("user:test")).unwrap_err();
    assert!(restored.starts_with("read-only: "), "{restored}");
    let write = json!({ "ops": [{ "op": "text.insert", "target": "root", "field": "body", "index": 0, "text": "x" }] });
    assert_eq!(doc.model_batch(&write).unwrap_err().to_json()["code"], "read-only");
    assert!(Exchange::new().batch(&mut doc, &write, false).unwrap_err().to_string().contains("read-only: "));

    // A script still reads it.
    doc.model_batch(&json!({ "ops": [{ "op": "command", "id": "text.read", "params": { "start": 0, "end": 6 } }] })).unwrap();

    assert_eq!(doc.text(), text);
    assert_eq!(doc.revision(), revision);
    assert_eq!(kition_kit::session::__version(&doc), since);
    assert!(!doc.dirty());
    assert_eq!(doc.save(None).unwrap(), bytes);
}

/// Another person's changes come from a copy that never had the file's bytes. A read-only note showed
/// them, and no save wrote them. What a live session needs besides them still works, and so do the
/// comments, which are the host's.
#[test]
fn a_read_only_note_takes_no_change_of_another_person() {
    let bytes = b"# Note\n\xFF broken\n";
    let mut doc = NoteDocument::open("broken.md", bytes).unwrap();
    let (text, revision, since) = (doc.text().to_owned(), doc.revision, kition_kit::session::__version(&doc));
    let snapshot = kition_kit::session::__snapshot(&doc).unwrap();
    let copy = || NoteDocument::open_with_kdm_state("broken.md", &[], &snapshot, &[]).unwrap();
    let refused = "read-only: the file is not valid UTF-8, so another person's change cannot change it";

    let mut other = copy();
    other.execute("text.insert", json!({ "at": 6, "text": " ahead" })).unwrap();
    let changes = kition_kit::session::__export_changes(&other, &since).unwrap();
    assert_eq!(KitSessionDocument::import_changes(&mut doc, &changes).unwrap_err(), refused);
    assert_eq!(kition_kit::session::__version(&doc), since);

    let live = |doc: &mut NoteDocument, request: LiveRequest| request.through(|key| KitSessionDocument::import_changes(doc, key), str::to_owned);
    let mut other = copy();
    live(&mut doc, LiveRequest::Start(0)).unwrap();
    live(&mut other, LiveRequest::Start(0)).unwrap();
    other.execute("text.insert", json!({ "at": 6, "text": " ahead" })).unwrap();
    let batch = other.session.export_live_batch::<NoteDocument>().unwrap();
    assert!(!batch.changes.is_empty());
    assert_eq!(doc.receive_live_batch(1, &batch).unwrap_err(), refused);
    assert_eq!((doc.text(), doc.revision, doc.dirty()), (text.as_str(), revision, false));

    let mut commented = copy();
    commented.execute("comment.add", json!({ "anchor": { "quote": "broken" }, "body": "Which byte?" })).unwrap();
    let listed = commented.execute("comment.list", json!({})).unwrap();
    let part =
        kition_kit::kdm::comments_part::KitionComments::from_list(kition_kit::kdm::comments_part::CommentsRole::Home, &"0".repeat(64), &listed)
            .unwrap();
    doc.reconcile_comments(&part).unwrap();
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()["threads"][0]["anchor"]["quote"], "broken");
    let batch = doc.session.export_live_batch::<NoteDocument>().unwrap();
    live(&mut doc, LiveRequest::Accept(1, batch.changes)).unwrap();

    assert_eq!(doc.text(), text);
    assert_eq!(doc.save(None).unwrap(), bytes);
}

#[test]
fn the_object_model_is_served_over_the_change_exchange() {
    let mut doc = plan();
    let snapshot = kition_kit::session::__snapshot(&doc).unwrap();
    let mut exchange = Exchange::new();
    let described = exchange.describe(&mut doc).unwrap();
    assert!(described.to_string().contains("\"Note\""));
    let reopened = <NoteDocument as KdmStatePort>::model_open_kdm_state("plan.md", &snapshot, &[]).unwrap();
    assert_eq!(reopened.text(), PLAN);
    assert!(<NoteDocument as KdmStatePort>::model_open_kdm_state("plan.md", b"junk", &[]).is_err());
}

#[test]
fn only_markdown_names_open() {
    assert!(NoteDocument::open("plan.txt", PLAN.as_bytes()).is_err());
    assert!(NoteDocument::open("PLAN.MARKDOWN", PLAN.as_bytes()).is_ok());
    assert!(NoteDocument::create("new.md", 0, 0).unwrap().text().is_empty());
    // A host creates a document named by a title only.
    let untitled = NoteDocument::create("untitled", 1920, 1080).unwrap();
    assert!(untitled.text().is_empty());
    assert!(untitled.commands().iter().any(|command| command.id == "text.insert"));
}

// ---- The file: synthetic edges, read-only files, external changes ------------------------------

#[test]
fn every_edge_saves_back_byte_for_byte() {
    for (label, bytes) in kition_note_kdm::file::bench::EDGE_FILES {
        let doc = NoteDocument::open("edge.md", bytes).unwrap();
        assert_eq!(doc.save(None).unwrap(), *bytes, "{label}");
        let snapshot = kition_kit::session::__snapshot(&doc).unwrap();
        let shared = NoteDocument::open_with_kdm_state("edge.md", &[], &snapshot, &[]).unwrap();
        assert_eq!(shared.save(None).unwrap(), *bytes, "{label}: a co-editor without the file");
    }
}

#[test]
fn an_edit_in_a_crlf_note_changes_only_its_bytes() {
    let mut doc = NoteDocument::open("plan.md", b"\xEF\xBB\xBFone\r\ntwo\r\nthree\r\n").unwrap();
    // "two" starts at 4; text pasted with CRLF endings takes the note's.
    doc.execute("text.insert", json!({ "at": 4, "text": "new\r\nline\r\n" })).unwrap();
    assert_eq!(doc.save(None).unwrap(), b"\xEF\xBB\xBFone\r\nnew\r\nline\r\ntwo\r\nthree\r\n");
    assert!(!doc.text().contains('\r'));
}

#[test]
fn a_mixed_note_keeps_every_cr_through_an_edit() {
    let mut doc = NoteDocument::open("mixed.md", b"one\r\ntwo\nthree\rfour\n").unwrap();
    assert_eq!(doc.inspect().unwrap()["lineEndings"]["eol"], "mixed");
    doc.execute("text.insert", json!({ "at": 0, "text": "zero\n" })).unwrap();
    assert_eq!(doc.save(None).unwrap(), b"zero\none\r\ntwo\nthree\rfour\n");
}

#[test]
fn invalid_utf8_opens_read_only_and_saves_its_bytes() {
    let bytes = kition_note_kdm::file::bench::INVALID_UTF8_FILE;
    let mut doc = NoteDocument::open("broken.md", bytes).unwrap();
    assert!(doc.is_read_only());
    assert_eq!(doc.text(), "# Note\n\u{FFFD}\u{FFFD} broken\n");
    let error = doc.execute("text.insert", json!({ "at": 0, "text": "x" })).unwrap_err();
    assert!(error.starts_with("read-only"), "{error}");
    assert_eq!(doc.execute("text.read", json!({ "start": 0, "end": 6 })).unwrap()["text"], "# Note");
    assert!(doc.disabled_commands().contains(&"text.insert".to_owned()));
    assert_eq!(doc.save(None).unwrap(), bytes);
    let found = doc.check();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, "note.invalid-utf8");
    assert!(doc.merge_file(b"# Note\n").unwrap_err().starts_with("read-only"));
}

#[test]
fn an_external_change_merges_with_unsaved_edits() {
    let mut doc = NoteDocument::open("plan.md", b"# Plan\n\nFirst point.\nSecond point.\n").unwrap();
    doc.execute("text.insert", json!({ "at": 19, "text": ", edited here" })).unwrap();
    let answer = doc.merge_file(b"# Plan\n\nFirst point.\nSecond point, edited outside.\n").unwrap();
    assert_eq!(answer["changed"], true);
    assert_eq!(doc.text(), "# Plan\n\nFirst point, edited here.\nSecond point, edited outside.\n");
    // The person's edit is still theirs to undo; the merge is not an undo step.
    doc.execute("edit.undo", json!({})).unwrap();
    assert_eq!(doc.text(), "# Plan\n\nFirst point.\nSecond point, edited outside.\n");
    // The same file again changes nothing; a later change merges from it.
    assert_eq!(doc.merge_file(b"# Plan\n\nFirst point.\nSecond point, edited outside.\n").unwrap()["changed"], false);
    assert!(doc.merge_file(b"\xFF").unwrap_err().starts_with("note.invalid-utf8"));
}

#[test]
fn an_external_change_of_a_clean_note_leaves_it_saved() {
    let mut doc = NoteDocument::open("plan.md", b"# Plan\n").unwrap();
    doc.mark_saved();
    assert_eq!(doc.merge_file(b"# Plan\n\nAgreed in a draft.\n").unwrap()["changed"], true);
    assert_eq!(doc.text(), "# Plan\n\nAgreed in a draft.\n");
    assert!(!doc.dirty(), "a clean note that took the file has nothing to save");
    // With unsaved edits the merge keeps them, and they are still unsaved.
    doc.execute("text.insert", json!({ "at": 6, "text": " now" })).unwrap();
    doc.merge_file(b"# Plan\n\nAgreed in a draft.\nMore.\n").unwrap();
    assert_eq!(doc.text(), "# Plan now\n\nAgreed in a draft.\nMore.\n");
    assert!(doc.dirty());
}

#[test]
fn an_external_change_of_line_endings_is_taken() {
    let mut doc = NoteDocument::open("plan.md", b"a\nb\n").unwrap();
    assert_eq!(doc.merge_file(b"a\r\nb\r\n").unwrap()["changed"], true);
    assert_eq!(doc.save(None).unwrap(), b"a\r\nb\r\n");
}

#[test]
fn a_stored_kdm_state_takes_the_files_line_style() {
    let a = NoteDocument::open("plan.md", b"a\nb\n").unwrap();
    let snapshot = kition_kit::session::__snapshot(&a).unwrap();
    let b = NoteDocument::open_with_kdm_state("plan.md", b"a\r\nb\r\nc\r\n", &snapshot, &[]).unwrap();
    assert_eq!(b.text(), "a\nb\nc\n");
    assert_eq!(b.save(None).unwrap(), b"a\r\nb\r\nc\r\n");
    assert_eq!(b.doc_id(), a.doc_id());
    // A file that is not UTF-8 opens read-only, without the KDM state.
    assert!(NoteDocument::open_with_kdm_state("plan.md", b"\xFF", &snapshot, &[]).unwrap().is_read_only());
}

#[test]
fn inspect_from_the_view_s_chunks_matches_the_whole_note_indexed() {
    let text = "---\ntitle: A\ntags: [x]\n---\n# One\n\nbody #tag\n\nSetext\n------\n\n- [ ] open\n- [x] done\n\n### Deep\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> [!tip] Hi\n> there\n\n# Two\n\nwords here ^block\n";
    let doc = NoteDocument::open("a.md", text.as_bytes()).unwrap();
    let inspected = doc.inspect().unwrap();
    let ix = kition_note_markdown::index(text);
    let outline: Vec<serde_json::Value> = ix
        .headings
        .iter()
        .enumerate()
        .map(|(at, heading)| {
            // A note opened gives its sections ids in document order.
            json!({ "id": format!("section:{}", at + 1), "path": heading.path, "level": heading.level, "line": ix.lines.line_of(heading.range.start) + 1 })
        })
        .collect();
    assert_eq!(inspected["outline"], json!(outline));
    assert_eq!(inspected["words"], json!(ix.words));
    assert_eq!(
        inspected["tasks"],
        json!({ "open": 1, "done": 1, "list": [
            { "id": "task:1", "text": "open", "checked": false, "line": 12 },
            { "id": "task:2", "text": "done", "checked": true, "line": 13 },
        ] })
    );
    assert_eq!(inspected["links"]["tags"], json!(ix.tags.len()));
    assert_eq!(inspected["links"]["blockIds"], json!(ix.block_ids.len()));
    assert_eq!(inspected["callouts"], json!(ix.callouts.len()));
    assert_eq!(inspected["tables"][0]["line"], json!(ix.lines.line_of(ix.tables[0].range.start) + 1));
    assert_eq!(inspected["properties"].as_array().map(Vec::len), Some(2));
    assert_eq!(inspected["heading"], json!("One"));
}

#[test]
fn an_agents_reply_is_shown_from_the_objects_it_names_only() {
    // `modelReply` (kition-sdk `__model_reply`) reads the tool ids of the objects a reply names,
    // never the whole note's: a reply naming one of many threads comes back as the full read shows
    // it, and one naming none comes back unchanged.
    let mut doc = plan();
    let added: Vec<String> = (0..200)
        .map(|index| {
            let answer = doc
                .execute(
                    "comment.add",
                    json!({ "anchor": { "quote": "Goals" }, "body": format!("Comment {index}"), "created": "2026-11-25T10:00:00Z" }),
                )
                .unwrap();
            // The KDM state's id of the thread: what a reply names.
            crate::premise::object_of(answer["id"].as_str().unwrap()).to_owned()
        })
        .collect();
    let thread = added[100].clone();
    let full = kition_kit::kdm::tool_ids::ToolIds::of_kdm_state(doc.session.kdm_state());
    let mut threads = serde_json::Map::new();
    threads.insert(thread.clone(), json!({ "open": true }));
    let naming = json!({ "thread": thread, "threads": threads, "note": "Goals" });
    let shown: serde_json::Value = serde_json::from_str(&kition_kit::session::__model_reply(&doc, &naming.to_string()).unwrap()).unwrap();
    assert_eq!(shown, full.show_json(&naming));
    let none = json!({ "words": 3, "outline": [{ "path": ["Plan"], "line": 1 }], "text": "Goals" });
    assert_eq!(kition_kit::session::__model_reply(&doc, &none.to_string()).unwrap(), none.to_string());
}

#[test]
fn a_comments_part_read_from_a_lagging_anchor_brings_in_no_change() {
    // A stored anchor may lag its quote (an undo puts back the range it had before another
    // person's concurrent edit); comment.list reads it where the quote is now, and the comments
    // part is written from that list. Bringing the part in when the note opens changes nothing:
    // every editor of a live session does it, and a change of each one's own would split them.
    let mut doc = plan();
    let added = doc.execute("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?" })).unwrap();
    let thread = added["id"].as_str().unwrap().strip_prefix(kition_kit::comments::THREAD).unwrap().to_owned();
    let lagging = doc.session.kdm_state().get(&kition_kit::kdm::ObjectId::from_string(&thread), "anchor").unwrap();
    doc.execute("text.insert", json!({ "at": 0, "text": "AB" })).unwrap();
    doc.session
        .execute(&Origin::system("test"), |_, tx| {
            tx.set(&kition_kit::kdm::ObjectId::from_string(&thread), "anchor", lagging.clone())
                .map_err(|error| kition_kit::session::KitError::new(error.to_string()))
        })
        .unwrap();
    let listed = doc.execute("comment.list", json!({})).unwrap();
    assert_eq!(listed["threads"][0]["anchor"]["range"], json!({ "start": 10, "end": 15 }), "{listed}");
    let part =
        kition_kit::kdm::comments_part::KitionComments::from_list(kition_kit::kdm::comments_part::CommentsRole::Home, &"0".repeat(64), &listed)
            .unwrap();
    let before = kition_kit::session::__snapshot(&doc).unwrap();
    doc.reconcile_comments(&part).unwrap();
    assert_eq!(kition_kit::session::__snapshot(&doc).unwrap(), before, "no change: the part reads as the note stores it");

    // A part whose anchor is elsewhere is the thread's place (the part is their home).
    let mut moved = part.clone();
    moved.threads[0].anchor = json!({ "ids": ["note"], "field": "body", "range": { "start": 2, "end": 8 }, "quote": "# Plan" });
    doc.reconcile_comments(&moved).unwrap();
    assert_eq!(doc.execute("comment.list", json!({})).unwrap()["threads"][0]["anchor"]["range"], json!({ "start": 2, "end": 8 }));
}

/// A file emptied by another program is the note's text, as any other change of the file is; no
/// file at all (`open_with_kdm_state` with no bytes) is the stored note.
#[test]
fn a_file_emptied_while_the_note_was_closed_opens_empty() {
    let mut a = plan();
    a.execute("comment.add", json!({ "anchor": { "quote": "Goals" }, "body": "Which ones?", "created": "2026-11-24T10:00:00Z" })).unwrap();
    let snapshot = kition_kit::session::__snapshot(&a).unwrap();
    let mut b = NoteDocument::open_file_with_kdm_state("plan.md", &[], &snapshot, &[]).unwrap();
    assert_eq!(b.text(), "");
    assert_eq!(b.save(None).unwrap(), b"");
    assert_eq!(b.doc_id(), a.doc_id());
    assert!(!b.session.can_undo(), "the import is not the person's undo step");
    assert_eq!(b.execute("comment.list", json!({})).unwrap()["threads"].as_array().unwrap().len(), 1, "its comments stay");
    // Their text is gone: the same word written later is not it, nor does the comments part the
    // host kept from before say so.
    let listed = a.execute("comment.list", json!({})).unwrap();
    let part =
        kition_kit::kdm::comments_part::KitionComments::from_list(kition_kit::kdm::comments_part::CommentsRole::Home, &"0".repeat(64), &listed)
            .unwrap();
    b.reconcile_comments(&part).unwrap();
    b.execute("text.insert", json!({ "at": 0, "text": "Other notes.\n\nGoals of the year\n" })).unwrap();
    assert_eq!(b.execute("comment.list", json!({})).unwrap()["threads"][0]["orphaned"], true);
    assert_eq!(NoteDocument::open_with_kdm_state("plan.md", &[], &snapshot, &[]).unwrap().text(), PLAN);
}

/// A save writes the note as it was when the save began. What is typed while it is written is not
/// in the file, and what another program then takes out of the file goes from the note.
#[test]
fn a_file_changed_after_a_save_is_merged_against_what_the_save_wrote() {
    let mut doc = NoteDocument::open("a.md", b"A\n").unwrap();
    doc.execute("text.insert", json!({ "at": 1, "text": "B" })).unwrap();
    let written = doc.save(None).unwrap();
    doc.execute("text.insert", json!({ "at": 2, "text": "C" })).unwrap();
    doc.file_written(&written);
    assert_eq!(doc.text(), "ABC\n", "what was typed meanwhile stays");
    doc.merge_file(b"A\n").unwrap();
    assert_eq!(doc.text(), "AC\n");
}

/// What a co-editor adds while the save is written is not in the file: another program's change of
/// that file does not take it away.
#[test]
fn a_co_editor_s_change_the_save_did_not_write_stays_when_the_file_changes() {
    let mut a = NoteDocument::open("a.md", b"# Plan\n\n1\n").unwrap();
    a.execute("text.insert", json!({ "at": 9, "text": "0" })).unwrap();
    let since = kition_kit::session::__version(&a);
    let mut b = NoteDocument::open_with_kdm_state("a.md", &[], &kition_kit::session::__snapshot(&a).unwrap(), &[]).unwrap();
    let written = a.save(None).unwrap();
    assert_eq!(written, b"# Plan\n\n10\n");
    b.execute("text.insert", json!({ "at": 10, "text": "0" })).unwrap();
    kition_kit::session::__import_changes(&mut a, &kition_kit::session::__export_changes(&b, &since).unwrap()).unwrap();
    a.file_written(&written);
    a.merge_file(b"# Plans\n\n10\n").unwrap();
    assert_eq!(a.text(), "# Plans\n\n100\n");
    assert!(a.dirty(), "the file does not hold it yet");
    // Their save of it, later, brings nothing in twice.
    assert_eq!(a.merge_file(b"# Plans\n\n100\n").unwrap()["changed"], false);
    assert_eq!(a.text(), "# Plans\n\n100\n");
    assert!(!a.dirty());
}

/// A co-editor saves and types on, and all of it is here already: their file is behind the note,
/// not a deletion.
#[test]
fn a_co_editor_s_save_from_before_their_last_words_takes_none_away() {
    let mut a = NoteDocument::open("a.md", b"one\nlast\n").unwrap();
    let since = kition_kit::session::__version(&a);
    let mut b = NoteDocument::open_with_kdm_state("a.md", &[], &kition_kit::session::__snapshot(&a).unwrap(), &[]).unwrap();
    b.execute("text.insert", json!({ "at": 3, "text": " two" })).unwrap();
    let saved = b.save(None).unwrap();
    b.execute("text.insert", json!({ "at": 7, "text": " three" })).unwrap();
    kition_kit::session::__import_changes(&mut a, &kition_kit::session::__export_changes(&b, &since).unwrap()).unwrap();
    a.merge_file(&saved).unwrap();
    assert_eq!(a.text(), "one two three\nlast\n");
}

/// Reading what the file would be is no save: it does not push out what a save under way wrote.
#[test]
fn asking_for_the_file_s_size_changes_no_later_merge() {
    let mut a = NoteDocument::open("a.md", b"A\n").unwrap();
    let since = kition_kit::session::__version(&a);
    let mut b = NoteDocument::open_with_kdm_state("a.md", &[], &kition_kit::session::__snapshot(&a).unwrap(), &[]).unwrap();
    let written = a.save(None).unwrap();
    b.execute("text.insert", json!({ "at": 1, "text": "X" })).unwrap();
    kition_kit::session::__import_changes(&mut a, &kition_kit::session::__export_changes(&b, &since).unwrap()).unwrap();
    a.execute("text.insert", json!({ "at": 2, "text": "Y" })).unwrap();
    for _ in 0..4 {
        a.execute("file.properties", json!({})).unwrap();
    }
    a.file_written(&written);
    a.merge_file(b"AX\n").unwrap();
    assert_eq!(a.text(), "AXY\n");
}

/// The same with a co-editor, whose change comes in while the save is written: once they save it
/// too, it is not brought in twice.
#[test]
fn a_co_editor_s_change_during_a_save_is_not_merged_twice() {
    let mut a = NoteDocument::open("a.md", b"one\ntwo\n").unwrap();
    a.execute("text.insert", json!({ "at": 3, "text": " mine" })).unwrap();
    let since = kition_kit::session::__version(&a);
    let mut b = NoteDocument::open_with_kdm_state("a.md", &[], &kition_kit::session::__snapshot(&a).unwrap(), &[]).unwrap();
    let written = a.save(None).unwrap();
    b.execute("text.insert", json!({ "at": 12, "text": " theirs" })).unwrap();
    let change = kition_kit::session::__export_changes(&b, &since).unwrap();
    kition_kit::session::__import_changes(&mut a, &change).unwrap();
    assert_eq!(a.text(), "one mine\ntwo theirs\n");
    a.file_written(&written);
    a.merge_file(&b.save(None).unwrap()).unwrap();
    assert_eq!(a.text(), "one mine\ntwo theirs\n");
}
