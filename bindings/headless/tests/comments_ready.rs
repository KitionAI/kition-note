//! The seven comment commands as an agent runs them, in every kit alike (KitCommon CM-C2a), through
//! kition-sdk's shared contract (`kition_headless::comments_ready`) against the backend
//! `kition-note` serves (case `note.comments/agent`).
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use kition_headless::comments_ready::{self, CommentPlace, CommentPlaces, Comments, Orphan, Selection};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use kition_kit::session::KitSessionDocument;
use kition_note_kit::NoteDocument;
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");
const BASIC: &str = include_str!("../../../conformance/basic.md");

fn kit() -> Headless<NoteDocument> {
    let info = KitInfo::from_manifest(MANIFEST, &[], kition_note_kit::EDITOR_STATE).unwrap();
    Headless::<NoteDocument>::with_kdm_state_port(info).with_file_identity(FileIdentity::NotEmbedded).with_document_data()
}

/// A place on `quote`: the words as an agent names them, the range as the person's editor sends it,
/// and the whole anchor `comment.list` answers. A range alone is a position in the text: it is still
/// in the note when what it held is gone, so only the words can say that a place is no more.
fn on(quote: &str) -> (CommentPlace, Value) {
    let at = BASIC.find(quote).unwrap();
    let start = BASIC.get(..at).unwrap().chars().count();
    let range = json!({ "start": start, "end": start + quote.chars().count() });
    let listed = json!({ "ids": ["note"], "field": "body", "range": range, "quote": quote });
    (CommentPlace { listed, editor: Some(json!({ "range": range })), ..CommentPlace::new(json!({ "quote": quote })) }, range)
}

fn places() -> CommentPlaces {
    let (anchor, range) = on("Collect feedback");
    let gone = json!({ "start": range["start"], "end": range["end"], "text": "" });
    CommentPlaces { anchor, elsewhere: on("Book the review meeting").0, orphan: Orphan::After(vec![("text.replace".to_owned(), gone)]) }
}

/// The person's selection is in bytes of the text.
fn select(doc: &mut NoteDocument, anchor: &Value) -> Result<(), String> {
    let at = |name: &str| {
        let scalar = anchor["range"][name].as_u64().and_then(|at| usize::try_from(at).ok()).ok_or_else(|| format!("no range: {anchor}"))?;
        Ok::<_, String>(BASIC.char_indices().nth(scalar).map_or(BASIC.len(), |(at, _)| at))
    };
    let (anchor, focus) = (at("start")?, at("end")?);
    doc.execute("select.set", json!({ "anchor": anchor, "focus": focus })).map(|_| ())
}

#[test]
fn an_agents_comments_are_as_in_every_kit() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    kition_note_kit::fonts_from_package();
    kition_headless::give_resources::<NoteDocument>(repo).unwrap();
    kition_note_kit::serve_agents();
    let comments = Comments {
        file: "basic.md",
        places: |_| Ok(places()),
        select: Selection::By(select),
        role: |doc: &mut NoteDocument, role| doc.session_mut().set_comment_role(role),
        undoes: true,
    };
    if let Err(failures) = comments_ready::check(MANIFEST, repo, kit, comments) {
        panic!("{failures:#?}");
    }
}
