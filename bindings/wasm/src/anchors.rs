//! Where a note's comment thread is anchored: the note's own part of kition-sdk's comment
//! commands (`kition_kit::comments`, which take, answer and refuse the rest the same way in every
//! kit). A thread is on a range of the note's text, `{range: {start, end}}` in Unicode characters
//! as `text.find` answers them, or on the whole note, `{ids: ["note"]}`. What `comment.list` reads
//! back (the range with the text it quotes, the note's id and its `body` field) is taken as it is.

use kition_kit::comments::{Anchors, quote};
use kition_kit::kdm::Tx;
use kition_kit::kdm::comment::CommentAnchor;
use kition_kit::session::{KitError, Result};
use kition_note_kdm::{BODY, root_id};
use kition_note_markdown::index;
use serde_json::{Value, json};

/// The anchor of a thread in a note. `person`: the editor's person, whose New Comment without an
/// anchor is on their selection or the word at the caret (the editor names that range before it
/// comes here, `NoteDocument::with_comment_place`), else on the whole note; an agent names the place.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoteAnchors {
    pub person: bool,
}

/// The one way to write each anchor, as a refusal says it.
pub const FORMS: &str = "`anchor: {range: {start, end}}` (Unicode characters of the note, as text.find answers them) for text, or `anchor: {ids: [\"note\"]}` for the whole note";

fn invalid(message: impl Into<String>) -> KitError {
    KitError::new(format!("invalid-params: {}", message.into()))
}

impl Anchors for NoteAnchors {
    fn schema(&self) -> Value {
        quote::with_quote(json!({
            "type": "object",
            "x-khp-type": "kdm.CommentAnchor",
            "description": "Where the thread is: `{range: {start, end}}` for a range of the note's text (Unicode characters from 0, as text.find answers them), or `{ids: [\"note\"]}` for the whole note. comment.list reads it back with the text it quotes (`quote`) and the note's field (`field: \"body\"`); written back so, it is taken as it is.",
            "additionalProperties": false,
            "properties": {
                "range": {
                    "type": "object",
                    "additionalProperties": false,
                    "description": "The text it is on: `start` and `end` in Unicode characters of the note.",
                    "properties": { "start": { "type": "integer", "required": true }, "end": { "type": "integer", "required": true } }
                },
                "ids": { "type": "array", "items": { "type": "string", "enum": ["note"] }, "description": "[\"note\"]: the note." },
                "field": { "type": "string", "enum": [BODY], "description": "\"body\": the note's text, as comment.list reads it." },
                "quote": { "type": "string", "description": "The text the range holds, as comment.list reads it; refused when the range holds other text. Experimental: given without `range`, it names the place itself, the one place in the note's text that holds it exactly; `prefix`, `suffix` or `occurrence` pick one when it occurs more than once." },
                "label": { "type": "string", "description": "A short name of the place, kept with the thread and read back by comment.list." }
            }
        }))
    }

    fn notation(&self) -> String {
        format!(
            "{{ range?: {{ start: number, end: number }}, ids?: [\"note\"], field?: \"body\", quote?: string, {}, label?: string }}",
            quote::NOTATION
        )
    }

    /// The note's text is one run, its body: an anchor named by the text it quotes is found there
    /// by kition-sdk's rules (an ambiguous quote is refused with its places, never guessed).
    fn segments(&self, tx: &Tx<'_>) -> Result<Option<Vec<quote::Segment>>> {
        let text = tx.text(&root_id(), BODY).map_err(|error| KitError::new(error.to_string()))?;
        Ok(Some(vec![quote::Segment { id: root_id().as_str().to_owned(), field: BODY.to_owned(), page: None, text }]))
    }

    fn check(&self, tx: &Tx<'_>, value: &Value) -> Result<CommentAnchor> {
        if value.is_null() {
            if self.person {
                return Ok(crate::run::anchor_at("", &index(""), None));
            }
            return Err(invalid(format!("`anchor` is missing: {FORMS}")));
        }
        let Some(members) = value.as_object() else {
            return Err(invalid(format!("`anchor` is {value}: {FORMS}")));
        };
        if let Some(other) = members.keys().find(|key| !matches!(key.as_str(), "range" | "ids" | "field" | "quote" | "label")) {
            return Err(invalid(format!("`anchor` has `{other}`, which a note's anchor does not take: {FORMS}")));
        }
        if let Some(range) = members.get("range").and_then(Value::as_object)
            && let Some(other) = range.keys().find(|key| !matches!(key.as_str(), "start" | "end"))
        {
            return Err(invalid(format!("`anchor.range` has `{other}`, which a note's range does not take: {FORMS}")));
        }
        if !members.contains_key("range") && !members.contains_key("ids") && !members.contains_key("quote") {
            return Err(invalid(format!("`anchor` names no place: {FORMS}")));
        }
        let text = tx.text(&root_id(), BODY).map_err(|error| KitError::new(error.to_string()))?;
        let ix = index(&text);
        let range = crate::run::anchor_range(&text, &ix, value)?;
        let mut anchor = crate::run::anchor_at(&text, &ix, range);
        // A short name of the place, as the person's editor names it (a thread on the whole note).
        anchor.label = members.get("label").and_then(Value::as_str).filter(|label| !label.trim().is_empty()).map(str::to_owned);
        Ok(anchor)
    }
}
