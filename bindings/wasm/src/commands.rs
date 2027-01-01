//! The note's command catalogue (`docs/architecture.md` section 3.2): every command with its title, what
//! it does (`KitCommand.description`), its parameters as notation and as a `ParameterSchemaSpec`
//! (KHP A5, A6), what it answers as a `ValueSchemaSpec` (`KitCommand.output_schema`, KHP A1), and
//! whether it changes the document. `run.rs`, `export.rs` and `editor.rs` run them;
//! `tests/commands.rs` checks every command's real answers against what it declares.
//!
//! Parameter names never use the words the Kit Process Protocol reads as file access (`path`,
//! `target`, `file`, ...; kition-headless `FILE_PARAMS`): a heading is named by `heading` (its
//! path from the top) or `line`, and a link's destination is `destination`.

use kition_kit::KitCommand;
use serde_json::{Map, Value, json};

const EXPECTED: &str = "The text there now; the command is refused when it differs.";
const HEADING: &str =
    "The editor's: the heading's path from the top, each element a heading's plain text, for example [\"Plan\", \"Risks\"]; or give line.";
const HEADING_LINE: &str = "The editor's: the heading's line, from 1, instead of heading.";
const TABLE: &str = "The editor's: the table's index in the note, from 0 (document order), instead of id.";
const TABLE_ID: &str = "The table's id as note_inspect lists it ({\"id\": \"table:1\"}).";
const THREAD_ID: &str = "The thread's id, `thread:…` as comment.list gives it.";
const SECTION_ID: &str = "The section's id as note_inspect lists it ({\"id\": \"section:3\"}): it names the same section after a rename or a move, for as long as the note stays open.";

fn integer(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn boolean(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn one_of(values: &[&str], description: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": description })
}

fn strings(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

fn any(description: &str) -> Value {
    json!({ "type": "json", "description": description })
}

fn required(mut spec: Value) -> Value {
    if let Some(object) = spec.as_object_mut() {
        object.insert("required".into(), Value::Bool(true));
    }
    spec
}

fn schema(fields: &[(&str, Value)]) -> Value {
    Value::Object(fields.iter().map(|(name, spec)| ((*name).to_owned(), spec.clone())).collect::<Map<_, _>>())
}

fn heading_fields() -> Vec<(&'static str, Value)> {
    vec![("id", string(SECTION_ID)), ("heading", strings(HEADING)), ("line", integer(HEADING_LINE))]
}

fn with_heading(mut fields: Vec<(&'static str, Value)>) -> Value {
    let mut all = heading_fields();
    all.append(&mut fields);
    schema(&all)
}

// What a command answers (KHP A1 `output.schema`): one `ValueSchemaSpec`. Objects are closed
// (`additionalProperties: false`) and a field every answer has is `required`, so a schema says
// exactly what comes back.

fn number(description: &str) -> Value {
    json!({ "type": "number", "description": description })
}

fn array(items: Value, description: &str) -> Value {
    json!({ "type": "array", "items": items, "description": description })
}

/// An object with exactly `fields`.
fn object(fields: &[(&str, Value)]) -> Value {
    json!({ "type": "object", "additionalProperties": false, "properties": schema(fields) })
}

fn described(mut node: Value, description: &str) -> Value {
    if let Some(object) = node.as_object_mut() {
        object.insert("description".into(), Value::String(description.into()));
    }
    node
}

/// `spec`, a length in the note's document pixels (`"unit": "px"`).
fn px(mut spec: Value) -> Value {
    if let Some(object) = spec.as_object_mut() {
        object.insert("unit".into(), Value::String("px".into()));
    }
    spec
}

/// `node`, or `null`.
fn or_null(node: Value, description: &str) -> Value {
    json!({ "oneOf": [node, { "type": "null" }], "description": description })
}

/// The answer of a command that answers nothing more: `{}`.
fn nothing() -> Value {
    described(object(&[]), "An empty object: the command answers nothing more.")
}

/// The answer of an edit command: whether the text changed.
fn edited() -> Value {
    object(&[("changed", required(boolean("Whether the note's text changed (false when it already read so).")))])
}

/// The answer of `text.insert`, `text.delete` and `text.replace`.
fn new_length() -> Value {
    object(&[("length", required(integer("The note's length after the edit, in Unicode characters.")))])
}

/// The answer of the fold commands.
fn folds() -> Value {
    object(&[("folded", required(integer("How many headings and list items are folded now.")))])
}

/// `edit.undo` and `edit.redo`: whether a step was taken, and what it made stale on screen.
fn history() -> Value {
    object(&[
        ("done", required(boolean("Whether there was a step to take; false changes nothing."))),
        (
            "damage",
            required(described(
                object(&[
                    ("kind", required(one_of(&["none", "full", "rects"], "Nothing, the whole view, or the rectangles in rects."))),
                    (
                        "rects",
                        array(
                            px(array(json!({ "type": "integer" }), "[x0, y0, x1, y1]")),
                            "With kind rects: the areas to draw again, in document pixels.",
                        ),
                    ),
                ]),
                "What the step made stale on screen.",
            )),
        ),
    ])
}

/// What printed pages could not draw as it is (`page.layout`, `file.export` of a PDF).
fn unsupported() -> Value {
    described(
        object(&[
            ("missingGlyphs", required(integer("Characters drawn as boxes: none of the note's faces has them."))),
            ("missingSample", required(string("Up to 24 of those characters, in order of first use."))),
            ("images", required(integer("Images drawn as labelled boxes."))),
            ("embeds", required(integer("Embeds drawn as labelled boxes."))),
            ("math", required(integer("Math drawn as its source."))),
            ("mermaid", required(integer("Mermaid diagrams drawn as their source."))),
            ("html", required(integer("HTML blocks drawn as their source."))),
        ]),
        "What the pages could not draw as the editor shows it.",
    )
}

fn text_read_output() -> Value {
    object(&[
        ("text", required(string("The text between start and end (the whole note by default), front matter included."))),
        ("length", required(integer("The whole note's length, in Unicode characters."))),
    ])
}

fn outline_output() -> Value {
    object(&[
        (
            "headings",
            required(array(
                object(&[
                    ("path", required(strings("The heading's path: the plain texts of the headings above it and its own."))),
                    ("level", required(integer("1 to 6."))),
                    ("line", required(integer("The heading's line, from 1."))),
                    ("start", required(integer("Where its section starts (Unicode characters)."))),
                    ("end", required(integer("Where its section ends, subsections included (exclusive)."))),
                    ("words", required(integer("The words under it, subsections included."))),
                ]),
                "This page's headings, in document order.",
            )),
        ),
        ("total", required(integer("How many headings the note has."))),
        ("next", string("The cursor of the next page; absent on the last page.")),
    ])
}

/// `section.read` and `block.read`: Markdown and where it is.
fn span_output() -> Value {
    object(&[
        ("markdown", required(string("The Markdown, as the file has it."))),
        ("start", required(integer("Where it starts, in Unicode characters."))),
        ("end", required(integer("Where it ends (exclusive)."))),
        ("line", required(integer("Its first line, from 1."))),
    ])
}

fn property_list_output() -> Value {
    object(&[
        (
            "properties",
            required(array(
                object(&[
                    ("key", required(string("The key."))),
                    (
                        "type",
                        required(one_of(
                            &["string", "number", "boolean", "null", "date", "datetime", "list", "other", "unknown"],
                            "What the value reads as; other is YAML the note does not type, unknown a value it could not read.",
                        )),
                    ),
                    ("value", required(any("The value: a string (dates too), number, boolean, list of strings, or null."))),
                    (
                        "style",
                        required(one_of(
                            &["empty", "plain", "single-quoted", "double-quoted", "flow-list", "block-list", "complex"],
                            "How it is written; property.set keeps the style. A complex one is only replaced whole.",
                        )),
                    ),
                    ("lines", required(array(json!({ "type": "integer" }), "Its first and last line, from 1."))),
                    ("complex", string("Why it is complex, when it is.")),
                ]),
                "The front matter's top-level properties, in order; empty without front matter.",
            )),
        ),
        ("invalid", object(&[("line", required(integer("The line, from 1."))), ("message", required(string("What is wrong.")))])),
        ("duplicates", strings("Keys written more than once.")),
    ])
}

fn table_read_output() -> Value {
    object(&[
        ("id", required(string(TABLE_ID))),
        (
            "cells",
            required(array(
                strings("A row's cells' text, column 0 first."),
                "The cells' texts, one list per row: row 0 is the header and the body rows count from 1, as table.setCell {row, column} and the other table commands number them.",
            )),
        ),
        ("align", required(array(one_of(&["left", "center", "right", "none"], "A column's alignment."), "Each column's alignment."))),
        ("lines", required(array(json!({ "type": "integer" }), "Its first and last line, from 1."))),
    ])
}

fn links_output() -> Value {
    let link = object(&[
        (
            "kind",
            required(one_of(
                &["wikilink", "markdown", "embed", "image", "url"],
                "The link's kind; markdown includes reference links and <autolinks>.",
            )),
        ),
        ("id", required(string("The link's id (\"link:4\"): what link.update takes."))),
        ("line", required(integer("Its line, from 1."))),
        ("destination", required(string("The destination as written."))),
        (
            "state",
            required(one_of(
                &["resolved", "missing", "missing-anchor", "external", "unknown"],
                "Whether its target exists: a file the host has, a heading or block of this note, a web address, or unknown when the host cannot say (a [[name]] that is neither beside the note nor at the root: the note may be in another folder).",
            )),
        ),
        ("text", string("The text shown (a wikilink's alias).")),
        ("anchor", string("The part after the file: #heading or #^block.")),
    ]);
    let tag = object(&[
        ("kind", required(one_of(&["tag"], "A tag."))),
        ("line", required(integer("Its line, from 1."))),
        ("name", required(string("The tag without #."))),
        ("property", boolean("True when it is written in the tags property.")),
    ]);
    let block = object(&[
        ("kind", required(one_of(&["blockId"], "A block id."))),
        ("line", required(integer("Its line, from 1."))),
        ("blockId", required(string("The block id without the caret: what block.read, block.replace and block.setId take."))),
    ]);
    object(&[("links", required(array(json!({ "oneOf": [link, tag, block] }), "Links in document order, then tags, then block ids.")))])
}

fn projection_output() -> Value {
    object(&[(
        "objects",
        required(array(
            object(&[
                ("id", required(string("The object's id this session: section:3, task:2, table:1, property:1, link:4."))),
                ("kind", required(one_of(&["section", "task", "table", "property", "link"], "Its kind."))),
                (
                    "label",
                    required(string(
                        "How it reads: a heading path joined by ›, a task's text, a table's header cells, a property key, a link's destination.",
                    )),
                ),
                ("line", required(integer("Its first line, from 1."))),
                ("path", strings("A section's heading path.")),
                ("checked", boolean("Whether a task is checked.")),
            ]),
            "The objects, sections first, each kind in document order.",
        )),
    )])
}

fn tasks_output() -> Value {
    object(&[(
        "tasks",
        required(array(
            object(&[
                ("line", required(integer("The task's line, from 1."))),
                ("checked", required(boolean("Whether it is checked."))),
                ("text", required(string("Its text, without the box and block id."))),
                ("blockId", required(or_null(json!({ "type": "string" }), "Its block id, or null."))),
            ]),
            "The tasks, in document order.",
        )),
    )])
}

fn find_output() -> Value {
    object(&[
        ("count", required(integer("How many matches are answered."))),
        ("more", required(boolean("Whether there are more than limit."))),
        (
            "matches",
            required(array(
                object(&[
                    ("start", required(integer("Where it starts, in Unicode characters."))),
                    ("end", required(integer("Where it ends (exclusive)."))),
                    ("line", required(integer("Its line, from 1."))),
                    ("text", required(string("The text matched."))),
                ]),
                "The matches, in document order.",
            )),
        ),
    ])
}

fn layout_output() -> Value {
    object(&[
        ("pages", required(integer("How many pages the note prints on."))),
        (
            "pageSize",
            required(described(
                object(&[("width", required(number("Points."))), ("height", required(number("Points.")))]),
                "The page size in points.",
            )),
        ),
        (
            "blocks",
            required(array(
                object(&[
                    ("page", required(integer("The page, from 1."))),
                    ("line", required(integer("The block's first line, from 1."))),
                    ("kind", required(string("What the block is, for example paragraph, heading, list, quote, code, table, math or rule."))),
                    ("x", required(number("Its left edge on the page, in points."))),
                    ("y", required(number("Its top edge on the page, in points."))),
                    ("width", required(number("Points."))),
                    ("height", required(number("Points."))),
                ]),
                "Where each block (or the given page's blocks) lands, at most 500.",
            )),
        ),
        (
            "overflow",
            required(array(
                object(&[
                    ("page", required(integer("The page, from 1."))),
                    ("line", required(integer("The block's first line, from 1."))),
                    ("kind", required(string("code or table."))),
                    ("width", required(number("The width it needs, in points."))),
                ]),
                "Blocks wider than the page's column: a code line wrapped, a table squeezed.",
            )),
        ),
        ("unsupported", required(unsupported())),
    ])
}

fn export_output() -> Value {
    object(&[
        ("format", required(one_of(&["html", "pdf"], "The format written."))),
        ("data", required(string("The file's bytes, base64."))),
        ("bytes", required(integer("Its size in bytes."))),
        ("name", required(string("A file name for it: the note's, ending in .html or .pdf."))),
        ("mime", required(one_of(&["text/html", "application/pdf"], "Its media type."))),
        ("pages", integer("A PDF's page count.")),
        ("unsupported", unsupported()),
    ])
}

fn goto_output() -> Value {
    object(&[("thread", required(or_null(json!({ "type": "string" }), "The thread shown, or null when there is none.")))])
}

fn shown_output() -> Value {
    object(&[("value", required(boolean("Whether the comments panel shows.")))])
}

fn found_output() -> Value {
    object(&[
        ("count", required(integer("How many matches the body has."))),
        ("current", required(integer("The match shown and selected, from 1; 0 for none."))),
        ("start", integer("Where the match shown starts, in Unicode characters.")),
        ("end", integer("Where it ends (exclusive).")),
        ("replaced", integer("How many matches were replaced (edit.replace).")),
    ])
}

fn properties_output() -> Value {
    object(&[
        (
            "facts",
            required(array(
                object(&[
                    ("key", required(string("The fact's name: title, words, characters, lines, headings, tasks, comments or bytes."))),
                    ("label", required(string("Its English label."))),
                    ("value", required(string("Its value, as shown."))),
                ]),
                "The note's facts.",
            )),
        ),
        (
            "metadata",
            required(
                json!({ "type": "object", "additionalProperties": false, "properties": {}, "description": "What a person may change here: nothing (properties are the front matter's)." }),
            ),
        ),
    ])
}

fn inspect_output() -> Value {
    object(&[
        ("title", required(or_null(json!({ "type": "string" }), "The first heading's text, or null."))),
        (
            "outline",
            required(array(
                object(&[
                    ("id", required(string(SECTION_ID))),
                    ("path", required(array(json!({ "type": "string" }), "The heading's path from the top."))),
                    ("level", required(integer("Its level, 1 to 6."))),
                    ("line", required(integer("Its line, from 1."))),
                ]),
                "The headings in order, at most 200.",
            )),
        ),
        ("headings", required(integer("How many headings the note has."))),
        ("words", required(integer("Words."))),
        ("characters", required(integer("Unicode characters."))),
        ("lines", required(integer("Lines."))),
        ("pages", required(integer("Printed letter pages."))),
        ("tables", required(integer("Tables."))),
        (
            "tasks",
            required(described(object(&[("open", required(integer("Open tasks."))), ("done", required(integer("Done tasks.")))]), "Task items.")),
        ),
        (
            "comments",
            required(described(
                object(&[("open", required(integer("Open threads."))), ("resolved", required(integer("Resolved threads.")))]),
                "Comment threads.",
            )),
        ),
    ])
}

fn render_schema() -> Value {
    schema(&[
        ("scale", json!({ "type": "number", "description": "Pixels per document pixel, more than 0 and at most 2; 1 by default." })),
        ("maxSize", px(integer("The longer side at most, in pixels (16 to 4096)."))),
        (
            "target",
            described(
                render_target(),
                "What to draw, with a little of the note around it: an object by its `id`, or what a diagnostic of the check is about, its `objectId` and `path` as the check gives them. The top of the note without it.",
            ),
        ),
    ])
}

fn render_target() -> Value {
    object(&[
        ("id", string("An object by the id the inspect lists: `section:2` (with its subsections), `task:1`, `table:1`, `property:1`, `link:3`.")),
        ("objectId", string("A diagnostic's object: `note`, or an id as in `id`.")),
        ("path", string("With `objectId`: the line and column a diagnostic gives, `body:12:1`, both from 1; its line is drawn.")),
    ])
}

fn render_output() -> Value {
    object(&[
        ("png", required(string("The picture, base64."))),
        ("mimeType", required(one_of(&["image/png"], "image/png."))),
        ("pixelWidth", required(px(integer("The picture's width in pixels.")))),
        ("pixelHeight", required(px(integer("The picture's height in pixels.")))),
        ("scale", required(number("Pixels per document pixel, after maxSize."))),
    ])
}

fn variables_output() -> Value {
    object(&[("markdown", required(string("The text with its variables filled in.")))])
}

fn find_replace_output() -> Value {
    object(&[("replaced", required(integer("How many matches were replaced."))), ("changed", required(boolean("Whether the note's text changed.")))])
}

fn task_set_output() -> Value {
    object(&[("checked", required(boolean("Whether the task is checked now."))), ("changed", required(boolean("Whether the note's text changed.")))])
}

fn table_create_output() -> Value {
    object(&[
        ("id", required(string("The new table's id (\"table:3\"), what the table commands take."))),
        ("changed", required(boolean("Whether the note's text changed."))),
    ])
}

fn retarget_output() -> Value {
    object(&[
        ("links", required(integer("How many links and embeds were rewritten."))),
        ("changed", required(boolean("Whether the note's text changed."))),
    ])
}

fn line_endings_output() -> Value {
    object(&[
        ("changed", required(boolean("Whether the file changed."))),
        ("eol", required(one_of(&["lf", "crlf"], "The line endings the file has now."))),
        ("bom", required(boolean("Whether the file starts with a byte order mark."))),
    ])
}

/// Where a character is drawn, in document pixels.
fn caret_fields() -> Vec<(&'static str, Value)> {
    vec![
        ("x", required(px(number("Across, in document pixels.")))),
        ("y", required(px(number("The line's top, in document pixels.")))),
        ("height", required(px(number("The caret's height, in document pixels.")))),
    ]
}

/// The person's caret: where it is drawn, and whether another person's change put it there.
fn drawn_caret_fields() -> Vec<(&'static str, Value)> {
    let mut caret = caret_fields();
    caret.push(("remote", boolean("True when another person's change put the caret there.")));
    caret
}

fn selection_output() -> Value {
    object(&[
        ("anchor", required(integer("Where the selection started, in Unicode characters."))),
        ("focus", required(integer("Where it ends: the caret."))),
        ("start", required(integer("The selection's start."))),
        ("end", required(integer("Its end (exclusive)."))),
        ("text", required(string("The selected text."))),
        ("line", required(integer("The caret's line, from 1."))),
        ("column", required(integer("The caret's column, from 1, in Unicode characters."))),
        ("before", required(string("The caret's line before it, at most 80 characters (for completions)."))),
        ("caret", required(described(object(&drawn_caret_fields()), "Where the caret is drawn."))),
    ])
}

fn where_output() -> Value {
    object(&caret_fields())
}

fn cut_output() -> Value {
    object(&[("text", required(string("The text cut, for the clipboard; empty when nothing was selected.")))])
}

fn table_geometry_output() -> Value {
    object(&[(
        "tables",
        required(array(
            object(&[
                ("table", required(integer("The table's index in the note, from 0 (document order)."))),
                ("columns", required(px(array(json!({ "type": "number" }), "The column edges across, in document pixels.")))),
                (
                    "rows",
                    required(array(
                        object(&[
                            ("top", required(px(number("Document pixels.")))),
                            ("bottom", required(px(number("Document pixels.")))),
                            ("line", required(integer("The row's line, from 1."))),
                        ]),
                        "Each row, the header first.",
                    )),
                ),
            ]),
            "The tables drawn between top and bottom.",
        )),
    )])
}

fn code_blocks_output() -> Value {
    object(&[(
        "blocks",
        required(array(
            object(&[
                ("top", required(px(number("Document pixels.")))),
                ("bottom", required(px(number("Document pixels.")))),
                ("left", required(px(number("Its box's left edge, in document pixels.")))),
                ("right", required(px(number("Its box's right edge, in document pixels.")))),
                ("language", required(string("The fence's language, or empty."))),
                ("callout", required(boolean("Inside a callout (a copy button only, no language label)."))),
                ("start", required(integer("Where its code starts, in Unicode characters."))),
                ("end", required(integer("Where its code ends (exclusive)."))),
            ]),
            "The fenced code blocks drawn between top and bottom.",
        )),
    )])
}

fn diagrams_output() -> Value {
    let kind = || one_of(&["mermaid", "html"], "A Mermaid diagram or an HTML block.");
    object(&[
        (
            "wanted",
            required(array(
                object(&[("kind", required(kind())), ("source", required(string("Its source: the key diagram.set sizes it by.")))]),
                "The blocks away from the caret the editor has not sized yet.",
            )),
        ),
        ("column", required(px(number("The text column's width, in document pixels.")))),
        (
            "diagrams",
            required(array(
                object(&[
                    ("kind", required(kind())),
                    ("source", required(string("Its source."))),
                    ("top", required(px(number("Document pixels.")))),
                    ("left", required(px(number("Document pixels.")))),
                    ("width", required(px(number("Document pixels.")))),
                    ("height", required(px(number("Document pixels.")))),
                    ("code", required(integer("Where its source starts, in Unicode characters."))),
                ]),
                "The blocks drawn between top and bottom.",
            )),
        ),
    ])
}

fn diagram_set_output() -> Value {
    object(&[("changed", required(boolean("Whether the size differed from the one the editor had.")))])
}

fn properties_view_output() -> Value {
    let row = object(&[
        ("key", required(string("The key."))),
        ("kind", required(one_of(&["tags", "aliases", "list", "checkbox", "number", "date", "datetime", "text"], "How the row shows its value."))),
        ("values", required(strings("The value, as text: one item, or each item of a list."))),
        ("y", required(px(number("The row's top, in document pixels.")))),
        ("height", required(px(number("Document pixels.")))),
        ("value", required(integer("Where the value starts in the text, in Unicode characters."))),
    ]);
    or_null(
        object(&[
            ("top", required(px(number("Document pixels.")))),
            ("bottom", required(px(number("Document pixels.")))),
            ("left", required(px(number("Document pixels.")))),
            ("width", required(px(number("Document pixels.")))),
            ("end", required(integer("Where the front matter's text ends, in Unicode characters."))),
            ("rows", required(array(row, "One row per property."))),
            ("collapsed", required(boolean("Folded to its heading."))),
        ]),
        "The properties block, or null when the note shows none (no front matter, an empty one, or one edited as its source).",
    )
}

fn image_wanted_output() -> Value {
    object(&[
        ("images", required(strings("Pictures the note's picture lines name that are neither loaded nor known missing, by name."))),
        ("drawn", required(strings("Pictures drawn now, by name."))),
    ])
}

fn card_wanted_output() -> Value {
    object(&[
        ("files", required(strings("Files the note's file cards name that the editor has not described, by the name the note writes."))),
        ("drawn", required(strings("File cards drawn now, by the name the note writes."))),
        ("missing", required(strings("Files of the note's file cards the editor described as missing, by the name the note writes."))),
    ])
}

fn card_set_output() -> Value {
    object(&[("changed", required(boolean("Whether it differed from what the note knew, so the card is drawn again.")))])
}

fn image_set_output() -> Value {
    object(&[("drawn", required(boolean("Whether the bytes were a picture; otherwise it is recorded as missing.")))])
}

fn view_width_output() -> Value {
    object(&[
        ("changed", required(boolean("Whether the width, the height or the text column differed, so the page is laid out again."))),
        ("width", required(px(integer("The page's width now, in document pixels.")))),
        ("caret", required(described(object(&drawn_caret_fields()), "Where the caret is drawn now."))),
    ])
}

fn view_scheme_output() -> Value {
    object(&[
        ("changed", required(boolean("Whether the palette differed, so the note is painted again."))),
        ("scheme", required(string("The color scheme the note paints with now."))),
    ])
}

fn block_at_output() -> Value {
    object(&[
        ("callout", required(boolean("Whether the point is in a callout."))),
        ("active", required(boolean("Whether the caret is in that callout too (shown as its source)."))),
    ])
}

fn fold_properties_output() -> Value {
    object(&[("folded", required(boolean("Whether the properties block is folded now.")))])
}

/// One command of the catalogue.
pub struct Spec {
    pub id: &'static str,
    pub title: &'static str,
    /// What it does, when to choose it, and what it changes or answers (`KitCommand.description`).
    pub description: &'static str,
    pub params: &'static str,
    pub schema: fn() -> Value,
    /// What it answers (`KitCommand.output_schema`, KHP A1).
    pub output: fn() -> Value,
    pub mutates: bool,
    /// Offered to agents; the others are the editor's or the host's (kit.json
    /// `agent.editorOnly`, each with what an agent uses instead).
    pub agent: bool,
    pub menu: Option<&'static [&'static str]>,
    pub shortcut: Option<&'static str>,
}

const fn spec(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    params: &'static str,
    schema: fn() -> Value,
    output: fn() -> Value,
    mutates: bool,
) -> Spec {
    Spec { id, title, description, params, schema, output, mutates, agent: true, menu: None, shortcut: None }
}

const fn private(mut spec: Spec) -> Spec {
    spec.agent = false;
    spec
}

/// One of the editor's commands, in a menu, with a shortcut; it takes no parameters.
const fn editor_item(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    menu: &'static [&'static str],
    shortcut: Option<&'static str>,
    mutates: bool,
    output: fn() -> Value,
) -> Spec {
    Spec { id, title, description, params: "{}", schema: no_params, output, mutates, agent: false, menu: Some(menu), shortcut }
}

/// An Insert date command: the local time, in the page's time zone or the one `utcOffset` gives.
const fn with_utc_offset(mut spec: Spec) -> Spec {
    spec.params = "{ utcOffset?: number }";
    spec.schema = utc_offset_schema;
    spec
}

fn utc_offset_schema() -> Value {
    schema(&[("utcOffset", integer("Minutes local time is ahead of UTC (negative behind); the page's time zone by default."))])
}

/// Insert callout: of a kind, or a note.
const fn with_callout_kind(mut spec: Spec) -> Spec {
    spec.params = "{ kind?: string }";
    spec.schema = callout_kind_schema;
    spec
}

/// The kinds of callout the Insert menu offers, as the note writes them in capitals: the five of
/// GitHub's alerts, then the others the note draws. (A note may name a kind otherwise, `[!FAQ]`;
/// it is drawn as the kind it stands for.)
pub const CALLOUT_KINDS: &[&str] = &[
    "note",
    "tip",
    "important",
    "warning",
    "caution",
    "abstract",
    "info",
    "todo",
    "success",
    "question",
    "failure",
    "danger",
    "bug",
    "example",
    "quote",
];

fn callout_kind_schema() -> Value {
    schema(&[("kind", one_of(CALLOUT_KINDS, "The callout's kind; a note with a title by default."))])
}

pub const SPECS: &[Spec] = &[
    // Read
    spec(
        "text.read",
        "Read the text",
        "Answers the note's raw Markdown (front matter included) and its length, or only the part between `start` and `end` (text positions from 0). Use it to read exact text before editing by position.",
        "{ start?: number, end?: number } (the whole text by default)",
        || schema(&[("start", integer("Where to start; 0 by default.")), ("end", integer("Where to stop (exclusive); the end by default."))]),
        text_read_output,
        false,
    ),
    private(spec(
        "outline.read",
        "Read the outline",
        "Lists the headings with their level, line (from 1), heading path, section range and word count, a page at a time (`limit`, then `cursor` from `next`). Use it to find the path or line that section commands take.",
        "{ limit?: number, cursor?: string }",
        || {
            schema(&[
                ("limit", integer("The most headings to answer (default 200, at most 1000).")),
                ("cursor", string("Where the previous page ended (its next value).")),
            ])
        },
        outline_output,
        false,
    )),
    private(spec(
        "projection.read",
        "List the note's objects and their ids",
        "Lists the note's sections, tasks, tables, properties and links with the ids this session gives them (`section:3`, `task:2`), their label and first line, in document order by kind; `kinds` limits the list. Section commands take a section's id as `id`, `task.set` a task's, and receipts and `others` name what changed by these ids. An id follows its object through edits (a section renamed or moved keeps it) while the note stays open; it is never written into the file.",
        "{ kinds?: (\"section\" | \"task\" | \"table\" | \"property\" | \"link\")[] }",
        || {
            schema(&[(
                "kinds",
                json!({ "type": "array", "items": { "type": "string", "enum": ["section", "task", "table", "property", "link"] }, "description": "Only these kinds; all by default." }),
            )])
        },
        projection_output,
        false,
    )),
    spec(
        "section.read",
        "Read a section",
        "Answers the Markdown of the section `id`: everything under its heading line (subsections included), with its range and first line; `withHeading: true` includes the heading line, as `section.replace` takes it.",
        "{ id: string, withHeading?: boolean }",
        || {
            with_heading(vec![(
                "withHeading",
                json!({ "type": "boolean", "default": false, "description": "Include the heading line (left out by default, as section.replace leaves it)." }),
            )])
        },
        span_output,
        false,
    ),
    spec(
        "block.read",
        "Read a block",
        "Answers the Markdown of the block carrying the block id `blockId` (`^id`), with its range and first line.",
        "{ blockId: string }",
        || schema(&[("blockId", required(string("The block id, without the caret (^).")))]),
        span_output,
        false,
    ),
    spec(
        "property.list",
        "List the properties",
        "Lists the front-matter properties with key, value, type, writing style and lines, and reports duplicated keys and YAML it cannot read. Use it before `property.set`, `property.delete` or `property.rename`.",
        "{}",
        no_params,
        property_list_output,
        false,
    ),
    spec(
        "table.read",
        "Read a table",
        "Answers the table `id` as `cells` (row 0 the header, then the body rows, each a list of cell texts, column 0 first: `cells[row][column]` is what table.setCell {row, column} writes), each column's alignment and its first and last line.",
        "{ id: string }",
        || schema(&[("id", string(TABLE_ID)), ("table", integer(TABLE))]),
        table_read_output,
        false,
    ),
    spec(
        "link.list",
        "List links, tags and block ids",
        "Lists the note's wikilinks, Markdown links, embeds, images and URLs (each with its id, `link:4`, which link.update takes, its line and whether the target exists), tags, and block ids (`blockId`, which the block commands take); `kinds` limits the list.",
        "{ kinds?: (\"wikilink\" | \"markdown\" | \"embed\" | \"image\" | \"url\" | \"tag\" | \"blockId\")[] }",
        || {
            schema(&[(
                "kinds",
                json!({ "type": "array", "items": { "type": "string", "enum": ["wikilink", "markdown", "embed", "image", "url", "tag", "blockId"] }, "description": "Only these kinds; all by default." }),
            )])
        },
        links_output,
        false,
    ),
    private(spec(
        "task.list",
        "List tasks",
        "Lists the task items (`- [ ]`, `- [x]`) with line, text, checked and block id, in the whole note or one section.",
        "{ id?: string, heading?: string[], line?: number } (all tasks by default)",
        || with_heading(Vec::new()),
        tasks_output,
        false,
    )),
    spec(
        "text.find",
        "Find text",
        "Finds text (or a regular expression with `regex: true`) in the note's body (the front matter is not searched: read properties with `property.list`) and answers each match's `start`, `end`, line and text. The way to get the text positions `text.replace` and `comment.add` take.",
        "{ find: string, regex?: boolean, caseSensitive?: boolean, limit?: number }",
        || {
            schema(&[
                ("find", required(string("The text, or a regular expression with regex."))),
                ("regex", boolean("Read find as a regular expression (Rust syntax).")),
                ("caseSensitive", json!({ "type": "boolean", "default": true, "description": "Match case." })),
                ("limit", integer("The most matches to answer (default 100).")),
            ])
        },
        find_output,
        false,
    ),
    spec(
        "page.layout",
        "Read the page layout",
        "Answers how the note prints on `letter` or `a4` paper: the page count, the page size in points (`pageSize`), where each block lands (page, x, y, width, height in points), blocks too wide for the column, and what the pages cannot draw. Use it to check page breaks before exporting a PDF.",
        "{ paper?: \"letter\" | \"a4\", page?: number } (every page by default)",
        || {
            schema(&[
                ("paper", json!({ "type": "string", "enum": ["letter", "a4"], "default": "letter", "description": "The paper the pages print on." })),
                ("page", integer("Only the blocks placed on this page, from 1.")),
            ])
        },
        layout_output,
        false,
    ),
    private(spec(
        "file.export",
        "Export",
        "Writes the note as a standalone HTML file (the reading view with its stylesheet; `standalone: false` only the `<main>` element) or prints it to a PDF on `letter` or `a4` paper, and answers the file as base64 `data` with its size, a file name and, for a PDF, its page count and what the pages could not draw. A parameter of the other format is refused. Does not change the note.",
        "{ format: \"html\" | \"pdf\", standalone?: boolean, paper?: \"letter\" | \"a4\" }",
        || {
            schema(&[
                ("format", required(json!({ "type": "string", "enum": ["html", "pdf"], "description": "The file's format." }))),
                (
                    "standalone",
                    json!({ "type": "boolean", "default": true, "description": "Formats: html. A whole file with its stylesheet; false writes the <main> element only." }),
                ),
                (
                    "paper",
                    json!({ "type": "string", "enum": ["letter", "a4"], "default": "letter", "description": "Formats: pdf. The paper the pages print on." }),
                ),
            ])
        },
        export_output,
        false,
    )),
    private(spec(
        "file.print",
        "Print",
        "Answers the note's pages as PDF bytes (base64 `data`, as `file.export` answers a PDF) on `letter` or `a4` paper, for the host's print. Does not change the note.",
        "{ paper?: \"letter\" | \"a4\" }",
        || {
            schema(&[(
                "paper",
                json!({ "type": "string", "enum": ["letter", "a4"], "default": "letter", "description": "The paper the pages print on." }),
            )])
        },
        export_output,
        false,
    )),
    private(spec(
        "file.properties",
        "Properties",
        "Reads the note's facts (its title, words, characters, lines, headings, tasks, comment threads and size) as `facts`, `{ key, label, value }` rows. `metadata` is empty: a note's properties are its front matter, which `property.set` changes.",
        "{}",
        no_params,
        properties_output,
        false,
    )),
    private(spec(
        "file.inspect",
        "Inspect",
        "Reads the structure of the whole note: its title (the first heading), the outline with each heading's path, level and line, how many headings, words, characters, lines and printed pages it has, its tables, tasks and comment threads in short. Changes nothing.",
        "{}",
        no_params,
        inspect_output,
        false,
    )),
    private(spec(
        "file.render",
        "Picture of the note",
        "Draws the top of the note, or the lines of `target`, as the editor shows it (the column at its width, at most 4096 pixels down) as a PNG for looking at it: `scale` pixels per document pixel (1 by default, at most 2), smaller when `maxSize` (the longer side in pixels, 16 to 4096) asks for it. Answers `png` (base64), `mimeType`, `pixelWidth`, `pixelHeight` and `scale`. Changes nothing.",
        "{ target?: { id } | { objectId, path? }, scale?: number, maxSize?: number }",
        render_schema,
        render_output,
        false,
    )),
    spec(
        "text.expandVariables",
        "Expand variables",
        "Answers `markdown` with the variables (`{{title}}`, `{{date}}`, `{{time}}`, `{{date:FORMAT}}`) filled in, without changing the note; pass the result to `note.write` or `section.insert`.",
        "{ markdown: string, title?: string, date?: string }",
        || {
            schema(&[
                ("markdown", required(string("Text with {{title}}, {{date}}, {{time}} and {{date:FORMAT}} (YYYY, MM, DD, HH, mm, ss)."))),
                ("title", string("What {{title}} becomes.")),
                ("date", string("The date and time to use, ISO 8601 (2026-10-23 or 2026-10-23T14:05); now by default.")),
            ])
        },
        variables_output,
        false,
    ),
    // Text
    private(spec(
        "text.insert",
        "Insert text",
        "Inserts `text` at a text position (from 0) and answers the note's new length. Get positions from `text.find`; inserting at 0 puts text above the front matter.",
        "{ at: number, text: string, expected?: string }",
        || {
            schema(&[
                ("at", required(integer("Where to insert."))),
                ("text", required(string("The Markdown to insert."))),
                ("expected", string("What the empty range at `at` holds: \"\"; any other text fails the insert.")),
            ])
        },
        new_length,
        true,
    )),
    private(spec(
        "text.delete",
        "Delete text",
        "Deletes the text between `start` and `end` and answers the note's new length; pass `expected` (the text you mean to delete) so a stale position fails instead of deleting the wrong text.",
        "{ start: number, end: number, expected?: string }",
        || {
            schema(&[
                ("start", required(integer("Where the range starts."))),
                ("end", required(integer("Where the range ends (exclusive)."))),
                ("expected", string(EXPECTED)),
            ])
        },
        new_length,
        true,
    )),
    spec(
        "text.replace",
        "Replace text",
        "Replaces the text between `start` and `end` (text positions from 0, as text.find answers them) with `text` and answers the note's new length: `start` = `end` inserts, an empty `text` deletes. Pass `expected` with the current text so a stale range fails.",
        "{ start: number, end: number, text: string, expected?: string }",
        || {
            schema(&[
                ("start", required(integer("Where the range starts."))),
                ("end", required(integer("Where the range ends (exclusive); start to insert."))),
                ("text", required(string("The Markdown to put there; empty to delete."))),
                ("expected", string(EXPECTED)),
            ])
        },
        new_length,
        true,
    ),
    spec(
        "text.findReplace",
        "Find and replace",
        "Replaces every match of `find` in the note's body with `replace` (matches in the front matter are not counted: change properties with `property.set`); `regex` and `caseSensitive` as in `text.find`. Answers how many were replaced. To replace one match, text.find it and text.replace its range.",
        "{ find: string, replace: string, regex?: boolean, caseSensitive?: boolean }",
        || {
            schema(&[
                ("find", required(string("The text, or a regular expression with regex."))),
                ("replace", required(string("The replacement; with regex, $1 names a group."))),
                ("regex", boolean("Read find as a regular expression (Rust syntax).")),
                ("caseSensitive", json!({ "type": "boolean", "default": true, "description": "Match case." })),
            ])
        },
        find_replace_output,
        true,
    ),
    spec(
        "note.write",
        "Write the whole note",
        "Replaces the whole note with `markdown` as one undo step, rewriting only the lines that differ. Use it to write a new note; prefer section, block and text commands to change part of one.",
        "{ markdown: string }",
        || schema(&[("markdown", required(string("The note's whole new Markdown; only the lines that differ are changed.")))]),
        edited,
        true,
    ),
    // Structure
    spec(
        "section.replace",
        "Replace a section",
        "Replaces everything under the heading line of the section `id` (subsections included) with `markdown`, keeping the heading line; `withHeading: true` replaces the heading line too (then `markdown` includes it), as `section.read` with `withHeading: true` reads it.",
        "{ id: string, markdown: string, withHeading?: boolean }",
        || {
            with_heading(vec![
                ("markdown", required(string("The section's new Markdown."))),
                (
                    "withHeading",
                    json!({ "type": "boolean", "default": false, "description": "Replace the heading line too (kept by default, as section.read leaves it out)." }),
                ),
            ])
        },
        edited,
        true,
    ),
    spec(
        "section.insert",
        "Insert into a section",
        "Inserts `markdown` as a new block relative to the section `id`: before its heading, after the section and its subsections, right under the heading (`start`), or at the end of its own text before its subsections (`end`). Without `id` (and without `position`) the block goes at the end of the note.",
        "{ id?: string, position?: \"before\" | \"after\" | \"start\" | \"end\", markdown: string } (the end of the note without id)",
        || {
            with_heading(vec![
                (
                    "position",
                    one_of(
                        &["before", "after", "start", "end"],
                        "With id: before the heading, after the section, or inside it at its start or end; required with id.",
                    ),
                ),
                ("markdown", required(string("The Markdown to insert."))),
            ])
        },
        edited,
        true,
    ),
    spec(
        "section.delete",
        "Delete a section",
        "Deletes the section `id`: its heading and everything under it, subsections included.",
        "{ id: string }",
        || with_heading(Vec::new()),
        edited,
        true,
    ),
    spec(
        "section.move",
        "Move a section",
        "Moves the section `id`, with its subsections, before, after, or into the start or end of the section `to` (both ids as note_inspect lists them); a section cannot move into itself.",
        "{ id: string, to: string, position: \"before\" | \"after\" | \"start\" | \"end\" }",
        || {
            with_heading(vec![
                ("to", string("The section to move it next to or into, by its id ({\"to\": \"section:5\"}).")),
                ("toHeading", strings("The editor's: the heading to move it next to, by path.")),
                ("toLine", integer("The editor's: the heading to move it next to, by line, instead of toHeading.")),
                ("position", required(one_of(&["before", "after", "start", "end"], "Where, relative to that section."))),
            ])
        },
        edited,
        true,
    ),
    spec(
        "heading.setLevel",
        "Set a heading's level",
        "Sets the level (1 to 6) of the heading of the section `id` by rewriting only its `#` run (an underlined heading's underline); its subsections keep their own levels.",
        "{ id: string, level: number, style?: \"atx\" }",
        || {
            with_heading(vec![
                ("level", required(json!({ "type": "integer", "minimum": 1, "maximum": 6, "description": "The new level, 1 to 6." }))),
                ("style", one_of(&["atx"], "Rewrite an underlined heading as a # heading.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "block.replace",
        "Replace a block",
        "Replaces the block carrying the block id `blockId` with `markdown`, keeping its `^id` unless `markdown` sets one.",
        "{ blockId: string, markdown: string }",
        || {
            schema(&[
                ("blockId", required(string("The block id, without the caret (^)."))),
                ("markdown", required(string("The block's new Markdown; its ^id is kept unless this sets one."))),
            ])
        },
        edited,
        true,
    ),
    private(spec(
        "block.append",
        "Append a block",
        "Appends `markdown` as a new block at the end of the section `id` (subsections included), or at the end of the note without one.",
        "{ id?: string, markdown: string } (the end of the note without id)",
        || with_heading(vec![("markdown", required(string("The Markdown to add as a block of its own.")))]),
        edited,
        true,
    )),
    spec(
        "block.setId",
        "Set a block id",
        "Renames the block id `blockId` (`^id`) of a block to `to`; links to the old id are not changed. A block without an id gets one by text.replace, writing ` ^name` at the end of its last line.",
        "{ blockId: string, to: string }",
        || {
            schema(&[
                ("blockId", string("The block's id now, without the caret.")),
                ("to", required(string("The new id: letters, digits and hyphens, without the caret."))),
                ("line", integer("The editor's: the block's last line, from 1, instead of blockId: gives that block an id.")),
                ("occurrence", integer("The editor's: which of the blocks with that id, from 1.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "task.set",
        "Check or uncheck a task",
        "Checks (`checked: true`) or unchecks the task `id` (`- [ ]` / `- [x]`) and answers whether it is checked now; note_inspect lists the tasks with their ids and `checked`.",
        "{ id: string, checked: boolean }",
        || {
            schema(&[
                ("id", string("The task's id as note_inspect lists it ({\"id\": \"task:2\"}).")),
                ("checked", required(boolean("Checked (true) or not (false)."))),
                ("line", integer("The editor's: the task's line, from 1, instead of id.")),
                ("blockId", string("The editor's: the task's block id, instead of id.")),
            ])
        },
        task_set_output,
        true,
    ),
    // Properties
    spec(
        "property.set",
        "Set a property",
        "Sets a front-matter property to a string, number, boolean, null or list of strings in the key's own writing style, adding the property (and the front matter) when it is missing.",
        "{ key: string, value: string | number | boolean | null | string[] }",
        || {
            schema(&[
                ("key", required(string("A top-level property key."))),
                ("value", required(any("A string, number, boolean, null, or a list of strings."))),
                ("new", boolean("The editor's: true only adds the property: one the note has stays as it is, and changed is false.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "property.delete",
        "Delete a property",
        "Deletes the front-matter property `key` and its lines.",
        "{ key: string }",
        || {
            schema(&[
                ("key", required(string("A top-level property key."))),
                ("occurrence", integer("The editor's: which of a key written twice, from 1.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "property.rename",
        "Rename a property",
        "Renames the front-matter property `key` to `to`, changing only the key and keeping its value and place.",
        "{ key: string, to: string }",
        || schema(&[("key", required(string("The property's key now."))), ("to", required(string("The new key.")))]),
        edited,
        true,
    ),
    // Tables
    spec(
        "table.add",
        "Insert a table",
        "Inserts a new table of `rows` rows (the header row and empty body rows) and `columns` columns, with optional header cells, relative to the section `id` (`position`, `end` by default), or at the end of the note without `id`, and answers its id.",
        "{ id?: string, position?: \"before\" | \"after\" | \"start\" | \"end\", columns: number, rows?: number, header?: string[] } (the end of the note without id)",
        || {
            schema(&[
                ("id", string(SECTION_ID)),
                (
                    "position",
                    one_of(
                        &["before", "after", "start", "end"],
                        "Where, relative to the section: before its heading, after it, or inside it at its start or end; end by default.",
                    ),
                ),
                ("columns", required(json!({ "type": "integer", "minimum": 1, "maximum": 64, "description": "How many columns." }))),
                ("rows", integer("How many rows, the header row included, as table.read's cells count them: 1 is the header alone; 2 by default.")),
                ("header", strings("The header cells.")),
                ("line", integer("The editor's: insert before this line, from 1.")),
                ("heading", strings("The editor's: a heading's path, with position.")),
            ])
        },
        table_create_output,
        true,
    ),
    spec(
        "table.setCell",
        "Set a table cell",
        "Sets one cell's text in the table `id`: `row` 0 is the header and body rows count from 1, `column` counts from 0, as table.read's `cells` number them. Pass `expected` with the current text so a stale cell fails.",
        "{ id: string, row: number, column: number, text: string, expected?: string }",
        || {
            schema(&[
                ("id", string(TABLE_ID)),
                ("table", integer(TABLE)),
                ("row", required(integer("The row, 0 for the header row."))),
                ("column", required(integer("The column, from 0."))),
                ("text", required(string("The cell's new text (inline Markdown, one line)."))),
                ("expected", string("The cell's text now; the command is refused when it differs.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "table.insertRow",
        "Insert a table row",
        "Inserts a body row into the table `id` before body row `at` (1 is the first; one past the last appends) with optional `cells`.",
        "{ id: string, at: number, cells?: string[] }",
        || {
            schema(&[
                ("id", string(TABLE_ID)),
                ("table", integer(TABLE)),
                ("at", required(integer("Where the new row goes: 1 before the first body row; one past the last appends."))),
                ("cells", strings("The new row's cells.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "table.insertColumn",
        "Insert a table column",
        "Inserts a column into the table `id` at `at` (from 0; one past the last appends) with an optional header and alignment; every row gets an empty cell there.",
        "{ id: string, at: number, header?: string, align?: \"left\" | \"center\" | \"right\" | \"none\" }",
        || {
            schema(&[
                ("id", string(TABLE_ID)),
                ("table", integer(TABLE)),
                ("at", required(integer("Where the new column goes, from 0; one past the last appends."))),
                ("header", string("The new column's header.")),
                ("align", one_of(&["left", "center", "right", "none"], "The new column's alignment.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "table.deleteRow",
        "Delete a table row",
        "Deletes body row `row` (from 1) from the table `id`; the header row cannot be deleted.",
        "{ id: string, row: number }",
        || schema(&[("id", string(TABLE_ID)), ("table", integer(TABLE)), ("row", required(integer("The body row, from 1.")))]),
        edited,
        true,
    ),
    spec(
        "table.deleteColumn",
        "Delete a table column",
        "Deletes column `column` (from 0) from every row of the table `id`, header included.",
        "{ id: string, column: number }",
        || schema(&[("id", string(TABLE_ID)), ("table", integer(TABLE)), ("column", required(integer("The column, from 0.")))]),
        edited,
        true,
    ),
    spec(
        "table.moveRow",
        "Move a table row",
        "Moves body row `from` to position `to` within the table `id` (body rows count from 1).",
        "{ id: string, from: number, to: number }",
        || {
            schema(&[
                ("id", string(TABLE_ID)),
                ("table", integer(TABLE)),
                ("from", required(integer("The body row to move, from 1."))),
                ("to", required(integer("Where it ends up, from 1."))),
            ])
        },
        edited,
        true,
    ),
    spec(
        "table.moveColumn",
        "Move a table column",
        "Moves column `from` to position `to` within the table `id` (from 0), header and alignment included.",
        "{ id: string, from: number, to: number }",
        || {
            schema(&[
                ("id", string(TABLE_ID)),
                ("table", integer(TABLE)),
                ("from", required(integer("The column to move, from 0."))),
                ("to", required(integer("Where it ends up, from 0."))),
            ])
        },
        edited,
        true,
    ),
    spec(
        "table.align",
        "Align a table column",
        "Sets the alignment (left, center, right or none) of a column of the table `id` by rewriting only its cell of the delimiter row.",
        "{ id: string, column: number, align: \"left\" | \"center\" | \"right\" | \"none\" }",
        || {
            schema(&[
                ("id", string(TABLE_ID)),
                ("table", integer(TABLE)),
                ("column", required(integer("The column, from 0."))),
                ("align", required(one_of(&["left", "center", "right", "none"], "The alignment."))),
            ])
        },
        edited,
        true,
    ),
    spec(
        "table.format",
        "Format a table",
        "Rewrites the table `id` with padded cells so its columns line up in the Markdown source, keeping every cell's text.",
        "{ id: string }",
        || schema(&[("id", string(TABLE_ID)), ("table", integer(TABLE))]),
        edited,
        true,
    ),
    // Links
    spec(
        "link.insert",
        "Insert a link",
        "Inserts a link to `destination` at a text position, as a wikilink or a Markdown link, with optional display text, or as an embed with `embed: true`.",
        "{ at: number, destination: string, text?: string, style?: \"wikilink\" | \"markdown\", embed?: boolean }",
        || {
            schema(&[
                ("at", required(integer("Where to insert."))),
                ("destination", required(string("What the link points at, as the note writes it: Plan, Plan#Risks, docs/plan.md."))),
                ("text", string("The text shown (a wikilink's alias).")),
                (
                    "style",
                    json!({ "type": "string", "enum": ["wikilink", "markdown"], "default": "wikilink", "description": "[[wikilink]] or [text](markdown)." }),
                ),
                ("embed", boolean("Embed it (![[...]]) instead of linking.")),
            ])
        },
        edited,
        true,
    ),
    spec(
        "link.update",
        "Change a link",
        "Changes the destination (and the text, when given) of the link `id` (`link:4`, as note_inspect and link.list list it); nothing else of the link changes.",
        "{ id: string, destination: string, text?: string }",
        || {
            schema(&[
                ("id", string("The link's id ({\"id\": \"link:4\"}).")),
                ("destination", required(string("The new destination."))),
                ("text", string("The new text shown.")),
                ("line", integer("The editor's: the link's line, from 1, with index.")),
                ("index", integer("The editor's: which link of the line, from 0.")),
            ])
        },
        edited,
        true,
    ),
    private(spec(
        "link.retarget",
        "Retarget links to a renamed file",
        "Rewrites every link and embed to the file `from` so it points at `to`, as after a rename, and answers how many it rewrote; the host runs it.",
        "{ from: string, to: string }",
        || {
            schema(&[
                ("from", required(string("The old link destination, for example Plan or docs/plan.md."))),
                ("to", required(string("The new one."))),
            ])
        },
        retarget_output,
        true,
    )),
    // Comments (KitCommon 1.0 section 3: the ids and parameters every kit answers)
    private(spec(
        "comment.goto",
        "Go to a comment thread",
        "Selects the text the comment thread `id` is anchored to in the editor and shows it.",
        "{ id: string }",
        || schema(&[("id", required(string(THREAD_ID)))]),
        goto_output,
        false,
    )),
    private(spec(
        "comment.next",
        "Next comment thread",
        "Selects the text of the open comment thread after `id` (after the caret without it), wrapping around, and answers its id.",
        "{ id?: string }",
        || schema(&[("id", string("The thread to go on from; the caret by default."))]),
        goto_output,
        false,
    )),
    private(spec(
        "comment.previous",
        "Previous comment thread",
        "Selects the text of the open comment thread before `id` (before the caret without it), wrapping around, and answers its id.",
        "{ id?: string }",
        || schema(&[("id", string("The thread to go back from; the caret by default."))]),
        goto_output,
        false,
    )),
    private(spec(
        "view.comments",
        "Comments",
        "Shows or hides the comments panel (`value`; toggles without it) and answers whether it shows. The editor frame holds the panel.",
        "{ value?: boolean }",
        || schema(&[("value", boolean("Show (true) or hide (false); toggles without it."))]),
        shown_output,
        false,
    )),
    // Find (KitCommon 1.0 CM-S7): the editor's find bar.
    private(spec(
        "edit.find",
        "Find",
        "Finds `text` in the note's body (the front matter is the properties') and selects the match: a new query the first match from the selection's start, the same query again the one after the match shown (the one before with `backward`), wrapping around; `matchCase` and `wholeWord` as in a find bar. Answers `count` (the matches), `current` (the one shown, from 1; 0 for none) and its `start` and `end` in Unicode characters. Changes no text.",
        "{ text: string, matchCase?: boolean, wholeWord?: boolean, regex?: boolean, backward?: boolean }",
        || {
            schema(&[
                ("text", required(string("The text to find."))),
                ("matchCase", boolean("Match case; false by default.")),
                ("regex", boolean("Treat text as a regular expression. In replacements, $1 names a capture group.")),
                ("wholeWord", boolean("Only whole words; false by default.")),
                ("backward", boolean("The match before the one shown.")),
            ])
        },
        found_output,
        false,
    )),
    private(spec(
        "edit.replace",
        "Replace",
        "Replaces the match of `text` the selection holds (the one `edit.find` shows) with `replacement` and selects the next match (without one selected, selects the next and replaces nothing), or every match in the body with `all`, as one undo step. Answers `count`, `current`, `start` and `end` as `edit.find` does, and `replaced`.",
        "{ text: string, replacement: string, matchCase?: boolean, wholeWord?: boolean, regex?: boolean, all?: boolean }",
        || {
            schema(&[
                ("text", required(string("The text to find."))),
                ("replacement", required(string("The text that replaces a match."))),
                ("matchCase", boolean("Match case; false by default.")),
                ("regex", boolean("Treat text as a regular expression. In replacements, $1 names a capture group.")),
                ("wholeWord", boolean("Only whole words; false by default.")),
                ("all", boolean("Replace every match, up to 10,000; more are refused and nothing changes.")),
            ])
        },
        found_output,
        true,
    )),
    // File and history
    spec(
        "file.setLineEndings",
        "Set the line endings",
        "Sets the file's line endings to LF or CRLF and whether it starts with a byte order mark; the text is otherwise unchanged. Answers the line style the file has now.",
        "{ eol: \"lf\" | \"crlf\", bom?: boolean }",
        || {
            schema(&[
                ("eol", required(one_of(&["lf", "crlf"], "LF or CRLF for every line."))),
                ("bom", boolean("Write a UTF-8 byte order mark; unchanged by default.")),
            ])
        },
        line_endings_output,
        true,
    ),
    // The editor's commands: they act on the selection, which only the editor has (never an agent's).
    private(spec(
        "select.get",
        "Read the selection",
        "Answers the editor's selection: anchor and focus positions, the selected text, the caret's line and column, the line's text before it, and where the caret is drawn.",
        "{}",
        no_params,
        selection_output,
        false,
    )),
    private(spec(
        "select.set",
        "Set the selection",
        "Sets the editor's selection by anchor and focus positions, selects a line, puts the caret at a line and column, or at a point of the document.",
        "{ anchor?: number, focus?: number, line?: number, column?: number, x?: number, y?: number }",
        selection_schema,
        nothing,
        false,
    )),
    editor_item("edit.selectAll", "Select All", "Selects the whole note in the editor.", &["Edit"], Some("Cmd+A"), false, nothing),
    private(spec(
        "edit.cut",
        "Cut",
        "Removes the editor's selection from the note and answers its text for the clipboard.",
        "{}",
        no_params,
        cut_output,
        true,
    )),
    private(spec(
        "table.geometry",
        "Where the tables are drawn",
        "Answers where the editor draws each table's columns and rows between `top` and `bottom`, for the table widget's controls.",
        "{ top?: number, bottom?: number }",
        range_schema,
        table_geometry_output,
        false,
    )),
    private(spec(
        "code.blocks",
        "Where the code blocks are drawn",
        "Answers where the editor draws each fenced code block between `top` and `bottom`, with its language, for its copy and language controls.",
        "{ top?: number, bottom?: number }",
        range_schema,
        code_blocks_output,
        false,
    )),
    private(spec(
        "diagram.view",
        "The Mermaid diagrams to draw and where",
        "Answers the Mermaid diagrams and HTML blocks the editor still has to size, those drawn between `top` and `bottom` with their boxes, and the column width.",
        "{ top?: number, bottom?: number }",
        range_schema,
        diagrams_output,
        false,
    )),
    private(spec(
        "diagram.set",
        "A Mermaid diagram's drawn size",
        "Gives the editor a Mermaid diagram's or HTML block's drawn size, by its source, so the page reserves that space; answers whether the size changed.",
        "{ source: string, width: number, height: number }",
        diagram_schema,
        diagram_set_output,
        false,
    )),
    private(spec(
        "property.view",
        "The front matter as a properties block",
        "Answers the front matter as the editor's properties block (each row's key, kind, values and position), or null when the note shows none.",
        "{}",
        no_params,
        properties_view_output,
        false,
    )),
    private(spec(
        "image.wanted",
        "The pictures the note draws that are not loaded",
        "Answers the pictures the note draws that the editor has not loaded yet, and those drawn now, by name.",
        "{}",
        no_params,
        image_wanted_output,
        false,
    )),
    private(spec(
        "image.set",
        "Hand the note a picture's bytes",
        "Hands the editor a picture's bytes (`data`, base64) by name so the note draws it; bytes that are not a picture record it as missing.",
        "{ name: string, data: string }",
        picture_schema,
        image_set_output,
        false,
    )),
    private(spec(
        "card.wanted",
        "The file cards the note draws that are not described",
        "Answers the files the note's file cards name (an embed of another kind of file alone on its line) that the editor has not described yet, the cards drawn now, and those described as missing, by the name the note writes.",
        "{}",
        no_params,
        card_wanted_output,
        false,
    )),
    private(spec(
        "card.set",
        "Describe a file card's file",
        "Tells the note what the host knows of a file card's file, by the name the note writes: whether it exists, and the kit that opens it (its name, title and small icon as SVG markup); the card draws so.",
        "{ name: string, exists: boolean, kit?: { name: string, title: string, icon?: string } }",
        card_schema,
        card_set_output,
        false,
    )),
    private(spec(
        "select.replace",
        "Replace the selection",
        "Replaces the editor's selection with `text`; with `paste: true` it is pasted text, and an address pasted over a selection links it. With `held`, it goes to the place the editor held instead: over the text that was selected there, or after it when that text changed. With `mark`, it goes over that mark and the letters and digits typed after it, up to the caret (`/tab`), and answers whether they stood there; the person's next command is in the same undo step.",
        "{ text: string, paste?: boolean, held?: number, mark?: string }",
        replace_schema,
        nothing,
        true,
    )),
    private(spec(
        "view.width",
        "Fit the page to the visible width",
        "Sets the page to the editor's visible width (and height) so lines wrap to it, the text column at most 700 px wide or, with `fullWidth`, as wide as the page allows; answers whether that changed, the page's width and where the caret is drawn.",
        "{ width: number, height?: number, fullWidth?: boolean }",
        width_schema,
        view_width_output,
        false,
    )),
    private(spec(
        "view.scheme",
        "Paint the note in the host's color scheme",
        "Paints the note with the light or the dark palette, as the host's color scheme is; nothing moves. Answers whether that changed.",
        "{ scheme: 'light' | 'dark' }",
        scheme_schema,
        view_scheme_output,
        false,
    )),
    private(spec(
        "view.hoverOut",
        "The pointer left the note: nothing is hovered",
        "Tells the editor the pointer left the note, so no heading or item is drawn hovered.",
        "{}",
        no_params,
        nothing,
        false,
    )),
    private(spec(
        "select.where",
        "Where a character is drawn",
        "Answers where the character at text position `at` is drawn on the page (x, top and height, in document pixels).",
        "{ at: number }",
        where_schema,
        where_output,
        false,
    )),
    private(spec(
        "view.blockAt",
        "What block a point of the page is in",
        "Answers whether the page point `x`, `y` is in a callout, and whether the caret is in that callout too.",
        "{ x: number, y: number }",
        point_schema,
        block_at_output,
        false,
    )),
    private(spec(
        "view.foldProperties",
        "Fold the properties block to its heading, or open it",
        "Folds the properties block to its heading line in the editor, or opens it again; writes nothing and answers whether it is folded now.",
        "{}",
        no_params,
        fold_properties_output,
        false,
    )),
    private(spec(
        "format.math",
        "Inline math",
        "Toggles inline math (`$…$`) on the editor's selection, or on the word at the caret.",
        "{}",
        no_params,
        nothing,
        true,
    )),
    private(spec(
        "format.highlightColor",
        "Highlight in a colour",
        "Highlights the editor's selection in `color` (the coloured highlight syntax, `==🔴…==`); in a highlight of that colour the highlight goes, in another its colour changes.",
        "{ color: string }",
        highlight_color_schema,
        nothing,
        true,
    )),
    private(spec(
        "format.clear",
        "Clear formatting",
        "Removes bold, italic, strikethrough, highlight, inline code and inline math marks from the lines the editor's selection covers.",
        "{}",
        no_params,
        nothing,
        true,
    )),
    private(spec(
        "select.controlKey",
        "A macOS Control editing key",
        "Runs a macOS Control editing key (`key`, for example `a`, `e`, `k`, `t`, `o`) or Page Up and Page Down on the editor's caret, as macOS text fields do.",
        "{ key: string, shift?: boolean }",
        control_key_schema,
        nothing,
        true,
    )),
    editor_item(
        "format.bold",
        "Bold",
        "Toggles bold (`**…**`) on the editor's selection, or on the word at the caret.",
        &["Format"],
        Some("Cmd+B"),
        true,
        nothing,
    ),
    editor_item(
        "format.italic",
        "Italic",
        "Toggles italic (`*…*`) on the editor's selection, or on the word at the caret.",
        &["Format"],
        Some("Cmd+I"),
        true,
        nothing,
    ),
    editor_item(
        "format.strike",
        "Strikethrough",
        "Toggles strikethrough (`~~…~~`) on the editor's selection, or on the word at the caret.",
        &["Format"],
        Some("Cmd+Shift+K"),
        true,
        nothing,
    ),
    editor_item(
        "format.code",
        "Inline Code",
        "Toggles inline code (backticks) on the editor's selection, or on the word at the caret.",
        &["Format"],
        Some("Cmd+E"),
        true,
        nothing,
    ),
    editor_item(
        "format.highlight",
        "Highlight",
        "Toggles highlight (`==…==`) on the editor's selection, or on the word at the caret.",
        &["Format"],
        Some("Cmd+Shift+H"),
        true,
        nothing,
    ),
    editor_item(
        "format.link",
        "Link",
        "Turns the editor's selection into a Markdown link (`[text]()`) and puts the caret where its address goes (where its text goes, without a selection).",
        &["Format"],
        Some("Cmd+K"),
        true,
        nothing,
    ),
    editor_item(
        "format.paragraph",
        "Paragraph",
        "Turns the headings on the lines the editor's selection covers back into plain paragraphs.",
        &["Format", "Heading"],
        Some("Cmd+0"),
        true,
        nothing,
    ),
    editor_item(
        "format.heading1",
        "Heading 1",
        "Turns the lines the editor's selection covers into level-1 headings.",
        &["Format", "Heading"],
        Some("Cmd+1"),
        true,
        nothing,
    ),
    editor_item(
        "format.heading2",
        "Heading 2",
        "Turns the lines the editor's selection covers into level-2 headings.",
        &["Format", "Heading"],
        Some("Cmd+2"),
        true,
        nothing,
    ),
    editor_item(
        "format.heading3",
        "Heading 3",
        "Turns the lines the editor's selection covers into level-3 headings.",
        &["Format", "Heading"],
        Some("Cmd+3"),
        true,
        nothing,
    ),
    editor_item(
        "format.heading4",
        "Heading 4",
        "Turns the lines the editor's selection covers into level-4 headings.",
        &["Format", "Heading"],
        Some("Cmd+4"),
        true,
        nothing,
    ),
    editor_item(
        "format.heading5",
        "Heading 5",
        "Turns the lines the editor's selection covers into level-5 headings.",
        &["Format", "Heading"],
        Some("Cmd+5"),
        true,
        nothing,
    ),
    editor_item(
        "format.heading6",
        "Heading 6",
        "Turns the lines the editor's selection covers into level-6 headings.",
        &["Format", "Heading"],
        Some("Cmd+6"),
        true,
        nothing,
    ),
    editor_item(
        "list.bullet",
        "Bulleted List",
        "Turns the selected lines into a bulleted list (`- `), or back into paragraphs when every line is one already.",
        &["Format", "List"],
        Some("Cmd+Shift+8"),
        true,
        nothing,
    ),
    editor_item(
        "list.numbered",
        "Numbered List",
        "Turns the selected lines into a numbered list (`1. `), or back into paragraphs when every line is one already.",
        &["Format", "List"],
        Some("Cmd+Shift+7"),
        true,
        nothing,
    ),
    editor_item(
        "list.task",
        "Task List",
        "Turns the selected lines into task items (`- [ ] `), or takes the task marker away when every line has it.",
        &["Format", "List"],
        Some("Cmd+Shift+9"),
        true,
        nothing,
    ),
    editor_item(
        "list.toggleCheckbox",
        "Toggle Checkbox",
        "Checks the task items in the editor's selection, or opens them when none is open; other lines go a step: text becomes a task, a list item gets a box.",
        &["Format", "List"],
        Some("Cmd+L"),
        true,
        nothing,
    ),
    editor_item(
        "edit.indent",
        "Indent",
        "Indents every line the editor's selection covers by a tab (inside a quote, after its `>`).",
        &["Format"],
        Some("Cmd+]"),
        true,
        nothing,
    ),
    editor_item(
        "edit.outdent",
        "Outdent",
        "Takes one tab, or up to four spaces, from the start of every line the editor's selection covers.",
        &["Format"],
        Some("Cmd+["),
        true,
        nothing,
    ),
    editor_item("edit.moveLineUp", "Move Line Up", "Moves the lines the editor's selection covers up by one line.", &["Edit"], None, true, nothing),
    editor_item(
        "edit.moveLineDown",
        "Move Line Down",
        "Moves the lines the editor's selection covers down by one line.",
        &["Edit"],
        None,
        true,
        nothing,
    ),
    editor_item(
        "edit.deleteParagraph",
        "Delete Paragraph",
        "Deletes the lines the editor's selection covers (the caret's line without a selection).",
        &["Edit"],
        Some("Cmd+D"),
        true,
        nothing,
    ),
    editor_item(
        "format.comment",
        "Comment",
        "Wraps the editor's selection (or the word at the caret) in a Markdown comment (`%%…%%`) hidden when the note is read, or takes the comment away.",
        &["Format"],
        Some("Cmd+/"),
        true,
        nothing,
    ),
    editor_item(
        "format.quote",
        "Quote",
        "Turns the selected lines into a block quote (`> `), or back into paragraphs when every line is quoted already.",
        &["Format"],
        Some("Cmd+Shift+."),
        true,
        nothing,
    ),
    editor_item(
        "format.headingUp",
        "Promote Heading",
        "Raises the headings the editor's selection covers by one level (for example `###` to `##`); a plain line becomes a level-6 heading.",
        &["Format", "Heading"],
        Some("Cmd+Shift+["),
        true,
        nothing,
    ),
    editor_item(
        "format.headingDown",
        "Demote Heading",
        "Lowers the headings the editor's selection covers by one level (for example `##` to `###`); a level-6 heading becomes a paragraph.",
        &["Format", "Heading"],
        Some("Cmd+Shift+]"),
        true,
        nothing,
    ),
    editor_item(
        "view.fold",
        "Fold Heading",
        "Folds or opens the heading, or the list item with children, on the editor caret's line; answers how many are folded.",
        &["View"],
        Some("Cmd+Alt+["),
        false,
        folds,
    ),
    editor_item(
        "view.foldAll",
        "Fold All Headings",
        "Folds every heading and every list item with children in the editor; answers how many are folded.",
        &["View"],
        None,
        false,
        folds,
    ),
    editor_item("view.unfoldAll", "Unfold All", "Opens every fold in the editor; answers that none is folded.", &["View"], None, false, folds),
    editor_item(
        "view.foldMore",
        "Fold More",
        "Folds the innermost open heading or list item around the editor's caret; answers how many are folded.",
        &["View"],
        None,
        false,
        folds,
    ),
    editor_item(
        "view.foldLess",
        "Fold Less",
        "Opens the outermost folded heading or list item around the editor's caret; answers how many are folded.",
        &["View"],
        None,
        false,
        folds,
    ),
    editor_item(
        "edit.selectSection",
        "Select Section",
        "Selects the whole section under the heading above the editor's caret.",
        &["Edit"],
        None,
        false,
        nothing,
    ),
    editor_item(
        "edit.sortLines",
        "Sort Lines",
        "Sorts the lines the editor's selection covers alphabetically, ignoring case.",
        &["Edit"],
        None,
        true,
        nothing,
    ),
    editor_item(
        "edit.trimWhitespace",
        "Trim Trailing Spaces",
        "Removes trailing spaces and tabs from the lines the editor's selection covers.",
        &["Edit"],
        None,
        true,
        nothing,
    ),
    editor_item(
        "wikilink.insert",
        "Wikilink",
        "Wraps the editor's selection in a wikilink (`[[…]]`), or inserts an empty one to type a note name into.",
        &["Insert"],
        None,
        true,
        nothing,
    ),
    editor_item(
        "embed.insert",
        "Embed",
        "Wraps the editor's selection in an embed (`![[…]]`), or inserts an empty one.",
        &["Insert"],
        None,
        true,
        nothing,
    ),
    editor_item(
        "image.insert",
        "Image",
        "Inserts a Markdown image (`![…]()`) at the editor's caret, the selection as its alt text.",
        &["Insert"],
        None,
        true,
        nothing,
    ),
    editor_item("tag.insert", "Tag", "Inserts a tag sign (`#`) before the editor's selection to type a tag into.", &["Insert"], None, true, nothing),
    editor_item(
        "table.insert",
        "Table",
        "Inserts an empty two-column table (header, delimiter and one body row) at the editor's caret.",
        &["Insert"],
        None,
        true,
        nothing,
    ),
    editor_item(
        "mathBlock.insert",
        "Math Block",
        "Puts the lines the editor's selection covers between `$$` fences, or inserts an empty math block.",
        &["Insert"],
        None,
        true,
        nothing,
    ),
    with_callout_kind(editor_item(
        "callout.insert",
        "Callout",
        "Puts the lines the editor's selection covers in a callout of `kind` (`> [!TIP]`), or starts a new one there; without `kind`, a note callout (`> [!NOTE]`), a new one with a title and contents.",
        &["Insert"],
        None,
        true,
        nothing,
    )),
    editor_item(
        "footnote.insert",
        "Footnote",
        "Inserts a footnote reference at the editor's caret and its definition at the end of the note, the caret there.",
        &["Insert"],
        None,
        true,
        nothing,
    ),
    with_utc_offset(editor_item(
        "date.insert",
        "Date",
        "Puts today's local date (YYYY-MM-DD) in place of the editor's selection.",
        &["Insert"],
        None,
        true,
        nothing,
    )),
    with_utc_offset(editor_item(
        "timestamp.insert",
        "Date and Time",
        "Puts the current local date and time (YYYY-MM-DD HH:mm) in place of the editor's selection.",
        &["Insert"],
        None,
        true,
        nothing,
    )),
    editor_item(
        "codeBlock.insert",
        "Code Block",
        "Puts the lines the editor's selection covers between ``` fences, or inserts an empty code block.",
        &["Insert"],
        Some("Cmd+Shift+C"),
        true,
        nothing,
    ),
    editor_item("rule.insert", "Horizontal Rule", "Inserts a horizontal rule (`---`) at the editor's caret.", &["Insert"], None, true, nothing),
    // Undo scopes (KitModel 1.1 M12a, engine rule E14a): an agent's undo takes back only its own steps.
    Spec {
        menu: Some(&["Edit"]),
        shortcut: Some("Cmd+Z"),
        ..spec(
            "edit.undo",
            "Undo",
            "Takes back the caller's last edit (the person's or, with `scope: \"agent\"`, the agent's) without touching the other's edits; answers whether there was one.",
            "{ scope?: \"person\" | \"agent\" }",
            undo_schema,
            history,
            true,
        )
    },
    Spec {
        menu: Some(&["Edit"]),
        shortcut: Some("Cmd+Shift+Z"),
        ..spec(
            "edit.redo",
            "Redo",
            "Applies again the edit the caller's last undo took back, in the same scope as `edit.undo`; answers whether there was one.",
            "{ scope?: \"person\" | \"agent\" }",
            redo_schema,
            history,
            true,
        )
    },
];

/// No parameters.
fn no_params() -> Value {
    schema(&[])
}

fn selection_schema() -> Value {
    schema(&[
        ("anchor", integer("Where the selection starts, in Unicode characters; or give line, or x and y.")),
        ("focus", integer("Where it ends (the caret); anchor by default.")),
        ("line", integer("Or a line, from 1: selects it, or with column puts the caret there.")),
        ("column", integer("With line: the column, from 1, in Unicode characters (at most the line's end).")),
        ("x", px(json!({ "type": "number", "description": "Or a point of the document (with y), in document pixels: the caret goes there." }))),
        ("y", px(json!({ "type": "number", "description": "With x: the point's y, in document pixels." }))),
    ])
}

fn card_schema() -> Value {
    let kit = object(&[
        ("name", required(string("The kit's short name, as Tessera's kit icons are named (`motion`)."))),
        ("title", required(string("The kit's title (`Motion`)."))),
        ("icon", string("The kit's small icon, SVG markup.")),
    ]);
    schema(&[
        ("name", required(string("The file's name as the note writes it."))),
        ("exists", required(boolean("Whether the workspace has the file."))),
        ("kit", described(kit, "The kit that opens files of its kind; none when no kit does.")),
    ])
}

fn picture_schema() -> Value {
    schema(&[("name", required(string("The picture's name as the note writes it."))), ("data", required(string("Its bytes, base64.")))])
}

fn diagram_schema() -> Value {
    schema(&[
        ("source", required(string("The diagram's source: the code between its fences."))),
        ("width", required(px(json!({ "type": "number", "description": "Its drawn width in document pixels." })))),
        ("height", required(px(json!({ "type": "number", "description": "Its drawn height in document pixels." })))),
    ])
}

fn range_schema() -> Value {
    schema(&[
        ("top", json!({ "type": "number", "description": "Only tables below this document height." })),
        ("bottom", json!({ "type": "number", "description": "Only tables above this document height." })),
    ])
}

fn width_schema() -> Value {
    schema(&[
        ("width", required(px(json!({ "type": "number", "description": "The visible width in document pixels." })))),
        ("height", px(json!({ "type": "number", "description": "The visible height in document pixels: the room below the note is half of it." }))),
        ("fullWidth", boolean("Whether the text column fills the page between its side margins; no by default.")),
    ])
}

fn scheme_schema() -> Value {
    schema(&[("scheme", required(one_of(&["light", "dark"], "The host's color scheme.")))])
}

fn highlight_color_schema() -> Value {
    schema(&[("color", required(one_of(&["red", "orange", "yellow", "green", "blue", "purple"], "The highlight's colour.")))])
}

fn control_key_schema() -> Value {
    schema(&[
        ("key", required(string("The letter (a, e, b, f, p, n, v, d, h, k, o, or t), or pageUp or pageDown."))),
        ("shift", boolean("With Shift (Page Up and Page Down extend the selection).")),
    ])
}

fn point_schema() -> Value {
    schema(&[
        ("x", required(px(json!({ "type": "number", "description": "Across, in document pixels." })))),
        ("y", required(px(json!({ "type": "number", "description": "Down, in document pixels." })))),
    ])
}

fn where_schema() -> Value {
    schema(&[("at", required(integer("The character, from 0, in Unicode characters.")))])
}

fn replace_schema() -> Value {
    schema(&[
        ("text", required(string("The text that replaces the selection."))),
        ("paste", boolean("Plain text the person pasted: an address over a selection links it.")),
        ("held", integer("A place the editor held (`holdSelection`), to put the text at instead of the selection.")),
        (
            "mark",
            string("A mark at a line's start or after a space (`/`): the text goes over it and what was typed after it, instead of the selection."),
        ),
    ])
}

/// Whether the editor runs `id` itself, on its selection.
pub fn is_editor(id: &str) -> bool {
    id.starts_with("select.")
        || id.starts_with("format.")
        || id.starts_with("list.")
        || matches!(
            id,
            "wikilink.insert"
                | "embed.insert"
                | "image.insert"
                | "tag.insert"
                | "table.insert"
                | "mathBlock.insert"
                | "callout.insert"
                | "footnote.insert"
                | "date.insert"
                | "timestamp.insert"
                | "codeBlock.insert"
                | "rule.insert"
                | "edit.selectAll"
                | "edit.cut"
                | "edit.selectSection"
                | "edit.sortLines"
                | "edit.trimWhitespace"
                | "edit.indent"
                | "edit.outdent"
                | "edit.moveLineUp"
                | "edit.moveLineDown"
                | "edit.deleteParagraph"
                | "code.blocks"
                | "diagram.view"
                | "diagram.set"
                | "property.view"
                | "table.geometry"
                | "view.width"
                | "view.scheme"
                | "view.hoverOut"
                | "view.fold"
                | "view.foldAll"
                | "view.unfoldAll"
                | "view.foldMore"
                | "view.foldLess"
                | "view.blockAt"
                | "view.foldProperties"
                | "image.wanted"
                | "image.set"
                | "card.wanted"
                | "card.set"
                | "edit.find"
                | "edit.replace"
                | "comment.goto"
                | "comment.next"
                | "comment.previous"
                | "view.comments"
        )
}

/// `edit.undo`'s parameters: the undo scope, else the scope of the origin it runs as.
fn undo_schema() -> Value {
    schema(&[(
        "scope",
        one_of(
            &["person", "agent"],
            "Whose last step to undo: the person's or the agent's. By default the scope of whoever runs it (an agent undoes only its own steps).",
        ),
    )])
}

fn redo_schema() -> Value {
    schema(&[(
        "scope",
        one_of(&["person", "agent"], "Whose last undone step to redo: the person's or the agent's. By default the scope of whoever runs it."),
    )])
}

/// The commands only the editor or the host runs, which kit.json declares `agent.editorOnly`.
pub fn excluded() -> Vec<&'static str> {
    SPECS.iter().filter(|spec| !spec.agent).map(|spec| spec.id).collect()
}

/// Every command, with whether it can run now.
pub fn list(can_undo: bool, can_redo: bool, read_only: bool) -> Vec<KitCommand> {
    SPECS
        .iter()
        .map(|spec| {
            // Undo and Redo stay enabled: kit-editor's editor also undoes steps the engine does not hold
            // (a merged draft is a script step of its model), and an undo with nothing to take back
            // answers `done: false`.
            let _ = (can_undo, can_redo);
            let enabled = !(spec.mutates && read_only);
            let addresses = crate::premise::addresses(spec.id);
            KitCommand {
                id: spec.id.into(),
                title: spec.title.into(),
                menu: spec.menu.map(|menu| menu.iter().map(|item| (*item).to_owned()).collect()),
                shortcut: spec.shortcut.map(str::to_owned),
                params: Some(spec.params.into()),
                schema: Some((spec.schema)()),
                description: spec.description.into(),
                output_schema: Some((spec.output)()),
                keywords: Vec::new(),
                mutates: spec.mutates,
                enabled,
                targets: addresses.and_then(|addresses| addresses.targets),
                objects: addresses.map_or(&[], |addresses| addresses.objects),
                object_types: addresses.map_or(&[], |addresses| addresses.object_types),
                places: addresses.map_or(&[], |addresses| addresses.places),
                ..Default::default()
            }
        })
        .chain(comments())
        .collect()
}

/// What an agent has to give to name an object, by command. The editor may name the same object by
/// its heading path, line or number, which kit.json keeps from agents (`agent.editorOnly`
/// `<command>#<parameter>`), so its catalogue lists the id as one of several ways.
const AGENT_IDS: &[(&str, &[&str])] = &[
    ("block.setId", &["blockId"]),
    ("heading.setLevel", &["id"]),
    ("link.update", &["id"]),
    ("section.delete", &["id"]),
    ("section.move", &["id", "to"]),
    ("section.read", &["id"]),
    ("section.replace", &["id"]),
    ("table.align", &["id"]),
    ("table.deleteColumn", &["id"]),
    ("table.deleteRow", &["id"]),
    ("table.format", &["id"]),
    ("table.insertColumn", &["id"]),
    ("table.insertRow", &["id"]),
    ("table.moveColumn", &["id"]),
    ("table.moveRow", &["id"]),
    ("table.read", &["id"]),
    ("table.setCell", &["id"]),
    ("task.set", &["id"]),
];

/// Lists the ids of [`AGENT_IDS`] as required: for a process that serves agents.
pub fn require_agent_ids(commands: &mut [KitCommand]) {
    for command in commands {
        let ids = AGENT_IDS.iter().find(|(id, _)| *id == command.id).map_or(&[][..], |(_, ids)| *ids);
        for id in ids {
            if let Some(member) = command.schema.as_mut().and_then(|schema| schema.get_mut(*id)).and_then(Value::as_object_mut) {
                member.insert("required".into(), Value::Bool(true));
            }
        }
    }
}

/// The comment commands, kition-sdk's one implementation (`kition_kit::comments`) with the note's
/// anchor ([`crate::anchors::NoteAnchors`]), after the catalogue's own.
fn comments() -> Vec<KitCommand> {
    kition_kit::comments::commands(&crate::anchors::NoteAnchors::default())
        .into_iter()
        .map(|mut command| {
            // Every parameter says what it is in one sentence, as the catalogue's own do.
            for member in command.schema.as_mut().and_then(Value::as_object_mut).into_iter().flat_map(|members| members.values_mut()) {
                if let Some(description) = member.get_mut("description")
                    && let Some(text) = description.as_str().filter(|text| !text.ends_with('.'))
                {
                    *description = Value::String(format!("{text}."));
                }
            }
            let addresses = crate::premise::addresses(&command.id);
            command.places = addresses.map_or(&[], |addresses| addresses.places);
            // A thread whose text is gone says so (KitCommon CM-C4); its range is where it was.
            if command.id == "comment.list"
                && let Some(thread) = command.output_schema.as_mut().and_then(|schema| schema.pointer_mut("/properties/threads/items/properties"))
                && let Some(members) = thread.as_object_mut()
            {
                members.insert(
                    "orphaned".into(),
                    boolean("True when the text it was anchored to is no longer in the note; its range is where that text was."),
                );
                command
                    .description
                    .push_str(" A thread on text keeps its range on that text as the note changes; one whose text is gone is `orphaned`.");
            }
            command
        })
        .collect()
}

/// The refusal an agent is given for a member `command` does not take, in kition-sdk's words
/// (`kition_kit::schema::refuse_unoffered`, the same that kition-headless answers): it names only
/// the members an agent is offered (without those kit.json keeps for a person, `agent.editorOnly`
/// `<command>#<parameter>`, and those kition-sdk keeps from agents in every kit,
/// `kition_kit::schema::AGENT_CLOSED`) and the one written form (`agent.editorOnly` `<command>#*`
/// when kit.json declares it, else the command with its offered members).
pub fn agent_refusal(command: &str, schema: &Value, params: &Value) -> Option<String> {
    let (withheld, form) = kition_kit::schema::agent_withheld(manifest_agent(), command);
    let withheld: Vec<&str> = withheld.iter().map(String::as_str).collect();
    kition_kit::schema::refuse_unoffered(command, schema, params, &withheld, form.as_deref()).err()
}

/// kit.json's `agent` object.
fn manifest_agent() -> &'static Value {
    static AGENT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        serde_json::from_str::<Value>(include_str!("../../../kit.json"))
            .ok()
            .and_then(|manifest| manifest.get("agent").cloned())
            .unwrap_or(Value::Null)
    })
}

/// The commands of the note's own catalogue an agent runs (agent-interface standard, section 4:
/// the kit's own check is an allow-list). Every command is here, in [`AGENT_SHARED`] or in
/// kit.json's `agent.editorOnly`, exactly once; a command new to the catalogue is a person's until
/// it is listed here, and the kit refuses an agent's call of it ([`refuse_unoffered`]).
pub const AGENT_COMMANDS: &[&str] = &[
    "text.read",
    "section.read",
    "block.read",
    "property.list",
    "table.read",
    "link.list",
    "text.find",
    "page.layout",
    "text.expandVariables",
    "text.replace",
    "text.findReplace",
    "note.write",
    "section.replace",
    "section.insert",
    "section.delete",
    "section.move",
    "heading.setLevel",
    "block.replace",
    "block.setId",
    "task.set",
    "property.set",
    "property.delete",
    "property.rename",
    "table.add",
    "table.setCell",
    "table.insertRow",
    "table.insertColumn",
    "table.deleteRow",
    "table.deleteColumn",
    "table.moveRow",
    "table.moveColumn",
    "table.align",
    "table.format",
    "link.insert",
    "link.update",
    "file.setLineEndings",
    "edit.undo",
    "edit.redo",
];

/// The shared commands an agent runs, listed by name: kition-sdk's comment commands
/// (`kition_kit::comments`), all seven, as in every kit (KitCommon CM-C2a).
pub const AGENT_SHARED: &[&str] =
    &["comment.list", "comment.add", "comment.reply", "comment.edit", "comment.resolve", "comment.move", "comment.delete"];

/// Whether an agent's call of `command` reaches the note: a command of [`AGENT_COMMANDS`] or
/// [`AGENT_SHARED`].
pub fn offered_to_agents(command: &str) -> bool {
    AGENT_COMMANDS.contains(&command) || AGENT_SHARED.contains(&command)
}

/// Refuses an agent's call of a command neither offered to agents nor shared, before it runs:
/// naming what an agent uses instead when kit.json's `agent.editorOnly` says it.
pub fn refuse_unoffered(command: &str) -> Result<(), String> {
    if offered_to_agents(command) {
        return Ok(());
    }
    match manifest_agent().pointer("/editorOnly").and_then(|closed| closed.get(command)).and_then(Value::as_str) {
        Some(instead) => Err(format!("unknown-command: `{command}` is the editor's, not an agent's command: use {instead}")),
        None => Err(format!("unknown-command: `{command}` is not offered to agents: note_commands lists the commands an agent runs")),
    }
}

/// The one form for a member another kit or an earlier note took, said in the refusal (nothing is
/// taken under the other name).
pub fn slip(command: &str, params: &Value) -> Option<&'static str> {
    let given = |name: &str| params.get(name).is_some();
    match command {
        "task.set" if given("done") => Some("a task's state is `checked`: {\"id\": \"task:2\", \"checked\": true}"),
        "comment.add" | "comment.move" if ["quote", "heading", "line", "occurrence"].into_iter().any(given) => Some(
            "a comment's place is its `anchor`: {\"anchor\": {\"range\": {\"start\": 10, \"end\": 18}}} (text.find gives the positions), or {\"anchor\": {\"ids\": [\"note\"]}} for the whole note",
        ),
        "table.add" if given("cells") => {
            Some("a new table is `columns`, `rows` (the header row counted) and `header`; table.setCell writes its cells")
        }
        _ => None,
    }
}

pub fn is_known(id: &str) -> bool {
    SPECS.iter().any(|spec| spec.id == id) || kition_kit::comments::COMMANDS.contains(&id)
}

pub fn mutates(id: &str) -> bool {
    SPECS.iter().any(|spec| spec.id == id && spec.mutates) || kition_kit::comments::WRITES.contains(&id)
}
