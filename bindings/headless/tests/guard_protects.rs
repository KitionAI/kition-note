//! Concurrency protection still holds by typed id (agent-interface standard, section 4): for each
//! family of kept writes (one per handler and per kind of id), through the kits' MCP server's
//! tools with `basis`: (a) another writer changes what this write reads on the same object, and the
//! write is refused as a conflict naming the object by its typed id, nothing written; (b) another
//! writer changes an unrelated object, and the write applies, both changes kept.
//!
//! The other writer is a colleague's program changing the `.md` (the body's objects: `note`,
//! `section:N`, `task:N`, `table:N`, `link:N`, `property:N`), or another agent of the same server
//! (comment threads and comments, `thread:<id>` and `comment:<id>`, which live beside the file and
//! which only the comment commands write). The comment types carry kition-sdk's shared tool
//! ids, so the guard names a thread `thread:<id>` in others' changes; the note's premises name it
//! the same way (a premise on the bare id would hold nothing).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use serde_json::{Value, json};

/// The objects a refused write's conflicts name: a conflict's object (`id`), or the place it
/// holds (`place.id`) and the objects under it (`place.under`).
fn conflict_ids(refused: &Value) -> Vec<String> {
    let conflicts = refused["conflicts"].as_array().or_else(|| refused["error"]["data"]["conflicts"].as_array());
    let mut ids = Vec::new();
    for conflict in conflicts.unwrap_or_else(|| panic!("conflicts: {refused}")) {
        let named = conflict
            .get("id")
            .into_iter()
            .chain(conflict.pointer("/place/id"))
            .chain(conflict.pointer("/place/under").and_then(Value::as_array).into_iter().flatten());
        let named: Vec<String> = named.map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned)).collect();
        assert!(!named.is_empty(), "a conflict names its object: {conflict}");
        ids.extend(named);
    }
    ids
}

/// Whether `id` is a typed id: the root `note`, or `<kind>:<value>`.
fn typed(id: &str) -> bool {
    id == "note" || id.split_once(':').is_some_and(|(kind, value)| !kind.is_empty() && !value.is_empty())
}

/// `steps` with `basis` is refused as a conflict that names `object`, every object it names
/// typed, and the file is as it was.
async fn refused_naming(f: &Fixture, basis: &str, steps: Value, object: &str) {
    let before = f.text();
    let refused = f.run(basis, steps.clone()).await.unwrap_err();
    assert_eq!(code(&refused), "conflict", "{steps}: {refused}");
    let ids = conflict_ids(&refused);
    assert!(ids.iter().any(|id| id == object), "{steps}: the conflict names {object}: {ids:?} {refused}");
    assert!(ids.iter().all(|id| typed(id)), "{steps}: typed ids only: {ids:?}");
    assert_eq!(f.text(), before, "{steps}: nothing written");
}

/// A body write: the command and its parameters, the colleague's change of what it reads, the
/// object the conflict names, and what the write leaves in the file.
type Case = (&'static str, Value, (&'static str, Value), &'static str, &'static str);

/// The note's body writes, each by the place or id an agent names: a colleague edits what the
/// write reads (refused, naming the note or the object by its typed id), or another part (applied,
/// both edits in the file).
#[tokio::test(flavor = "multi_thread")]
async fn body_writes_are_refused_when_their_object_changed_and_apply_beside_another_change() {
    let notes_edit = ("text.findReplace", json!({ "find": "Some closing notes.", "replace": "Their closing notes." }));
    // (write, the colleague's change of what it reads, the object the conflict names, what the
    // write leaves in the file). The unrelated change is `notes_edit` unless the write is there.
    let intro = NOTE.chars().take(NOTE.find("Intro text").unwrap()).count();
    let cases: Vec<Case> = vec![
        (
            "text.replace",
            json!({ "start": intro, "end": intro + 10, "text": "Opening" }),
            ("text.findReplace", json!({ "find": "Intro text", "replace": "Their intro" })),
            "note",
            "Opening with a",
        ),
        (
            "section.replace",
            json!({ "id": "section:2", "markdown": "- Ship it" }),
            ("text.findReplace", json!({ "find": "Collect feedback", "replace": "Gather feedback" })),
            "note",
            "- Ship it",
        ),
        (
            "heading.setLevel",
            json!({ "id": "section:4", "level": 3 }),
            ("heading.setLevel", json!({ "heading": ["Launch plan", "Timeline"], "level": 4 })),
            "note",
            "\n### Timeline",
        ),
        (
            "task.set",
            json!({ "id": "task:1", "checked": true }),
            ("task.set", json!({ "blockId": "draft", "checked": true })),
            "note",
            "- [x] Draft the announcement",
        ),
        (
            "table.setCell",
            json!({ "id": "table:1", "row": 1, "column": 1, "text": "Mine" }),
            ("table.setCell", json!({ "table": 0, "row": 1, "column": 1, "text": "Theirs" })),
            "note",
            "| 1 | Mine |",
        ),
        (
            "link.update",
            json!({ "id": "link:1", "destination": "timeline", "text": "the timeline" }),
            ("text.findReplace", json!({ "find": "[[timeline]]", "replace": "[[schedule]]" })),
            "note",
            "[[timeline|the timeline]]",
        ),
        (
            "property.set",
            json!({ "key": "status", "value": "review" }),
            ("property.set", json!({ "key": "status", "value": "final" })),
            "note",
            "status: review",
        ),
        (
            "block.replace",
            json!({ "blockId": "book", "markdown": "- [ ] Book the room ^book" }),
            ("text.findReplace", json!({ "find": "Book the review meeting", "replace": "Book the meeting" })),
            "note",
            "Book the room ^book",
        ),
        (
            "comment.add",
            json!({ "anchor": { "quote": "Beta build" }, "body": "Which build?" }),
            ("text.findReplace", json!({ "find": "Beta build", "replace": "Alpha build" })),
            "note",
            "",
        ),
    ];
    for (command, params, theirs, object, mine) in cases {
        let f = Fixture::new();
        let write = step(command, params.clone());
        // (a) The same object.
        let basis = f.observe().await;
        f.colleague(&[(theirs.0, theirs.1.clone())]);
        refused_naming(&f, &basis, write.clone(), object).await;
        f.shutdown().await;
        // (b) Another object: both changes are kept.
        let f = Fixture::new();
        let basis = f.observe().await;
        f.colleague(&[(notes_edit.0, notes_edit.1.clone())]);
        f.run(&basis, write.clone()).await.unwrap_or_else(|refused| panic!("{command} {params} after an unrelated change: {refused}"));
        let text = f.text();
        assert!(text.contains("Their closing notes.") && text.contains(mine), "{command} {params}: both changes kept:\n{text}");
        f.shutdown().await;
    }
}

/// `note.write` rests on the whole note: any change of the body refuses it, naming the note; a
/// change of a comment thread beside it does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_whole_note_write_rests_on_the_note_and_not_on_its_threads() {
    let f = Fixture::new();
    let added = f.ok("run", json!({ "steps": [{ "command": "comment.add", "params": { "anchor": { "ids": ["note"] }, "body": "Done?" } }] })).await;
    let thread = added["completed"][0]["result"]["id"].as_str().unwrap().to_owned();
    let write = step("note.write", json!({ "markdown": "# Launch plan\n\nMine.\n" }));
    let basis = f.observe().await;
    f.colleague(&[("text.findReplace", json!({ "find": "Some closing notes.", "replace": "Their closing notes." }))]);
    refused_naming(&f, &basis, write.clone(), "note").await;
    let basis = f.observe().await;
    f.call_by("agent-other", "run", json!({ "steps": [{ "command": "comment.resolve", "params": { "id": thread } }] })).await;
    f.run(&basis, write).await.unwrap();
    assert_eq!(f.text(), "# Launch plan\n\nMine.\n");
    let threads = f.ok("run", json!({ "steps": [{ "command": "comment.list", "params": {} }] })).await;
    assert_eq!(threads["completed"][0]["result"]["threads"][0]["resolved"], json!(true), "{threads}");
    f.shutdown().await;
}

/// The comment threads as `comment.list` answers them now.
async fn threads(f: &Fixture) -> Vec<Value> {
    let read = f.ok("run", json!({ "steps": [{ "command": "comment.list", "params": {} }] })).await;
    read["completed"][0]["result"]["threads"].as_array().unwrap().clone()
}

/// Two threads by this agent, each with its first comment: `(thread, comment)` of each.
async fn two_threads(f: &Fixture) -> [(String, String); 2] {
    let mut made = Vec::new();
    for (quote, body) in [("Beta build", "Which build?"), ("Venue", "Which venue?")] {
        let added = f.ok("run", json!({ "steps": [{ "command": "comment.add", "params": { "anchor": { "quote": quote }, "body": body } }] })).await;
        let thread = added["completed"][0]["result"]["id"].as_str().unwrap().to_owned();
        let listed = threads(f).await;
        let comment = listed.iter().find(|candidate| candidate["id"] == json!(thread)).unwrap()["comments"][0]["id"].as_str().unwrap().to_owned();
        made.push((thread, comment));
    }
    [made[0].clone(), made[1].clone()]
}

/// The thread `id` as `comment.list` answers it now.
async fn thread(f: &Fixture, id: &str) -> Value {
    threads(f).await.into_iter().find(|candidate| candidate["id"] == json!(id)).unwrap_or(Value::Null)
}

/// `comment.resolve` rests on the thread's `resolved`: another agent's resolve of the same thread
/// refuses it, naming `thread:<id>`; of another thread, it applies and both are kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_resolve_is_refused_by_the_same_threads_change_by_its_typed_id() {
    let f = Fixture::new();
    let [(a, _), (b, _)] = two_threads(&f).await;
    let basis = f.observe().await;
    f.call_by("agent-other", "run", json!({ "steps": [{ "command": "comment.resolve", "params": { "id": a } }] })).await;
    refused_naming(&f, &basis, step("comment.resolve", json!({ "id": a, "resolved": false })), &a).await;
    assert_eq!(thread(&f, &a).await["resolved"], json!(true), "the other agent's resolve stands");
    let basis = f.observe().await;
    f.call_by("agent-other", "run", json!({ "steps": [{ "command": "comment.resolve", "params": { "id": b } }] })).await;
    f.run(&basis, step("comment.resolve", json!({ "id": a, "resolved": false }))).await.unwrap();
    assert_eq!((thread(&f, &a).await["resolved"].clone(), thread(&f, &b).await["resolved"].clone()), (json!(false), json!(true)));
    f.shutdown().await;
}

/// `comment.reply` rests on its thread as the agent read it: another agent's resolve of it, or its move to
/// other words, refuses the reply, naming `thread:<id>`. Text written above the thread, which moves its
/// range along with its words, does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_rests_on_its_thread_as_it_was_read() {
    let f = Fixture::new();
    let [(a, _), _] = two_threads(&f).await;
    let reply = || step("comment.reply", json!({ "id": a, "body": "Build 2." }));
    for change in [("comment.resolve", json!({ "id": a })), ("comment.move", json!({ "id": a, "anchor": { "quote": "Feedback round" } }))] {
        let basis = f.observe().await;
        f.call_by("agent-other", "run", json!({ "steps": step(change.0, change.1) })).await;
        refused_naming(&f, &basis, reply(), &a).await;
        assert_eq!(thread(&f, &a).await["comments"].as_array().map(Vec::len), Some(1), "{}", change.0);
    }
    let basis = f.observe().await;
    f.call_by("agent-other", "run", json!({ "steps": step("text.findReplace", json!({ "find": "Intro text", "replace": "A longer intro" })) })).await;
    f.run(&basis, reply()).await.unwrap();
    assert_eq!(thread(&f, &a).await["comments"].as_array().map(Vec::len), Some(2));
    f.shutdown().await;
}

/// `comment.edit` rests on the comment's `body` and `author`: a change of that comment's text by
/// another agent of the same server, which writes as the same author (`agent:local`), refuses it,
/// naming `comment:<id>`; of another comment, it applies and both are kept.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_is_refused_by_the_same_comments_change_by_its_typed_id() {
    let f = Fixture::new();
    let [(a, first), (b, second)] = two_threads(&f).await;
    let edit = |comment: &str, body: &str| json!({ "steps": step("comment.edit", json!({ "id": comment, "body": body })) });
    let basis = f.observe().await;
    f.call_by("agent-other", "run", edit(&first, "Theirs")).await;
    refused_naming(&f, &basis, step("comment.edit", json!({ "id": first, "body": "Mine" })), &first).await;
    assert_eq!(thread(&f, &a).await["comments"][0]["body"], json!("Theirs"), "the other writer's text stands");
    let basis = f.observe().await;
    f.call_by("agent-other", "run", edit(&second, "Theirs too")).await;
    f.run(&basis, step("comment.edit", json!({ "id": first, "body": "Mine" }))).await.unwrap();
    assert_eq!(
        (thread(&f, &a).await["comments"][0]["body"].clone(), thread(&f, &b).await["comments"][0]["body"].clone()),
        (json!("Mine"), json!("Theirs too"))
    );
    f.shutdown().await;
}

/// `comment.reply` rests on its thread being there: another writer's delete of the thread refuses
/// it `deleted`, naming `thread:<id>`; another thread deleted, it applies.
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_is_refused_by_its_threads_delete_by_its_typed_id() {
    let f = Fixture::new();
    let [(a, _), (b, _)] = two_threads(&f).await;
    let basis = f.observe().await;
    f.call_by("agent-other", "run", json!({ "steps": step("comment.delete", json!({ "id": b })) })).await;
    f.run(&basis, step("comment.reply", json!({ "id": a, "body": "Build 2." }))).await.unwrap();
    assert_eq!(thread(&f, &a).await["comments"].as_array().map(Vec::len), Some(2));
    assert_eq!(thread(&f, &b).await, Value::Null);
    let basis = f.observe().await;
    f.call_by("agent-other", "run", json!({ "steps": step("comment.delete", json!({ "id": a })) })).await;
    let refused = f.run(&basis, step("comment.reply", json!({ "id": a, "body": "Build 3." }))).await.unwrap_err();
    assert_eq!(reasons(&refused), "deleted", "{refused}");
    assert!(conflict_ids(&refused).contains(&a), "{refused}");
    f.shutdown().await;
}
