//! Runs the commands of `commands.rs`: reads answer from the text and its index; writes turn the
//! minimal-span edits of `kition-note-edit` into one KDM transaction.

use kition_kit::kdm::comment::{self, AnchorRange, CommentAnchor};
use kition_kit::kdm::comments_part::KitionComments;
use kition_kit::kdm::{KdmState, Origin, Tx};
use kition_kit::session::{KitError, Result};
use kition_note_check::{FileLookup, Resolved};
use kition_note_edit::{Edit, EditError, HeadingRef, block, find as search, links, props, section, table};
use kition_note_kdm::file::merge::TextEdit;
use kition_note_kdm::file::{Eol, LineStyle, normalize_inserted};
use kition_note_kdm::{BODY, NoteModel, apply_text_edits, root_id, set_style, write_body};
use kition_note_markdown::{Align, Anchor, Index, LinkKind, Style, Typed, index, sub};
use serde_json::{Map, Value, json};

use crate::clock;
use crate::files::HostFiles;
use crate::positions::{byte_range, scalar_position};
use crate::projection::{Kind, Snapshot};

/// Sets `key` of a JSON object.
fn put(object: &mut Value, key: &str, value: Value) {
    if let Some(map) = object.as_object_mut() {
        map.insert(key.to_owned(), value);
    }
}

fn err(error: EditError) -> KitError {
    KitError::new(error.to_string())
}

fn invalid(message: impl Into<String>) -> KitError {
    KitError::new(format!("invalid-params: {}", message.into()))
}

fn number(params: &Value, key: &str) -> Result<Option<usize>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|value| usize::try_from(value).ok())
            .map(Some)
            .ok_or_else(|| invalid(format!("{key} must be a whole number from 0, not {value}"))),
    }
}

fn need_number(params: &Value, key: &str) -> Result<usize> {
    number(params, key)?.ok_or_else(|| invalid(format!("{key} is required")))
}

fn text_of<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(other) => Err(invalid(format!("{key} must be a string, not {other}"))),
    }
}

fn need_text<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    text_of(params, key)?.ok_or_else(|| invalid(format!("{key} is required")))
}

fn flag(params: &Value, key: &str) -> Result<Option<bool>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(other) => Err(invalid(format!("{key} must be true or false, not {other}"))),
    }
}

fn texts(params: &Value, key: &str) -> Result<Option<Vec<String>>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned).ok_or_else(|| invalid(format!("{key} must be a list of strings"))))
            .collect::<Result<_>>()
            .map(Some),
        Some(other) => Err(invalid(format!("{key} must be a list of strings, not {other}"))),
    }
}

/// `heading` (a path) or `line`; one of them when `needed`.
fn heading_ref(params: &Value, heading: &str, line: &str, needed: bool) -> Result<Option<HeadingRef>> {
    match (texts(params, heading)?, number(params, line)?) {
        (Some(_), Some(_)) => Err(invalid(format!("give {heading} or {line}, not both"))),
        (Some(path), None) => Ok(Some(HeadingRef::Path(path))),
        (None, Some(line)) => Ok(Some(HeadingRef::Line(line))),
        (None, None) if needed => Err(invalid(format!("{heading} (a heading path) or {line} is required"))),
        (None, None) => Ok(None),
    }
}

/// The section a section command names: `id` (an agent's), resolved to its heading's line before
/// the handler runs, or the editor's `heading` path or `line`.
fn need_heading(params: &Value) -> Result<HeadingRef> {
    heading_ref(params, "heading", "line", false)?
        .ok_or_else(|| invalid("`id` is the section's id as note_inspect lists it ({\"id\": \"section:3\"})"))
}

/// The table a table command names: `id` (an agent's), resolved to its number before the handler
/// runs, or the editor's `table` number.
fn need_table(params: &Value) -> Result<usize> {
    number(params, "table")?.ok_or_else(|| invalid("`id` is the table's id as note_inspect lists it ({\"id\": \"table:1\"})"))
}

fn position_param(params: &Value, needed: bool) -> Result<section::Position> {
    match text_of(params, "position")? {
        Some(name) => section::Position::parse(name).ok_or_else(|| invalid(format!("position must be before, after, start or end, not {name:?}"))),
        None if needed => Err(invalid("position is required")),
        None => Ok(section::Position::End),
    }
}

/// Positions of the text, in Unicode scalar values.
struct Positions<'a> {
    text: &'a str,
    ix: &'a Index,
}

impl Positions<'_> {
    fn at(&self, byte: usize) -> usize {
        self.ix.lines.scalar(self.text, byte)
    }

    /// A position of the request as a byte offset.
    fn byte(&self, position: usize) -> Result<usize> {
        self.ix
            .lines
            .byte_of_scalar(self.text, position)
            .ok_or_else(|| KitError::new(format!("out-of-range: {position} is past the end of the text")))
    }

    fn line(&self, byte: usize) -> usize {
        self.ix.lines.line_of(byte) + 1
    }
}

pub(crate) fn typed_value(typed: &Typed) -> Value {
    match typed {
        Typed::String(s) | Typed::Date(s) | Typed::DateTime(s) => json!(s),
        // A whole number reads as one (`2027`, not `2027.0`), so property.set writes it back as it was.
        Typed::Number(n) => n
            .parse::<i64>()
            .map(Value::from)
            .ok()
            .or_else(|| n.parse::<f64>().ok().and_then(|n| serde_json::Number::from_f64(n).map(Value::Number)))
            .unwrap_or_else(|| json!(n)),
        Typed::Boolean(b) => json!(b),
        Typed::Null => Value::Null,
        Typed::List(items) => json!(items),
        Typed::Other => Value::Null,
    }
}

fn property_value(params: &Value) -> Result<props::Value> {
    match params.get("value") {
        None => Err(invalid("value is required")),
        Some(Value::Null) => Ok(props::Value::Null),
        Some(Value::Bool(b)) => Ok(props::Value::Bool(*b)),
        Some(Value::Number(n)) => Ok(props::Value::Number(n.to_string())),
        Some(Value::String(s)) => Ok(props::Value::Str(s.clone())),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned).ok_or_else(|| invalid("a list value holds strings only")))
            .collect::<Result<_>>()
            .map(props::Value::List),
        Some(other) => Err(invalid(format!("value must be a string, number, boolean, null or a list of strings, not {other}"))),
    }
}

/// A link's state: whether its destination exists (`unknown` when the host cannot say).
fn link_state(files: &dyn FileLookup, ix: &Index, link: &kition_note_markdown::Link) -> &'static str {
    if link.is_external() {
        return "external";
    }
    if link.file.trim().is_empty() {
        return match &link.anchor {
            None => "missing",
            Some(Anchor::Heading(name))
                if ix.headings.iter().any(|heading| heading.text.to_lowercase() == name.rsplit('#').next().unwrap_or(name).trim().to_lowercase()) =>
            {
                "resolved"
            }
            Some(Anchor::Block(id)) if ix.block_ids.iter().any(|block| block.id == *id) => "resolved",
            Some(_) => "missing-anchor",
        };
    }
    match kition_note_check::resolve(files, link) {
        Resolved::Found(_) => "resolved",
        Resolved::Missing => "missing",
        Resolved::Unknown => "unknown",
    }
}

/// Runs a read-only command; listings name each object by its id in the projection `ids` (of
/// the text now).
pub fn read(model: &NoteModel, kdm_state: &KdmState, id: &str, params: &Value, ids: &Snapshot) -> Result<Value> {
    let text = model.body();
    if id == "text.read" {
        let len = text.chars().count();
        let start = scalar_position(text, number(params, "start")?.unwrap_or(0))?;
        let end = scalar_position(text, number(params, "end")?.unwrap_or(len))?;
        if start > end {
            return Err(invalid(format!("start ({start}) is after end ({end})")));
        }
        return Ok(json!({ "text": text.get(byte_range(text, start, end)).unwrap_or_default(), "length": len }));
    }
    if id == "text.expandVariables" {
        let markdown = need_text(params, "markdown")?;
        let title = text_of(params, "title")?.unwrap_or_default();
        let when = match text_of(params, "date")? {
            Some(date) => clock::DateTime::parse(date)
                .ok_or_else(|| invalid(format!("date must be ISO 8601 (2026-10-23 or 2026-10-23T14:05), not {date:?}")))?,
            None => clock::now(),
        };
        return Ok(json!({ "markdown": clock::expand_variables(markdown, title, &when) }));
    }
    if id == "comment.list" {
        return comment_list(text, kdm_state, params);
    }
    let ix = index(text);
    let at = Positions { text, ix: &ix };
    match id {
        "outline.read" => {
            let limit = number(params, "limit")?.unwrap_or(200).clamp(1, 1000);
            let start = match text_of(params, "cursor")? {
                Some(cursor) => cursor.parse::<usize>().map_err(|_| invalid(format!("cursor {cursor:?} is not one this command answered")))?,
                None => 0,
            };
            let headings: Vec<Value> = ix
                .headings
                .iter()
                .skip(start)
                .take(limit)
                .map(|heading| {
                    let words = index(sub(text, heading.range.end..heading.section.end)).words;
                    let line = at.line(heading.range.start);
                    json!({ "path": heading.path, "level": heading.level, "line": line, "start": at.at(heading.section.start), "end": at.at(heading.section.end), "words": words })
                })
                .collect();
            let next = start + headings.len();
            let mut answer = json!({ "headings": headings, "total": ix.headings.len() });
            if next < ix.headings.len() {
                put(&mut answer, "next", json!(next.to_string()));
            }
            Ok(answer)
        }
        "section.read" => {
            let heading = need_heading(params)?;
            let range = section::read(&ix, &heading, flag(params, "withHeading")?.unwrap_or(false)).map_err(err)?;
            Ok(json!({ "markdown": sub(text, range.clone()), "start": at.at(range.start), "end": at.at(range.end), "line": at.line(range.start) }))
        }
        "block.read" => {
            let found = block::find(&ix, need_text(params, "blockId")?, None).map_err(err)?;
            Ok(
                json!({ "markdown": sub(text, found.block.clone()), "line": at.line(found.block.start), "start": at.at(found.block.start), "end": at.at(found.block.end) }),
            )
        }
        "property.list" => {
            let Some(fm) = &ix.frontmatter else { return Ok(json!({ "properties": [] })) };
            let properties: Vec<Value> = fm
                .entries
                .iter()
                .map(|entry| {
                    let mut property = json!({
                        "key": entry.key,
                        "type": entry.typed.as_ref().map_or("unknown", Typed::kind),
                        "value": entry.typed.as_ref().map_or(Value::Null, typed_value),
                        "style": entry.style.name(),
                        "lines": [at.line(entry.lines.start), at.line(entry.lines.end.saturating_sub(1).max(entry.lines.start))],
                    });
                    if let Style::Complex(why) = entry.style {
                        put(&mut property, "complex", json!(why));
                    }
                    property
                })
                .collect();
            let mut answer = json!({ "properties": properties });
            if let Some(invalid) = &fm.invalid {
                put(&mut answer, "invalid", json!({ "line": invalid.line, "message": invalid.message }));
            }
            if !fm.duplicates.is_empty() {
                put(&mut answer, "duplicates", json!(fm.duplicates));
            }
            Ok(answer)
        }
        "table.read" => {
            let number = need_table(params)?;
            let found = table::table(&ix, number).map_err(err)?;
            let cells =
                |row: &kition_note_markdown::Row| row.cells.iter().map(|cell| table::cell_value(sub(text, cell.content.clone()))).collect::<Vec<_>>();
            let id = ids.id_at(Kind::Table, found.range.start).map(|id| id.to_string());
            Ok(json!({
                "id": id,
                "cells": found.rows.iter().map(cells).collect::<Vec<_>>(),
                "align": found.align.iter().map(|align| align.name()).collect::<Vec<_>>(),
                "lines": [at.line(found.range.start), at.line(found.range.end.saturating_sub(1).max(found.range.start))],
            }))
        }
        "link.list" => {
            let kinds = texts(params, "kinds")?;
            let wanted = |kind: &str| kinds.as_ref().is_none_or(|kinds| kinds.iter().any(|wanted| wanted == kind));
            let files = HostFiles;
            let mut out = Vec::new();
            for link in &ix.links {
                let kind = match link.kind {
                    LinkKind::Reference | LinkKind::Autolink => "markdown",
                    other => other.name(),
                };
                if !wanted(kind) {
                    continue;
                }
                let line = at.line(link.range.start);
                let id = ids.id_at(Kind::Link, link.range.start).map(|id| id.to_string());
                let mut found =
                    json!({ "kind": kind, "id": id, "line": line, "destination": link.destination, "state": link_state(&files, &ix, link) });
                if let Some(shown) = &link.text {
                    put(&mut found, "text", json!(shown));
                }
                match &link.anchor {
                    Some(Anchor::Heading(name)) => put(&mut found, "anchor", json!(format!("#{name}"))),
                    Some(Anchor::Block(id)) => put(&mut found, "anchor", json!(format!("#^{id}"))),
                    None => {}
                }
                out.push(found);
            }
            if wanted("tag") {
                out.extend(ix.tags.iter().map(|tag| json!({ "kind": "tag", "line": at.line(tag.range.start), "name": tag.name })));
            }
            if wanted("blockId") {
                out.extend(ix.block_ids.iter().map(|found| json!({ "kind": "blockId", "line": at.line(found.range.start), "blockId": found.id })));
            }
            if let Some(fm) = &ix.frontmatter
                && wanted("tag")
            {
                // Tags written as the `tags` property count as tags too.
                for entry in fm.entries.iter().filter(|entry| entry.key == "tags" || entry.key == "tag") {
                    if let Some(Typed::List(names)) = &entry.typed {
                        out.extend(names.iter().map(|name| json!({ "kind": "tag", "line": at.line(entry.lines.start), "name": name.trim_start_matches('#'), "property": true })));
                    }
                }
            }
            Ok(json!({ "links": out }))
        }
        "task.list" => {
            let within = match heading_ref(params, "heading", "line", false)? {
                Some(heading) => Some(kition_note_edit::find_heading(&ix, &heading).map_err(err)?.section.clone()),
                None => None,
            };
            let tasks: Vec<Value> = ix
                .tasks
                .iter()
                .filter(|task| within.as_ref().is_none_or(|range| range.contains(&task.marker.start)))
                .map(|task| {
                    let line_range = ix.lines.content(text, ix.lines.line_of(task.marker.start)).unwrap_or(task.marker.clone());
                    let item_text = sub(text, task.marker.end..line_range.end).trim();
                    let block_id = ix
                        .block_ids
                        .iter()
                        .find(|found| line_range.start <= found.range.start && found.range.end <= line_range.end)
                        .map(|found| found.id.clone());
                    let shown = block_id.as_ref().map_or(item_text, |id| item_text.trim_end_matches(&format!("^{id}")).trim_end());
                    let line = at.line(task.marker.start);
                    json!({ "line": line, "checked": task.done, "text": shown, "blockId": block_id })
                })
                .collect();
            Ok(json!({ "tasks": tasks }))
        }
        "text.find" => {
            let limit = number(params, "limit")?.unwrap_or(100).clamp(1, search::MAX_MATCHES);
            // The front matter is the properties' (`property.list`); find reads the body.
            let body = ix.frontmatter.as_ref().map_or(0, |found| found.range.end);
            let found = search::find_all(
                text,
                body,
                need_text(params, "find")?,
                flag(params, "regex")?.unwrap_or(false),
                flag(params, "caseSensitive")?.unwrap_or(true),
                limit + 1,
            )
            .map_err(err)?;
            let more = found.len() > limit;
            let matches: Vec<Value> = found.iter().take(limit).map(|range| json!({ "start": at.at(range.start), "end": at.at(range.end), "line": at.line(range.start), "text": sub(text, range.clone()) })).collect();
            Ok(json!({ "count": matches.len(), "more": more, "matches": matches }))
        }
        "projection.read" => {
            let kinds = texts(params, "kinds")?;
            let objects: Vec<Value> = ids
                .items
                .iter()
                .filter(|(id, _)| kinds.as_ref().is_none_or(|kinds| kinds.iter().any(|kind| kind == id.kind.noun())))
                .map(|(id, item)| {
                    let mut object = json!({ "id": id.to_string(), "kind": id.kind.noun(), "label": item.label, "line": item.line });
                    if id.kind == Kind::Section {
                        put(&mut object, "path", json!(item.key.split('\u{1f}').collect::<Vec<_>>()));
                    }
                    if let Some(done) = item.done {
                        put(&mut object, "checked", json!(done));
                    }
                    object
                })
                .collect();
            Ok(json!({ "objects": objects }))
        }
        other => Err(KitError::new(format!("the note has no read command {other}"))),
    }
}

/// `comment.list`: kition-sdk's list (`kition_kit::comments::list`), each thread's text range
/// where the text it quotes is now (it moves with others' edits), and `orphaned: true` on a thread
/// whose text is gone (KitCommon CM-C4).
pub fn comment_list(text: &str, kdm_state: &KdmState, params: &Value) -> Result<Value> {
    let mut listed = kition_kit::comments::list(kdm_state, params)?;
    let ix = index(text);
    for thread in listed.get_mut("threads").and_then(Value::as_array_mut).into_iter().flatten() {
        match listed_anchor(text, &ix, thread.get("anchor").unwrap_or(&Value::Null)) {
            Some(Some(anchor)) => put(thread, "anchor", serde_json::to_value(&anchor).unwrap_or(Value::Null)),
            Some(None) => put(thread, "orphaned", json!(true)),
            None => {}
        }
    }
    Ok(listed)
}

/// A stored thread anchor as `comment.list` reads it: `Some(Some(anchor))` with its range where
/// its quote is now, `Some(None)` when the quote is gone (orphaned), `None` when it has no range
/// (read as it is stored).
fn listed_anchor(text: &str, ix: &Index, stored: &Value) -> Option<Option<CommentAnchor>> {
    let mut anchor = serde_json::from_value::<CommentAnchor>(stored.clone()).ok()?;
    anchor.range?;
    Some(relocate(text, ix, &anchor).map(|range| {
        anchor.range = Some(AnchorRange { start: ix.lines.scalar(text, range.start) as u64, end: ix.lines.scalar(text, range.end) as u64 });
        anchor
    }))
}

/// The comments part `part` (written from `comment.list`, so each anchor is where its quote is
/// now) in the note's stored terms: a thread's anchor that is what `comment.list` reads from the
/// anchor the note stores for it is that stored anchor. A stored anchor may lag its quote (an undo
/// puts back the range it had before another person's concurrent edit; reads relocate it), and
/// bringing in the part must not write such an anchor anew: every editor that opens the note
/// brings the part in, and with live editing a change each one made on its own would leave them
/// on different versions (`stale: the changes went another way`). So is the anchor of a thread whose
/// text is all gone from the file since the part was written.
pub fn part_as_stored(text: &str, kdm_state: &KdmState, part: &KitionComments) -> KitionComments {
    let mut part = part.clone();
    let Ok(threads) = comment::threads(kdm_state) else { return part };
    let ix = index(text);
    for thread in threads {
        let id = format!("{}{}", kition_kit::comments::THREAD, thread.id.as_str());
        let Some(written) = part.threads.iter_mut().find(|written| written.id == id) else { continue };
        let (Some(listed), Ok(anchor)) = (listed_anchor(text, &ix, &thread.anchor), serde_json::from_value::<CommentAnchor>(written.anchor.clone()))
        else {
            continue;
        };
        // The part may hold the beginning alone of a quote.
        let quotes = |quote: &Option<String>| quote.as_deref().unwrap_or("").starts_with(anchor.quote.as_deref().unwrap_or(""));
        let stored = match listed {
            Some(listed) => quotes(&listed.quote) && CommentAnchor { quote: listed.quote.clone(), ..anchor.clone() } == listed,
            // All its text went since the part was written: it is not looked for elsewhere.
            None => thread.anchor().is_some_and(|stored| {
                stored.range.is_some_and(|range| range.end <= range.start) && quotes(&stored.quote) && relocate(text, &ix, &anchor).is_none()
            }),
        };
        if stored {
            written.anchor = thread.anchor.clone();
        }
    }
    part
}

/// The text the open comment threads are anchored to now (bytes), for the view to tint.
pub fn open_anchors(text: &str, kdm_state: &KdmState) -> Vec<std::ops::Range<usize>> {
    let Ok(threads) = comment::threads(kdm_state) else { return Vec::new() };
    let anchors: Vec<CommentAnchor> = threads.iter().filter(|thread| !thread.resolved).filter_map(|thread| thread.anchor()).collect();
    if anchors.is_empty() {
        return Vec::new();
    }
    let ix = index(text);
    let mut ranges: Vec<std::ops::Range<usize>> =
        anchors.iter().filter_map(|anchor| relocate(text, &ix, anchor)).filter(|range| !range.is_empty()).collect();
    ranges.sort_by_key(|range| (range.start, range.end));
    ranges
}

/// Where a thread's quote is now: its stored range when it still holds the quote, else the
/// occurrence nearest to it; `None` when the quote is gone. A thread whose text was all deleted
/// keeps its quote on an empty range ([`follow`]): it is gone, and is not looked for elsewhere.
/// A quote may be the beginning alone of the text the range holds, as much as the comments part
/// keeps of it (`ANCHOR_TEXT_LIMIT`): found elsewhere, it stands for as long a text as the range is.
pub(crate) fn relocate(text: &str, ix: &Index, anchor: &CommentAnchor) -> Option<std::ops::Range<usize>> {
    let range = anchor.range?;
    let start = ix.lines.byte_of_scalar(text, usize::try_from(range.start).ok()?).unwrap_or(text.len());
    let end = ix.lines.byte_of_scalar(text, usize::try_from(range.end).ok()?).unwrap_or(text.len());
    let Some(quote) = anchor.quote.as_deref().filter(|quote| !quote.is_empty()) else { return Some(start..end.max(start)) };
    if text.get(start..end).is_some_and(|held| held.starts_with(quote)) {
        return Some(start..end);
    }
    if range.end <= range.start {
        return None;
    }
    let at = text.match_indices(quote).map(|(at, _)| at).min_by_key(|at| at.abs_diff(start))?;
    let length = usize::try_from(range.end - range.start).ok()?;
    let end = if length > quote.chars().count() {
        ix.lines.byte_of_scalar(text, ix.lines.scalar(text, at) + length).unwrap_or(text.len())
    } else {
        at + quote.len()
    };
    Some(at..end)
}

/// A thread's `anchor` (as stored) of `before` for the text `now`, a change made in the file:
/// where the text it quotes is now, nearest to where its range went (as [`relocate`] finds it
/// after the kit's own edits); when the text is gone, its range follows the change and the
/// thread is kept, its quote not found (`comment.list` says `orphaned`). A thread whose text was
/// gone before stays so, wherever else the same words are. One whose quote is the beginning alone
/// of what its range holds ([`relocate`]) follows the change with all of it.
pub fn reanchor(before: &str, now: &str, anchor: &Value) -> Value {
    let Ok(mut parsed) = serde_json::from_value::<CommentAnchor>(anchor.clone()) else { return anchor.clone() };
    let (Some(range), Some(quote)) = (parsed.range, parsed.quote.clone().filter(|quote| !quote.is_empty())) else { return anchor.clone() };
    let edits = kition_note_kdm::file::merge::diff_strings(before, now);
    let range = shown(before, range, &quote, &parsed);
    let held = held(before, range, &quote);
    if range.end <= range.start || held.as_ref().is_some_and(|held| held.len() > quote.len()) {
        let (start, end, covers) = follow(range, held.as_deref(), &edits, now);
        parsed.range = Some(AnchorRange { start, end });
        if held.is_some() && covers != held {
            parsed.quote = covers;
        }
        return serde_json::to_value(&parsed).unwrap_or_else(|_| anchor.clone());
    }
    let goes = |at: u64| -> usize {
        let at = usize::try_from(at).unwrap_or(usize::MAX);
        crate::projection::shifted(&edits, at, false).unwrap_or_else(|| {
            // Inside an edit: where that edit starts.
            let from = edits.iter().find(|edit| edit.from <= at && at < edit.to).map_or(at, |edit| edit.from);
            crate::projection::shifted(&edits, from, false).unwrap_or(from)
        })
    };
    let ix = index(now);
    let near = ix.lines.byte_of_scalar(now, goes(range.start)).unwrap_or(now.len());
    match now.match_indices(quote.as_str()).map(|(at, _)| at).min_by_key(|at| at.abs_diff(near)) {
        Some(at) => {
            parsed.range = Some(AnchorRange { start: ix.lines.scalar(now, at) as u64, end: ix.lines.scalar(now, at + quote.len()) as u64 });
        }
        // Its text was edited: where what is left of it went, quoting that (or, all of it gone,
        // an empty range keeping the quote: `comment.list` says `orphaned`).
        None => {
            let (start, end, quote) = follow(range, Some(quote.as_str()), &edits, now);
            parsed.range = Some(AnchorRange { start, end });
            parsed.quote = quote;
        }
    }
    serde_json::to_value(&parsed).unwrap_or_else(|_| anchor.clone())
}

/// The place in `text` a thread is shown at: its stored `range` while that holds the quote, else where
/// [`relocate`] finds it, so a change of the text moves the thread from there and not from a place it left.
fn shown(text: &str, range: AnchorRange, quote: &str, anchor: &CommentAnchor) -> AnchorRange {
    if range.end <= range.start || held(text, range, quote).is_some() {
        return range;
    }
    let ix = index(text);
    let place = relocate(text, &ix, anchor);
    place.map_or(range, |at| AnchorRange { start: ix.lines.scalar(text, at.start) as u64, end: ix.lines.scalar(text, at.end) as u64 })
}

/// What `range` (Unicode characters) of `text` holds, when that is what `quote` quotes, whole or its
/// beginning alone ([`relocate`]).
fn held(text: &str, range: AnchorRange, quote: &str) -> Option<String> {
    let (from, to) = (usize::try_from(range.start).unwrap_or(usize::MAX), usize::try_from(range.end).unwrap_or(usize::MAX));
    let held: String = text.chars().skip(from).take(to.saturating_sub(from)).collect();
    (!quote.is_empty() && held.starts_with(quote)).then_some(held)
}

/// Where a thread's text range `range` (Unicode characters of the text before `edits`; `quote`
/// the text it held) is after `edits` (sorted, separated, of that text), in `now`, the text after
/// them, with the quote it is stored with then (KitCommon CM-C4, H8 of the comments plan): text
/// typed inside it widens it, text typed at an edge stays outside, a part deleted narrows it, edits
/// before it move it, and its quote is the text it covers now. When all of its text is gone it
/// keeps the quote on an empty range where it was ([`relocate`] finds it gone), unless what the edits
/// that took it put there, one or several side by side, holds the quoted text again: then it is there.
fn follow(range: AnchorRange, quote: Option<&str>, edits: &[TextEdit], now: &str) -> (u64, u64, Option<String>) {
    let (start, end) = (usize::try_from(range.start).unwrap_or(usize::MAX), usize::try_from(range.end).unwrap_or(usize::MAX));
    let grows = |edit: &TextEdit| edit.insert.chars().count() as isize - (edit.to - edit.from) as isize;
    // Each edge, through the edits before it; an edge inside a replaced span takes the
    // replacement in.
    let mut shift = 0isize;
    let mut new_start = None;
    for edit in edits {
        if edit.to <= start {
            shift += grows(edit);
        } else {
            if edit.from <= start {
                new_start = Some(edit.from.saturating_add_signed(shift));
            }
            break;
        }
    }
    let new_start = new_start.unwrap_or(start.saturating_add_signed(shift));
    let mut shift = 0isize;
    let mut new_end = None;
    for edit in edits {
        if edit.to < end || (edit.to == end && edit.from < end) {
            shift += grows(edit);
        } else {
            if edit.from < end {
                new_end = Some(edit.from.saturating_add_signed(shift) + edit.insert.chars().count());
            }
            break;
        }
    }
    // An empty range, of a thread whose text is gone, stays one.
    let new_end = if end <= start { new_start } else { new_end.unwrap_or(end.saturating_add_signed(shift)).max(new_start) };
    let touched = edits.iter().any(|edit| (edit.from < end && edit.to > start) || (edit.from == edit.to && start < edit.from && edit.from < end));
    let (Some(quote), true) = (quote, touched) else { return (new_start as u64, new_end as u64, quote.map(str::to_owned)) };
    let covered: usize = edits.iter().map(|edit| edit.to.min(end).saturating_sub(edit.from.max(start))).sum();
    if covered >= end.saturating_sub(start) {
        // All of it gone. What the edits that took it put there may hold the quoted text again: they
        // lie side by side, so it is one piece of the text now.
        let mut shift = 0isize;
        let mut piece: Option<(usize, usize)> = None;
        for edit in edits {
            if edit.from < end && edit.to > start {
                let from = edit.from.saturating_add_signed(shift);
                piece = Some((piece.map_or(from, |(first, _)| first), from + edit.insert.chars().count()));
            }
            shift += grows(edit);
        }
        if let Some((from, to)) = piece {
            let put: String = now.chars().skip(from).take(to - from).collect();
            if let Some(at) = put.find(quote) {
                let from = from + put.get(..at).unwrap_or("").chars().count();
                return (from as u64, (from + quote.chars().count()) as u64, Some(quote.to_owned()));
            }
        }
        return (new_start as u64, new_start as u64, Some(quote.to_owned()));
    }
    let covers: String = now.chars().skip(new_start).take(new_end - new_start).collect();
    (new_start as u64, new_end as u64, Some(covers))
}

/// The threads of `kdm_state` whose quoted text is not in `text` (orphaned), with that text.
pub fn orphaned(text: &str, kdm_state: &KdmState) -> Vec<(String, String)> {
    let Ok(threads) = comment::threads(kdm_state) else { return Vec::new() };
    orphaned_of(text, threads.iter().map(|thread| (thread.id.as_str().to_owned(), thread.anchor.clone())))
}

/// The threads (id, stored anchor) whose quoted text is not in `text`, with that text.
pub fn orphaned_of(text: &str, threads: impl Iterator<Item = (String, Value)>) -> Vec<(String, String)> {
    let ix = index(text);
    threads
        .filter_map(|(id, anchor)| {
            let anchor: CommentAnchor = serde_json::from_value(anchor).ok()?;
            let quote = anchor.quote.clone().filter(|quote| !quote.is_empty() && anchor.range.is_some())?;
            relocate(text, &ix, &anchor).is_none().then_some((id, quote))
        })
        .collect()
}

/// The byte range of a comment `anchor` (KitCommon's anchor, CM-C3): its `range` in Unicode
/// characters of the note (holding its `quote` when one is given), else its `quote`'s first
/// occurrence; `None` (the whole note) without either. Its `ids`, when given, name the note.
pub(crate) fn anchor_range(text: &str, ix: &Index, anchor: &Value) -> Result<Option<std::ops::Range<usize>>> {
    let parsed: CommentAnchor =
        serde_json::from_value(anchor.clone()).map_err(|error| invalid(format!("anchor is not a comment anchor: {error}")))?;
    let root = root_id();
    if parsed.ids.iter().any(|id| id != root.as_str()) {
        return Err(invalid(format!("anchor names {:?}: a note's threads are on the note, \"{}\"", parsed.ids, root.as_str())));
    }
    if parsed.field.as_deref().is_some_and(|field| field != BODY) {
        return Err(invalid(format!("anchor's field must be \"{BODY}\"")));
    }
    if let Some(range) = parsed.range {
        let byte = |position: u64| {
            usize::try_from(position)
                .ok()
                .and_then(|position| ix.lines.byte_of_scalar(text, position))
                .ok_or_else(|| KitError::new(format!("out-of-range: {position} is past the end of the text")))
        };
        let (from, to) = (byte(range.start)?, byte(range.end)?);
        if from > to {
            return Err(invalid("the anchor's range starts after its end"));
        }
        if let Some(quote) = parsed.quote.as_deref().filter(|quote| !quote.is_empty())
            && text.get(from..to) != Some(quote)
        {
            return Err(KitError::new(format!("stale: the range holds {:?}, not the quote {quote:?}", text.get(from..to).unwrap_or(""))));
        }
        return Ok(Some(from..to));
    }
    if let Some(quote) = parsed.quote.as_deref().filter(|quote| !quote.is_empty()) {
        return text
            .find(quote)
            .map(|start| Some(start..start + quote.len()))
            .ok_or_else(|| KitError::new(format!("not-found: {quote:?} does not occur in the note")));
    }
    Ok(None)
}

/// `comment.add` and `comment.move` take a text range one way, as the stored anchor has it:
/// `anchor: {range: {start, end}}`. A top-level `start` or `end` is refused with that spelling (the
/// schema does not name them, so the generic refusal would not say where they go).
pub fn top_level_range(command: &str, params: &Value) -> Option<String> {
    if !matches!(command, "comment.add" | "comment.move") {
        return None;
    }
    let (name, value) = ["start", "end"].into_iter().find_map(|name| params.get(name).map(|value| (name, value)))?;
    Some(format!(
        "`{command}` has no parameter `{name}` (got {value}): a text range is `anchor: {{range: {{start, end}}}}`, in Unicode characters of the note"
    ))
}

/// The byte range a comment command's `anchor` names (`None`: the whole note).
fn comment_range(text: &str, ix: &Index, params: &Value) -> Result<Option<std::ops::Range<usize>>> {
    match params.get("anchor").filter(|anchor| !anchor.is_null()) {
        Some(anchor) => anchor_range(text, ix, anchor),
        None => Ok(None),
    }
}

/// The anchor a thread on `range` (bytes of `text`; the whole note without one) is stored with.
pub(crate) fn anchor_at(text: &str, ix: &Index, range: Option<std::ops::Range<usize>>) -> CommentAnchor {
    let mut anchor = CommentAnchor::object(&root_id());
    anchor.field = Some(BODY.to_owned());
    if let Some(range) = range {
        anchor.range = Some(AnchorRange { start: ix.lines.scalar(text, range.start) as u64, end: ix.lines.scalar(text, range.end) as u64 });
        anchor.quote = Some(sub(text, range).to_owned());
    }
    anchor
}

/// Applies byte `edits` of `text` as one change of the body; inserted line endings take the
/// note's. An edit that puts back the text it takes is no change: nothing is written for it, and a
/// comment on that text stays as it is. Answers whether the text changed.
fn apply(tx: &mut Tx<'_>, text: &str, ix: &Index, eol: Eol, edits: Vec<Edit>) -> Result<bool> {
    let mut edits = kition_note_edit::normalize(edits).map_err(err)?;
    for edit in &mut edits {
        edit.insert = normalize_inserted(&edit.insert, eol).into_owned();
    }
    edits.retain(|edit| text.get(edit.range.clone()) != Some(edit.insert.as_str()));
    // Counted from edit to edit, which are in order: from its line's start for each, thousands of
    // edits in one long line took a scan of it apiece.
    let mut last = edits.first().map_or((0, 0), |edit| (edit.range.start, ix.lines.scalar(text, edit.range.start)));
    let mut scalar_at = |at: usize| {
        last = (at, last.1 + text.get(last.0..at).map_or(0, |between| between.chars().count()));
        last.1
    };
    let scalar: Vec<TextEdit> = edits
        .iter()
        .map(|edit| {
            let (from, to) = (scalar_at(edit.range.start), scalar_at(edit.range.end));
            TextEdit::new(from, to, edit.insert.as_str())
        })
        .collect();
    apply_text_edits(tx, &scalar)?;
    carry_anchors(tx, text, &scalar)?;
    Ok(!scalar.is_empty())
}

/// Applies byte `edits` of the note's text as one change, as a command's are ([`apply`]): the
/// editor's Replace All, whose matches are the find bar's.
pub(crate) fn edit_body(model: &NoteModel, tx: &mut Tx<'_>, edits: Vec<Edit>) -> Result<bool> {
    let text = model.body();
    apply(tx, text, &index(text), model.style().eol, edits)
}

/// Moves the comment threads' anchors with a write's scalar `edits` (sorted, of the text `before`
/// them), in the same step, so a thread stays on its text ([`follow`]): without this an anchor kept
/// its old place and [`relocate`] took the occurrence of its quote nearest to it, which after a long
/// insertion above can be another one, and a word typed inside it lost it. A thread whose text an
/// edit changes quotes what it covers now; one whose text is all gone keeps its quote, orphaned.
fn carry_anchors(tx: &mut Tx<'_>, before: &str, edits: &[TextEdit]) -> Result<()> {
    if edits.is_empty() {
        return Ok(());
    }
    let mut now: Option<String> = None;
    for thread in tx.objects_of_type(comment::COMMENT_THREAD_TYPE) {
        let Ok(stored) = tx.get(&thread, "anchor") else { continue };
        let Ok(mut anchor) = serde_json::from_value::<CommentAnchor>(stored) else { continue };
        let Some(stored) = anchor.range else { continue };
        // From where the thread is shown: another person's change may have left the range off its text.
        // A thread already orphaned keeps its quote and is looked for by it.
        let range = anchor.quote.as_deref().map_or(stored, |quote| shown(before, stored, quote, &anchor));
        let held = anchor.quote.as_deref().and_then(|quote| held(before, range, quote));
        if held.is_some() && now.is_none() {
            now = Some(tx.text(&root_id(), BODY).map_err(|error| KitError::new(error.to_string()))?);
        }
        let (start, end, covers) = follow(range, held.as_deref(), edits, now.as_deref().unwrap_or(""));
        let moved = AnchorRange { start, end };
        let quote = if held.is_some() && covers != held { covers } else { anchor.quote.clone() };
        if moved == stored && quote == anchor.quote {
            continue;
        }
        anchor.range = Some(moved);
        anchor.quote = quote;
        tx.set(&thread, "anchor", serde_json::to_value(&anchor).map_err(|error| KitError::new(error.to_string()))?)?;
    }
    Ok(())
}

/// What a write that edits the body does, worked out from the text alone (no transaction): the
/// byte `edits` it makes, the byte ranges it reads to find its place (`reads`: a heading's line, a
/// table, a property's lines; the edits' own ranges are read too), the range a comment command
/// anchors (`anchor`), and the members of its answer. [`write`] applies it; the premise guard
/// (`crate::premise`) works it out on the text an agent observed and on the text now, so that
/// what a write rests on and what it does are one computation.
#[derive(Debug, Default)]
pub struct Plan {
    pub edits: Vec<Edit>,
    pub reads: Vec<std::ops::Range<usize>>,
    /// What each name the write gives stands for: a heading path's whole section, a block id's
    /// block, a property key's lines (the guard compares them when the name is found elsewhere).
    pub names: Vec<std::ops::Range<usize>>,
    pub anchor: Option<std::ops::Range<usize>>,
    pub result: Map<String, Value>,
}

/// The line `line` (from 1) of the note, without its ending.
fn line_range(text: &str, ix: &Index, line: usize) -> Option<std::ops::Range<usize>> {
    ix.lines.content(text, line.checked_sub(1)?)
}

/// The heading or line `at` names: its line's range.
fn heading_line(text: &str, ix: &Index, at: &HeadingRef) -> Result<std::ops::Range<usize>> {
    let found = kition_note_edit::find_heading(ix, at).map_err(err)?;
    Ok(ix.lines.content(text, ix.lines.line_of(found.range.start)).unwrap_or(found.range.clone()))
}

/// The section of the heading a path names (nothing for a heading named by line).
fn named_section(ix: &Index, at: &HeadingRef) -> Option<std::ops::Range<usize>> {
    match at {
        HeadingRef::Path(_) => kition_note_edit::find_heading(ix, at).ok().map(|heading| heading.section.clone()),
        HeadingRef::Line(_) => None,
    }
}

/// The table `number` names: its range.
/// The lines of the rows of the table `params` names that its parameters `rows` give (row 0 is the
/// header).
fn table_rows(ix: &Index, params: &Value, rows: &[&str]) -> Result<Vec<std::ops::Range<usize>>> {
    let Some(table) = ix.tables.get(need_table(params)?) else { return Ok(Vec::new()) };
    let mut lines = Vec::new();
    for name in rows {
        if let Some(row) = table.rows.get(need_number(params, name)?) {
            lines.push(row.line.clone());
        }
    }
    Ok(lines)
}

fn table_range(ix: &Index, params: &Value) -> Result<Vec<std::ops::Range<usize>>> {
    Ok(ix.tables.get(need_table(params)?).map(|table| table.range.clone()).into_iter().collect())
}

/// The plan of `text.insert`, `text.delete` and `text.replace`: the scalar range and the text.
fn text_edit<'a>(text: &str, id: &str, params: &'a Value) -> Result<(usize, usize, &'a str)> {
    let range = |params: &Value| -> Result<(usize, usize)> {
        let (start, end) = (scalar_position(text, need_number(params, "start")?)?, scalar_position(text, need_number(params, "end")?)?);
        if start > end {
            return Err(invalid(format!("start ({start}) is after end ({end})")));
        }
        Ok((start, end))
    };
    let (from, to, insert) = match id {
        "text.insert" => {
            let at = scalar_position(text, need_number(params, "at")?)?;
            (at, at, need_text(params, "text")?)
        }
        "text.delete" => {
            let (from, to) = range(params)?;
            (from, to, "")
        }
        _ => {
            let (from, to) = range(params)?;
            (from, to, need_text(params, "text")?)
        }
    };
    if let Some(expected) = text_of(params, "expected")? {
        let holds = text.get(byte_range(text, from, to)).unwrap_or_default();
        if holds != expected {
            return Err(KitError::new(format!("stale: the range holds {holds:?}, not {expected:?}")));
        }
    }
    Ok((from, to, insert))
}

/// The plan of write `id` on `text` (see [`Plan`]); `Ok(None)` for a command that does not edit or
/// anchor at the body (`note.write`, `file.setLineEndings` and the comment commands by thread).
pub fn plan(text: &str, ix: &Index, id: &str, params: &Value) -> Result<Option<Plan>> {
    let at = Positions { text, ix };
    let mut plan = Plan::default();
    plan.edits = match id {
        "text.insert" | "text.delete" | "text.replace" => {
            let (from, to, insert) = text_edit(text, id, params)?;
            vec![Edit::new(byte_range(text, from, to), insert)]
        }
        "comment.add" | "comment.move" => {
            let range = comment_range(text, ix, params)?;
            plan.anchor = range;
            Vec::new()
        }
        "text.findReplace" => {
            // Every match: one match is text.find, then text.replace of its range.
            let occurrence = search::Occurrence::All;
            // The front matter is the properties' (`property.set`); find and replace edits the body.
            let body = ix.frontmatter.as_ref().map_or(0, |found| found.range.end);
            let (edits, count) = search::replace(
                text,
                body,
                need_text(params, "find")?,
                need_text(params, "replace")?,
                occurrence,
                flag(params, "regex")?.unwrap_or(false),
                flag(params, "caseSensitive")?.unwrap_or(true),
            )
            .map_err(err)?;
            plan.result.insert("replaced".into(), json!(count));
            edits
        }
        "section.replace" => {
            let heading = need_heading(params)?;
            plan.reads.push(heading_line(text, ix, &heading)?);
            plan.names.extend(named_section(ix, &heading));
            section::replace(text, ix, &heading, need_text(params, "markdown")?, flag(params, "withHeading")?.unwrap_or(false)).map_err(err)?
        }
        "section.insert" if heading_ref(params, "heading", "line", false)?.is_none() => {
            // No section: the note's end, as a block of its own.
            if text_of(params, "position")?.is_some() {
                return Err(invalid("`position` is relative to a section: give its `id` too, or leave both out for the end of the note"));
            }
            block::append(text, ix, None, need_text(params, "markdown")?).map_err(err)?
        }
        "section.insert" => {
            let heading = need_heading(params)?;
            plan.reads.push(heading_line(text, ix, &heading)?);
            plan.names.extend(named_section(ix, &heading));
            section::insert(text, ix, &heading, position_param(params, true)?, need_text(params, "markdown")?).map_err(err)?
        }
        "section.delete" => {
            let heading = need_heading(params)?;
            plan.reads.push(heading_line(text, ix, &heading)?);
            plan.names.extend(named_section(ix, &heading));
            section::delete(ix, &heading).map_err(err)?
        }
        "section.move" => {
            let heading = need_heading(params)?;
            let to = heading_ref(params, "toHeading", "toLine", false)?
                .ok_or_else(|| invalid("`to` is the id of the section to move it next to or into ({\"to\": \"section:5\"})"))?;
            plan.reads.push(heading_line(text, ix, &heading)?);
            plan.reads.push(heading_line(text, ix, &to)?);
            plan.names.extend(named_section(ix, &heading));
            plan.names.extend(named_section(ix, &to));
            section::move_to(text, ix, &heading, &to, position_param(params, true)?).map_err(err)?
        }
        "heading.setLevel" => {
            let level = u8::try_from(need_number(params, "level")?).map_err(|_| invalid("level must be 1 to 6"))?;
            let atx = match text_of(params, "style")? {
                None => false,
                Some("atx") => true,
                Some(other) => return Err(invalid(format!("style must be \"atx\", not {other:?}"))),
            };
            let heading = need_heading(params)?;
            plan.reads.push(heading_line(text, ix, &heading)?);
            plan.names.extend(named_section(ix, &heading));
            section::set_level(text, ix, &heading, level, atx).map_err(err)?
        }
        "block.replace" => {
            let id = need_text(params, "blockId")?;
            plan.reads.push(block::find(ix, id, None).map_err(err)?.block.clone());
            plan.names = plan.reads.clone();
            block::replace(text, ix, id, need_text(params, "markdown")?).map_err(err)?
        }
        "block.append" => {
            let heading = heading_ref(params, "heading", "line", false)?;
            if let Some(heading) = &heading {
                plan.reads.push(heading_line(text, ix, heading)?);
                plan.names.extend(named_section(ix, heading));
            }
            block::append(text, ix, heading.as_ref(), need_text(params, "markdown")?).map_err(err)?
        }
        "block.setId" => {
            let id = need_text(params, "to")?;
            match (number(params, "line")?, text_of(params, "blockId")?) {
                (Some(line), None) => {
                    plan.reads.extend(line_range(text, ix, line));
                    block::set_id_on_line(text, ix, line, id).map_err(err)?
                }
                (None, Some(old)) => {
                    let occurrence = number(params, "occurrence")?;
                    // It rewrites the block's id, and the id names the block: what the block says
                    // besides is not what it rests on.
                    let found = block::find(ix, old, occurrence).map_err(err)?;
                    plan.reads.push(found.range.clone());
                    plan.names.push(found.block.clone());
                    block::set_id(text, ix, old, occurrence, id).map_err(err)?
                }
                _ => return Err(invalid("`blockId` is the block's id now; `to` its new one")),
            }
        }
        "task.set" => {
            let task = match (number(params, "line")?, text_of(params, "blockId")?) {
                (Some(line), None) => block::task_on_line(ix, line).map_err(err)?,
                (None, Some(id)) => {
                    let found = block::find(ix, id, None).map_err(err)?;
                    plan.reads.push(found.block.clone());
                    plan.names.push(found.block.clone());
                    block::task_of(ix, found).map_err(err)?
                }
                _ => return Err(invalid("`id` is the task's id as note_inspect lists it ({\"id\": \"task:2\"})")),
            };
            plan.reads.extend(ix.lines.content(text, ix.lines.line_of(task.marker.start)));
            let checked = flag(params, "checked")?.ok_or_else(|| invalid("`checked` is required: true checks the task, false unchecks it"))?;
            plan.result.insert("checked".into(), json!(checked));
            block::toggle(text, task, Some(checked))
        }
        "property.set" | "property.delete" | "property.rename" => {
            let key = need_text(params, "key")?;
            let occurrence = if id == "property.delete" { number(params, "occurrence")? } else { None };
            let entries: Vec<_> = ix.frontmatter.iter().flat_map(|fm| fm.entries.iter()).filter(|entry| entry.key == key).collect();
            match occurrence {
                Some(n) => plan.reads.extend(n.checked_sub(1).and_then(|index| entries.get(index)).map(|entry| entry.lines.clone())),
                None => plan.reads.extend(entries.iter().map(|entry| entry.lines.clone())),
            }
            plan.names = plan.reads.clone();
            match id {
                // Whether the note has it is asked of the note the write is made on, not before, and
                // after both parameters are read: a wrong one is refused, whatever the note holds.
                "property.set" => match (flag(params, "new")?, property_value(params)?) {
                    (Some(true), _) if !entries.is_empty() => Vec::new(),
                    (_, value) => props::set(text, ix, key, &value).map_err(err)?,
                },
                "property.delete" => props::delete(ix, key, occurrence).map_err(err)?,
                _ => props::rename(ix, key, need_text(params, "to")?).map_err(err)?,
            }
        }
        "table.add" => {
            let columns = need_number(params, "columns")?;
            let header = texts(params, "header")?.unwrap_or_default();
            // A section by its id (its heading's line, `headingLine`), or the editor's heading path.
            let section = match (number(params, "headingLine")?, texts(params, "heading")?) {
                (Some(line), _) => Some(HeadingRef::Line(line)),
                (None, Some(path)) => Some(HeadingRef::Path(path)),
                (None, None) => None,
            };
            if section.is_none() && number(params, "line")?.is_none() && text_of(params, "position")?.is_some() {
                return Err(invalid("`position` is relative to a section: give its `id` too, or leave both out for the end of the note"));
            }
            let place = match (number(params, "line")?, section) {
                (Some(_), Some(_)) => return Err(invalid("give line or heading, not both")),
                (Some(line), None) => {
                    let range = ix
                        .lines
                        .line(line.checked_sub(1).ok_or_else(|| invalid("line counts from 1"))?)
                        .ok_or_else(|| KitError::new(format!("out-of-range: the note has {} lines", ix.lines.count())))?;
                    plan.reads.push(range.clone());
                    table::block_place(ix, range.start, line).map_err(err)?;
                    range.start
                }
                (None, Some(path)) => {
                    plan.reads.push(heading_line(text, ix, &path)?);
                    plan.names.extend(named_section(ix, &path));
                    let heading = kition_note_edit::find_heading(ix, &path).map_err(err)?;
                    section::position_at(text, ix, heading, position_param(params, false)?)
                }
                (None, None) => text.len(),
            };
            plan.result.insert("table".into(), json!(ix.tables.iter().filter(|found| found.range.start < place).count()));
            // `rows` counts the header row, as table.read's `cells` do.
            let rows = number(params, "rows")?.unwrap_or(2);
            let body = rows.checked_sub(1).ok_or_else(|| invalid("`rows` counts the header row too: 1 is a table of its header alone"))?;
            table::create(place, text, columns, body, &header).map_err(err)?
        }
        "table.setCell" => {
            plan.reads = table_range(ix, params)?;
            table::set_cell(
                text,
                ix,
                need_table(params)?,
                need_number(params, "row")?,
                need_number(params, "column")?,
                need_text(params, "text")?,
                text_of(params, "expected")?,
            )
            .map_err(err)?
        }
        "table.insertRow" => {
            plan.reads = table_range(ix, params)?;
            table::insert_row(text, ix, need_table(params)?, need_number(params, "at")?, &texts(params, "cells")?.unwrap_or_default()).map_err(err)?
        }
        "table.insertColumn" => {
            plan.reads = table_range(ix, params)?;
            let align = align_param(params, false)?;
            table::insert_column(text, ix, need_table(params)?, need_number(params, "at")?, text_of(params, "header")?, align).map_err(err)?
        }
        "table.deleteRow" => {
            // The row it deletes: an edit of another row or of the header leaves it as it was.
            plan.reads = table_rows(ix, params, &["row"])?;
            table::delete_row(ix, need_table(params)?, need_number(params, "row")?).map_err(err)?
        }
        "table.deleteColumn" => {
            plan.reads = table_range(ix, params)?;
            table::delete_column(ix, need_table(params)?, need_number(params, "column")?).map_err(err)?
        }
        "table.moveRow" => {
            plan.reads = table_rows(ix, params, &["from", "to"])?;
            table::move_row(text, ix, need_table(params)?, need_number(params, "from")?, need_number(params, "to")?).map_err(err)?
        }
        "table.moveColumn" => {
            plan.reads = table_range(ix, params)?;
            table::move_column(text, ix, need_table(params)?, need_number(params, "from")?, need_number(params, "to")?).map_err(err)?
        }
        "table.align" => {
            // The column's cell of the delimiter row, which holds its alignment.
            plan.reads = ix
                .tables
                .get(need_table(params)?)
                .and_then(|table| table.delimiter.cells.get(need_number(params, "column").ok()?))
                .map(|cell| cell.segment.clone())
                .into_iter()
                .collect();
            table::align(text, ix, need_table(params)?, need_number(params, "column")?, align_param(params, true)?).map_err(err)?
        }
        "table.format" => {
            plan.reads = table_range(ix, params)?;
            table::format(text, ix, need_table(params)?).map_err(err)?
        }
        "link.insert" => {
            let position = at.byte(need_number(params, "at")?)?;
            let style = match text_of(params, "style")? {
                None | Some("wikilink") => links::LinkStyle::Wikilink,
                Some("markdown") => links::LinkStyle::Markdown,
                Some(other) => return Err(invalid(format!("style must be wikilink or markdown, not {other:?}"))),
            };
            let written = links::render(need_text(params, "destination")?, text_of(params, "text")?, style, flag(params, "embed")?.unwrap_or(false))
                .map_err(err)?;
            vec![Edit::insert(position, written)]
        }
        "link.update" => {
            let line = number(params, "line")?
                .ok_or_else(|| invalid("`id` is the link's id as note_inspect and link.list list it ({\"id\": \"link:4\"})"))?;
            let index = need_number(params, "index")?;
            plan.reads.push(links::find(ix, line, index).map_err(err)?.range.clone());
            links::update(text, ix, line, index, need_text(params, "destination")?, text_of(params, "text")?).map_err(err)?
        }
        "link.retarget" => {
            let (edits, count) = links::retarget(text, ix, need_text(params, "from")?, need_text(params, "to")?).map_err(err)?;
            plan.result.insert("links".into(), json!(count));
            edits
        }
        _ => return Ok(None),
    };
    Ok(Some(plan))
}

/// Writes one command into `tx`; answers its result. A comment command runs as `caller`, which
/// carries the session's comment role (`KitSession::comment_caller`, CM-C12).
pub fn write(model: &NoteModel, tx: &mut Tx<'_>, id: &str, params: &Value, origin: &Origin, caller: &kition_kit::comments::Caller) -> Result<Value> {
    let text = model.body();
    let eol = model.style().eol;
    if kition_kit::comments::WRITES.contains(&id) {
        // kition-sdk's comment commands, with the note's anchor (`crate::anchors`).
        let anchors = crate::anchors::NoteAnchors { person: origin.kind == kition_kit::kdm::OriginKind::Person };
        return kition_kit::comments::write(tx, id, params, caller, &anchors);
    }
    match id {
        "text.insert" | "text.delete" | "text.replace" => return text_command(model, tx, id, params),
        "note.write" => {
            let markdown = normalize_inserted(need_text(params, "markdown")?, eol).into_owned();
            let changed = write_body(tx, text, &markdown)?;
            if changed {
                carry_anchors(tx, text, &kition_note_kdm::file::merge::diff_strings(text, &markdown))?;
            }
            return Ok(json!({ "changed": changed }));
        }
        "file.setLineEndings" => {
            let target = match need_text(params, "eol")? {
                "lf" => Eol::Lf,
                "crlf" => Eol::Crlf,
                other => return Err(invalid(format!("eol must be \"lf\" or \"crlf\", not {other:?}"))),
            };
            let style = LineStyle { eol: target, bom: flag(params, "bom")?.unwrap_or(model.style().bom) };
            let mut edits = Vec::new();
            let mut chars = text.char_indices().peekable();
            let mut scalar = 0usize;
            while let Some((_, c)) = chars.next() {
                if c == '\r' {
                    // `\r\n` becomes `\n` (the register writes the ending); a lone CR is a line break.
                    let lone = chars.peek().is_none_or(|(_, next)| *next != '\n');
                    edits.push(TextEdit::new(scalar, scalar + 1, if lone { "\n" } else { "" }));
                }
                scalar += 1;
            }
            apply_text_edits(tx, &edits)?;
            carry_anchors(tx, text, &edits)?;
            set_style(tx, model.style(), style)?;
            return Ok(json!({ "changed": !edits.is_empty() || model.style() != style, "eol": style.eol.as_str(), "bom": style.bom }));
        }
        _ => {}
    }
    let ix = index(text);
    let Some(Plan { edits, mut result, .. }) = plan(text, &ix, id, params)? else {
        return Err(KitError::new(format!("the note has no command {id}")));
    };
    let changed = apply(tx, text, &ix, eol, edits)?;
    result.insert("changed".into(), json!(changed));
    Ok(Value::Object(result))
}

fn align_param(params: &Value, needed: bool) -> Result<Align> {
    match text_of(params, "align")? {
        Some(name) => Align::parse(name).ok_or_else(|| invalid(format!("align must be left, center, right or none, not {name:?}"))),
        None if needed => Err(invalid("align is required")),
        None => Ok(Align::None),
    }
}

/// `text.insert`, `text.delete`, `text.replace` at positions in Unicode scalar values.
fn text_command(model: &NoteModel, tx: &mut Tx<'_>, id: &str, params: &Value) -> Result<Value> {
    let text = model.body();
    let (from, to, insert) = text_edit(text, id, params)?;
    let insert = normalize_inserted(insert, model.style().eol);
    // The text put back where it was is no change: a comment on a part of it stays as it is ([`apply`]).
    if text.get(byte_range(text, from, to)) != Some(insert.as_ref()) {
        let edits = [TextEdit::new(from, to, insert.as_ref())];
        apply_text_edits(tx, &edits)?;
        carry_anchors(tx, text, &edits)?;
    }
    let length = text.chars().count() - to + from + insert.chars().count();
    Ok(json!({ "length": length }))
}

#[cfg(test)]
mod follow_tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::reanchor;
    use serde_json::json;

    /// A note changed in its file while it was closed (`continuity`): a thread whose text was
    /// edited there quotes what is left of it; one whose text is gone keeps its quote, orphaned.
    #[test]
    fn a_change_in_the_file_carries_the_threads_text() {
        let before = "Intro.\n\nAfter the review the launch moves to March.\n";
        let start = before.find("the launch").unwrap();
        let anchor =
            json!({ "ids": ["note"], "field": "body", "range": { "start": start, "end": start + 25 }, "quote": "the launch moves to March" });
        let now = before.replace("launch moves", "launch date moves");
        assert_eq!(
            reanchor(before, &now, &anchor),
            json!({ "ids": ["note"], "field": "body", "range": { "start": start, "end": start + 30 }, "quote": "the launch date moves to March" })
        );
        let now = before.replace("the launch moves to March", "");
        assert_eq!(
            reanchor(before, &now, &anchor),
            json!({ "ids": ["note"], "field": "body", "range": { "start": start, "end": start }, "quote": "the launch moves to March" })
        );
    }
}
