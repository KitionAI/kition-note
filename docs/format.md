# The note file format

What a Kition note holds. The object types, their fields and the shapes of their values are
generated from the kit's schema (`crates/kdm/kdm-model/model/schema.json`); the other sections are
written by hand. The layers this page builds on are in kition-base's
`docs/platform/data-architecture.md`.

## The file and its entries

A note is a Markdown file, `.md` or `.markdown` (media type `text/markdown`), in Obsidian-flavoured
Markdown, which the kit opens, edits and saves (`kit.json` `formats`); a new note is an `.md` file
named "Untitled note". The kit has no Kition file of its own and no container: Markdown is a text
format, so `KitModel` M25 to M27 do not apply, and the kit writes no JSON of its own into the file.
The file is the note's text, character for character, and nothing else: comment threads are never
written into it.

The document is one `Note` object, always of id `note`, whose `body` text is the whole file, with
two registers saying how the file writes it: `eol`, the line ending (`crlf`, or `mixed` when its
lines end in different ways; left out for `lf`), and `bom`, whether the file starts with a UTF-8
byte order mark (left out when it does not). In a `crlf` note each CRLF is a line feed in `body`
and is written back as CRLF; a `mixed` note keeps every line's own ending in `body`. A command that
changes the line style writes both registers, `lf` and `false` included.

The host keeps the note's KDM state beside the file (its history, its document id and its comment
threads): the kit hands it the KDM state's snapshot when the note is saved and opens the file with it
again, so the note keeps its document id and its object ids; what the file holds that the KDM state
does not is written as one import change. The snapshot's object table is the content this page
describes, with the KDM state's version beside it. The file itself carries no document id
(`file.identity` answers none, and a fork is the same bytes).

Every byte string opens as a note. A file that is not valid UTF-8 opens read-only: its text, each
invalid sequence shown as U+FFFD, is the `body`, saving writes the file's bytes back unchanged,
and a command that would change the note is refused (`read-only:`).

The `Section`, `Task`, `Table`, `Link` and `Property` types are the note's projection: the kit
computes them from the text for agents and the object model (their tool ids `section:1`,
`task:1`, ...) and never stores them, so the `Note` object's lists of them are always empty in the
content.

## The kit's own value types

The kit stores no value type of its own: the note is text, and the only `json` value is a comment
thread's anchor. The schema keeps the reserved definition kition-base gives `CommentThread`
(`kition_kdm::comment::COMMENT_THREAD_TYPE_JSON`, `{"kind": "json"}`) with the shared tool ids
(`COMMENT_THREAD_TOOL_ID_JSON`, `COMMENT_TOOL_ID_JSON`: a thread is `thread:<its object id>`, a
comment `comment:<its object id>`, wherever a tool names them), which a test of the kit checks, so the anchor is listed under "Not yet described" below; what the kit stores there is the
shared `kdm.CommentAnchor` (`KitCommon` CM-C3), and a test checks every stored anchor against it.
A note's anchor names the note's body and, unless the thread is on the whole note, the range of
text it was made on and that text:

```json
{ "ids": ["note"], "field": "body", "range": { "start": 8, "end": 13 }, "quote": "Goals" }
```

`ids` is always `["note"]` and `field` always `body`. `range` counts Unicode characters (scalar
values) of `body`, `[start, end)`; the kit moves it with every edit of the text (text written inside
widens it, a part deleted narrows it), and when the file changes outside it finds the quote again
nearest to where it was, or follows what is left of the text. `quote` is the text the range holds:
when the thread was made or moved, and again after each edit of that text. When all of its text is
gone the range is empty and `quote` keeps the text it last held (`comment.list` says `orphaned`). A
thread on the whole note has neither `range` nor `quote`, and may have a `label`, the name the
editor gives its place. The anchor never names `point` or `page`.

Pictures and other bytes the host keeps are named in the text by the bare URL
`kition-asset:<sha256>` (`KitModel` M30) in Markdown's own link syntax: `![shot](kition-asset:…)`.
The note never holds the bytes. Another file of the workspace is an ordinary Markdown link or
wikilink (`[[Roadmap]]`, `![[diagram.png]]`, `[plan](plans/plan.md)`), written in the text; the
kit stores no `kdm.Link`.

## Units

The note stores no length, angle, ratio or time but one: a comment's `created`, an ISO 8601 UTC
string (the kit writes it to the second, `2026-12-06T10:00:00Z`, when the caller gives none). A
comment anchor's `range` counts Unicode characters of the note's text.

## Kept members

None. The whole file is the `body` text with its line style, which the kit keeps as it is; nothing
is kept beside it that an editor or an agent does not read.

## What can be linked to

A link to a note may name, in its `view` (`KitLinks`), where to show it:

- `heading`: a heading path from the top (`["Plan", "Risks"]`), or one heading's text, as a
  wikilink's `#heading` part names it;
- `blockId`: a block id, without the caret, as a wikilink's `#^block` part names it;
- `path`: `body:<line>` or `body:<line>:<column>` (both from 1, the column in Unicode characters),
  the shape of the note's diagnostic targets.

The note selects the line it names and scrolls to it; a view the note does not hold is ignored.
`kit.json` lists no `links`; the projection's tool ids (`section:1`, `task:2`) are for agents and
are not link targets.

## Round trip

**`.md`, `.markdown`.** The file is read into `Note.body` with its line style in `eol` and `bom`,
and written back from them: a note opened and saved unchanged is the same bytes, a byte order mark,
CRLF or mixed line ends and any Markdown included, and an edit changes only the bytes it is about.
Nothing is regenerated from a parse of the note. A file that is not valid UTF-8 is saved as its
original bytes. Comment threads are never written into the file: their home is the document's comments part
(`comments.json`), which the host keeps beside it with the KDM state.


<!-- kition-format:begin (generated by kition-base tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.note`, schema version 1). The root type is `Note`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Note`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `body` | text | plain text | The whole Markdown file, character for character, without its byte order mark (`bom`): in a `crlf` file each CRLF is a line feed here, and a `mixed` file keeps its line endings as they are. Plain text, no marks; pictures and attachments the host keeps are `kition-asset:<sha256>` links in the text. |
| `bom` | boolean |  | optional, Whether the file starts with a UTF-8 byte order mark; left out when an opened or new note's file has none. |
| `eol` | enum | one of `lf`, `crlf`, `mixed` | optional, The file's line ending: `crlf`, or `mixed` when its lines end in different ways (each line's own ending is then in `body`); left out for `lf` in a new or opened note. |
| `links` | list | `Link` |  |
| `properties` | list | `Property` |  |
| `sections` | list | `Section` |  |
| `tables` | list | `Table` |  |
| `tasks` | list | `Task` |  |

### `Comment`

tool id `comment:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  | optional |
| `mentions` | json | [`kdm.CommentMentions`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentmentions) | optional |
| `name` | string |  | optional |

### `CommentThread`

tool id `thread:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor) |  |
| `comments` | list | `Comment` |  |
| `resolved` | boolean |  | optional |

### `Link`

computed by the kit, never stored; tool id `link:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `destination` | string |  | read-only |
| `number` | string |  | read-only |

### `Property`

computed by the kit, never stored; tool id `property:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | read-only |
| `number` | string |  | read-only |
| `value` | json | any | optional, read-only, The value as property.list reads it and property.set writes it: a string (dates too), number, boolean or list of strings; left out when it is null or cannot be read. |

### `Section`

computed by the kit, never stored; tool id `section:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `body` | string |  | read-only |
| `heading` | string |  | read-only |
| `level` | integer |  | ≥ 1, ≤ 6 |
| `links` | list | `Link` |  |
| `number` | string |  | read-only |
| `path` | json | array of string | read-only, The heading path: the plain text of each heading from the top down to this one, a list of strings, as note_inspect's outline reads it. |
| `sections` | list | `Section` |  |
| `tables` | list | `Table` |  |
| `tasks` | list | `Task` |  |

### `Table`

computed by the kit, never stored; tool id `table:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `columns` | integer |  | read-only |
| `header` | string |  | read-only |
| `number` | string |  | read-only |
| `rows` | integer |  | read-only, Its rows, the header row (row 0) included, as table.read's cells and table.add count them. |
| `text` | string |  | read-only |

### `Task`

computed by the kit, never stored; tool id `task:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `checked` | boolean |  |  |
| `number` | string |  | read-only |
| `text` | string |  | read-only |

## Shared types

The shared types this format stores, defined in kition-base:

- [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`kdm.CommentMentions`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentmentions)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file

The content of a note opened from the three-line file `# Plan`, an empty line and `Goals`, with
one comment thread on "Goals", as the kit stores it; the kit mints a new document id and new
thread and comment ids for every note (a test checks that this is what it stores, its ids aside):

```json
{
  "kdm": 1,
  "kit": "kit.note",
  "docId": "019af2c4-6b00-7a3e-9d2b-6f4e2a1b0c01",
  "schemaVersion": 1,
  "objects": {
    "019af2c4-6b01-7f00-8a6e-3c2d1b0a9f02": {
      "$type": "Comment",
      "author": "person:ada",
      "body": "Which quarter?",
      "created": "2026-12-06T10:00:00Z",
      "name": "Ada"
    },
    "019af2c4-6b01-7f01-b4c3-7e6d5c4b3a03": {
      "$type": "CommentThread",
      "anchor": { "field": "body", "ids": ["note"], "quote": "Goals", "range": { "end": 13, "start": 8 } },
      "comments": ["019af2c4-6b01-7f00-8a6e-3c2d1b0a9f02"],
      "resolved": false
    },
    "note": {
      "$type": "Note",
      "body": "# Plan\n\nGoals\n"
    }
  }
}
```

- `kdm`, `kit`, `docId`, `schemaVersion`: the content encoding's header (`KitModel` C1 to C16): the
  data model version, the kit, the document id and the document's minimum schema version.
- `objects`: the object table, by id. The comment and the thread have minted ids; the note is
  always `note`.
- The `Comment`: who wrote it (`author`, a principal id), their display name when they wrote it
  (`name`), its text (`body`), when (`created`) and, when it has any, the people it mentions
  (`mentions`, the host's user ids and names).
- The `CommentThread`: where it sits (`anchor`: the note's `body`, the characters 8 to 13 and the
  text they held), its comments in order, and whether it is resolved.
- The `Note`: `body`, the whole file. The file ends its lines with line feeds and has no byte
  order mark, so `eol` and `bom` are left out; the projection's lists are empty and left out.
