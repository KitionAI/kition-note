//! Call context: the note keeps editor state (the selection, folds, the view's width and the
//! heading under the pointer) that no agent's command reads. Every write an agent is offered
//! declares no `reads`, and runs the same whatever the person's editor shows; `check_context`
//! passes with the kit's editor-state list.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::CallContext;
use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use kition_note_kit::{EDITOR_STATE, KitDocument, NoteDocument};
use serde_json::{Value, json};

const NOTE: &str = "---\ntitle: Launch plan\nstatus: draft\n---\n\n# Launch plan\n\nIntro text with a [[timeline]] link.\n\n## Goals\n\n- Ship the beta\n- Collect feedback\n\n## Tasks\n\n- [ ] Draft the announcement ^draft\n- [ ] Book the review meeting ^book\n\n## Timeline\n\n| Week | Milestone |\n| --- | --- |\n| 1 | Beta build |\n| 2 | Feedback round |\n";

/// One call of every write an agent is offered, as an agent writes it (objects by the ids
/// `note_inspect` lists).
fn samples() -> Vec<(&'static str, Value)> {
    vec![
        ("text.replace", json!({ "start": 10, "end": 12, "text": "Y" })),
        ("text.replace", json!({ "start": 10, "end": 10, "text": "X" })),
        ("text.replace", json!({ "start": 10, "end": 12, "text": "" })),
        ("text.findReplace", json!({ "find": "beta", "replace": "gamma" })),
        ("note.write", json!({ "markdown": "# New\n" })),
        ("section.replace", json!({ "id": "section:2", "markdown": "- One" })),
        ("section.insert", json!({ "id": "section:2", "position": "end", "markdown": "- Two" })),
        ("section.insert", json!({ "markdown": "The end." })),
        ("section.delete", json!({ "id": "section:2" })),
        ("section.move", json!({ "id": "section:2", "to": "section:4", "position": "after" })),
        ("heading.setLevel", json!({ "id": "section:2", "level": 3 })),
        ("block.replace", json!({ "blockId": "draft", "markdown": "- [ ] Draft it" })),
        ("block.setId", json!({ "blockId": "draft", "to": "first" })),
        ("task.set", json!({ "id": "task:1", "checked": true })),
        ("property.set", json!({ "key": "status", "value": "review" })),
        ("property.delete", json!({ "key": "status" })),
        ("property.rename", json!({ "key": "status", "to": "state" })),
        ("table.add", json!({ "columns": 2 })),
        ("table.setCell", json!({ "id": "table:1", "row": 1, "column": 1, "text": "Alpha" })),
        ("table.insertRow", json!({ "id": "table:1", "at": 2 })),
        ("table.insertColumn", json!({ "id": "table:1", "at": 1 })),
        ("table.deleteRow", json!({ "id": "table:1", "row": 1 })),
        ("table.deleteColumn", json!({ "id": "table:1", "column": 1 })),
        ("table.moveRow", json!({ "id": "table:1", "from": 1, "to": 2 })),
        ("table.moveColumn", json!({ "id": "table:1", "from": 0, "to": 1 })),
        ("table.align", json!({ "id": "table:1", "column": 1, "align": "center" })),
        ("table.format", json!({ "id": "table:1" })),
        ("link.insert", json!({ "at": 10, "destination": "Other" })),
        ("link.update", json!({ "id": "link:1", "destination": "Elsewhere" })),
        ("comment.add", json!({ "anchor": { "quote": "Beta build" }, "body": "Which?" })),
        ("file.setLineEndings", json!({ "eol": "crlf" })),
        // The editor's (kit.json `agent.editorOnly`), which do the same whatever the selection too.
        ("text.insert", json!({ "at": 10, "text": "X" })),
        ("text.delete", json!({ "start": 10, "end": 12 })),
        ("block.append", json!({ "markdown": "The end." })),
        ("block.setId", json!({ "line": 12, "to": "ship" })),
        ("task.set", json!({ "line": 17, "checked": true })),
        ("section.replace", json!({ "heading": ["Launch plan", "Goals"], "markdown": "- One" })),
        ("table.setCell", json!({ "table": 0, "row": 1, "column": 1, "text": "Alpha" })),
        ("link.update", json!({ "line": 8, "index": 0, "destination": "Elsewhere" })),
    ]
}

/// The commands an agent is offered on a thread that is there.
const ON_A_THREAD: [&str; 5] = ["comment.reply", "comment.edit", "comment.resolve", "comment.move", "comment.delete"];

/// A note opened with the person's editor somewhere: a selection, a fold, a width.
fn opened(selection: Value) -> NoteDocument {
    let mut doc = NoteDocument::open("plan.md", NOTE.as_bytes()).unwrap();
    doc.execute("select.set", selection).unwrap();
    doc
}

#[test]
fn no_write_an_agent_is_offered_reads_editor_state() {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    // The commands kit.json keeps for a person (`agent.editorOnly` keys without `#parameter`).
    let excluded: Vec<&str> =
        manifest["agent"]["editorOnly"].as_object().unwrap().keys().map(String::as_str).filter(|key| !key.contains('#')).collect();
    let doc = NoteDocument::create("a.md", 1, 1).unwrap();
    let offered: Vec<_> = doc.commands().into_iter().filter(|command| command.schema.is_some() && !excluded.contains(&command.id.as_str())).collect();
    for command in &offered {
        assert!(command.reads.is_empty(), "{} declares reads {:?}", command.id, command.reads);
    }
    let sampled: Vec<&str> = samples().iter().map(|(id, _)| *id).collect();
    // The commands on a thread are run by `every_write_on_a_thread_does_the_same_whatever_the_selection`.
    for command in offered
        .iter()
        .filter(|command| command.mutates && !matches!(command.id.as_str(), "edit.undo" | "edit.redo") && !ON_A_THREAD.contains(&command.id.as_str()))
    {
        assert!(sampled.contains(&command.id.as_str()), "{} has no sample here", command.id);
    }
}

#[test]
fn every_write_does_the_same_whatever_the_selection() {
    for (command, params) in samples() {
        let mut answers = Vec::new();
        for selection in [json!({ "anchor": 0 }), json!({ "anchor": 40, "focus": 120 }), json!({ "line": 17 })] {
            let mut doc = opened(selection);
            let answer = doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command}: {error}"));
            let answer = if command == "comment.add" { json!(null) } else { answer };
            answers.push((answer, String::from_utf8(doc.save(None).unwrap()).unwrap()));
        }
        assert!(answers.windows(2).all(|pair| pair[0] == pair[1]), "{command} differs with the selection: {answers:#?}");
    }
}

#[test]
fn every_write_on_a_thread_does_the_same_whatever_the_selection() {
    let agent = Origin::agent("agent:test");
    for command in ON_A_THREAD {
        let mut left = Vec::new();
        for selection in [json!({ "anchor": 0 }), json!({ "anchor": 40, "focus": 120 }), json!({ "line": 17 })] {
            let mut doc = opened(selection);
            let mut run = |command: &str, params: Value| doc.execute_as(command, params, &agent).unwrap_or_else(|error| panic!("{command}: {error}"));
            let thread = run("comment.add", json!({ "anchor": { "quote": "Beta build" }, "body": "Which?" }))["id"].clone();
            let first = run("comment.list", json!({}))["threads"][0]["comments"][0]["id"].clone();
            run(
                command,
                match command {
                    "comment.reply" => json!({ "id": thread, "body": "The second." }),
                    "comment.edit" => json!({ "id": first, "body": "Which build?" }),
                    "comment.move" => json!({ "id": thread, "anchor": { "quote": "Feedback round" } }),
                    _ => json!({ "id": thread }),
                },
            );
            let threads = run("comment.list", json!({}))["threads"].as_array().unwrap().clone();
            let said = |thread: &Value| thread["comments"].as_array().unwrap().iter().map(|comment| comment["body"].clone()).collect::<Vec<_>>();
            left.push(threads.iter().map(|thread| (thread["anchor"].clone(), thread["resolved"].clone(), said(thread))).collect::<Vec<_>>());
        }
        assert!(left.windows(2).all(|pair| pair[0] == pair[1]), "{command} differs with the selection: {left:#?}");
        assert_eq!(left[0].is_empty(), command == "comment.delete", "{command}: {left:#?}");
    }
}

#[test]
fn check_context_passes_with_the_editor_state_list_and_set_context_refuses_what_the_note_has_not() {
    let mut doc = opened(json!({ "anchor": 40, "focus": 120 }));
    kition_kit::testing::check_context(&mut doc, &CallContext::default(), EDITOR_STATE).unwrap();
    for context in [
        CallContext { on: vec![json!("note")], ..CallContext::default() },
        CallContext { part: Some(json!({ "page": 1 })), ..CallContext::default() },
        CallContext { time: Some(1.0), ..CallContext::default() },
    ] {
        let refused = doc.set_context(&context).unwrap_err();
        assert!(refused.contains("not available"), "{refused}");
    }
}
