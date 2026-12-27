//! One way per thing (the agent interface standard, kition-sdk `docs/standards/agent-interface.md`,
//! tests T1-T8): what an agent is offered is exactly what the kit takes, through the kits' MCP
//! server's tools on the `kition-note` executable, as an agent calls them.
//!
//! - The guide's start section stays within 3,500 characters, and every example in the guide runs
//!   as written and leaves the note it says.
//! - Written forms: each command offered lists exactly the members it takes; each listed member is
//!   taken, an unlisted one is refused by name.
//! - Each command and parameter `kit.json` keeps for a person (`agent.editorOnly`) is refused,
//!   naming the kept way, and is not listed; the kit's catalogue still has it for the editor.
//! - Read and write use one name: what the reads answer, written back by the same names, changes
//!   nothing.
//! - On a small corpus of notes (`conformance/notes/`): two runs of two steps with `basis`, the
//!   second step naming what the first made (`as`), are not refused; a note another program made
//!   saves unchanged, an agent's comment beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use common::{NOTE, kit};
use kition_kits::KitManager;
use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_note_kit::{KitDocument, NoteDocument};
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");
const MANIFEST: &str = include_str!("../../../kit.json");
const AGENT: &str = "agent-one-way";

/// Notes written for these tests: front matter, sections, tasks, tables, links, a block id.
const CORPUS: &[(&str, &str)] = &[
    ("garden-plan.md", include_str!("../../../conformance/notes/garden-plan.md")),
    ("book-club.md", include_str!("../../../conformance/notes/book-club.md")),
    ("bike-repair.md", include_str!("../../../conformance/notes/bike-repair.md")),
    ("move-checklist.md", include_str!("../../../conformance/notes/move-checklist.md")),
];

/// The note the guide's examples after the start section work on (`plan.md`).
const PLAN: &str = include_str!("../../../conformance/basic.md");

/// Each command an agent is offered, with the members it takes.
const OFFERED: &[(&str, &[&str])] = &[
    ("text.read", &["start", "end"]),
    ("section.read", &["id", "withHeading"]),
    ("block.read", &["blockId"]),
    ("property.list", &[]),
    ("table.read", &["id"]),
    ("link.list", &["kinds"]),
    ("text.find", &["find", "regex", "caseSensitive", "limit"]),
    ("page.layout", &["paper", "page"]),
    ("text.expandVariables", &["markdown", "title", "date"]),
    ("comment.list", &["resolved", "author"]),
    ("text.replace", &["start", "end", "text", "expected"]),
    ("text.findReplace", &["find", "replace", "regex", "caseSensitive"]),
    ("note.write", &["markdown"]),
    ("section.replace", &["id", "markdown", "withHeading"]),
    ("section.insert", &["id", "position", "markdown"]),
    ("section.delete", &["id"]),
    ("section.move", &["id", "to", "position"]),
    ("heading.setLevel", &["id", "level", "style"]),
    ("block.replace", &["blockId", "markdown"]),
    ("block.setId", &["blockId", "to"]),
    ("task.set", &["id", "checked"]),
    ("property.set", &["key", "value"]),
    ("property.delete", &["key"]),
    ("property.rename", &["key", "to"]),
    ("table.add", &["id", "position", "columns", "rows", "header"]),
    ("table.setCell", &["id", "row", "column", "text", "expected"]),
    ("table.insertRow", &["id", "at", "cells"]),
    ("table.insertColumn", &["id", "at", "header", "align"]),
    ("table.deleteRow", &["id", "row"]),
    ("table.deleteColumn", &["id", "column"]),
    ("table.moveRow", &["id", "from", "to"]),
    ("table.moveColumn", &["id", "from", "to"]),
    ("table.align", &["id", "column", "align"]),
    ("table.format", &["id"]),
    ("link.insert", &["at", "destination", "text", "style", "embed"]),
    ("link.update", &["id", "destination", "text"]),
    ("comment.add", &["anchor", "body", "mentions"]),
    ("comment.reply", &["id", "body", "mentions"]),
    ("comment.edit", &["id", "body", "mentions"]),
    ("comment.resolve", &["id", "resolved"]),
    ("comment.move", &["id", "anchor"]),
    ("comment.delete", &["id"]),
    ("file.setLineEndings", &["eol", "bom"]),
    ("edit.undo", &[]),
    ("edit.redo", &[]),
];

/// `agent.editorOnly`: each key that keeps a command or a parameter for a person, with what an
/// agent uses instead. (A `<command>#*` key keeps nothing: it is the command's one written form,
/// [`forms`].)
fn closed() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["agent"]["editorOnly"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(key, _)| !key.ends_with("#*"))
        .map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned()))
        .collect()
}

/// `agent.editorOnly`'s `<command>#*` keys: each command with its one written form.
fn forms() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["agent"]["editorOnly"]
        .as_object()
        .unwrap()
        .iter()
        .filter_map(|(key, form)| Some((key.strip_suffix("#*")?.to_owned(), form.as_str().unwrap().to_owned())))
        .collect()
}

/// A workspace served by the kits' MCP server's tools, with the `kition-note` executable.
struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-note-one-way-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-note"))))]);
        Self { kits, dir }
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap()
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), AGENT).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    /// The refusal's message: the call must not run.
    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(output) => panic!("{tool} {input} ran: {}", output.output),
            Err(error) => error.message,
        }
    }

    /// One `note_run` of one step: the step's answer.
    async fn step(&self, path: &str, command: &str, params: Value) -> Value {
        let ran = self.ok("note_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await;
        ran["completed"][0]["result"].clone()
    }

    /// `note_inspect`'s details.
    async fn details(&self, path: &str) -> Value {
        self.ok("note_inspect", json!({ "path": path })).await["details"].clone()
    }

    /// The members `note_commands` lists for `command`, or `None` when it does not list it.
    async fn listed(&self, path: &str, command: &str) -> Option<Value> {
        let answer = self.ok("note_commands", json!({ "path": path, "query": command })).await;
        answer["commands"].as_array().unwrap().iter().find(|listed| listed["id"] == command).map(|listed| listed["params"].clone())
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn members(schema: &Value) -> BTreeSet<String> {
    schema["properties"].as_object().map(|properties| properties.keys().cloned().collect()).unwrap_or_default()
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Where `find` starts in `text`, in Unicode characters.
fn at(text: &str, find: &str) -> usize {
    text[..text.find(find).unwrap_or_else(|| panic!("no {find:?} in {text:?}"))].chars().count()
}

// The guide.

/// The start section, trimmed.
fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    GUIDE[from..to].trim()
}

/// Each `json` block of the guide: its calls (`tool`, input), in order.
fn examples() -> Vec<Vec<(String, Value)>> {
    fn finish(text: &mut String, calls: &mut Vec<(String, Value)>) {
        let call = std::mem::take(text);
        if call.trim().is_empty() {
            return;
        }
        let (tool, input) = call.trim().split_once(' ').unwrap_or_else(|| panic!("a call is `<tool> <input>`: {call}"));
        let input = serde_json::from_str(input).unwrap_or_else(|error| panic!("{tool}'s input is JSON ({error}): {input}"));
        calls.push((tool.to_owned(), input));
    }
    let mut blocks = Vec::new();
    for block in GUIDE.split("```json").skip(1) {
        let block = block.split("```").next().unwrap();
        let (mut calls, mut text) = (Vec::new(), String::new());
        for line in block.lines() {
            if line.starts_with("note_") {
                finish(&mut text, &mut calls);
                text = line.to_owned();
            } else {
                text.push('\n');
                text.push_str(line);
            }
        }
        finish(&mut text, &mut calls);
        blocks.push(calls);
    }
    blocks
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let length = start().chars().count();
    assert!(length <= 3_500, "the start section is {length} characters");
    for said in ["note_inspect", "id", "text.find", "text.replace", "basis", "read them again", "is the editor's, not an agent's"] {
        assert!(start().contains(said), "the start section says `{said}`");
    }
    assert!(!GUIDE.contains("note_batch"), "the guide offers no batch tool");
}

/// Every example runs as written: the start section's on a new note, the ones below it on
/// `plan.md` (the conformance note), each block in a workspace of its own, in order.
#[tokio::test(flavor = "multi_thread")]
async fn every_example_in_the_guide_runs_as_written() {
    let blocks = examples();
    assert!(blocks.len() >= 5, "the start example and the examples below it: {}", blocks.len());
    assert_eq!(blocks[0][0].0, "note_create", "the start section's example comes first");
    let ws = Workspace::new("examples");
    ws.write("plan.md", PLAN);
    for (n, calls) in blocks.iter().enumerate() {
        for (tool, input) in calls {
            let got = ws.ok(tool, input.clone()).await;
            if tool == "note_check" {
                assert_eq!(got["diagnostics"].as_array().map(Vec::len), Some(0), "example {n}: the check finds nothing wrong: {got}");
            }
        }
    }
    // What the examples say they leave.
    let trip = ws.read("Trip.md");
    for line in ["- [x] Tent", "- [ ] Stove", "- [ ] Map", "| 1 | Lakeside |"] {
        assert!(trip.contains(line), "the start example leaves `{line}`: {trip}");
    }
    let threads = ws.step("Trip.md", "comment.list", json!({})).await;
    assert_eq!(threads["threads"][0]["anchor"]["quote"], "Trip", "{threads}");
    let plan = ws.read("plan.md");
    for line in [
        "- [x] Draft the announcement",
        "- [x] Book the review meeting\n- [ ] Send the invite to the ten teams",
        "| 2 | Feedback round (two weeks) |",
        "| 3 | General availability |",
        "status: review",
    ] {
        assert!(plan.contains(line), "the examples leave `{line}`: {plan}");
    }
    ws.close().await;
}

// Written forms.

#[tokio::test(flavor = "multi_thread")]
async fn each_command_offered_lists_exactly_the_members_it_takes() {
    // The commands the kit has, less those it keeps for a person, are the ones offered.
    let doc = NoteDocument::open("plan.md", NOTE.as_bytes()).unwrap();
    let kept: Vec<String> = closed().into_iter().map(|(key, _)| key).filter(|key| !key.contains('#')).collect();
    let offered: BTreeSet<String> = doc.commands().into_iter().map(|command| command.id).filter(|id| !kept.contains(id)).collect();
    assert_eq!(offered, OFFERED.iter().map(|(id, _)| (*id).to_owned()).collect::<BTreeSet<_>>());

    let ws = Workspace::new("written-forms");
    ws.write("plan.md", NOTE);
    for (id, takes) in OFFERED {
        let params = ws.listed("plan.md", id).await.unwrap_or_else(|| panic!("{id} is listed"));
        assert_eq!(members(&params), names(takes), "{id} lists exactly what it takes");
    }

    // Each command with every member it lists: taken.
    let intro = at(NOTE, "Intro text");
    let mut written: Vec<(&str, Value)> = vec![
        ("text.read", json!({ "start": 0, "end": 10 })),
        ("section.read", json!({ "id": "section:2", "withHeading": true })),
        ("block.read", json!({ "blockId": "draft" })),
        ("property.list", json!({})),
        ("table.read", json!({ "id": "table:1" })),
        ("link.list", json!({ "kinds": ["wikilink"] })),
        ("text.find", json!({ "find": "beta", "regex": false, "caseSensitive": true, "limit": 5 })),
        ("page.layout", json!({ "paper": "a4", "page": 1 })),
        ("text.expandVariables", json!({ "markdown": "# {{title}} {{date}}", "title": "Day", "date": "2026-10-23" })),
        ("comment.list", json!({ "resolved": false, "author": "nobody" })),
        ("text.replace", json!({ "start": intro, "end": intro, "text": "Really. ", "expected": "" })),
        ("text.findReplace", json!({ "find": "Some closing notes.", "replace": "Closing notes.", "regex": false, "caseSensitive": true })),
        ("section.replace", json!({ "id": "section:6", "markdown": "## Notes\n\nNew closing.", "withHeading": true })),
        ("section.insert", json!({ "id": "section:2", "position": "end", "markdown": "- Third goal" })),
        ("section.move", json!({ "id": "section:6", "to": "section:2", "position": "after" })),
        ("heading.setLevel", json!({ "id": "section:5", "level": 3, "style": "atx" })),
        ("block.replace", json!({ "blockId": "draft", "markdown": "- [ ] Draft the post" })),
        ("block.setId", json!({ "blockId": "book", "to": "booking" })),
        ("task.set", json!({ "id": "task:2", "checked": true })),
        ("property.set", json!({ "key": "status", "value": "review" })),
        ("property.rename", json!({ "key": "status", "to": "state" })),
        ("property.delete", json!({ "key": "state" })),
        ("table.add", json!({ "id": "section:4", "position": "end", "columns": 2, "rows": 2, "header": ["A", "B"] })),
        ("table.setCell", json!({ "id": "table:1", "row": 1, "column": 1, "text": "Beta", "expected": "Beta build" })),
        ("table.insertRow", json!({ "id": "table:1", "at": 3, "cells": ["3", "GA"] })),
        ("table.insertColumn", json!({ "id": "table:1", "at": 2, "header": "Owner", "align": "left" })),
        ("table.deleteRow", json!({ "id": "table:1", "row": 3 })),
        ("table.deleteColumn", json!({ "id": "table:1", "column": 2 })),
        ("table.moveRow", json!({ "id": "table:1", "from": 1, "to": 2 })),
        ("table.moveColumn", json!({ "id": "table:1", "from": 0, "to": 1 })),
        ("table.align", json!({ "id": "table:1", "column": 0, "align": "center" })),
        ("table.format", json!({ "id": "table:1" })),
        ("link.update", json!({ "id": "link:1", "destination": "schedule", "text": "the schedule" })),
        (
            "comment.add",
            json!({ "anchor": { "range": { "start": intro, "end": intro + 7 } }, "body": "Why really, @Ann?", "mentions": [{ "person": "ann", "name": "Ann", "start": 12, "length": 4 }] }),
        ),
        ("file.setLineEndings", json!({ "eol": "lf", "bom": false })),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
    ];
    for (command, params) in &written {
        let takes = OFFERED.iter().find(|(id, _)| id == command).unwrap().1;
        assert_eq!(params.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>(), names(takes), "{command} is given every member here");
        ws.step("plan.md", command, params.clone()).await;
    }
    let length = ws.step("plan.md", "text.read", json!({})).await["length"].clone();
    ws.step("plan.md", "link.insert", json!({ "at": length, "destination": "Other", "text": "other", "style": "markdown", "embed": false })).await;
    let threads = ws.step("plan.md", "comment.list", json!({})).await;
    let thread = threads["threads"][0]["id"].as_str().unwrap().to_owned();
    written = vec![("comment.reply", json!({ "id": thread, "body": "Because." })), ("comment.resolve", json!({ "id": thread, "resolved": true }))];
    for (command, params) in &written {
        ws.step("plan.md", command, params.clone()).await;
    }
    let reply = ws.step("plan.md", "comment.list", json!({})).await["threads"][0]["comments"][1]["id"].as_str().unwrap().to_owned();
    ws.step("plan.md", "comment.edit", json!({ "id": reply, "body": "Because it fits." })).await;
    ws.step("plan.md", "comment.move", json!({ "id": thread, "anchor": { "ids": ["note"] } })).await;
    ws.step("plan.md", "comment.delete", json!({ "id": reply })).await;
    ws.step("plan.md", "note.write", json!({ "markdown": "# Written\n" })).await;
    assert_eq!(ws.read("plan.md"), "# Written\n");

    // A member no command lists: refused, by name, and nothing runs (on a note of its own).
    ws.write("colour.md", NOTE);
    for (command, _) in OFFERED {
        let refused = ws.refused("note_run", json!({ "path": "colour.md", "steps": [{ "command": command, "params": { "colour": "red" } }] })).await;
        assert!(refused.contains("colour"), "{command}: {refused}");
    }
    let refused = ws
        .refused(
            "note_run",
            json!({ "path": "colour.md", "steps": [{ "command": "comment.add", "params": { "anchor": { "range": { "start": 0, "end": 3 }, "colour": "red" }, "body": "x" } }] }),
        )
        .await;
    assert!(refused.contains("colour"), "{refused}");
    assert_eq!(ws.read("colour.md"), NOTE, "nothing ran");
    ws.close().await;
}

/// The forms a person's editor or another kit took and an agent does not: refused, nothing run.
/// Those the kit refuses say the one form and name only what an agent is offered; those
/// kition-sdk's tools refuse first (a member no schema lists) name the member.
#[tokio::test(flavor = "multi_thread")]
async fn other_spellings_are_refused_with_the_one_form() {
    let ws = Workspace::new("other-spellings");
    ws.write("plan.md", NOTE);
    for (command, params, says) in [
        ("task.set", json!({ "id": "task:1" }), "`checked` is required"),
        ("task.set", json!({ "id": "section:1", "checked": true }), "\"id\": \"task:1\""),
        ("section.replace", json!({ "markdown": "x" }), "\"id\": \"section:3\""),
        ("section.insert", json!({ "position": "end", "markdown": "x" }), "give its `id` too"),
        ("table.read", json!({}), "\"id\": \"table:1\""),
        ("section.move", json!({ "id": "section:2", "position": "after" }), "\"to\": \"section:5\""),
        ("comment.add", json!({ "body": "x" }), "`{range: {start, end}}`"),
        ("comment.reply", json!({ "id": "01abc", "body": "x" }), "starts with `thread:`"),
    ] {
        let refused = ws.refused("note_run", json!({ "path": "plan.md", "steps": [{ "command": command, "params": params }] })).await;
        assert!(refused.contains(says), "{command} {params}: the refusal says `{says}`: {refused}");
        for kept in ["`line`", "`heading`", "`blockId`", "`author`", "`created`"] {
            assert!(!refused.contains(kept), "{command} {params}: names only what an agent is offered: {refused}");
        }
    }
    for (command, params, member) in [
        ("comment.add", json!({ "body": "x", "end": 3 }), "`end`"),
        ("comment.add", json!({ "body": "x", "quote": "beta" }), "`quote`"),
        ("comment.add", json!({ "body": "x", "anchor": { "point": { "x": 1, "y": 2 } } }), "`anchor.point`"),
        ("task.set", json!({ "id": "task:1", "done": true }), "`done`"),
        ("text.findReplace", json!({ "find": "beta", "replace": "x", "occurrence": 2 }), "`occurrence`"),
    ] {
        let refused = ws.refused("note_run", json!({ "path": "plan.md", "steps": [{ "command": command, "params": params }] })).await;
        assert!(refused.contains(member), "{command} {params}: the refusal names {member}: {refused}");
    }
    assert_eq!(ws.read("plan.md"), NOTE, "nothing ran");
    ws.close().await;
}

/// The same forms given to the kit directly as an agent (a host that does not check parameters
/// before the kit): the refusal names the one form and only the members an agent is offered.
#[test]
fn the_kit_names_the_one_form_of_a_member_it_does_not_take() {
    let mut doc = NoteDocument::open("plan.md", NOTE.as_bytes()).unwrap();
    let agent = kition_note_kit::Origin::agent("person:local");
    for (command, params, says) in [
        ("comment.add", json!({ "body": "x", "start": 0, "end": 3 }), "anchor: {range: {start, end}}"),
        ("comment.add", json!({ "body": "x", "quote": "beta" }), "a comment's place is its `anchor`"),
        ("task.set", json!({ "id": "task:1", "done": true }), "a task's state is `checked`"),
        ("comment.add", json!({ "body": "x", "anchor": { "point": { "x": 1, "y": 2 } } }), "anchor: {range: {start, end}}"),
    ] {
        let refused = kition_note_kit::KitSessionDocument::execute_as(&mut doc, command, params.clone(), &agent).unwrap_err();
        assert!(refused.contains(says), "{command} {params}: {refused}");
        for kept in ["`line`", "`blockId`", "`author`", "`created`"] {
            assert!(!refused.contains(kept), "{command} {params}: names only what an agent is offered: {refused}");
        }
    }
    assert_eq!(doc.text(), NOTE);
}

/// A command with a written form of its own (`agent.editorOnly` `<command>#*`): a member it does
/// not take is refused with that form, by kition-sdk's tools and by the kit alike, nothing run.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_a_command_does_not_take_is_refused_with_its_declared_form() {
    let ws = Workspace::new("forms");
    ws.write("plan.md", NOTE);
    let forms = forms();
    assert!(forms.iter().any(|(command, _)| command == "comment.add"), "{forms:?}");
    let mut doc = NoteDocument::open("plan.md", NOTE.as_bytes()).unwrap();
    let agent = kition_note_kit::Origin::agent("person:local");
    for (command, form) in &forms {
        let params = json!({ "body": "x", "plaece": 1 });
        let refused = ws.refused("note_run", json!({ "path": "plan.md", "steps": [{ "command": command, "params": params }] })).await;
        assert!(refused.contains("`plaece`") && refused.contains(form.as_str()), "{command}: the tools' refusal says {form}: {refused}");
        let refused = kition_note_kit::KitSessionDocument::execute_as(&mut doc, command, params, &agent).unwrap_err();
        assert!(refused.contains("`plaece`") && refused.contains(form.as_str()), "{command}: the kit's refusal says {form}: {refused}");
    }
    assert_eq!(ws.read("plan.md"), NOTE, "nothing ran");
    assert_eq!(doc.text(), NOTE);
    ws.close().await;
}

// Closed commands.

#[tokio::test(flavor = "multi_thread")]
async fn each_command_kept_for_a_person_is_refused_naming_the_kept_way() {
    let ws = Workspace::new("closed");
    ws.write("plan.md", NOTE);
    let closed = closed();
    let doc = NoteDocument::open("plan.md", NOTE.as_bytes()).unwrap();
    let catalogue = doc.commands();
    for (key, instead) in &closed {
        let (command, param) = key.split_once('#').map_or((key.as_str(), None), |(command, param)| (command, Some(param)));
        // The kit still has it, for the person's editor.
        let entry = catalogue.iter().find(|entry| entry.id == command).unwrap_or_else(|| panic!("{key}: the catalogue has {command}"));
        if let Some(param) = param {
            assert!(entry.schema.as_ref().unwrap().get(param).is_some(), "{key}: {command} takes {param}");
        }
        let mut params = json!({});
        if let Some(param) = param {
            params[param] = json!(1);
        }
        let refused = ws.refused("note_run", json!({ "path": "plan.md", "steps": [{ "command": command, "params": params }] })).await;
        assert!(refused.contains("is the editor's, not an agent's"), "{key}: {refused}");
        assert!(refused.contains(instead.as_str()), "{key}: the refusal names `{instead}`: {refused}");
        // Not listed: the command, or the parameter of a command an agent is offered.
        let listed = ws.listed("plan.md", command).await;
        match param {
            None => assert!(listed.is_none(), "{key} is not listed: {listed:?}"),
            Some(param) => assert!(!members(&listed.unwrap_or_else(|| panic!("{command} is listed"))).contains(param), "{key} is not listed"),
        }
    }
    assert_eq!(ws.read("plan.md"), NOTE, "nothing ran");
    ws.close().await;
}

// Read and write with one name.

#[tokio::test(flavor = "multi_thread")]
async fn what_the_reads_answer_written_back_changes_nothing() {
    let ws = Workspace::new("read-write");
    let mut notes: Vec<(&str, &str)> = CORPUS.to_vec();
    notes.push(("plan.md", NOTE));
    for (name, text) in notes {
        ws.write(name, text);
        let details = ws.details(name).await;
        let mut steps = Vec::new();
        // Each section as section.read reads it, written whole.
        for section in details["outline"].as_array().unwrap() {
            let read = ws.step(name, "section.read", json!({ "id": section["id"], "withHeading": true })).await;
            steps.push(json!({ "command": "section.replace", "params": { "id": section["id"], "markdown": read["markdown"], "withHeading": true } }));
        }
        // Each task by its `checked`.
        for task in details["tasks"]["list"].as_array().unwrap() {
            steps.push(json!({ "command": "task.set", "params": { "id": task["id"], "checked": task["checked"] } }));
        }
        // Each table's cells, by the row and column table.read numbers them.
        for table in details["tables"].as_array().unwrap() {
            let read = ws.step(name, "table.read", json!({ "id": table["id"] })).await;
            assert_eq!(read["id"], table["id"], "{name}");
            let cells = read["cells"].as_array().unwrap();
            assert_eq!(json!(cells.len()), table["rows"], "{name}: the rows note_inspect counts are table.read's");
            for (row, cells) in cells.iter().enumerate() {
                for (column, text) in cells.as_array().unwrap().iter().enumerate() {
                    steps.push(json!({ "command": "table.setCell", "params": { "id": table["id"], "row": row, "column": column, "text": text, "expected": text } }));
                }
            }
        }
        // Each property's value, typed.
        for property in ws.step(name, "property.list", json!({})).await["properties"].as_array().unwrap() {
            if property["style"] != "complex" && property["type"] != "unknown" && property["type"] != "other" {
                steps.push(json!({ "command": "property.set", "params": { "key": property["key"], "value": property["value"] } }));
            }
        }
        // Each link's destination, by its id.
        for link in ws.step(name, "link.list", json!({ "kinds": ["wikilink", "markdown", "embed", "image"] })).await["links"].as_array().unwrap() {
            steps.push(json!({ "command": "link.update", "params": { "id": link["id"], "destination": link["destination"] } }));
        }
        // The line endings, by file.setLineEndings's own members.
        steps.push(json!({ "command": "file.setLineEndings", "params": details["lineEndings"] }));
        let ran = ws.ok("note_run", json!({ "path": name, "steps": steps })).await;
        assert_eq!(ws.read(name), text, "{name}: the same bytes: {ran}");
        // A comment's anchor as comment.list reads it is taken as it is.
        let quote = text.lines().find(|line| line.starts_with('#')).unwrap();
        let start = at(text, quote);
        let thread = ws
            .step(
                name,
                "comment.add",
                json!({ "anchor": { "range": { "start": start, "end": start + quote.chars().count() } }, "body": "Read back" }),
            )
            .await;
        let anchor = ws.step(name, "comment.list", json!({})).await["threads"][0]["anchor"].clone();
        ws.step(name, "comment.add", json!({ "anchor": anchor, "body": "Written back" })).await;
        let threads = ws.step(name, "comment.list", json!({})).await["threads"].clone();
        assert_eq!(threads[0]["id"], thread["id"], "{name}");
        assert_eq!(threads[1]["anchor"], threads[0]["anchor"], "{name}: the anchor read is the anchor written");
        // The query reads what the commands write, by the same names.
        let task = details["tasks"]["list"].get(0);
        let section = &details["outline"][0];
        let mut ids = vec![section["id"].clone()];
        ids.extend(task.map(|task| task["id"].clone()));
        let read = ws.ok("note_query", json!({ "path": name, "objects": ids })).await;
        assert_eq!(read["objects"][0]["fields"]["path"], section["path"], "{name}: a section's path, as the outline reads it");
        if let Some(task) = task {
            assert_eq!(read["objects"][1]["fields"]["checked"], task["checked"], "{name}: a task's `checked`");
        }
        assert_eq!(ws.read(name), text, "{name}: comments stay out of the file");
    }
    ws.close().await;
}

// The corpus.

/// The last section's id and the first task's, as note_inspect lists them.
async fn first_ids(ws: &Workspace, name: &str) -> (String, Option<String>) {
    let details = ws.details(name).await;
    let section = details["outline"].as_array().unwrap().last().unwrap()["id"].as_str().unwrap().to_owned();
    let task = details["tasks"]["list"].as_array().unwrap().first().map(|task| task["id"].as_str().unwrap().to_owned());
    (section, task)
}

#[tokio::test(flavor = "multi_thread")]
async fn two_runs_of_two_steps_with_basis_are_not_refused_on_the_corpus() {
    let ws = Workspace::new("basis");
    for (name, text) in CORPUS {
        ws.write(name, text);
        let read = ws.ok("note_inspect", json!({ "path": name })).await;
        let revision = read["revision"].as_str().unwrap_or_else(|| panic!("{name}: a revision: {read}")).to_owned();
        let (section, task) = first_ids(&ws, name).await;
        let task = task.unwrap_or_else(|| panic!("{name} has a task"));
        let ran = ws
            .ok(
                "note_run",
                json!({ "path": name, "basis": revision, "steps": [
                    { "command": "table.add", "params": { "id": section, "position": "end", "columns": 2, "header": ["What", "Who"] } },
                    { "command": "task.set", "params": { "id": task, "checked": true } },
                ] }),
            )
            .await;
        let revision = ran["revision"].as_str().unwrap_or_else(|| panic!("{name}: a revision: {ran}")).to_owned();
        let table = ran["completed"][0]["result"]["id"].as_str().unwrap_or_else(|| panic!("{name}: table.add answers its id: {ran}")).to_owned();
        ws.ok(
            "note_run",
            json!({ "path": name, "basis": revision, "steps": [
                { "command": "table.setCell", "params": { "id": table, "row": 1, "column": 0, "text": "Check" } },
                { "command": "comment.add", "params": { "anchor": { "ids": ["note"] }, "body": "Checked." } },
            ] }),
        )
        .await;
        let saved = ws.read(name);
        assert!(saved.contains("| Check |"), "{name}: {saved}");
    }
    ws.close().await;
}

/// A run's later step names the object an earlier step made (`as`): a table, then its cell.
#[tokio::test(flavor = "multi_thread")]
async fn a_later_step_names_what_an_earlier_one_made() {
    let ws = Workspace::new("named");
    let (name, text) = CORPUS[0];
    ws.write(name, text);
    let (section, _) = first_ids(&ws, name).await;
    ws.ok(
        "note_run",
        json!({ "path": name, "steps": [
            { "command": "table.add", "params": { "id": section, "position": "end", "columns": 2, "header": ["What", "Who"] }, "as": "added" },
            { "command": "table.setCell", "params": { "id": "$added", "row": 1, "column": 1, "text": "Sam" } },
        ] }),
    )
    .await;
    assert!(ws.read(name).contains("|  | Sam |"), "{}", ws.read(name));
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_note_another_program_made_saves_unchanged() {
    for (name, text) in CORPUS {
        let doc = NoteDocument::open(name, text.as_bytes()).unwrap();
        assert_eq!(doc.save(Some(name)).unwrap(), text.as_bytes(), "{name}");
    }
    // Saved by the agent's call, with a comment: the file holds the note alone.
    let ws = Workspace::new("save-unchanged");
    for (name, text) in CORPUS {
        ws.write(name, text);
        ws.step(name, "comment.add", json!({ "anchor": { "ids": ["note"] }, "body": "Looks right." })).await;
        assert_eq!(ws.read(name), *text, "{name}: nothing added to the file");
        let threads = ws.step(name, "comment.list", json!({})).await;
        assert_eq!(threads["threads"].as_array().map(Vec::len), Some(1), "{name}: {threads}");
    }
    ws.close().await;
}

/// Every fix `note_check` gives is a step `note_run` takes, and it repairs what it was given for
/// (KHP A21).
#[tokio::test(flavor = "multi_thread")]
async fn a_checks_fix_runs_as_it_is_and_repairs_the_note() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let ws = Workspace::new("check-fix");
    let mut texts: Vec<(String, String)> = Vec::new();
    for code in
        ["unclosed-fence", "frontmatter-duplicate-key", "duplicate-block-id", "table-column-mismatch", "heading-level-skip", "mixed-line-endings"]
    {
        texts.push((code.to_owned(), std::fs::read_to_string(folder.join(format!("check-{code}.md"))).unwrap()));
    }
    texts.push(("broken-anchor".to_owned(), "# Plan\n\nSee [[#Plan]], [[#R-isks]].\n\n## Risks\n\nNone.\n".to_owned()));
    for (code, text) in texts {
        let name = format!("{code}.md");
        ws.write(&name, &text);
        let found = ws.ok("note_check", json!({ "path": name })).await;
        let diagnostic = found["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|found| found["code"] == format!("note.{code}"))
            .unwrap_or_else(|| panic!("{found}"));
        let fix = &diagnostic["fix"];
        assert!(fix.is_object(), "{code}: a fix: {diagnostic}");
        ws.step(&name, fix["command"].as_str().unwrap(), fix["params"].clone()).await;
        let after = ws.ok("note_check", json!({ "path": name })).await;
        assert_eq!(after["diagnostics"], json!([]), "{code}: {fix} left {}", ws.read(&name));
    }
    assert!(ws.read("duplicate-block-id.md").contains("^a1-2"), "{}", ws.read("duplicate-block-id.md"));
    assert!(ws.read("broken-anchor.md").contains("[[#Risks]]"), "{}", ws.read("broken-anchor.md"));
    ws.close().await;
}
