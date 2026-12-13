//! In memory == saved: every write family an agent uses, on every file of `conformance/`, of the
//! round-trip samples (`tools/xtask/round-trip/`) and of `corpus/`, leaves a document whose saved file reads back to the same model: the same body (the
//! text a receipt tells as the root's `body`), the same line style registers (`eol`, `bom`), the
//! same inspect. A write a file cannot take (no table, no task) is skipped and counted.
//!
//! Comment threads are the one thing a saved file does not hold: they live in the object model the
//! host stores, never in the `.md` (`docs/architecture.md` 2.4). Their absence after a reread is checked here as
//! that rule, not as a difference.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;
use std::process::Command;

use kition_note_kit::{KitDocument, NoteDocument};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = folder(&root, "conformance");
    files.extend(folder(&root, "tools/xtask/round-trip"));
    files.extend(corpus(&root));
    files
}

/// The `.md` files of a folder of the repository, by name.
fn folder(root: &Path, folder: &str) -> Vec<(String, Vec<u8>)> {
    let mut names: Vec<_> = std::fs::read_dir(root.join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    names.sort();
    names.iter().map(|path| (format!("{folder}/{}", path.file_name().unwrap().to_string_lossy()), std::fs::read(path).unwrap())).collect()
}

/// A shared runner may hit the raw file host's rate limit. The Contents API can serve
/// the same bytes at the same commit. Both paths must pass the manifest hash below.
fn fetch_fixture(url: &str, partial: &Path) -> std::process::ExitStatus {
    let fetch = |source: &str| {
        Command::new("curl")
            .args(["-fsSL", "--retry", "3", "--retry-max-time", "20", "--max-time", "30", "-H", "Accept: application/vnd.github.raw+json", "-o"])
            .arg(partial)
            .arg(source)
            .status()
            .unwrap()
    };
    let status = fetch(url);
    if !status.success()
        && let Some(path) = url.strip_prefix("https://raw.githubusercontent.com/")
        && let [owner, repo, commit, file] = path.splitn(4, '/').collect::<Vec<_>>().as_slice()
    {
        return fetch(&format!("https://api.github.com/repos/{owner}/{repo}/contents/{file}?ref={commit}"));
    }
    status
}

/// The corpus files `tools/xtask/corpus.json` lists, from `corpus/`; a missing or changed file is
/// fetched there by its pinned commit, as `cargo xtask corpus` does, so a fresh checkout runs the
/// whole corpus.
fn corpus(root: &Path) -> Vec<(String, Vec<u8>)> {
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(root.join("tools/xtask/corpus.json")).unwrap()).unwrap();
    let dir = root.join("corpus");
    std::fs::create_dir_all(&dir).unwrap();
    let sha256 = |bytes: &[u8]| Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let mut files = Vec::new();
    for entry in manifest["files"].as_array().unwrap() {
        let (name, url, hash) = (entry["name"].as_str().unwrap(), entry["url"].as_str().unwrap(), entry["sha256"].as_str().unwrap());
        let path = dir.join(name);
        if !std::fs::read(&path).is_ok_and(|bytes| sha256(&bytes) == hash) {
            // Fetched beside the file, then moved into place: a test running alongside never reads half a file.
            let partial = dir.join(format!("{name}.{}.part", std::process::id()));
            let status = fetch_fixture(url, &partial);
            assert!(status.success(), "curl {url}: {status}");
            assert_eq!(sha256(&std::fs::read(&partial).unwrap()), hash, "download of {name} differs from corpus.json");
            std::fs::rename(&partial, &path).unwrap();
        }
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(sha256(&bytes), hash, "corpus/{name}: the hash differs from corpus.json");
        files.push((format!("corpus/{name}"), bytes));
    }
    files
}

fn read(doc: &mut NoteDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap()
}

/// The writes to try on `doc`, with params taken from what it holds.
fn writes(doc: &mut NoteDocument) -> Vec<(&'static str, Value)> {
    let text = doc.text().to_owned();
    let length = text.chars().count();
    let headings = read(doc, "outline.read", json!({}))["headings"].as_array().cloned().unwrap_or_default();
    let tasks = read(doc, "task.list", json!({}))["tasks"].as_array().cloned().unwrap_or_default();
    let tables = doc.inspect().unwrap()["tables"].as_array().map_or(0, Vec::len);
    let links = read(doc, "link.list", json!({ "kinds": ["wikilink", "markdown"] }))["links"].as_array().cloned().unwrap_or_default();
    let properties = read(doc, "property.list", json!({}))["properties"].as_array().cloned().unwrap_or_default();
    let mut writes = vec![
        ("text.insert", json!({ "at": length / 2, "text": "X" })),
        ("text.findReplace", json!({ "find": "the", "replace": "THE" })),
        ("note.write", json!({ "markdown": format!("{text}\nAppended by note.write.\n") })),
        ("block.append", json!({ "markdown": "Appended." })),
        ("property.set", json!({ "key": "c8", "value": ["a", "b"] })),
        ("table.add", json!({ "columns": 2, "rows": 3, "header": ["A", "B"] })),
        ("link.insert", json!({ "at": length, "destination": "Other note" })),
        ("comment.add", json!({ "anchor": { "range": { "start": 0, "end": length.min(5) } }, "body": "A comment." })),
        ("file.setLineEndings", json!({ "eol": "crlf" })),
        ("file.setLineEndings", json!({ "eol": "lf", "bom": false })),
    ];
    if length > 4 {
        writes.push(("text.replace", json!({ "start": 1, "end": 3, "text": "é😀" })));
        writes.push(("text.delete", json!({ "start": length - 2, "end": length })));
    }
    if let (Some(first), Some(last)) = (headings.first(), headings.last()) {
        writes.push(("section.insert", json!({ "heading": first["path"], "position": "end", "markdown": "Inserted." })));
        writes.push(("section.replace", json!({ "line": first["line"], "markdown": "Replaced." })));
        writes.push(("section.delete", json!({ "line": last["line"] })));
        writes.push(("heading.setLevel", json!({ "line": first["line"], "level": 3 })));
        writes.push(("block.append", json!({ "line": first["line"], "markdown": "Appended under." })));
        if first["line"] != last["line"] {
            writes.push(("section.move", json!({ "line": first["line"], "toLine": last["line"], "position": "after" })));
        }
        // On the heading's line, by its range.
        let line = first["line"].as_u64().unwrap() as usize;
        let start: usize = text.split('\n').take(line - 1).map(|line| line.chars().count() + 1).sum();
        let end = start + text.split('\n').nth(line - 1).unwrap_or_default().trim_end_matches('\r').chars().count();
        writes.push(("comment.add", json!({ "anchor": { "range": { "start": start, "end": end } }, "body": "On a heading." })));
    }
    if let Some(task) = tasks.first() {
        writes.push(("task.set", json!({ "line": task["line"], "checked": !task["checked"].as_bool().unwrap() })));
        writes.push(("block.setId", json!({ "line": task["line"], "to": "c8task" })));
    }
    if tables > 0 {
        writes.push(("table.setCell", json!({ "table": 0, "row": 0, "column": 0, "text": "Cell | piped" })));
        writes.push(("table.insertRow", json!({ "table": 0, "at": 1, "cells": ["x"] })));
        writes.push(("table.insertColumn", json!({ "table": 0, "at": 0, "header": "H", "align": "right" })));
        writes.push(("table.deleteColumn", json!({ "table": 0, "column": 0 })));
        writes.push(("table.moveRow", json!({ "table": 0, "from": 1, "to": 1 })));
        writes.push(("table.align", json!({ "table": 0, "column": 0, "align": "center" })));
        writes.push(("table.format", json!({ "table": 0 })));
    }
    if let Some(link) = links.first() {
        writes.push(("link.update", json!({ "id": link["id"], "destination": "Renamed" })));
        writes.push(("link.retarget", json!({ "from": link["destination"], "to": "Elsewhere" })));
    }
    if let Some(property) = properties.first() {
        writes.push(("property.rename", json!({ "key": property["key"], "to": "renamed-key" })));
        writes.push(("property.delete", json!({ "key": property["key"], "occurrence": 1 })));
    }
    writes
}

/// What a read of the document says of the model: body, registers, inspect without the session.
fn model(doc: &NoteDocument) -> (String, Value, Value) {
    let inspected = doc.inspect().unwrap();
    let mut content = kition_kit::document_content(inspected.clone(), kition_note_kit::EDITOR_STATE);
    // Comments are not in the file (above); everything else read from the file must agree, but
    // for the ids of the session (a reopened note gives them in document order again).
    if let Some(map) = content.as_object_mut() {
        map.remove("comments");
    }
    without_ids(&mut content);
    (doc.text().to_owned(), inspected["lineEndings"].clone(), content)
}

/// `value` without the ids the projection gives (`section:3`, `task:1`, `link:2`).
fn without_ids(value: &mut Value) {
    match value {
        Value::Object(members) => {
            if members.get("id").and_then(Value::as_str).is_some_and(|id| kition_note_kit::projection::Id::parse(id).is_some()) {
                members.remove("id");
            }
            members.values_mut().for_each(without_ids);
        }
        Value::Array(items) => items.iter_mut().for_each(without_ids),
        _ => {}
    }
}

#[test]
fn every_write_family_on_every_file_saves_what_it_holds() {
    let (mut checked, mut skipped, mut differ) = (0, 0, Vec::new());
    for (name, bytes) in fixtures() {
        let probe = NoteDocument::open("note.md", &bytes).unwrap();
        if probe.is_read_only() {
            skipped += 1;
            continue;
        }
        let mut doc = NoteDocument::open("note.md", &bytes).unwrap();
        for (command, params) in writes(&mut doc) {
            let mut doc = NoteDocument::open("note.md", &bytes).unwrap();
            if doc.execute(command, params.clone()).is_err() {
                skipped += 1;
                continue;
            }
            checked += 1;
            let saved = doc.save(None).unwrap();
            let reread = NoteDocument::open("note.md", &saved).unwrap();
            if model(&doc) != model(&reread) {
                differ.push(format!("{name}: {command} {params}"));
            }
            if command == "comment.add" {
                assert_eq!(reread.inspect().unwrap()["comments"], json!({ "open": 0, "resolved": 0 }), "a comment went into the file");
            }
            // Saved again unchanged: byte for byte.
            assert_eq!(reread.save(None).unwrap(), saved, "{name}: {command}: a reread saves other bytes");
        }
    }
    println!("in memory == saved: {checked} writes checked, {} differ, {skipped} skipped", differ.len());
    assert!(differ.is_empty(), "{differ:#?}");
}
