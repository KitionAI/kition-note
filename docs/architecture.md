# Note kit design: schema `kit.note` v1, commands, `note_check`, editor, export

## 1. Overview

This is the design reference of the Note kit: the KDM schema, the commands with their parameters,
the `note_check` catalogue, the editor on the engine, and previews and export.

- The kit is a Rust engine implementing kition-sdk's `KitDocument` over `kition_kit::session`
  (engine contract 2), compiled to WebAssembly for the page and built as the headless
  `kition-note` executable for agents. The editor is the kit's own `web/` on
  `@kition/sdk/editor`, shown by the host in a frame.
- **The stored text is the file.** Open and save without an edit is byte-identical; an edit
  changes only the bytes it is about. Markdown is never regenerated from a parse.
- **Comments are not written into the `.md`.** They are KDM objects of the KDM state the host stores.
- Kits reach other files only through handles the host lends; requests carry no path-shaped
  strings. An agent never replaces an existing file except through a draft the person merges.

Names: package `kition-note-ui`, crate `kition-note-kit`, module `kition_note_kit`, class
`NoteDocument`, headless executable `kition-note`.

## 2. KDM schema `kit.note` v1

### 2.1 Schema

```json
{
  "kdm": 1,
  "kit": "kit.note",
  "schemaVersion": 1,
  "root": "Note",
  "types": {
    "Note": {
      "fields": {
        "body": { "kind": "text" },
        "eol":  { "kind": "enum", "values": ["lf", "crlf", "mixed"], "optional": true },
        "bom":  { "kind": "boolean", "optional": true }
      }
    },
    "CommentThread": "<kition_kdm::comment::COMMENT_THREAD_TYPE_JSON>",
    "Comment":       "<kition_kdm::comment::COMMENT_TYPE_JSON> + mentions: COMMENT_MENTIONS_FIELD_JSON"
  }
}
```

The two comment types are inserted verbatim from kition-sdk `crates/kition-kdm/src/comment.rs`, the shared comment types of every kit, with `Comment`'s field `mentions` (`COMMENT_MENTIONS_FIELD_JSON`, the people a comment mentions, KitCommon CM-C13); `model/schema.json` is generated from the Rust constants and a test keeps them equal.

| Field | Kind | Meaning | Who writes it |
|---|---|---|---|
| `Note.body` | `text`, no marks | The whole file as text, without a byte order mark. Line endings are `\n` when the file used one style; a file with mixed endings or a lone CR keeps every `\r` exactly where it was | Every text command; import as a `system` change |
| `Note.eol` | `enum` `lf` \| `crlf` \| `mixed`, optional (absent = `lf`) | How `\n` in `body` is written: `lf` as is, `crlf` as `\r\n`, `mixed` as is (the `\r` characters are in `body`) | Import (from the file), `file.setLineEndings` |
| `Note.bom` | `boolean`, optional (absent = `false`) | Write a UTF-8 byte order mark first | Import, `file.setLineEndings` |
| `CommentThread`, `Comment` | reserved types | Comment threads beside the content (section 2.4) | `comment.*` commands |

Exporting the file is `bom ? EF BB BF : ""` followed by `body` with `\n` → `\r\n` when `eol` is `crlf`. Nothing else is derived; there is no serialiser. `eol` and `bom` are independent: any combination is valid.

### 2.2 Why the file stays one text field (no block objects)

| Option | Round trip | Changes | Cost |
|---|---|---|---|
| **One `text` field holding the file (chosen)** | Byte-identical by construction: export writes the stored characters back | Text inserts and deletes at character positions, taken in order on one line of versions (2.7); a draft merges only if the note's text did not change meanwhile (a text both sides changed collides) | Structure is a derived index: the engine re-parses changed regions (source-positioned) |
| Block objects (`Paragraph`, `Heading`, `Table`, `Cell` …) with marks | Every save regenerates Markdown from objects: spacing, list markers, table padding, YAML style, escapes and HTML must all be reproduced; byte identity needs a lossless concrete-syntax tree in the KDM | A structural edit (splitting a paragraph, moving a cell) changes several objects, with rules per block kind for each edit and each draft merge | A serialiser and a fidelity suite |
| Text plus a stored index (heading ids, table objects kept in sync) | Byte-identical | Every text change must update the stored index too, or the index disagrees with the text and needs repair rules | Two sources of truth for one fact |

Structure is therefore never stored. Headings, sections, tables, properties, links, tasks and block ids are what the Markdown index (`crates/engine/markdown`) finds in `body`; commands edit the exact source span of what they address (section 3).

### 2.3 Line style and bytes

| | `kit.note` | Reason |
|---|---|---|
| Line style | `eol`, `bom` registers | A co-editor, a headless agent or a restored checkpoint that never read the file must write it in the file's style |
| Final newline | Not recorded | It is a character of `body` |
| Mixed endings, lone CR | Kept in `body` | Byte identity for every file |
| Invalid UTF-8 | Refused for editing: the note opens read-only and `check` reports `note.invalid-utf8` | Never write bytes the person did not have |
| Comment types | kition-sdk's `kition_kdm::comment` constants | One definition for every kit |

### 2.4 Comments: where they live

- Threads are KDM objects of the KDM state, so they go in the same ordered changes as the text (2.7) and travel with them through `kdmState/export` and `kdmState/import`; a commenter role may write only them.
- **The `.md` never holds them.** Their home is the document's comments part (`comments.json`, Kit UI protocol UI-R8), which the host stores with the KDM state in one commit: `kit.json` declares `.md` and `.markdown` in `collaboration.comments.home`, so the editor writes the part with `role: "home"`, and on opening the engine brings the KDM state's threads in line with it (`reconcileComments`). A note opened without its KDM state gets its threads back from the part.
- Anchors are `{ ids: [<Note id>], field: "body", range: { start, end }, quote }`, or `{ ids: [<Note id>], field: "body", label? }` for the whole note (the editor names such a thread's place in `label`). All comment commands run in the Rust engine, so stored ranges are always **Unicode scalar** offsets; the editor converts for display. Every write moves the threads' anchors with its edits in the same step (`carry_anchors` in `bindings/wasm/src/run.rs`): text written before a thread moves it, text written inside widens it, text written right at an edge stays outside, a part deleted narrows it, and its `quote` becomes the text it covers now. When all of its text is gone the thread is kept with the quote it had on an empty range, and `comment.list` says `orphaned` (it is not moved to the same words elsewhere); an undo takes the anchor back with the text. A thread whose range no longer holds its quote (another KDM state's change) is found again by its `quote` nearest to the stored range; a file changed while the note was closed is diffed, and each thread is found by its quote or follows what is left of its text.
- In the editor the comments are KitCommon 1.0's: the editor frame's comments button and panel (Tessera's `CommentsPanel` and `CommentThread`) over `comment.list`, `comment.add`, `comment.reply`, `comment.edit`, `comment.resolve`, `comment.delete` and `comment.goto`, and Tessera's `CommentMarker` at the start of each open thread's text, which the engine tints (`web/src/CommentMarks.tsx`). New Comment starts a thread on the selection from the panel's New, Insert, the context menu, Mod+Alt+M, and the New Comment button the selection shows in the margin beside it (`SelectionBar`, also to a person who may only comment); with nothing selected it is on the word at the caret, which it selects, and only where the caret touches no word on the whole note, labelled so. Insert also has Previous comment and Next comment (`comment.previous`, `comment.next`). The flag at a thread's start opens the thread beside it; a press on the thread's tinted text puts the caret there and opens the thread in the margin beside it with the keyboard left in the note (with the panel open, the thread is selected there too). The selected, open or hovered thread's text is tinted stronger over the engine's tint. A thread whose text is gone has no marker; the panel lists it. A thread is a leased object (`thread:{objectId}`): a change to it from the panel or an agent takes the thread's lease first (`web/src/useNote.ts`), and a lease another person holds refuses it with a notice naming them.
- **A host that keeps threads itself** (Kit UI protocol capability `comment-anchors`) gets none of these: the editor lists `comment-anchors`, a selection's Comment (selection bar, context menu, Mod+Alt+M) sends `host/service` `comment.create` with the anchor `{ ids: ["note"], range: { start, end }, quote }` (scalar offsets of `body`, the quote at most 500 characters), and the kit's own threads are none. The editor marks each open thread of `comments/show` (a tint over its text from `presenceLocate`, Tessera's `CommentMarker` at its start) and sends `comments/activated` on a marker's click. The host stores an anchor as it was made, so the editor keeps it on the text (`web/src/commentAnchors.ts`): while the note is open each range moves through every change (the common start and end of the text before and after), and an arriving anchor is found by its quote nearest to its range; `comments/locate` answers from the same ranges. `comment.create` is served only to a person with comment rights, so a viewer is offered no Comment; a read-only person selects with the mouse through `select.set` (`web/src/readOnlySelect.ts`), since kit-editor refuses the text tool's gestures there.
- Headless: the executable serves the KDM state methods (`model.open`, `model.import`, `model.export`, `model.save`), so a host that stores the KDM state can give the agent the same threads.

### 2.5 Identity, open and save

| Step | Behaviour |
|---|---|
| Open a file with no stored KDM state | `import`: a new KDM state (new document UUID) created with `body`, `eol`, `bom` in its creating `system` change; the body is inserted in pieces of about 16 KB, last first, for edit cost |
| Open a file with its stored KDM state | Load the KDM state, then merge what the file holds that the KDM state does not as one `system` change (patience line diff refined per line, with a work budget; `crates/formats/markdown-file/src/merge.rs`); a file changed on disk while unsaved edits exist merges the same way and never overwrites them |
| Save | Export as in 2.1; the host writes the `.md` and stores the KDM state |
| `model.open` (headless, used by drafts) | Implemented; never falls back to an empty document |
| Invalid UTF-8 | The engine keeps the original bytes, shows a lossy text read-only, refuses every mutating command with `read-only`, and saves the original bytes unchanged |

### 2.6 Positions

**Every command that takes or returns a text position counts Unicode characters** (Unicode scalar values, the KDM's unit); there is no other way to count. A TypeScript caller that holds UTF-16 offsets converts them itself. A position past the end of the text is `out-of-range`. Agents are steered away from raw offsets towards addresses (heading path, block id, property key, table coordinates, quote, line, object id).

### 2.7 Live co-editing

Hosts with KDM state storage negotiate `live-editing` with the Note engine. Each editor starts at the same checkpoint. After a local action the host exports the pending changes and acknowledges the exact batch the server accepts. On receipt the engine applies the ordered batch and rebases the local pending text. Two people can insert at the same gap in a paragraph. The agreed insertion comes first and both survive. Each person's Undo submits an inverse of their own step. Draft review keeps its conflict rules.

| Edit | Lease scope |
|---|---|
| Typing, formatting, table commands and front matter properties | None. Each command edits characters in the single `Note.body` field. Sections, tasks, tables, links and properties are projections of that field. |
| `file.setLineEndings` | `note` covers the root's line-ending and byte-order-mark attributes. |
| Replying, moving an anchor, resolving, reopening or deleting a comment | `thread:{objectId}` covers the existing thread, its anchor and its comment list. Deleting the last comment also removes the thread. Creating a new thread allocates fresh IDs. |

A remote change moves the local caret, both selection ends and folds with the source text. The open canvas retains its viewport and composition field. A property editor or comment composer closes when its target is removed.

A viewer or editor shares a selection, a caret and both ends of a text range. Offsets count Unicode scalar values. The engine locates body positions, wrapped line fragments, the note, projected objects and comment anchors in the local layout. The SDK overlay draws names, carets, selections, held objects and read-only history outlines in the colours assigned by the host. The overlay follows the viewport. Saving, exporting, printing and rendering previews use the document engine.


## 3. Commands

### 3.1 Conventions (every command)

- **One command, one transaction**, with the caller's origin: `person` from the editor, `agent` from `note_run`, `system` for imports, merges and the host's rename retargeting.
- **Positions** count Unicode characters, section 2.6. Ranges are `start`, `end` (end exclusive).
- **Addresses** (preferred by agents):

  | Address | Type | Meaning |
  |---|---|---|
  | `heading` | array of strings | Heading path from the top, each element a heading's plain text (inline Markdown removed, trimmed): `["Plan", "Risks"]`. Two sibling headings with the same text answer `ambiguous` with their lines; use `line` then |
  | `line` | integer, from 1 | A line of the current text (after the change that produced it) |
  | `section`, `task` | string | An object id from `projection.read` (`section:3`, `task:2`), which follows its object through edits while the note is open |
  | `blockId` | string | An Obsidian block id (`^risk-1`), without the caret |
  | `key` | string | A top-level frontmatter key |
  | `table` | integer, from 0 | A table's index in document order, as `table.read`, `note_inspect` and `task.list` number them |
  | `row`, `column` | integers, from 0 | `row` 0 is the header row, 1… the body rows (the delimiter row is not addressable); `column` from the left |
  | `quote` | string | Text to find; the first occurrence unless `occurrence` (from 1) is given |

- **Stale-range guard**: every command that edits a range or a table cell from positions computed earlier takes `expected` (the source text the caller believes is there) and refuses with `stale` when the text differs, so a stale position fails instead of changing the wrong text.
- **Minimal span**: a command rewrites only the source span of what it addresses and keeps the surrounding style (table padding and outer pipes, list markers, YAML list style, quoting, line endings). Formatting the whole construct is always a separate, explicit command (`table.format`).
- **Errors** are typed reasons: `invalid-params`, `not-found`, `ambiguous`, `out-of-range`, `stale`, `read-only`, `refused` (with a `code` such as `note.property-complex` when a check code describes why). An empty `params` answers a typed error and changes nothing.
- **Schemas**: every command carries a `ParameterSchemaSpec`, including the read-only ones; descriptions are one English sentence.
- **No file-like parameter names.** kition-headless treats a parameter named `path`, `paths`, `folder`, `dir`, `directory`, `output`, `outputDir`, `file`, `files` or `target` as file access and hides the command from agents (`FILE_PARAMS`). So the heading address is `heading` (not `path`), a link's destination is `destination` (not `target`), `section.move` names its target heading `toHeading` or `toLine`, and `table.add` takes `line`. A test (`every_agent_command_has_a_schema_and_no_file_parameter`) keeps it so.

### 3.2 Document commands

`R` = read-only (`mutates: false`). Agent: **yes** = listed by `note_commands` and run by `note_run`; **no** = the editor or host only (manifest `agent.exclude`). `bindings/wasm/src/commands.rs` lists every command with its schema; `run.rs` runs them on `kition-note-edit` and `export.rs` runs the exports.

| Command | Parameters | R | Agent | Notes |
|---|---|:-:|:-:|---|
| **Read** | | | | |
| `text.read` | `start?`, `end?` | R | yes | The text or a range; `length` in Unicode characters |
| `outline.read` | `limit?`, `cursor?` | R | yes | Headings with `path`, `level`, `line`, `range`, word count of the section; paged |
| `section.read` | `heading` or `line`, `withHeading?` (default `false`: the body under the heading; `true` includes the heading line) | R | yes | The section's Markdown and its range |
| `block.read` | `blockId` | R | yes | The block's Markdown, line and range |
| `property.list` | — | R | yes | Typed values (`string`, `number`, `boolean`, `date`, `datetime`, `list`), each key's line range and style, `complex: true` for keys the engine will not rewrite |
| `table.read` | `table` | R | yes | Header, alignment, rows as cell text, line range; `tables: n` without `table` |
| `link.list` | `kinds?` (`wikilink`, `markdown`, `embed`, `tag`, `blockId`) | R | yes | Every link with `line`, `index` (in the line), target, alias, and resolution state (`resolved`, `missing`, `missing-anchor`, `unknown` without host access) |
| `task.list` | `heading?` or `line?` | R | yes | Task items with `line`, `done`, text, block id |
| `text.find` | `find`, `regex?` (default `false`), `caseSensitive?`, `limit?` | R | yes | Matches with ranges and lines |
| `projection.read` | `kinds?` | R | yes | The note's sections, tasks, tables, properties and links with their ids, label and first line |
| `comment.list` | `resolved?`, `author?` | R | yes | Threads with KitCommon's anchor (`ids`, `field`, `range` where the text is now, `quote`), their comments, and where the text is now (`start`, `end`, `line`); `orphaned` once it is gone |
| `text.expandVariables` | `markdown`, `title?`, `date?` (ISO 8601) | R | yes | Expands `{{title}}`, `{{date}}`, `{{time}}` and `{{date:FORMAT}}`; pure, no file access |
| `page.layout` | `pageSize?` (`letter`, `a4`), `page?` | R | yes | Where each block lands on the pages, blocks too wide for the column, and what the pages cannot draw (section 6) |
| `file.export` | `format` (`html`, `pdf`), `standalone?` (HTML; default `true`: the stylesheet inlined; `false`: only the `<main>` element), `pageSize?` (PDF: `letter`, `a4`); a parameter of the other format is refused | R | yes | Answers the file as base64 `data` with `format`, `bytes`, `name`, `mime`, and for a PDF `pages` and `unsupported`; `note_export` writes it as a new file, and the editor frame's export dialog (KitCommon 1.0) is a form over it. One-inch margins. Section 6 |
| `file.print` | `pageSize?` (`letter`, `a4`) | R | no | The pages as a PDF, answered as `file.export` answers one, for the host's print (File ▸ Print…) |
| `file.properties` | — | R | yes | The note's facts (`{ key, label, value }`: title, words, characters, lines, headings, tasks, comment threads, size); `metadata` is empty (properties are the front matter) |
| `file.inspect` | — | R | yes | The structure: title, outline, counts, tasks and comment threads in short |
| `file.render` | `target?` (`{ id }`, or a diagnostic's `{ objectId, path? }`), `scale?` (at most 2), `maxSize?` (16 to 4096) | R | yes | The top of the note, or the lines of `target`, as a PNG |
| **Text** | | | | |
| `text.insert` | `at`, `text` | | yes | |
| `text.delete` | `start`, `end`, `expected?` | | yes | |
| `text.replace` | `start`, `end`, `text`, `expected?` | | yes | |
| `text.findReplace` | `find`, `replace`, `occurrence?` (integer from 1, or `"all"`; default 1), `regex?`, `caseSensitive?` | | yes | Answers the count replaced |
| `note.write` | `markdown` | | yes | The whole new text, applied as a line diff (never a whole replace), so only the lines that differ change |
| **Structure** | | | | |
| `section.replace` | `heading`, `line` or `section`, `markdown`, `withHeading?` (default `false`: the body under the heading) | | yes | |
| `section.insert` | `heading`, `line` or `section`, `position` (`before`, `after`, `start`, `end`: inside the section), `markdown` | | yes | Adds blank lines only where Markdown needs them |
| `section.delete` | `heading`, `line` or `section` | | yes | Heading and body, up to the next heading of the same or a higher level |
| `section.move` | `heading`, `line` or `section`; `toHeading`, `toLine` or `toSection`; `position` (`before`, `after`, `start`, `end`) | | yes | Keyboard "move section", agents |
| `heading.setLevel` | `heading`, `line` or `section`, `level` (1–6) | | yes | Changes only the marker (`##`), or turns a Setext heading into ATX only when asked (`style: "atx"`) |
| `block.replace` | `blockId`, `markdown` | | yes | Keeps the `^id` unless `markdown` sets one |
| `block.append` | `heading?`, `line?` or `section?` (end of section; end of note without), `markdown` | | yes | |
| `block.setId` | `line`, or `blockId` with `occurrence`; `id` | | yes | Fix for `note.duplicate-block-id` |
| `task.toggle` | `line`, `blockId` or `task`, `done?` (default: flip) | | yes | Changes the one character `[ ]` ↔ `[x]` |
| **Properties** | | | | |
| `property.set` | `key`, `value` (`json`: string, number, boolean, null, or a list of strings) | | yes | Replaces exactly the key's lines in the key's existing style (scalar, flow list, block list); a new key goes last in the block; creates the frontmatter when there is none. Refuses `note.property-complex` keys |
| `property.delete` | `key`, `occurrence?` | | yes | `occurrence` removes one of duplicated keys (fix for `note.frontmatter-duplicate-key`) |
| `property.rename` | `key`, `to` | | yes | Changes only the key token |
| **Tables** | | | | |
| `table.add` | `line` (insert before it) or `heading` with `position`, `columns`, `rows?`, `header?` (array of strings) | | yes | Written in the note's dominant table style, or `\| a \| b \|` with `---` when it has none |
| `table.setCell` | `table`, `row`, `column`, `text`, `expected?` | | yes | Rewrites only the cell's span; pads only when that row's cells were padded; escapes `\|` |
| `table.insertRow` | `table`, `at` (row index), `cells?` | | yes | |
| `table.insertColumn` | `table`, `at` (column index), `header?`, `align?` | | yes | Touches each row once, keeping each row's spacing |
| `table.deleteRow` | `table`, `row` | | yes | The header row cannot be deleted |
| `table.deleteColumn` | `table`, `column` | | yes | |
| `table.moveRow` | `table`, `from`, `to` | | yes | |
| `table.moveColumn` | `table`, `from`, `to` | | yes | |
| `table.align` | `table`, `column`, `align` (`left`, `center`, `right`, `none`) | | yes | Changes only that column's delimiter cell |
| `table.format` | `table` | | yes | The one command that rewrites a whole table (pads and aligns); fix for `note.table-column-mismatch` |
| **Links** | | | | |
| `link.insert` | `at`, `destination` (a link text, for example `Plan` or `docs/plan.md#Risks`), `text?`, `style?` (`wikilink` default, `markdown`), `embed?` | | yes | `destination` is document content, not a file request (no handle needed) |
| `link.update` | `line`, `index` (from 0), `destination`, `text?` | | yes | Changes one link's destination; fix for `note.broken-anchor` |
| `link.retarget` | `from`, `to` (old and new link targets) | | no | Run by the host as a `system` change on every linking note when a file is renamed; rewrites wikilinks, Markdown links and embeds, keeping aliases and anchors |
| **Comments** (manifest `collaboration.comments.commands`) | | | | |
| `comment.add` | `body`, then one of: `anchor` (KitCommon's: `range` `{start, end}` in characters with its `quote`, or a `quote`), `quote` (+`occurrence?`), `heading` or `line` (the heading line), nothing (the editor's person: the selection, else the word at the caret, else the whole note); `mentions?`, `author?`, `name?`, `created?` | | yes | An agent's comment is written as the agent's principal; an agent names the place |
| `comment.reply` | `id`, `body`, `mentions?`, `author?`, `name?` | | yes | |
| `comment.edit` | `id`, `comment`, `body`, `mentions?`, `author?`, `name?` | | yes | Its author only |
| `comment.resolve` | `id`, `resolved?` (default `true`) | | yes | |
| `comment.move` | `id`, `anchor`, `quote`, `heading` or `line` | | no | A person's gesture in the editor |
| `comment.delete` | `id`, `comment?` (the whole thread without it) | | no | Agents do not delete people's comments. Who may delete what is KitCommon CM-C12's one rule, by the session's comment role (`KitSession::comment_caller`) |
| `comment.goto`, `comment.next`, `comment.previous` | `id` (`id?` for next and previous) | R | no | Select a thread's text in the editor |
| `view.comments` | `value?` | R | no | Whether the comments panel shows; the editor frame holds the panel |
| `edit.find`, `edit.replace` | `text`, `replacement` (replace), `matchCase?`, `wholeWord?`, `regex?` (regular expression, `$1` capture groups in replacements), `backward?` (find), `all?` (replace) | | no | The editor frame's find bar: answer `{ count, current }` and select the match shown |
| **File and history** | | | | |
| `file.setLineEndings` | `eol` (`lf`, `crlf`), `bom?` | | yes | Rewrites `\r` in `body` and sets the registers in one transaction; fix for `note.mixed-line-endings` |
| `edit.undo` | `scope?` (`person`, `agent`) | | yes | In the undo scope `scope` names, else the scope of the origin it runs as: the person's Undo keeps the agent's steps, and an agent's undo takes back only its own |
| `edit.redo` | `scope?` (`person`, `agent`) | | yes | Like `edit.undo` |

The editor has further commands of its own that act on the selection or the view (`select.*`, `format.*`, `list.*`, the `*.insert` commands of the Insert menu such as `callout.insert`, most `edit.*`, `view.*`, and the table and diagram geometry it draws from); `kit.json` excludes them from agents. Tags, callouts and plain lists have no document commands of their own: tags are listed by `link.list` (`kind: tag`, also the `tags` property) and counted with callouts by `note_inspect`; list items are added with `block.append` or `section.insert` and checked with `task.toggle`.

Not commands: selection, viewport and fold state (the editor's own state, reported to the host as text ranges); link resolution for embeds (the binding asks the host for a handle and the engine reads it through the lent file); the links answer for the host's link index (`linksOf()`, an engine extra declared in `kit.json` `extras`).

### 3.3 Parameter schema examples

```json
{
  "text.replace": {
    "start":    { "type": "integer", "required": true, "description": "Where the range starts." },
    "end":      { "type": "integer", "required": true, "description": "Where the range ends (exclusive)." },
    "text":     { "type": "string",  "required": true, "description": "The Markdown to put there." },
    "expected": { "type": "string",  "description": "The text the range holds now; the command is refused when it differs." }
  },
  "section.replace": {
    "heading":     { "type": "array", "items": { "type": "string" }, "description": "Heading path from the top, for example [\"Plan\", \"Risks\"]." },
    "line":        { "type": "integer", "description": "The heading's line, from 1, instead of heading." },
    "markdown":    { "type": "string", "required": true, "description": "The new Markdown of the section." },
    "withHeading": { "type": "boolean", "default": false, "description": "Replace the heading line too." }
  },
  "table.setCell": {
    "table":    { "type": "integer", "required": true, "description": "The table's index in the note, from 0." },
    "row":      { "type": "integer", "required": true, "description": "The row, 0 for the header row." },
    "column":   { "type": "integer", "required": true, "description": "The column, from 0." },
    "text":     { "type": "string",  "required": true, "description": "The cell's new text (Markdown inline)." },
    "expected": { "type": "string",  "description": "The cell's text now; the command is refused when it differs." }
  },
  "property.set": {
    "key":   { "type": "string", "required": true, "description": "A top-level frontmatter key." },
    "value": { "type": "json",   "required": true, "description": "A string, number, boolean, null, or a list of strings." }
  }
}
```

A command that takes `heading` or `line` (one of the two) declares both optional and answers `invalid-params` when neither or both are given.

### 3.4 Agent surface

Manifest (`kit.json`, excerpt):

```json
"agent": {
  "prefix": "note",
  "tools": "document",
  "drafts": true,
  "objectModel": true,
  "layout": false,
  "render": "file.render",
  "export": { "command": "file.export", "data": "data" },
  "exclude": ["link.retarget", "comment.move", "comment.delete", "select.get", "…"]
},
"headless": {
  "executable": "kition-note",
  "protocol": "kition-kit/1",
  "features": ["view.describe", "file.check", "file.identity", "model.open", "model.import", "model.export", "model.save", "model.describe", "model.batch"]
}
```

| Tool | What note answers |
|---|---|
| `note_inspect` | Outline (heading paths, levels, lines; paged), properties typed, link, embed, tag and block-id counts with unresolved ones listed, tables (index, size, line), task counts, words, `eol`/`bom`, open and resolved comment threads; `preview: true` draws the top of the note through the engine at `scale` 1 or 2, or the lines of a `target`: an object's `id`, or a diagnostic's `objectId` and `path` (`file.render`) |
| `note_commands` | Section 3.2, agent-facing commands, with schemas |
| `note_run` | Steps of section 3.2 commands; structured reads go here |
| `note_query` | The object model: `Note`, `CommentThread`, `Comment`, and the projection's objects computed from the body. An agent writes through `note_run`; the object model's batch (`model.batch`) is what kit-env, workspace scripts and extensions write with. `eol` and `bom` are read-only in the object model, changed only through `file.setLineEndings`, which also rewrites the `\r` characters |
| `note_check` | Section 4 |
| `note_create`, `note_export` | `creates` `note` (`.md`, "Untitled note"); `exports` `html`, `pdf` through `file.export` |
| `note_draft_ready`, `note_draft_reopen` | Drafts are the way an agent changes an existing note |

`VOLATILE` `inspect()` keys (kept out of `view.describe` across a save): `selection`, `view`.

## 4. `note_check`

### 4.1 Rules

- `check()` reads the note and changes nothing (revision, dirty state, history unchanged); errors first; at most 100 diagnostics per code, the rest counted in one `note.truncated`.
- Link checks need to know whether targets exist. Link targets are asked of the host's lent files (`kition_kit::host`: headless `kition-note` lends the workspace, the host's kit worker does in the page): a missing file is the host's answer that it is not there (`host::exists`); no host, or any other answer, is `unknown` and raises **no** link diagnostic (never a false error).
- A wikilink without a folder is looked up beside the note and at the workspace root only, so a link to a note of that name in another folder can be reported.
- `target` is `{ objectId: "note", path: "body:<line>:<column>" }` (both from 1, the column in Unicode characters) and the message names the line and the heading path above it.
- Fix hints are commands `note_run` accepts (agent-facing commands of 3.2) with concrete params; a hint is given only when the fix is unambiguous. The check names a place as the editor does (the table below); an agent gets each as `note_run` takes it, an object by its id and text by position (`bindings/wasm/src/agent_check.rs`).
- The package ships `agent/checks.json` (`[{ code, severity, summary, fixture }]`); each `fixture` is `conformance/check-<code>.md`, which triggers exactly that code (`bindings/wasm/tests/checks.rs`).

### 4.2 Codes

| Code | Severity | Raised when | Fix hint | Triggering fixture (`conformance/check-<code>.md`) |
|---|---|---|---|---|
| `note.invalid-utf8` | error | The file is not valid UTF-8; the note is open read-only and saves its original bytes | — | Any short text with one byte `0xFF` in a line |
| `note.unclosed-fence` | error | A code fence (```` ``` ```` or `~~~`) or a `$$` math block is never closed, so the rest of the note renders as code | `text.insert { at: <end>, text: "\n```\n" }` (the opening fence's marker) | `# Setup\n\n```bash\nnpm install\n\nMore text that became code.\n` |
| `note.frontmatter-invalid` | error | The leading `---` block does not parse as YAML, so no property is read | — (edit the source) | `---\ntitle: [unclosed\n---\n# Note\n` |
| `note.frontmatter-duplicate-key` | error | A top-level key appears twice (readers disagree which one they keep) | `property.delete { key, occurrence: 2 }` | `---\ntags: [a]\ntags: [b]\n---\n` |
| `note.broken-link` | error | A wikilink or Markdown link names a file the host says does not exist, or its target is empty (`[[]]`, `[text]()`) | — | `See [[Missing note]] and [the plan](missing/plan.md).\n` |
| `note.broken-embed` | error | `![[…]]` or `![](…)` names a file that does not exist | — | `![[missing-diagram.png]]\n` |
| `note.broken-anchor` | error | A link's `#heading` or `#^block` part names no heading or block id in its target (this note when the link has no file part) | `link.update { line, index, destination }` when one heading matches ignoring case and punctuation | `# Plan\n\nSee [[#Risks]] and [[#^missing-id]].\n` |
| `note.duplicate-block-id` | error | The same `^id` ends two blocks, so links to it are ambiguous | `block.setId { blockId, occurrence, id: "<id>-<occurrence>" }` | `First ^a1\n\nSecond ^a1\n` |
| `note.table-column-mismatch` | warning | A table row has more or fewer cells than its header (cells are dropped or added when it renders) | `table.format { table }` | `\| a \| b \|\n\| - \| - \|\n\| 1 \| 2 \| 3 \|\n` |
| `note.heading-level-skip` | warning | A heading is more than one level below the previous heading (`#` then `###`), which breaks the outline and exported tables of contents | `heading.setLevel { line, level }` | `# Title\n\n### Detail\n` |
| `note.property-complex` | info | A key's value is a nested map, a block scalar, or carries comments; the engine reads it but will not rewrite it (`property.set` refuses it) | — | `---\nauthor:\n  name: Ann\nsummary: \|\n  Two\n  lines\n---\n` |
| `note.mixed-line-endings` | info | The file mixes line endings or has a lone CR; kept as is, new lines are written with `\n` | `file.setLineEndings { eol: "lf" }` | `one\r\ntwo\nthree\r\n` |
| `note.truncated` | info | More than 100 diagnostics of one code; the rest are counted, not listed | — | `conformance/check-truncated.md` |

The fixtures with bytes an editor cannot type (`0xFF`, CR) are written by `xtask`.

### 4.3 What is deliberately not a diagnostic

- Markdown style lint (list marker consistency, trailing spaces, line length): opinion, not breakage.
- Unresolved links when the host cannot answer: state `unknown` in `link.list`, no diagnostic.
- Obsidian settings in `.obsidian/` (attachment folder, link format): not read.
- Authoring errors of a command (bad table coordinates, ambiguous path): command errors (3.1), not check results.
- Blocks wider than the page column: reported by `page.layout`, not by `check`. A note is no layout kit (KHP A40, `agent.layout: false`): the file has no pages, boxes or print areas; pages exist only in a PDF export, where a wide code line wraps and a wide table is squeezed, and nothing is cut.

## 5. Editor on the engine

The engine lays out, draws, and edits the note; `web/` is kit-editor's frame around its canvas
(`KitDocumentCanvas`).

- **View** (`crates/view`). `kition-note-fonts` registers the faces the editor hands over through
  `addFont` (Inter, JetBrains Mono, Droid Sans Fallback; a web build embeds none), picks a face
  per character, shapes with harfrust, and caches skrifa outlines. `kition-note-view` styles every
  byte from pulldown-cmark's offset iterator, wraps each source line into rows whose pieces keep
  their source bytes, and draws with vello_cpu; lines are memoised, so an edit lays out only its
  line. Without fonts text draws as bars, so headless renders and the contract check still see
  the note.
- **Live preview.** The lines the selection touches show their Markdown; on the others the
  syntax that only shapes text is hidden (heading marks, emphasis and code marks, link brackets
  and destinations, quote marks, rules), bullets are dots, a task's marker is a box, and an
  image-only line draws its picture (bytes from the host through `image.wanted` / `image.set`).
  A line whose only content is an embed of another kind of file (`![[Title.kmotion]]`, not a
  picture, a recording or a note) draws as a file card: the kit's icon and title and the file's
  name, muted when the file is missing. A recording's line draws its cover (its first frame or
  its waveform) and, when the engine cannot make one (not read, over 32 MiB, a codec it does not
  decode), the same card. The editor tells the engine what the host knows of each
  card's file (`card.wanted` / `card.set`; `web/src/fileCards.ts`): the kit from `host/describe`
  (capability `describe-file`) with Tessera's small kit icon, else only whether the file exists
  (`host/stamp`) with a generic icon and the extension. A click on a card, or Enter inside its
  embed, opens the file through `host/open`.
- **Math and diagrams.** Math (`$…$`, `$$…$$`) is laid out in the engine (`crates/view/view/src/math.rs`)
  and drawn as formulas away from the caret. Mermaid diagrams and HTML blocks are drawn by the
  editor over the canvas (`web/src/Diagrams.tsx`): the engine asks for the blocks it has no size
  for (`diagram.view`) and keeps each one's room once it is measured (`diagram.set`).
- **Tables.** A GFM table is a grid: pipes and the delimiter row take no room, cells wrap in their
  columns, and caret stops carry a cell and a line offset. The editor puts the table controls
  over the canvas from `table.geometry` (append buttons on the edge rails, the column menu) and
  runs `table.*`.
- **Editing** (`bindings/wasm/src/editor.rs`). The selection is view state (byte offsets that
  follow other people's edits). One `text` tool: click, drag, double click, keys, typed and
  pasted text, all through `text.replace` as the local person; a typing run is one undo group,
  multi-line edits are one step. The editor's own commands act on the selection and are kept
  from agents (`select.*`, `format.*`, `list.*`, the Insert menu's `*.insert`, `edit.*`).
- **Line separator.** A `mixed` note keeps its `\r` characters in `body`; they draw nothing, the
  caret at a line's end stays before a trailing `\r`, and Enter there breaks after it.
- **Units.** The editor's commands count Unicode characters, the engine's only unit.
- **Pointer contract.** A click on a link drawn as a link opens it (`openLink` request, the host's
  `host/open`); Cmd/Ctrl+click opens one shown as Markdown. Copy and cut take the engine's
  selection; paste arrives as typed text.
- **Strings.** Kit strings are localised in the kit (`en-US`, `zh-CN`).

## 6. Previews, layout and export

`kition-note-export` (`crates/formats/export`) holds the reading view used for page previews,
`page.layout` and `file.export`: `doc.rs` reads the note into blocks (pulldown-cmark with the
note's options, plus the Obsidian syntax: `%%comments%%` dropped, highlights, tags, block ids,
callouts; the frontmatter is not drawn), `layout.rs` lays them out on Letter or A4 pages with
one-inch margins, `raster.rs` draws the pixels, `pdf.rs` writes a PDF 1.4 file, and `html.rs` the
HTML file. The pixels and the PDF draw the same marks, so a preview and an export agree. Printing
hands the PDF to the host.

The pages are set in the note's own faces (`kition-note-fonts`: Inter, JetBrains Mono, Droid Sans
Fallback for Chinese and Japanese, Noto Color Emoji), which the editor registers before a note
opens and the headless kit has built in: widths come from shaping, and the PDF draws the text with
Type 3 fonts made of those faces' glyphs (outlines; an emoji's colour layers), each with a
`ToUnicode` map so the text can be selected, copied and searched. Bold is the faces' bold weight;
the fallback face, which has no weight axis, is filled and stroked. Italic is slanted. Without any
registered face the layout falls back to PDF's standard Helvetica and Courier.

`page.layout` answers each page's placed blocks with their
source `line` and bounds, and the blocks wider than the column.

### 6.1 What the export draws

Drawn: headings, paragraphs with bold, italic, strikethrough, inline code, highlights, tags, links (URI annotations in the PDF), wikilinks (styled, not resolved), footnotes (numbered, listed at the end), bullet, numbered and task lists (nested), quotes and callouts, tables (alignment, wrapped cells, column widths by content), code blocks (wrapped by characters, across pages), rules. Text wraps at spaces and between wide characters; pages break between lines and table rows; a heading keeps its next line.

Not drawn yet, and how it shows (counted in every `page.layout` and PDF `file.export` answer as `unsupported`, and listed beside the export dialog's options before the person exports):

| Missing | Shows as |
|---|---|
| Characters none of the note's faces has (Korean, many symbols) | An outlined box per character, counted with a sample |
| Text in the pixels | Bars over each run's x-height (greeked); boxes and rules are exact |
| An emoji's composite modes and transparency in the PDF | Its layers painted over each other, opaque; a sweep gradient as the mean of its colours |
| Images and embeds (`![](…)`, `![[…]]`) | A labelled line, `[Image: …]` or `[Embed: …]` |
| Math (`$…$`, `$$…$$`) | Its source, in monospace |
| Mermaid diagrams | Their source in a code box |
| Raw HTML blocks | Their source (kept as HTML in the HTML export) |
| Syntax highlighting of code; heading anchors and an outline (bookmarks) in the PDF; internal links between notes in the PDF | Plain code; no PDF outline; wikilinks styled only |

The HTML export renders the same blocks with the Obsidian syntax (wikilinks as relative `.md` links, embeds, callouts, highlights, tags, block ids as element ids, footnotes), drops `%%comments%%` and the frontmatter, inlines a stylesheet, and never runs a script (math and Mermaid stay their source; `javascript:` links become `#`); raw HTML in the note is kept. Its expected file is `conformance/export.html` for `conformance/export.md`.

## 7. Known limitations

- Heading paths are ambiguous for repeated headings (`## Notes` under every day): the command
  answers `ambiguous` with the lines, and `note_inspect` lists lines with paths; use `line` or a
  section id.
- A property whose YAML style the lossless editor does not know (nested maps, block scalars,
  comments, flow maps, anchors, tags) is read but never rewritten: `property.set` refuses it with
  `note.property-complex`.
- Wikilinks without a folder are resolved beside the note and at the workspace root only
  (section 4.1).
- The PDF draws no images, math or diagrams, and the preview pixels greek the text (section 6.1).
