//! Regressions of the note's write commands: each test is the probe of one case under
//! `cases/regressions/`, and names it.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use kition_note_kit::NoteDocument;
use serde_json::{Value, json};

fn open(text: &str) -> NoteDocument {
    NoteDocument::open("note.md", text.as_bytes()).unwrap()
}

fn run(doc: &mut NoteDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// `cases/regressions/issue-setext-heading-to-atx`: an underlined heading whose text spans lines
/// keeps all of it when it becomes an ATX heading. The lines are joined with one space each, the
/// way Markdown reads the line breaks inside a heading, so the heading's text is unchanged.
#[test]
fn setext_heading_to_atx_keeps_every_line() {
    let text = "# Plan\n\nTitle part\ncontinued here\n---\n\nBody.\n";
    let mut doc = open(text);
    let before = run(&mut doc, "outline.read", json!({}));
    assert_eq!(before["headings"][1]["path"], json!(["Plan", "Title part continued here"]));
    run(&mut doc, "heading.setLevel", json!({ "line": 3, "level": 3, "style": "atx" }));
    assert_eq!(doc.text(), "# Plan\n\n### Title part continued here\n\nBody.\n");
    let after = run(&mut doc, "outline.read", json!({}));
    assert_eq!(after["headings"][1]["path"], before["headings"][1]["path"], "the heading's text is the same");

    // Indented lines and Windows line endings: the first line's indentation stays.
    let text = "Intro\n\n  One\r\n Two\r\n=====\r\n\r\nBody.\r\n";
    let mut doc = open(text);
    run(&mut doc, "heading.setLevel", json!({ "line": 3, "level": 4, "style": "atx" }));
    assert_eq!(doc.text(), "Intro\n\n  #### One Two\r\n\r\nBody.\r\n");
}

/// `cases/regressions/issue-block-replace-ids`: a block id the replacement sets is checked like
/// every other id write (`block.setId`): one another block carries is refused. And a tight list
/// item named by its id keeps its list marker and checkbox when only its text is given.
#[test]
fn block_replace_checks_new_ids_and_keeps_the_list_marker() {
    let text =
        "# Plan\n\nIntro text. ^intro\n\n- [ ] Draft ^draft\n- [x] Book the room ^book\n- Plain item ^plain\n  - Nested ^nested\n\n1. First ^first\n";
    let mut doc = open(text);
    let error = doc.execute("block.replace", json!({ "blockId": "intro", "markdown": "New intro ^book" })).unwrap_err();
    assert!(error.starts_with("refused:"), "{error}");
    assert_eq!(doc.text(), text, "nothing is written");
    run(&mut doc, "block.replace", json!({ "blockId": "intro", "markdown": "Same id again. ^intro" }));
    assert!(doc.text().contains("\nSame id again. ^intro\n"), "{}", doc.text());
    run(&mut doc, "block.replace", json!({ "blockId": "intro", "markdown": "A new id. ^lead" }));
    assert!(doc.text().contains("\nA new id. ^lead\n"), "{}", doc.text());

    let mut doc = open(text);
    run(&mut doc, "block.replace", json!({ "blockId": "book", "markdown": "Booked" }));
    assert!(doc.text().contains("\n- [x] Booked ^book\n"), "the marker and the checkbox stay:\n{}", doc.text());
    run(&mut doc, "block.replace", json!({ "blockId": "plain", "markdown": "Changed\n\nSecond paragraph" }));
    assert!(doc.text().contains("\n- Changed\n\n  Second paragraph ^plain\n  - Nested ^nested\n"), "{}", doc.text());
    run(&mut doc, "block.replace", json!({ "blockId": "nested", "markdown": "Inner" }));
    assert!(doc.text().contains("\n  - Inner ^nested\n"), "{}", doc.text());
    run(&mut doc, "block.replace", json!({ "blockId": "first", "markdown": "One" }));
    assert!(doc.text().ends_with("\n1. One ^first\n"), "{}", doc.text());
    // A replacement that starts with its own marker is written as given.
    let mut doc = open(text);
    run(&mut doc, "block.replace", json!({ "blockId": "draft", "markdown": "- [x] Drafted" }));
    assert!(doc.text().contains("\n- [x] Drafted ^draft\n"), "{}", doc.text());
}

/// `cases/regressions/issue-block-set-id-line`: `block.setId` by line marks a Markdown block, so a
/// line of the front matter, of a code block or of a table is refused as an invalid target; giving
/// a line the id it already has changes nothing and is not refused.
#[test]
fn block_set_id_by_line_takes_only_block_lines() {
    let text = "---\ntitle: Plan\n---\n# Plan\n\nIntro text. ^intro\n\n```rust\nfn main() {}\n```\n\n| A | B |\n| - | - |\n| 1 | 2 |\n";
    for line in [1, 2, 3, 8, 9, 10, 12, 13, 14] {
        let mut doc = open(text);
        let error = doc.execute("block.setId", json!({ "line": line, "to": "t" })).unwrap_err();
        assert!(error.starts_with("invalid-params:"), "line {line}: {error}");
        assert_eq!(doc.text(), text, "line {line}");
    }
    let mut doc = open(text);
    let answer = run(&mut doc, "block.setId", json!({ "line": 6, "to": "intro" }));
    assert_eq!(doc.text(), text, "{answer}");
    run(&mut doc, "block.setId", json!({ "line": 6, "to": "lead" }));
    assert!(doc.text().contains("Intro text. ^lead\n"), "{}", doc.text());
    // Another block's id is still refused.
    let error = doc.execute("block.setId", json!({ "line": 4, "to": "lead" })).unwrap_err();
    assert!(error.starts_with("refused:"), "{error}");
}

/// `cases/regressions/issue-task-toggle-block-id`: `task.set` by block id (the editor's form; an
/// agent names a task by its id) sets the task the id marks, wherever on the task the id stands:
/// on a continuation line, or on its own line after a one-task list.
#[test]
fn task_toggle_by_block_id_finds_the_task_the_id_marks() {
    let text = "# Tasks\n\n- [ ] Draft the post\n  with a second line ^draft\n- [ ] Other\n\nText.\n\n- [ ] Alone\n\n^alone\n";
    let mut doc = open(text);
    let answer = run(&mut doc, "task.set", json!({ "blockId": "draft", "checked": true }));
    assert_eq!(answer["checked"], true);
    assert!(doc.text().contains("- [x] Draft the post\n"), "{}", doc.text());
    assert!(doc.text().contains("- [ ] Other\n"), "{}", doc.text());
    run(&mut doc, "task.set", json!({ "blockId": "alone", "checked": true }));
    assert!(doc.text().contains("- [x] Alone\n"), "{}", doc.text());
}

/// `cases/regressions/issue-table-create-line`: `table.add` by line inserts before a line that
/// starts a block; a line inside a code block, the front matter or a table is refused instead of
/// writing the table into the code, the properties or the other table.
#[test]
fn table_create_by_line_refuses_lines_inside_other_blocks() {
    let text = "---\ntitle: Plan\n---\n# Plan\n\n```rust\nfn main() {}\n```\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\nEnd.\n";
    for line in [1, 2, 3, 7, 8, 11, 12] {
        let mut doc = open(text);
        let error = doc.execute("table.add", json!({ "line": line, "columns": 2 })).unwrap_err();
        assert!(error.starts_with("invalid-params:"), "line {line}: {error}");
        assert_eq!(doc.text(), text, "line {line}");
    }
    // Before the fence, before the other table and before a paragraph it lands as before.
    for (line, before) in [(6, "```rust"), (10, "| A | B |"), (14, "End.")] {
        let mut doc = open(text);
        run(&mut doc, "table.add", json!({ "line": line, "columns": 2, "header": ["X", "Y"] }));
        let at = doc.text().find("| X | Y |").unwrap();
        assert!(doc.text()[at..].contains(&format!("\n\n{before}")), "line {line}:\n{}", doc.text());
        assert!(doc.text().contains("```rust\nfn main() {}\n```\n"), "line {line}:\n{}", doc.text());
    }
}

/// `cases/regressions/issue-link-escaping`: `link.update` and `link.retarget` write what they are
/// given as Markdown reads it back: a destination with spaces, parentheses or angle brackets in an
/// angle-bracket destination (escaped inside it), or percent-encoded where the link is written so;
/// link text with brackets escaped. A wikilink cannot escape `]]` or `|`, so they are refused.
#[test]
fn link_writes_escape_what_they_write() {
    let destination = |doc: &mut NoteDocument, line: u64| {
        let links = run(doc, "link.list", json!({}));
        links["links"].as_array().unwrap().iter().find(|link| link["line"] == line).cloned().unwrap()
    };
    let text = "See [the site](https://example.com/site).\n\nA [[timeline]] link and ![chart](chart.png).\n\nAlso [doc](my%20doc.md).\n";

    let mut doc = open(text);
    run(&mut doc, "link.update", json!({ "line": 1, "index": 0, "destination": "notes/a (draft).md", "text": "the x](y site" }));
    let link = destination(&mut doc, 1);
    assert_eq!(link["destination"], "notes/a (draft).md", "{}", doc.text());
    // link.list answers the text as written.
    assert_eq!(link["text"], "the x\\](y site", "{}", doc.text());
    assert!(doc.text().ends_with("link and ![chart](chart.png).\n\nAlso [doc](my%20doc.md).\n"), "{}", doc.text());

    let mut doc = open(text);
    run(&mut doc, "link.update", json!({ "line": 1, "index": 0, "destination": "a <b>.md" }));
    // link.list answers the destination as written; the file it names is read back unescaped.
    assert_eq!(destination(&mut doc, 1)["destination"], "a \\<b\\>.md", "{}", doc.text());
    assert_eq!(run(&mut doc, "link.retarget", json!({ "from": "a <b>.md", "to": "c.md" }))["links"], 1, "{}", doc.text());
    assert!(doc.text().starts_with("See [the site](<c.md>)."), "{}", doc.text());

    let mut doc = open(text);
    let error = doc.execute("link.update", json!({ "line": 3, "index": 0, "destination": "timeline", "text": "a]]b" })).unwrap_err();
    assert!(error.starts_with("invalid-params:"), "{error}");
    assert_eq!(doc.text(), text);

    let mut doc = open(text);
    let answer = run(&mut doc, "link.retarget", json!({ "from": "chart.png", "to": "img/a)b.png" }));
    assert_eq!(answer["links"], 1);
    let images: Vec<Value> =
        run(&mut doc, "link.list", json!({}))["links"].as_array().unwrap().iter().filter(|link| link["kind"] == "image").cloned().collect();
    assert_eq!(images.len(), 1, "the image is still an image:\n{}", doc.text());
    assert_eq!(images[0]["destination"], "img/a)b.png", "{}", doc.text());

    let mut doc = open(text);
    run(&mut doc, "link.retarget", json!({ "from": "my doc.md", "to": "your (new) doc.md" }));
    assert!(doc.text().contains("[doc](your%20%28new%29%20doc.md)"), "percent-encoded as written:\n{}", doc.text());
    assert_eq!(destination(&mut doc, 5)["kind"], "markdown", "{}", doc.text());

    let mut doc = open(text);
    let error = doc.execute("link.retarget", json!({ "from": "timeline", "to": "a|b" })).unwrap_err();
    assert!(error.starts_with("invalid-params:"), "{error}");
    assert_eq!(doc.text(), text);

    // link.insert writes its text the same way: escaped, not stripped of its brackets.
    let mut doc = open("Text.\n");
    run(&mut doc, "link.insert", json!({ "at": 5, "destination": "a <b>.md", "text": "x]y", "style": "markdown" }));
    let link = destination(&mut doc, 1);
    assert_eq!((link["destination"].as_str(), link["text"].as_str()), (Some("a \\<b\\>.md"), Some("x\\]y")), "{}", doc.text());
}

/// `cases/regressions/issue-comment-author`: a comment's author is the caller. An agent (or any
/// caller with a principal of its own) that names an author is refused, its own principal too; only
/// the page's own person, whose principal the host passes in `author`, sets it.
#[test]
fn comment_author_is_the_caller() {
    let text = "# Plan\n\nShip the beta.\n";
    let agent = Origin::agent("agent:me");
    let mut doc = open(text);
    for author in ["person:bo", "agent:me"] {
        let error = doc.execute_as("comment.add", json!({ "anchor": { "quote": "beta" }, "body": "Which?", "author": author }), &agent).unwrap_err();
        assert!(error.starts_with("invalid-params:"), "{error}");
        assert!(run(&mut doc, "comment.list", json!({}))["threads"].as_array().unwrap().is_empty(), "no thread was added");
    }

    let added = doc.execute_as("comment.add", json!({ "anchor": { "quote": "beta" }, "body": "Which?" }), &agent).unwrap();
    let thread = added["id"].as_str().unwrap().to_owned();
    let error = doc.execute_as("comment.reply", json!({ "id": thread, "body": "Mine.", "author": "person:bo" }), &agent).unwrap_err();
    assert!(error.starts_with("invalid-params:"), "{error}");
    doc.execute_as("comment.reply", json!({ "id": thread, "body": "Mine." }), &agent).unwrap();
    let threads = run(&mut doc, "comment.list", json!({}));
    let authors: Vec<&Value> = threads["threads"][0]["comments"].as_array().unwrap().iter().map(|comment| &comment["author"]).collect();
    assert_eq!(authors, [&json!("agent:me"), &json!("agent:me")]);

    // The page's person: the host's principal for them comes in author.
    run(&mut doc, "comment.reply", json!({ "id": thread, "body": "From the page.", "author": "person:ann" }));
    let threads = run(&mut doc, "comment.list", json!({}));
    assert_eq!(threads["threads"][0]["comments"][2]["author"], "person:ann");
}

fn select(doc: &mut NoteDocument, anchor: usize, focus: usize) {
    run(doc, "select.set", json!({ "anchor": anchor, "focus": focus }));
}

/// `cases/regressions/issue-editor-list-front-matter`: the editor's list, quote and heading
/// commands change body lines only; the front matter's fences and properties stay as written.
#[test]
fn editor_line_commands_leave_the_front_matter() {
    let text = "---\ntitle: Plan\n---\n# Plan\n\nText.\n";
    for command in ["list.bullet", "list.numbered", "list.task", "format.quote", "format.heading2"] {
        // A note opens with the caret at its start, on the front matter's opening fence.
        let mut doc = open(text);
        let _ = doc.execute(command, json!({}));
        assert!(doc.text().starts_with("---\ntitle: Plan\n---\n"), "{command}:\n{}", doc.text());
        // A selection from the front matter into the body changes the body's lines only.
        let mut doc = open(text);
        select(&mut doc, 4, text.find("Plan\n\n").unwrap() + 2);
        let _ = doc.execute(command, json!({}));
        assert!(doc.text().starts_with("---\ntitle: Plan\n---\n"), "{command}:\n{}", doc.text());
    }
}

/// `cases/regressions/issue-editor-clear-images`: Clear formatting keeps an image (or embed) as it
/// is, takes a link's brackets away as before, and never pairs one link's `[` with another's `](`.
#[test]
fn clear_formatting_keeps_images() {
    let text = "See [the site](https://example.com) and ![chart](chart.png) **now**.\n";
    let mut doc = open(text);
    select(&mut doc, 0, text.len() - 1);
    run(&mut doc, "format.clear", json!({}));
    assert_eq!(doc.text(), "See the sitehttps://example.com and ![chart](chart.png) now.\n");

    let text = "- [ ] see [a](b) and ![[pic.png]] [c](d)\n";
    let mut doc = open(text);
    select(&mut doc, 0, text.len() - 1);
    run(&mut doc, "format.clear", json!({}));
    assert_eq!(doc.text(), "- [ ] see ab and ![[pic.png]] cd\n");
}

/// `cases/regressions/issue-editor-cut-text`: Cut's clipboard text is exactly the text it removes,
/// also when the deletion takes the opener of a span whose closer is cut.
#[test]
fn cut_answers_the_text_it_removes() {
    for (text, from, to) in [("a **b** c", 4, 9), ("a **b** c", 2, 9), ("plain text", 0, 5)] {
        let mut doc = open(text);
        select(&mut doc, from, to);
        let cut = run(&mut doc, "edit.cut", json!({}));
        let removed = text.len() - doc.text().len();
        let start = (0..=text.len()).find(|at| !doc.text().starts_with(&text[..*at + 1]) || *at == text.len()).unwrap();
        assert_eq!(cut["text"].as_str().unwrap(), &text[start..start + removed], "{text:?} {from}..{to}: left {:?}", doc.text());
    }
}

/// `cases/regressions/issue-editor-local-date`: Insert date and Insert date and time write the
/// local date and time: the page's time zone, or the offset given in `utcOffset`, not UTC.
#[test]
fn insert_date_uses_the_local_time() {
    let date = |offset: i64| {
        let mut doc = open("Today: \n");
        select(&mut doc, 7, 7);
        run(&mut doc, "date.insert", json!({ "utcOffset": offset }));
        doc.text().trim_start_matches("Today: ").trim_end().to_owned()
    };
    // Fourteen hours ahead of UTC and twelve behind are always on different dates.
    let (east, west) = (date(14 * 60), date(-12 * 60));
    assert_eq!((east.len(), west.len()), (10, 10), "{east} {west}");
    assert!(east > west, "{east} is after {west}");
    let stamp = |offset: i64| {
        let mut doc = open("At \n");
        select(&mut doc, 3, 3);
        run(&mut doc, "timestamp.insert", json!({ "utcOffset": offset }));
        doc.text().trim_start_matches("At ").trim_end().to_owned()
    };
    let (utc, plus_ninety) = (stamp(0), stamp(90));
    let minutes = |stamp: &str| stamp[11..13].parse::<i64>().unwrap() * 60 + stamp[14..16].parse::<i64>().unwrap();
    assert_eq!((minutes(&plus_ninety) - minutes(&utc)).rem_euclid(24 * 60), 90, "{utc} {plus_ninety}");
    // Out of range offsets are refused.
    let mut doc = open("x\n");
    let error = doc.execute("date.insert", json!({ "utcOffset": 100_000 })).unwrap_err();
    assert!(error.starts_with("invalid-params:"), "{error}");
}

/// `cases/regressions/issue-comment-anchor-moves`: a comment thread's anchor moves with the
/// note's writes, so a long insertion before the quoted text no longer makes the thread jump to
/// an equal word nearer its old place (here the front matter's tag).
#[test]
fn comment_anchors_move_with_writes() {
    let text = "---\ntitle: Launch plan\ntags: [beta, launch]\n---\n\n# Launch plan\n\nIntro text with a link and beta. ^intro\n\nMore.\n";
    let quoted = text.rfind("beta").unwrap();
    // The line of the text a thread is on: comment.list reads its range.
    let threads_line = |doc: &mut NoteDocument| {
        let from = run(doc, "comment.list", json!({}))["threads"][0]["anchor"]["range"]["start"].as_u64().unwrap() as usize;
        json!(doc.text().chars().take(from).filter(|c| *c == '\n').count() + 1)
    };
    let agent = Origin::agent("agent:me");
    let mut doc = open(text);
    doc.execute_as("comment.add", json!({ "anchor": { "range": { "start": quoted, "end": quoted + 4 } }, "body": "Which beta?" }), &agent).unwrap();
    assert_eq!(threads_line(&mut doc), 8);
    let long = "x".repeat(80);
    doc.execute_as("text.replace", json!({ "start": 63, "end": 63, "text": format!("{long}\n\n") }), &agent).unwrap();
    assert_eq!(threads_line(&mut doc), 10, "the thread stays on the text it quotes:\n{}", doc.text());
    let thread = &run(&mut doc, "comment.list", json!({}))["threads"][0];
    let from = thread["anchor"]["range"]["start"].as_u64().unwrap() as usize;
    assert_eq!(doc.text().chars().skip(from).take(4).collect::<String>(), "beta");
    // The other writes carry it too: a section write and the whole note written again.
    run(&mut doc, "section.insert", json!({ "heading": ["Launch plan"], "position": "start", "markdown": &format!("{long} beta") }));
    let whole = doc.text().replacen("# Launch plan", &format!("# Launch plan\n\n{long}"), 1);
    run(&mut doc, "note.write", json!({ "markdown": whole }));
    let from = run(&mut doc, "comment.list", json!({}))["threads"][0]["anchor"]["range"]["start"].as_u64().unwrap() as usize;
    let line = threads_line(&mut doc).as_u64().unwrap() as usize;
    assert_eq!(doc.text().lines().nth(line - 1).unwrap(), "Intro text with a link and beta. ^intro", "{}", doc.text());
    assert_eq!(doc.text().chars().skip(from).take(4).collect::<String>(), "beta");
}

/// `cases/regressions/issue-comment-edit-inside`: a thread on a range of text follows what is
/// done to that text. A word typed inside the commented text, or a part of it deleted, made the
/// thread lose its place (`orphaned`, its mark gone): its stored quote no longer matched. Now text
/// typed inside widens it, a part deleted narrows it, edits before it move it, and its quote is the
/// text it covers now; only when all of its text is gone is it orphaned, and kept, with the quote
/// it had (it does not jump to the same words elsewhere). A replacement that holds the quoted text
/// again keeps it there. Undo takes the thread back with the text.
#[test]
fn comment_follows_edits_inside_its_text() {
    let text = "# Plan\n\nAfter the review the launch moves to March, so the beta stays open. The beta ends.\n";
    let mut doc = open(text);
    let at = |doc: &NoteDocument, part: &str| doc.text().find(part).unwrap();
    let quote = "the launch moves to March";
    let start = at(&doc, quote);
    let id =
        run(&mut doc, "comment.add", json!({ "body": "Firm?", "anchor": { "range": { "start": start, "end": start + quote.len() } } }))["id"].clone();
    let listed = |doc: &mut NoteDocument| {
        let list = run(doc, "comment.list", json!({}));
        let thread = list["threads"].as_array().unwrap().iter().find(|thread| thread["id"] == id).unwrap().clone();
        let range = &thread["anchor"]["range"];
        (
            range["start"].as_u64().unwrap() as usize,
            range["end"].as_u64().unwrap() as usize,
            thread["anchor"]["quote"].as_str().unwrap().to_owned(),
            thread["orphaned"] == json!(true),
        )
    };
    let covers = |doc: &mut NoteDocument, wanted: &str| {
        let (from, to, quote, orphaned) = listed(doc);
        assert_eq!((doc.text().get(from..to).unwrap(), quote.as_str(), orphaned), (wanted, wanted, false), "{}", doc.text());
    };
    covers(&mut doc, quote);
    // Typed inside: wider.
    let inside = start + "the launch".len();
    run(&mut doc, "text.replace", json!({ "start": inside, "end": inside, "text": " date" }));
    covers(&mut doc, "the launch date moves to March");
    // A part deleted, at its start: narrower.
    run(&mut doc, "text.replace", json!({ "start": start, "end": start + 4, "text": "" }));
    covers(&mut doc, "launch date moves to March");
    // Its last word replaced: the new word is in it.
    let march = at(&doc, "March");
    run(&mut doc, "text.replace", json!({ "start": march, "end": march + 5, "text": "April" }));
    covers(&mut doc, "launch date moves to April");
    // Typed before it: moved.
    let paragraph = at(&doc, "After");
    run(&mut doc, "text.replace", json!({ "start": paragraph, "end": paragraph, "text": "Update: " }));
    covers(&mut doc, "launch date moves to April");
    // Typed right at its edges: outside.
    let (from, to, _, _) = listed(&mut doc);
    run(&mut doc, "text.replace", json!({ "start": to, "end": to, "text": "!" }));
    run(&mut doc, "text.replace", json!({ "start": from, "end": from, "text": "(" }));
    covers(&mut doc, "launch date moves to April");
    // A deletion over its start edge: what is left of it.
    let review = at(&doc, "review (launch");
    run(&mut doc, "text.replace", json!({ "start": review, "end": review + "review (lau".len(), "text": "" }));
    covers(&mut doc, "nch date moves to April");
    // Undo takes the thread back with the text.
    run(&mut doc, "edit.undo", json!({}));
    covers(&mut doc, "launch date moves to April");
    // A replacement that holds the quoted text again keeps the thread on it.
    let (from, to, _, _) = listed(&mut doc);
    run(&mut doc, "text.replace", json!({ "start": from - 1, "end": to + 2, "text": "[launch date moves to April]." }));
    covers(&mut doc, "launch date moves to April");
    // All of it deleted: kept, orphaned, with the quote it had, and no tint.
    let (from, to, _, _) = listed(&mut doc);
    run(&mut doc, "text.replace", json!({ "start": from, "end": to, "text": "" }));
    let (_, _, quote, orphaned) = listed(&mut doc);
    assert_eq!((quote.as_str(), orphaned), ("launch date moves to April", true), "{}", doc.text());
    // And Undo brings it back.
    run(&mut doc, "edit.undo", json!({}));
    covers(&mut doc, "launch date moves to April");

    // A thread whose text is deleted does not jump to the same words elsewhere.
    let mut doc = open(text);
    let second = doc.text().rfind("beta").unwrap();
    let id =
        run(&mut doc, "comment.add", json!({ "body": "Which beta?", "anchor": { "range": { "start": second, "end": second + 4 } } }))["id"].clone();
    run(&mut doc, "text.replace", json!({ "start": second, "end": second + 4, "text": "" }));
    let list = run(&mut doc, "comment.list", json!({}));
    let thread = list["threads"].as_array().unwrap().iter().find(|thread| thread["id"] == id).unwrap();
    assert_eq!((thread["orphaned"].clone(), thread["anchor"]["quote"].clone()), (json!(true), json!("beta")), "{thread}");

    // The editor's New Comment sent without a place (its anchor not read yet) is on the person's
    // selection, else on the word at the caret, else on the whole note.
    let place = |doc: &mut NoteDocument, body: &str| {
        let id = run(doc, "comment.add", json!({ "body": body }))["id"].clone();
        let list = run(doc, "comment.list", json!({}));
        list["threads"].as_array().unwrap().iter().find(|thread| thread["id"] == id).unwrap()["anchor"].clone()
    };
    let mut doc = open("# Plan\n\nShip the beta soon.\n\nEnd.\n");
    let at = doc.text().find("beta").unwrap();
    run(&mut doc, "select.set", json!({ "anchor": at, "focus": at + 4 }));
    assert_eq!(place(&mut doc, "Selected")["quote"], json!("beta"));
    run(&mut doc, "select.set", json!({ "anchor": at + 2 }));
    assert_eq!(place(&mut doc, "In a word")["quote"], json!("beta"));
    run(&mut doc, "select.set", json!({ "anchor": at + 4 }));
    assert_eq!(place(&mut doc, "At a word's end")["quote"], json!("beta"));
    let blank = doc.text().find("\n\nEnd").unwrap() + 1;
    run(&mut doc, "select.set", json!({ "anchor": blank }));
    assert_eq!(place(&mut doc, "On a blank line"), json!({ "ids": ["note"], "field": "body" }));
    // An agent names the place itself.
    assert!(doc.execute_as("comment.add", json!({ "body": "x" }), &Origin::agent("agent:me")).unwrap_err().starts_with("invalid-params"));

    // A thread on the whole note keeps the name the editor gives its place.
    let id = run(&mut doc, "comment.add", json!({ "body": "Overall fine", "anchor": { "ids": ["note"], "label": "Whole note" } }))["id"].clone();
    let list = run(&mut doc, "comment.list", json!({}));
    let thread = list["threads"].as_array().unwrap().iter().find(|thread| thread["id"] == id).unwrap();
    assert_eq!(thread["anchor"], json!({ "ids": ["note"], "field": "body", "label": "Whole note" }), "{thread}");
}

/// `cases/regressions/issue-find-replace-front-matter`: find and find and replace act on the
/// body; the front matter's properties change through `property.set`, so a match there is neither
/// found nor counted.
#[test]
fn find_and_replace_skip_the_front_matter() {
    let text = "---\ntitle: Plan\ntags: [beta, launch]\n---\n# Plan\n\nShip the beta soon.\n\nThe beta ends in May.\n";
    let found = run(&mut open(text), "text.find", json!({ "find": "beta" }));
    assert_eq!(found["count"], 2, "{found}");
    assert_eq!(found["matches"][0]["line"], 7, "{found}");
    assert_eq!(run(&mut open(text), "text.find", json!({ "find": "launch" }))["count"], 0);
    let mut doc = open(text);
    // Every match of the body (one way: text.findReplace replaces every match).
    let replaced = run(&mut doc, "text.findReplace", json!({ "find": "beta", "replace": "pilot" }));
    assert_eq!(replaced["replaced"], 2);
    assert!(doc.text().contains("tags: [beta, launch]"), "the tags property is untouched:\n{}", doc.text());
    assert!(doc.text().contains("Ship the pilot soon."), "the first match in the body is replaced:\n{}", doc.text());

    // One match: text.find counts in the body, and text.replace writes its range.
    let mut doc = open(text);
    let second = run(&mut doc, "text.find", json!({ "find": "beta" }))["matches"][1].clone();
    run(&mut doc, "text.replace", json!({ "start": second["start"], "end": second["end"], "text": "pilot" }));
    assert!(doc.text().contains("The pilot ends in May."), "the second match counts in the body:\n{}", doc.text());
    assert!(doc.text().contains("Ship the beta soon."), "{}", doc.text());

    // A word only the front matter holds is not found.
    let mut doc = open(text);
    let error = doc.execute("text.findReplace", json!({ "find": "launch", "replace": "x" })).unwrap_err();
    assert!(error.starts_with("not-found:"), "{error}");
    assert_eq!(doc.text(), text);
}

/// `cases/regressions/issue-format-over-lines`: a format over a selection of several lines marks
/// each line's text on its own line. A selection from the blank line above a paragraph to the
/// blank line below it made one code span with the line breaks inside it and took the blank lines
/// into it. Each line's part leaves its block prefix (a list marker) outside the marks; when every
/// line already has the format it comes off them all; one Undo takes the whole change back.
#[test]
fn format_over_lines_marks_each_line() {
    let text = "## T\n\npara one\npara two\n\nnext";
    let mut doc = open(text);
    select(&mut doc, 5, 24);
    run(&mut doc, "format.code", json!({}));
    assert_eq!(doc.text(), "## T\n\n`para one`\n`para two`\n\nnext");
    let selection = run(&mut doc, "select.get", json!({}));
    assert_eq!((selection["start"].as_u64(), selection["end"].as_u64()), (Some(7), Some(26)), "the parts' text stays selected");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(doc.text(), text, "one undo step");

    let text = "- one\n- two\n";
    let mut doc = open(text);
    select(&mut doc, 0, text.len());
    run(&mut doc, "format.bold", json!({}));
    assert_eq!(doc.text(), "- **one**\n- **two**\n");
    run(&mut doc, "format.bold", json!({}));
    assert_eq!(doc.text(), text, "every line has it: it comes off");

    let text = "- **one**\n- two\n";
    let mut doc = open(text);
    select(&mut doc, 0, text.len());
    run(&mut doc, "format.bold", json!({}));
    assert_eq!(doc.text(), "- **one**\n- **two**\n", "a line without it gets it, a line with it keeps it");
}
