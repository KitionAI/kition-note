//! The editor's side of the actions every kit shares (KitCommon 1.0): find and replace in the
//! note's body for the editor frame's find bar (`edit.find`, `edit.replace`, CM-S7), going to a
//! comment thread's text (`comment.goto`, `comment.next`, `comment.previous`), and whether the
//! comments panel shows (`view.comments`). Each acts on the editor's selection; matches are byte
//! ranges of the note's text here and Unicode characters in the answers.

use serde_json::{Value, json};

use super::{Join, front_matter_end, scalar};
use crate::NoteDocument;

/// What a find looks for: the text and how it matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Query {
    text: String,
    match_case: bool,
    whole_word: bool,
}

/// The last find: its query and the match it selected. The same query again goes on from that
/// match while it is still the selection; a new query, or a selection moved since, searches from
/// the selection's start.
#[derive(Clone, Debug, Default)]
pub(crate) struct FindState {
    query: Option<Query>,
    shown: Option<(usize, usize)>,
}

/// A boolean parameter, `false` when absent.
fn flag(command: &str, params: &Value, name: &str) -> Result<bool, String> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(other) => Err(format!("invalid-params: {command}'s {name} must be true or false, not {other}")),
    }
}

impl Query {
    /// The query of an `edit.find` or `edit.replace` call.
    fn of(command: &str, params: &Value) -> Result<Self, String> {
        let text = params.get("text").and_then(Value::as_str).ok_or_else(|| format!("invalid-params: {command}'s text is required"))?;
        if text.is_empty() {
            return Err(format!("invalid-params: {command}'s text is empty"));
        }
        Ok(Self { text: text.to_owned(), match_case: flag(command, params, "matchCase")?, whole_word: flag(command, params, "wholeWord")? })
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn same_char(a: char, b: char, match_case: bool) -> bool {
    a == b || (!match_case && a.to_lowercase().eq(b.to_lowercase()))
}

/// The matches of `query` in `text` from byte `start` on, in order and not overlapping.
pub(crate) fn matches(text: &str, start: usize, query: &Query) -> Vec<(usize, usize)> {
    let needle: Vec<char> = query.text.chars().collect();
    let mut found = Vec::new();
    let mut next = start;
    let Some(body) = text.get(start..) else { return found };
    for (offset, _) in body.char_indices() {
        let at = start + offset;
        if at < next {
            continue;
        }
        let Some(tail) = text.get(at..) else { continue };
        let mut rest = tail.char_indices();
        let mut end = at;
        let mut whole = true;
        for wanted in &needle {
            match rest.next() {
                Some((step, c)) if same_char(c, *wanted, query.match_case) => end = at + step + c.len_utf8(),
                _ => {
                    whole = false;
                    break;
                }
            }
        }
        if !whole {
            continue;
        }
        if query.whole_word
            && ((text.get(..at).and_then(|before| before.chars().next_back()).is_some_and(is_word) && needle.first().copied().is_some_and(is_word))
                || (text.get(end..).and_then(|after| after.chars().next()).is_some_and(is_word) && needle.last().copied().is_some_and(is_word)))
        {
            continue;
        }
        found.push((at, end));
        next = end;
    }
    found
}

/// `answer` with how many matches were replaced.
fn replaced(mut answer: Value, count: usize) -> Value {
    if let Some(object) = answer.as_object_mut() {
        object.insert("replaced".into(), json!(count));
    }
    answer
}

/// The match a find shows: after `from` when it goes on (`again`), at or after `from` for a new
/// query, before it going backward; past an end it wraps around.
fn choose(found: &[(usize, usize)], from: usize, again: bool, backward: bool) -> Option<usize> {
    if found.is_empty() {
        return None;
    }
    if backward {
        return found.iter().rposition(|(start, _)| *start < from).or(Some(found.len() - 1));
    }
    found.iter().position(|(start, _)| if again { *start > from } else { *start >= from }).or(Some(0))
}

impl NoteDocument {
    /// Selects `from..to` (bytes), as a search hit is shown.
    fn select_found(&mut self, from: usize, to: usize) {
        self.stop_typing();
        self.editor.anchor = from;
        self.editor.focus = to;
        self.editor.goal = None;
        self.editor.row_end = false;
        self.editor.engaged = true;
        self.unfold_at_caret();
    }

    /// `{ count, current }` (current from 1, 0 for none) and the shown match's `from` and `to`.
    fn found_answer(&self, found: &[(usize, usize)], shown: Option<usize>) -> Value {
        let text = self.editor_text();
        let mut answer = json!({ "count": found.len(), "current": shown.map_or(0, |index| index + 1) });
        if let (Some((from, to)), Some(object)) = (shown.and_then(|index| found.get(index)), answer.as_object_mut()) {
            object.insert("from".into(), json!(scalar(&text, *from)));
            object.insert("to".into(), json!(scalar(&text, *to)));
        }
        answer
    }

    /// Shows a match of `query` (the one after or before the match shown, with the same query) and
    /// answers it; with none, the selection stays.
    fn show_match(&mut self, query: Query, backward: bool) -> Value {
        let text = self.editor_text();
        let found = matches(&text, front_matter_end(&text), &query);
        let selection = self.editor.ordered();
        let again = self.editor.find.query.as_ref() == Some(&query) && self.editor.find.shown == Some(selection);
        let shown = choose(&found, selection.0, again, backward);
        if let Some(&(from, to)) = shown.and_then(|index| found.get(index)) {
            self.select_found(from, to);
            self.editor.find.shown = Some((from, to));
        } else {
            self.editor.find.shown = None;
        }
        self.editor.find.query = Some(query);
        self.found_answer(&found, shown)
    }

    /// `edit.find`.
    pub(crate) fn find_text(&mut self, params: &Value) -> Result<Value, String> {
        let query = Query::of("edit.find", params)?;
        let backward = flag("edit.find", params, "backward")?;
        Ok(self.show_match(query, backward))
    }

    /// `edit.replace`: the match the selection holds becomes `replacement` and the next one is
    /// selected, or every match with `all`; each an undo step of its own. Without a match
    /// selected it shows the next and replaces nothing.
    pub(crate) fn replace_text(&mut self, params: &Value) -> Result<Value, String> {
        let query = Query::of("edit.replace", params)?;
        let replacement =
            params.get("replacement").and_then(Value::as_str).ok_or("invalid-params: edit.replace's replacement is required")?.to_owned();
        let all = flag("edit.replace", params, "all")?;
        let text = self.editor_text();
        let found = matches(&text, front_matter_end(&text), &query);
        if all {
            if !found.is_empty() {
                self.stop_typing();
                self.editor.join = Join::Fresh;
                self.grouped(|doc| found.iter().rev().try_for_each(|&(from, to)| doc.replace(from, to, &replacement, false)))?;
                self.stop_typing();
            }
            let now = self.editor_text();
            let left = matches(&now, front_matter_end(&now), &query);
            self.editor.find = FindState::default();
            return Ok(replaced(self.found_answer(&left, None), found.len()));
        }
        let selection = self.editor.ordered();
        if selection.0 == selection.1 || !found.contains(&selection) {
            return Ok(replaced(self.show_match(query, false), 0));
        }
        self.stop_typing();
        self.editor.join = Join::Fresh;
        self.replace(selection.0, selection.1, &replacement, false)?;
        self.stop_typing();
        let after = self.editor.focus;
        let now = self.editor_text();
        let left = matches(&now, front_matter_end(&now), &query);
        let shown = choose(&left, after, false, false);
        if let Some(&(from, to)) = shown.and_then(|index| left.get(index)) {
            self.select_found(from, to);
            self.editor.find.shown = Some((from, to));
        } else {
            self.editor.find.shown = None;
        }
        self.editor.find.query = Some(query);
        Ok(replaced(self.found_answer(&left, shown), 1))
    }

    /// The open comment threads (all with `resolved`), each with where its text is now (bytes;
    /// the note's start for a thread on the whole note), in document order.
    fn thread_places(&self, resolved: bool) -> Vec<(String, usize, usize)> {
        let text = self.editor_text();
        let ix = kition_note_markdown::index(&text);
        let threads = kition_kit::kdm::comment::threads(self.session.replica()).unwrap_or_default();
        let mut places: Vec<(String, usize, usize)> = threads
            .iter()
            .filter(|thread| resolved || !thread.resolved)
            .filter_map(|thread| {
                let range = match thread.anchor() {
                    Some(anchor) if anchor.range.is_some() => crate::run::relocate(&text, &ix, &anchor)?,
                    _ => 0..0,
                };
                Some((thread.id.as_str().to_owned(), range.start, range.end))
            })
            .collect();
        places.sort_by_key(|(_, start, end)| (*start, *end));
        places
    }

    /// `comment.goto`, `comment.next` and `comment.previous`: selects a thread's text and answers
    /// its id.
    pub(crate) fn go_to_thread(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        let id = params.get("id").and_then(Value::as_str).map(str::to_owned);
        if command == "comment.goto" {
            let id = id.ok_or("invalid-params: comment.goto's id is required")?;
            let (_, from, to) = self
                .thread_places(true)
                .into_iter()
                .find(|(thread, _, _)| *thread == id)
                .ok_or_else(|| format!("not-found: no comment thread {id} whose text is in the note"))?;
            self.select_found(from, to);
            return Ok(json!({ "thread": id }));
        }
        let places = self.thread_places(false);
        let from = match &id {
            Some(id) => places
                .iter()
                .find(|(thread, _, _)| thread == id)
                .map(|(_, start, _)| *start)
                .ok_or_else(|| format!("not-found: no open comment thread {id}"))?,
            None => self.editor.ordered().0,
        };
        let forward = command == "comment.next";
        let chosen = if forward {
            places.iter().find(|(_, start, _)| *start > from).or_else(|| places.first())
        } else {
            places.iter().rev().find(|(_, start, _)| *start < from).or_else(|| places.last())
        };
        let Some((thread, start, end)) = chosen.cloned() else { return Ok(json!({ "thread": null })) };
        self.select_found(start, end);
        Ok(json!({ "thread": thread }))
    }

    /// `view.comments`: whether the comments panel shows (toggled without `value`).
    pub(crate) fn comments_panel(&mut self, params: &Value) -> Result<Value, String> {
        let shown = match params.get("value") {
            None | Some(Value::Null) => !self.editor.comments_shown,
            Some(Value::Bool(value)) => *value,
            Some(other) => return Err(format!("invalid-params: view.comments's value must be true or false, not {other}")),
        };
        self.editor.comments_shown = shown;
        Ok(json!({ "value": shown }))
    }
}
