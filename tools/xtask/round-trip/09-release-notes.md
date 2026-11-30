## Version 2.4.0

Released on 3 March 2026.

### New

- **Outline panel**: headings can be dragged to move their sections.
- **Tables**: a column can be sorted from its header menu.
  - Numbers sort as numbers, text sorts in alphabetical order.
  - Sorting is one step to undo.
- Search now finds text in properties ([[08-search#Properties]]).

### Improved

* Opening a note of 1 MB is twice as fast.
* The task list remembers which groups are folded.
* Pasting a link onto selected text turns the text into a link:
    1. select the text
    2. paste the address

### Fixed

- Typing after a footnote no longer moves the cursor to the end of the line.
- A table cell that ends in a backslash keeps its pipe.
- Fixed: `Ctrl+Z` after a paste removed the paste and the text before it.
-	A line indented with a tab is read as a list item.

## Version 2.3.1

Released on 14 January 2026.

1. Fixed a crash when a note's properties held a tab character.
2. Fixed the export of callouts whose title held a link.

## Version 2.3.0

### Breaking changes

> [!warning]
> Notes saved by this version keep their line endings. A note written with CRLF stays CRLF.

- The setting `Strict line breaks` moved to **Editor › Display**.

### Notes for plugin authors

```ts
// The old call, removed:
// editor.replaceRange(text, from);
// The new one:
editor.replace({ from, to: from }, text);
```

Thanks to everyone who reported problems and tested the early builds.
