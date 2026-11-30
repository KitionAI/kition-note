---
description: Ways to link notes, headings and blocks.
aliases:
  - Linking
cssclasses:
  - links
---

Links between notes are written between double square brackets.

## Link to a note

- [[Gardening]] links to the note called Gardening.
- [[Gardening.md]] names the file with its extension.
- [[Projects/Garden shed]] names a note in a folder.
- [[Gardening|my garden notes]] shows other text in place of the name.
- [[A note that does not exist yet]] is a link to a note still to be written.

A standard Markdown link works as well: [Gardening](Gardening.md), [Garden shed](Projects/Garden%20shed.md).

## Link to a heading

Add a hash and the heading's text after the note's name: [[Gardening#Soil]]. Headings below headings take one hash each: [[Gardening#Soil#Clay]].

A link to a heading in this note leaves out the name: [[#Link to a block]].

A Markdown link to a heading encodes spaces: [the block section](#Link%20to%20a%20block).

## Link to a block

A block is a paragraph, a list item, a quote or a table. Give it an id with a caret at the end of its line. ^intro-block

Then link to it with `#^`: [[05-links#^intro-block]], or in this note: [[#^intro-block]].

- A list item with an id ^list-id
- Another item

> A quote with an id.

^quote-id

| Fruit | Colour |
|---|---|
| Plum | purple |

^table-id

Block ids use letters, numbers and dashes only, so ^not_an_id stays plain text.

## Tags

Tags start with a hash: #garden, #garden/vegetables, #to-do, #2026-plans. A hash alone (# ) or a number (#123) is not a tag, and neither is a link anchor such as `[[Note#Heading]]`.

## Links in other places

Links work inside **[[bold text|bold]]**, in ==[[highlights]]==, in lists:

1. [[First]]
2. [[Second#Part]]

and in a callout:

> [!note] See also
> [[Gardening]] and [[Projects/Garden shed|the shed]].

A link is not read inside code: `[[not a link]]`.

```
[[not a link either]]
```

When a note is renamed, every link that points to it is updated to the new name, so the links in this note keep working.
