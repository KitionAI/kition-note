//! `note_check` as an agent reads it: each diagnostic's `fix` is a step `note_run` takes (KHP A21).
//! The check names a place as the person's editor does (a line, a table's number, an occurrence);
//! an agent names an object by its id and text by position, so its fix does too.

use std::sync::atomic::{AtomicBool, Ordering};

use kition_kit::diagnostics::{Diagnostic, Fix};
use kition_note_markdown::{Index, sub};
use serde_json::{Value, json};

use crate::NoteDocument;
use crate::projection::{Kind, Snapshot};

static SERVES_AGENTS: AtomicBool = AtomicBool::new(false);

/// Says that this process serves the note to agents (the headless kit): its check answers as an
/// agent reads it.
pub fn serve_agents() {
    SERVES_AGENTS.store(true, Ordering::SeqCst);
}

pub(crate) fn serves_agents() -> bool {
    SERVES_AGENTS.load(Ordering::SeqCst)
}

impl NoteDocument {
    /// The check's diagnostics with their fixes as steps an agent runs.
    pub(crate) fn check_for_agent(&self) -> Vec<Diagnostic> {
        let text = self.text();
        let index = kition_note_markdown::index(text);
        let ids = self.ids();
        self.found()
            .into_iter()
            .map(|mut diagnostic| {
                diagnostic.fix = diagnostic.fix.take().and_then(|fix| agent_fix(fix, text, &index, ids.now()));
                diagnostic
            })
            .collect()
    }
}

/// `fix` as the step an agent runs, `None` when the note no longer holds what it names.
fn agent_fix(fix: Fix, text: &str, index: &Index, ids: &Snapshot) -> Option<Fix> {
    let params = fix.params.clone().unwrap_or_default();
    let number = |key: &str| params.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
    let named = |key: &str| params.get(key).and_then(Value::as_str);
    let characters = |at: usize| sub(text, 0..at).chars().count();
    let id = |kind: Kind, start: usize| ids.id_at(kind, start).map(|id| id.to_string());
    let replace = |start: usize, end: usize, with: &str| json!({ "start": characters(start), "end": characters(end), "text": with });
    let (command, params) = match fix.command.as_str() {
        "text.insert" => ("text.replace", json!({ "start": number("at")?, "end": number("at")?, "text": named("text")? })),
        "property.delete" => {
            let entries = &index.frontmatter.as_ref()?.entries;
            let entry = entries.iter().filter(|entry| Some(entry.key.as_str()) == named("key")).nth(number("occurrence")?.checked_sub(1)?)?;
            ("text.replace", replace(entry.lines.start, entry.lines.end, ""))
        }
        "block.setId" => {
            let same = index.block_ids.iter().filter(|block| Some(block.id.as_str()) == named("blockId"));
            let block = same.into_iter().nth(number("occurrence")?.checked_sub(1)?)?;
            ("text.replace", replace(block.range.start, block.range.end, &format!("^{}", named("id")?)))
        }
        "table.format" => ("table.format", json!({ "id": id(Kind::Table, index.tables.get(number("table")?)?.range.start)? })),
        "heading.setLevel" => {
            let section = ids.id_on_line(Kind::Section, number("line")?)?.to_string();
            ("heading.setLevel", json!({ "id": section, "level": number("level")? }))
        }
        "link.update" => {
            let line = index.lines.line(number("line")?.checked_sub(1)?)?;
            let link = index.links.iter().filter(|link| line.start <= link.range.start && link.range.start < line.end).nth(number("index")?)?;
            ("link.update", json!({ "id": id(Kind::Link, link.range.start)?, "destination": named("destination")? }))
        }
        _ => return Some(fix),
    };
    Some(Fix { command: command.to_owned(), params: Some(params) })
}
