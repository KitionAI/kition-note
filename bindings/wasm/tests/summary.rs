//! The one line a host and an agent are told a note by (`summary` of `note_inspect`, and what a
//! note changed from and to outside the calls) says what is in the note, not the size of the page it
//! is drawn on (regressions/issue-summary-of-the-note).
#![allow(clippy::unwrap_used)]

use kition_note_kit::{KitDocument, NoteDocument};

fn summary(text: &str) -> String {
    NoteDocument::open("plan.md", text.as_bytes()).unwrap().summary()
}

#[test]
fn a_note_is_summed_up_by_its_heading_words_and_characters() {
    assert_eq!(summary("# Plan\n\nBook the room.\n"), "“Plan”, 4 words, 23 characters");
    assert_eq!(summary("Book the room.\n"), "3 words, 15 characters", "no heading, no title");
    assert_eq!(summary("Wörter\n"), "1 word, 7 characters", "characters, not bytes");
    assert_eq!(summary(""), "empty");
    let long = format!("# {}\n", "very ".repeat(60));
    assert!(summary(&long).chars().count() < 120, "a long heading is cut: {}", summary(&long));
}

/// The numbers are those of the details beside it.
#[test]
fn the_summary_counts_what_inspect_counts() {
    let mut doc = NoteDocument::open("plan.md", "# Plan\n\nFirst point.\n\n- [ ] Draft the post\n".as_bytes()).unwrap();
    let count = |doc: &NoteDocument| {
        let seen = doc.inspect().unwrap();
        format!("“Plan”, {} words, {} characters", seen["words"], seen["characters"])
    };
    assert_eq!(doc.summary(), count(&doc));
    doc.execute("block.append", serde_json::json!({ "markdown": "One more line." })).unwrap();
    assert_eq!(doc.summary(), count(&doc), "and follows an edit");
}
