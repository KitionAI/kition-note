//! The commands end to end on `NoteDocument`: typed errors on empty params, one-place edits,
//! comments, and the agent-facing catalogue.

use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use kition_kit::{KitCommand, KitDocument};
use serde_json::{Value, json};

use crate::NoteDocument;
use crate::commands::SPECS;

const NOTE: &str = "---\ntitle: Plan\ntags:\n  - work\nauthor:\n  name: Ann\n---\n# Plan\n\nGoals for the quarter. ^goals\n\n## Risks\n\n- [ ] Hire ^t1\n- [x] Budget\n\n| Item | Owner |\n| ---- | ----- |\n| Ship | Ann   |\n| Test | Bo    |\n\nSee [[Plan#Risks]] and [the doc](doc.md). #project\n\n## Owners\n\nAnn \u{1F600} and Bo.\n";

fn note() -> NoteDocument {
    NoteDocument::open("plan.md", NOTE.as_bytes()).unwrap()
}

fn run(doc: &mut NoteDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// The lines of `after` that differ from `before` (same line count assumed).
fn changed_lines(before: &str, after: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.split('\n').collect(), after.split('\n').collect());
    assert_eq!(a.len(), b.len(), "line count changed:\n{after}");
    a.iter().zip(&b).filter(|(x, y)| x != y).map(|(_, y)| (*y).to_owned()).collect()
}

const REASONS: &[&str] = &["invalid-params:", "not-found:", "ambiguous:", "out-of-range:", "stale:", "read-only:", "refused:"];

fn typed(error: &str) -> bool {
    REASONS.iter().any(|reason| error.starts_with(reason))
}

#[test]
fn every_command_survives_empty_params() {
    for read_only in [false, true] {
        let mut doc = if read_only { NoteDocument::open("bad.md", b"# Plan\n\xFF\n").unwrap() } else { note() };
        // The editor's commands act on the selection, so empty params are enough for them.
        for spec in SPECS.iter().filter(|spec| !crate::commands::is_editor(spec.id)) {
            let before = (doc.text().to_owned(), doc.revision());
            match doc.execute(spec.id, json!({})) {
                Ok(_) => {
                    if spec.mutates && !matches!(spec.id, "edit.undo" | "edit.redo") {
                        panic!("{} changed the note with empty params", spec.id);
                    }
                }
                Err(error) => {
                    assert!(typed(&error), "{}: an untyped error: {error}", spec.id);
                    assert_eq!((doc.text().to_owned(), doc.revision()), before, "{} failed and changed the note", spec.id);
                }
            }
            // Null params and wrong types are typed errors too.
            if let Err(error) = doc.execute(spec.id, Value::Null) {
                assert!(typed(&error), "{}: {error}", spec.id);
            }
            if let Err(error) = doc.execute(spec.id, json!({ "table": "x", "line": -1, "heading": 3, "key": 5, "markdown": [] })) {
                assert!(typed(&error), "{}: {error}", spec.id);
            }
        }
    }
}

#[test]
fn every_agent_command_has_a_schema_and_no_file_parameter() {
    // kition-headless hides a command whose parameters use these words (`FILE_PARAMS`). The one
    // parameter that may is `file.render`'s `target`, the part to draw (KHP A24), which is no file.
    let part_to_draw = |command: &str, name: &str| command == "file.render" && name == "target";
    const FILE_WORDS: &[&str] = &["path", "paths", "folder", "dir", "directory", "output", "outputdir", "file", "files", "target"];
    let doc = note();
    let listed = doc.commands();
    assert_eq!(listed.len(), SPECS.len() + kition_kit::comments::COMMANDS.len());
    for command in listed {
        let schema = command.schema.unwrap_or_else(|| panic!("{} has no schema", command.id));
        assert_eq!(kition_kit::schema::file_params(&schema), Vec::<String>::new(), "{} takes a file", command.id);
        let fields = schema.as_object().unwrap();
        for (name, spec) in fields {
            assert!(
                !FILE_WORDS.contains(&name.to_ascii_lowercase().as_str()) || part_to_draw(&command.id, name),
                "{} has a file-like parameter {name}",
                command.id
            );
            assert!(
                spec["description"].as_str().is_some_and(|description| description.ends_with('.')),
                "{}.{name} needs a one-sentence description",
                command.id
            );
        }
        let mut notation = command.params.unwrap();
        if command.id == "file.render" {
            let target = "target?: { id } | { objectId, path? }, ";
            assert!(notation.contains(target), "{notation}");
            notation = notation.replace(target, "");
        }
        let words: Vec<String> = notation.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(str::to_ascii_lowercase).collect();
        assert!(!words.iter().any(|word| FILE_WORDS.contains(&word.as_str())), "{}: notation {notation:?} names a file word", command.id);
    }
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    // The commands kit.json keeps for a person (`agent.editorOnly`, a key without `#parameter`)
    // are the catalogue's own.
    let mut excluded: Vec<&str> =
        manifest["agent"]["editorOnly"].as_object().unwrap().keys().map(String::as_str).filter(|key| !key.contains('#')).collect();
    let mut own = crate::commands::excluded();
    excluded.sort_unstable();
    own.sort_unstable();
    assert_eq!(excluded, own);
}

/// The rows of `docs/architecture.md` 3.2: each command with its parameters (`name`, `name?` when it
/// may be left out) and whether an agent runs it.
fn documented() -> Vec<(String, Vec<String>, bool)> {
    let page = include_str!("../../../docs/architecture.md");
    let table = page.split_once("### 3.2 ").unwrap().1.split_once("### 3.3 ").unwrap().0;
    let quoted = |cell: &str| cell.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
    let mut rows = Vec::new();
    for line in table.lines().filter(|line| line.starts_with("| `")) {
        // `\|` is a bar in a cell's text.
        let line = line.replace("\\|", "/");
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let agent = match cells[3] {
            "yes" => true,
            "no" => false,
            other => panic!("{line}: agent is {other:?}"),
        };
        // A parenthesis after a parameter says its values.
        let mut params = String::new();
        let mut depth = 0;
        for c in cells[1].chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 => params.push(c),
                _ => {}
            }
        }
        for id in quoted(cells[0]) {
            rows.push((id, quoted(&params), agent));
        }
    }
    rows
}

/// The page says what an agent is offered: the same commands, each with the same parameters, and no
/// command of the catalogue's that an agent runs is missing from it.
#[test]
fn the_documented_commands_are_the_offered_ones() {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let mut offered = note().agent_commands();
    crate::commands::require_agent_ids(&mut offered);
    let mut offered: Vec<(String, Vec<String>)> = offered
        .into_iter()
        .map(|command| {
            let (withheld, _) = kition_kit::schema::agent_withheld(&manifest["agent"], &command.id);
            let schema = command.schema.unwrap();
            let mut params: Vec<String> = schema
                .as_object()
                .unwrap()
                .iter()
                .filter(|(name, _)| !withheld.contains(name))
                .map(|(name, node)| if node["required"] == true { name.clone() } else { format!("{name}?") })
                .collect();
            params.sort();
            (command.id, params)
        })
        .collect();
    let rows = documented();
    let mut told: Vec<(String, Vec<String>)> = rows
        .iter()
        .filter(|(_, _, agent)| *agent)
        .map(|(id, params, _)| {
            let mut params = params.clone();
            params.sort();
            (id.clone(), params)
        })
        .collect();
    offered.sort();
    told.sort();
    assert_eq!(told, offered);
    // A command the page keeps for the editor or the host is one of the catalogue's.
    let catalogue: Vec<String> = note().commands().into_iter().map(|command| command.id).collect();
    for (id, _, agent) in rows {
        assert!(agent || (catalogue.contains(&id) && !crate::commands::offered_to_agents(&id)), "{id}");
    }
}

#[test]
fn table_cell_edits_change_only_that_cell() {
    let mut doc = note();
    run(&mut doc, "table.setCell", json!({ "table": 0, "row": 1, "column": 1, "text": "Cy", "expected": "Ann" }));
    let after = String::from_utf8(doc.save(None).unwrap()).unwrap();
    assert_eq!(changed_lines(NOTE, &after), vec!["| Ship | Cy    |"]);
    let stale = doc.execute("table.setCell", json!({ "table": 0, "row": 1, "column": 1, "text": "Di", "expected": "Ann" })).unwrap_err();
    assert!(stale.starts_with("stale:"), "{stale}");
    let table = run(&mut doc, "table.read", json!({ "table": 0 }));
    assert_eq!(table["cells"], json!([["Item", "Owner"], ["Ship", "Cy"], ["Test", "Bo"]]));
    assert_eq!(doc.inspect().unwrap()["tables"].as_array().map(Vec::len), Some(1));
}

#[test]
fn table_structure_commands_and_undo() {
    let mut doc = note();
    run(&mut doc, "table.insertRow", json!({ "table": 0, "at": 3, "cells": ["Fix", "Cy"] }));
    assert!(doc.text().contains("| Test | Bo    |\n| Fix  | Cy    |\n"));
    run(&mut doc, "table.insertColumn", json!({ "table": 0, "at": 2, "header": "Due", "align": "right" }));
    run(&mut doc, "table.align", json!({ "table": 0, "column": 0, "align": "center" }));
    run(&mut doc, "table.moveRow", json!({ "table": 0, "from": 1, "to": 2 }));
    run(&mut doc, "table.moveColumn", json!({ "table": 0, "from": 0, "to": 1 }));
    run(&mut doc, "table.deleteRow", json!({ "table": 0, "row": 3 }));
    run(&mut doc, "table.deleteColumn", json!({ "table": 0, "column": 2 }));
    run(&mut doc, "table.format", json!({ "table": 0 }));
    let table = run(&mut doc, "table.read", json!({ "table": 0 }));
    assert_eq!(table["cells"], json!([["Owner", "Item"], ["Bo", "Test"], ["Ann", "Ship"]]));
    for _ in 0..8 {
        run(&mut doc, "edit.undo", json!({}));
    }
    assert_eq!(doc.text(), NOTE);
    run(&mut doc, "table.add", json!({ "heading": ["Plan", "Owners"], "columns": 2, "header": ["A", "B"] }));
    assert!(doc.text().contains("Ann \u{1F600} and Bo.\n\n| A | B |\n| --- | --- |\n|  |  |\n"), "{}", doc.text());
    assert_eq!(doc.inspect().unwrap()["tables"].as_array().map(Vec::len), Some(2));
}

#[test]
fn property_commands_change_only_their_lines() {
    let mut doc = note();
    run(&mut doc, "property.set", json!({ "key": "title", "value": "Road map" }));
    let after = String::from_utf8(doc.save(None).unwrap()).unwrap();
    assert_eq!(changed_lines(NOTE, &after), vec!["title: Road map"]);
    run(&mut doc, "property.set", json!({ "key": "tags", "value": ["work", "q4"] }));
    assert!(doc.text().starts_with("---\ntitle: Road map\ntags:\n  - work\n  - q4\nauthor:"));
    let refused = doc.execute("property.set", json!({ "key": "author", "value": "Bo" })).unwrap_err();
    assert!(refused.starts_with("refused: note.property-complex"), "{refused}");
    run(&mut doc, "property.rename", json!({ "key": "title", "to": "name" }));
    run(&mut doc, "property.delete", json!({ "key": "tags" }));
    let listed = run(&mut doc, "property.list", json!({}));
    assert_eq!(listed["properties"][0]["key"], "name");
    assert_eq!(listed["properties"][1]["complex"], "nested map");
    run(&mut doc, "property.set", json!({ "key": "done", "value": true }));
    assert!(doc.text().contains("  name: Ann\ndone: true\n---\n"));
}

/// The editor adds a property in one step: whether the note has it was asked first, and one somebody
/// added in between was emptied.
#[test]
fn a_property_added_as_new_leaves_the_one_the_note_has() {
    let mut doc = note();
    for key in ["title", "tags", "author"] {
        assert_eq!(run(&mut doc, "property.set", json!({ "key": key, "value": null, "new": true })), json!({ "changed": false }), "{key}");
    }
    assert_eq!(doc.text(), NOTE);
    assert!(!doc.dirty());
    assert_eq!(run(&mut doc, "property.set", json!({ "key": "Title", "value": null, "new": true }))["changed"], true);
    assert!(doc.text().contains("\nTitle:\n---\n"), "{}", doc.text());
    assert_eq!(run(&mut doc, "property.set", json!({ "key": "Title", "value": "Plan", "new": true }))["changed"], false);
    assert!(doc.text().contains("\nTitle:\n---\n"), "{}", doc.text());
    // Without it the value is set, as ever.
    run(&mut doc, "property.set", json!({ "key": "Title", "value": "Plan", "new": false }));
    assert!(doc.text().contains("\nTitle: Plan\n---\n"), "{}", doc.text());
    // A wrong parameter is refused whether the note has the property or not.
    let text = doc.text().to_owned();
    for key in ["Title", "Missing"] {
        for wrong in [json!({ "value": null, "new": "yes" }), json!({ "new": true }), json!({ "value": { "a": 1 }, "new": true })] {
            let mut params = wrong.clone();
            params["key"] = json!(key);
            let refused = doc.execute("property.set", params).unwrap_err();
            assert!(refused.starts_with("invalid-params:"), "{key} {wrong}: {refused}");
        }
    }
    assert_eq!(doc.text(), text);
}

#[test]
fn section_and_heading_commands() {
    let mut doc = note();
    let read = run(&mut doc, "section.read", json!({ "heading": ["Plan", "Owners"], "withHeading": true }));
    assert_eq!(read["markdown"], "## Owners\n\nAnn \u{1F600} and Bo.\n");
    assert_eq!(read["line"], 24);
    run(&mut doc, "section.replace", json!({ "heading": ["Owners"], "markdown": "Cy." }));
    assert!(doc.text().ends_with("## Owners\n\nCy.\n"));
    run(&mut doc, "section.insert", json!({ "line": 12, "position": "before", "markdown": "## Context" }));
    assert!(doc.text().contains("^goals\n\n## Context\n\n## Risks\n"));
    run(&mut doc, "section.move", json!({ "heading": ["Owners"], "toHeading": ["Risks"], "position": "before" }));
    assert!(doc.text().contains("## Context\n\n## Owners\n\nCy.\n\n## Risks\n"), "{}", doc.text());
    run(&mut doc, "heading.setLevel", json!({ "heading": ["Plan", "Context"], "level": 3 }));
    assert!(doc.text().contains("### Context\n"));
    run(&mut doc, "section.delete", json!({ "heading": ["Plan", "Context"] }));
    assert!(!doc.text().contains("Context"));
    let outline = run(&mut doc, "outline.read", json!({ "limit": 2 }));
    assert_eq!(outline["headings"][1]["path"], json!(["Plan", "Owners"]));
    assert_eq!(outline["next"], "2");
    let error = doc.execute("section.read", json!({ "heading": ["Nope"] })).unwrap_err();
    assert!(error.starts_with("not-found"), "{error}");
}

#[test]
fn blocks_tasks_and_links() {
    let mut doc = note();
    assert_eq!(run(&mut doc, "block.read", json!({ "blockId": "goals" }))["markdown"], "Goals for the quarter. ^goals");
    run(&mut doc, "block.replace", json!({ "blockId": "goals", "markdown": "Goals for the year." }));
    assert!(doc.text().contains("Goals for the year. ^goals\n"));
    let toggled = run(&mut doc, "task.set", json!({ "blockId": "t1", "checked": true }));
    assert_eq!(toggled["checked"], true);
    assert!(doc.text().contains("- [x] Hire ^t1"));
    let tasks = run(&mut doc, "task.list", json!({ "heading": ["Plan", "Risks"] }));
    assert_eq!(tasks["tasks"][0]["text"], "Hire");
    assert_eq!(tasks["tasks"][0]["blockId"], "t1");
    run(&mut doc, "block.setId", json!({ "line": 26, "to": "owners" }));
    run(&mut doc, "block.append", json!({ "markdown": "The end." }));
    assert!(doc.text().ends_with("Bo. ^owners\n\nThe end.\n"), "{}", doc.text());
    let links = run(&mut doc, "link.list", json!({}));
    let kinds: Vec<&str> = links["links"].as_array().unwrap().iter().map(|link| link["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["wikilink", "markdown", "tag", "blockId", "blockId", "blockId", "tag"]);
    assert_eq!(links["links"][0]["state"], "unknown");
    run(&mut doc, "link.update", json!({ "line": 22, "index": 1, "destination": "docs/doc.md" }));
    assert!(doc.text().contains("[the doc](docs/doc.md)"));
    let at = doc.text().chars().count();
    run(&mut doc, "link.insert", json!({ "at": at, "destination": "Owners", "text": "people" }));
    assert!(doc.text().ends_with("The end.\n[[Owners|people]]"));
    run(&mut doc, "link.retarget", json!({ "from": "Plan", "to": "Road map" }));
    assert!(doc.text().contains("[[Road map#Risks]]"));
}

#[test]
fn text_commands_find_and_write() {
    let mut doc = note();
    // Find and replace act on the body only, so the front matter's
    // `name: Ann` is no longer counted.
    let found = run(&mut doc, "text.find", json!({ "find": "ann", "caseSensitive": false }));
    assert_eq!(found["count"], 2);
    let replaced = run(&mut doc, "text.findReplace", json!({ "find": "Bo", "replace": "Cy" }));
    assert_eq!(replaced["replaced"], 2);
    let whole = doc.text().replace("Goals", "Aims");
    run(&mut doc, "note.write", json!({ "markdown": whole }));
    assert!(doc.text().contains("Aims for the quarter"));
    let expanded = run(&mut doc, "text.expandVariables", json!({ "markdown": "# {{title}} {{date}}", "title": "Day", "date": "2026-10-23" }));
    assert_eq!(expanded["markdown"], "# Day 2026-10-23");
    let gone = run(&mut doc, "text.find", json!({ "find": "and Bo" }));
    assert_eq!(gone["count"], 0);
}

#[test]
fn comment_ranges_declare_and_enforce_their_two_fields() {
    let mut doc = note();
    let commands = doc.commands();
    for id in ["comment.add", "comment.move"] {
        let schema = commands.iter().find(|command| command.id == id).unwrap().schema.as_ref().unwrap();
        let range = &schema["anchor"]["properties"]["range"];
        assert_eq!(range["additionalProperties"], false, "{id}");
        for field in ["start", "end"] {
            assert_eq!(range["properties"][field]["required"], true, "{id}.{field}");
        }
    }
    let params = json!({ "body": "Why?", "anchor": { "range": { "start": 0, "end": 1, "offset": 2 } } });
    let error = doc.execute_as("comment.add", params, &Origin::agent("agent:test")).unwrap_err();
    assert!(error.contains("offset"), "{error}");
    assert_eq!(run(&mut doc, "comment.list", json!({}))["threads"], json!([]));
}

/// Text replaced by itself is no change: a comment on a part of it keeps to its words, and there is
/// nothing to undo or to save.
#[test]
fn text_replaced_by_itself_leaves_a_comment_on_a_part_of_it() {
    let mut doc = note();
    let agent = Origin::agent("agent:test");
    let at = run(&mut doc, "text.find", json!({ "find": "Goals for the quarter" }))["matches"][0].clone();
    let (start, end) = (at["start"].as_u64().unwrap(), at["end"].as_u64().unwrap());
    doc.execute_as("comment.add", json!({ "body": "Which?", "anchor": { "range": { "start": start, "end": start + 5 } } }), &agent).unwrap();
    doc.mark_saved();
    let answer = doc.execute_as("text.replace", json!({ "start": start, "end": end, "text": "Goals for the quarter" }), &agent).unwrap();
    assert_eq!(answer["length"], doc.text().chars().count());
    let anchor = run(&mut doc, "comment.list", json!({}))["threads"][0]["anchor"].clone();
    assert_eq!((anchor["quote"].clone(), anchor["range"].clone()), (json!("Goals"), json!({ "start": start, "end": start + 5 })));
    assert!(!doc.dirty());
}

#[test]
fn comments_live_beside_the_text() {
    let mut doc = note();
    let added = doc
        .execute_as("comment.add", json!({ "body": "Why?", "anchor": { "quote": "Goals for the quarter" } }), &Origin::agent("agent:test"))
        .unwrap();
    let thread = added["id"].as_str().unwrap().to_owned();
    run(&mut doc, "comment.reply", json!({ "id": thread, "body": "Because.", "author": "person:ann", "created": "2026-10-23T10:01:00Z" }));
    run(&mut doc, "text.insert", json!({ "at": 0, "text": "Intro\n" }));
    let threads = run(&mut doc, "comment.list", json!({}));
    let first = &threads["threads"][0];
    assert_eq!(first["comments"][0]["author"], "agent:test");
    assert_eq!(first["comments"][1]["body"], "Because.");
    assert_eq!(first["anchor"]["quote"], "Goals for the quarter");
    let from = first["anchor"]["range"]["start"].as_u64().unwrap() as usize;
    assert_eq!(doc.text().chars().skip(from).take(5).collect::<String>(), "Goals");
    run(&mut doc, "comment.resolve", json!({ "id": thread }));
    assert_eq!(doc.inspect().unwrap()["comments"]["resolved"], 1);
    run(&mut doc, "comment.move", json!({ "id": thread, "anchor": { "quote": "Budget" } }));
    assert_eq!(run(&mut doc, "comment.list", json!({}))["threads"][0]["anchor"]["quote"], "Budget");
    let comment = run(&mut doc, "comment.list", json!({}))["threads"][0]["comments"][1]["id"].as_str().unwrap().to_owned();
    run(&mut doc, "comment.delete", json!({ "id": comment }));
    assert_eq!(run(&mut doc, "comment.list", json!({}))["threads"][0]["comments"].as_array().unwrap().len(), 1);
    // Comments never reach the file.
    assert!(!String::from_utf8(doc.save(None).unwrap()).unwrap().contains("Why?"));
    assert!(doc.execute("comment.reply", json!({ "id": "thread:nope", "body": "x" })).unwrap_err().starts_with("not-found"));
}

#[test]
fn line_endings_are_set_in_one_step() {
    let mut doc = NoteDocument::open("mixed.md", b"one\r\ntwo\nthree\rfour\n").unwrap();
    assert!(doc.check().iter().any(|found| found.code == "note.mixed-line-endings"));
    run(&mut doc, "file.setLineEndings", json!({ "eol": "crlf" }));
    assert_eq!(doc.save(None).unwrap(), b"one\r\ntwo\r\nthree\r\nfour\r\n");
    assert!(doc.check().is_empty());
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(doc.save(None).unwrap(), b"one\r\ntwo\nthree\rfour\n");
}

#[test]
fn structural_commands_take_the_notes_line_endings() {
    let crlf = NOTE.replace('\n', "\r\n");
    let mut doc = NoteDocument::open("plan.md", crlf.as_bytes()).unwrap();
    run(&mut doc, "table.insertRow", json!({ "table": 0, "at": 3, "cells": ["Fix", "Cy"] }));
    run(&mut doc, "property.set", json!({ "key": "new", "value": "x" }));
    let saved = String::from_utf8(doc.save(None).unwrap()).unwrap();
    assert!(!saved.replace("\r\n", "").contains('\n'), "a bare LF slipped in");
    assert!(saved.contains("| Fix  | Cy    |\r\n"));
}

#[test]
fn inspect_summarises_the_note() {
    let doc = note();
    let seen = doc.inspect().unwrap();
    assert_eq!(seen["outline"][1]["path"], json!(["Plan", "Risks"]));
    assert_eq!(seen["tables"][0]["rows"], 3);
    assert_eq!((seen["tasks"]["open"].clone(), seen["tasks"]["done"].clone()), (json!(1), json!(1)));
    assert_eq!(seen["links"]["wikilinks"], 1);
    assert_eq!(seen["properties"][2]["complex"], true);
    assert_eq!(seen["lineEndings"]["eol"], "lf");
}

/// The kit's own check is an allow-list (agent-interface standard, section 4): every command of
/// the catalogue is in exactly one of the agent's commands (`AGENT_COMMANDS`), the shared ones
/// listed by name (`AGENT_SHARED`) and kit.json's `agent.editorOnly`; every listed command is the
/// catalogue's; the catalogue's own `agent` flag says the same. An agent's call of a closed command
/// is refused by the kit naming what kit.json says instead, a command in no list is refused, and
/// nothing is changed; an offered one runs.
#[test]
fn every_command_is_in_exactly_one_of_three_lists_and_the_kit_refuses_an_agent_the_rest() {
    use crate::commands::{AGENT_COMMANDS, AGENT_SHARED};

    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let closed: Vec<(String, String)> = manifest["agent"]["editorOnly"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(key, _)| !key.contains('#'))
        .map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned()))
        .collect();
    let catalogue: Vec<String> = note().commands().into_iter().map(|command| command.id).collect();
    let mut wrong = Vec::new();
    for id in &catalogue {
        let lists = [AGENT_COMMANDS.contains(&id.as_str()), AGENT_SHARED.contains(&id.as_str()), closed.iter().any(|(key, _)| key == id)];
        if lists.iter().filter(|listed| **listed).count() != 1 {
            wrong.push(format!("{id}: {lists:?} (agent's, shared, editorOnly)"));
        }
    }
    for id in AGENT_COMMANDS.iter().chain(AGENT_SHARED).copied().chain(closed.iter().map(|(key, _)| key.as_str())) {
        if !catalogue.iter().any(|command| command == id) {
            wrong.push(format!("{id}: listed, but not in the catalogue"));
        }
    }
    for spec in SPECS {
        if spec.agent != AGENT_COMMANDS.contains(&spec.id) {
            wrong.push(format!("{}: the catalogue's agent flag is {}", spec.id, spec.agent));
        }
    }
    for id in AGENT_SHARED {
        if !kition_kit::comments::COMMANDS.contains(id) {
            wrong.push(format!("{id}: shared, but no command of kition-sdk's comments"));
        }
    }
    assert!(wrong.is_empty(), "{} commands:\n{}", wrong.len(), wrong.join("\n"));

    let agent = Origin::agent("person:local");
    let mut doc = note();
    for (id, instead) in &closed {
        let before = (doc.text().to_owned(), doc.revision());
        let refused = KitSessionDocument::execute_as(&mut doc, id, json!({}), &agent).unwrap_err();
        assert!(refused.contains("is the editor's, not an agent's command") && refused.contains(instead.as_str()), "{id}: {refused}");
        assert_eq!((doc.text().to_owned(), doc.revision()), before, "{id}");
    }
    // A command the catalogue has and no list names: what a command added later and not listed is.
    assert!(crate::commands::refuse_unoffered("note.someLaterCommand").is_err_and(|error| error.contains("not offered to agents")));
    KitSessionDocument::execute_as(&mut doc, "task.set", json!({ "id": "task:1", "checked": true }), &agent).unwrap();
    assert!(doc.text().contains("- [x] Hire ^t1"), "{}", doc.text());
}

/// The agent's face through the person's editor (`ai/commands`, the page's `agentCommands()`)
/// lists what the headless kit lists to `note_commands`: every command of the allow-list, none
/// kit.json keeps for a person, each as the catalogue declares it; the editor's own `commands()`
/// keeps the person's. What the agent reads there (`agentInspect()`) is `note_inspect`'s answer.
#[test]
fn the_editor_offers_an_agent_the_commands_and_reads_of_the_headless_kit() {
    use crate::commands::{AGENT_COMMANDS, AGENT_SHARED};

    let doc = note();
    let offered: Vec<String> = doc.agent_commands().into_iter().map(|command| command.id).collect();
    let mut expected: Vec<String> = AGENT_COMMANDS.iter().chain(AGENT_SHARED).map(|id| (*id).to_owned()).collect();
    let mut listed = offered.clone();
    listed.sort();
    expected.sort();
    assert_eq!(listed, expected);
    for id in ["select.get", "select.where", "table.geometry", "text.insert", "file.inspect", "comment.delete"] {
        assert!(!offered.iter().any(|command| command == id), "{id} is offered to an agent");
        assert!(doc.commands().iter().any(|command| command.id == id), "{id} left the person's catalogue");
    }
    let person: Vec<KitCommand> = doc.commands();
    for command in doc.agent_commands() {
        let theirs = person.iter().find(|candidate| candidate.id == command.id).unwrap();
        assert_eq!(command.schema, theirs.schema, "{}", command.id);
    }
    assert_eq!(doc.agent_inspect().unwrap(), doc.inspect().unwrap());
}
