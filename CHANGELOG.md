# Changelog

Changes to Kition Note, newest first. A version is the kit package version in `kit.json`.

## Unreleased

## 0.2.2027010117

- The menus can be arranged. A right click on a row of a menu, or of the text's right-click menu, offers to put it in
  the quick access bar at the top, or to hide it, where the program that shows the note keeps such choices. That program
  can set the rows of each menu, the slash menu and the right-click menus included, and add buttons of its own to them.
- Choosing in the slash menu is one undo step with the text typed for it. That text comes back when the command is
  cancelled or fails.
- The right-click menu shows the key of every command that has one.
- A note whose file is not valid UTF-8 shows its text. The line saying that it is read-only took the whole page.
- `property.set` now protects inline YAML comments after a name such as `O'Brien` or a value with
  an escaped quote. Editing the property could erase the comment (#15).
- Insert > Property adds a property to the note, also to a note that has none yet: text, list, tags, number, checkbox,
  date, or date and time. The slash menu has a Property row, and the properties block offers the types beside the name
  of a new property. The keyboard then goes to its value. Until now a note without properties had only the key Cmd+;,
  and a list, a number or a checkbox had to be written by hand (#13).
- `property.set` protects lists of nested records from being overwritten (#17), keeps braces, tabs
  and carriage returns in text readable as YAML (#18), and compares escaped strings by their
  decoded text so a requested change is applied (#19).
- Adding, removing, moving or changing one item of a list property leaves the other items as they are
  written. An item added to `[1.10, 2.0]` turned the two into `1.1` and `2`. A list with a YAML
  anchor, alias or tag in it is read and no longer rewritten.
- Prices written close together, such as `$49/$199`, are text. The first one was drawn as a formula, with
  both dollar signs gone, and Clear formatting deleted them. A `$` right before a digit ends no formula. The
  formula command says so where the note would not read a formula, instead of writing the dollar signs.

## 0.2.2026123007

- A right click on a picture opens a menu of its own: Copy, Delete, Change picture…, Open picture, Save picture
  as…, and Copy link. The picture stays in view and the caret where it was; Delete takes it out of the note and
  leaves its file.
- A note can be read as soon as its editor is there. Its text is drawn with the fonts of the system, in the place
  it will have, until the kit's own fonts are downloaded. It stayed blank for up to three seconds.
- Insert > Callout, Code Block and Math Block leave the next line out when the selection ends right after a line
  break; it went into the block too.
- The text column ends as wide as the editor when its width changes twice in a row (Full width, then the window),
  and a chart is drawn for that width.
- Where the host says which kit opens a file, the card of a Mockup or Music file shows that kit's icon, and the
  card of a Design file today's icon of Design.

## 0.2.2026122913

- The page shows the note's own text only. The file's name is no longer drawn above the first line, where a note
  that starts with its title seemed to have two.

## 0.2.2026122821

- The word count counts Chinese punctuation, a word each, and other text up to the next space as one word
  (`hello,world`, an address), as the other kits do.
- Diagrams are drawn by Mermaid 13, with its new `default` and `dark` colors and the kinds of diagram it adds.
  A formula in a label (`$$x^2$$`) and the hand-drawn look are drawn as before.
- View > Document theme draws the note light or dark while the app keeps its own theme. The choice is the
  person's, for every note, and is not written into the note.
- A note opens with View > Outline as it was left last: turned on once, it is on in the next note too.
- The outline is made wider or narrower by dragging its edge, and the next note keeps the width.
- View > Full width lets the text use the whole width of the editor. A window made narrower or wider no longer
  scrolls the note back to a caret that is out of view.
- Insert > Callout has a row for each kind of callout, Note, Tip, Important, Warning and Caution first. It
  starts one at an empty line, or puts the selected lines in one.

## 0.2.2026122801

- An agent moves a comment thread and deletes a comment or a thread (`comment.move`, `comment.delete`), as
  a person does. The delete of a thread that got a reply the agent has not read is refused.
- An agent gives no name of its own with a comment: what it writes carries its own author, beside the
  person's.
- A note brought back by Undo to what was saved has no unsaved changes. When a call of an agent failed after
  its earlier edits were saved, those edits could not be undone any more. Nor does a note count as changed
  because the comments the host keeps came into it.
- Undo leaves what another program changed in the file. Text it had taken out came back with a longer
  deletion that was undone.
- A comment that is not kept yet stays unsaved when another program's change of the file is merged. The note
  counted as saved, and the comment was lost.
- A comment on a long passage is on all of it when the note is opened again. It was on the first 500
  characters.
- A comment whose text was deleted stays without text when the file changes. It went onto the same words
  elsewhere in the note.
- The people a comment mentions stay with it when the note is read again from its file.
- An agent's reply to a comment that somebody resolved or moved since the agent read it is refused.
- A folded section stays folded where it is when a Replace All is undone, or a line right before it. The fold
  went to the end of the last replacement, and to that line.
- The first line of a note keeps its place under the title when it becomes a heading or is one no more. It
  stood a little too high or too low until the note was opened again.
- `text.replace` with the text that is there changes nothing. A comment on a part of that text grew over
  all of it.
- A paste goes in where it was pasted, also when its pictures have to be downloaded first. It went
  over whatever was selected once they were there. Text written since is never taken away. A paste
  in a comment, the find bar or a property stays in that field.
- Pictures that a copied page holds in itself come with the paste. They were left out without a
  word; the person is told how many could not be kept.
- A note whose file another program emptied opens empty, with its comments. Its old text came back,
  and the next save wrote it over the file.
- Text typed while a save was being written goes in once when the file changes later. What that save
  had written was put in a second time. What another person wrote that the file does not hold yet
  stays when another program changes the file; it was taken for deleted.
- Adding a property under the name of one the note has leaves its value and says that it exists. The
  property was emptied, also when another person had added it a moment before.
- Moving a column of a table takes along the rows that are shorter than it. Their cells stayed under
  other headings.
- `text.findReplace` refuses to replace more than 10,000 matches. It replaced the first 10,000 and
  answered as if that were all.
- Replace All in the find bar replaces every match at once, up to the same 10,000. It replaced them one
  by one, and a long note stopped answering.
- `note_check` no longer reports `[[Plan]]`, `![[Plan]]` or `[[Mr. Smith]]` as broken when the note is in
  another folder, where a click opens it. `link.list` gives such a link the state `unknown`; it said `missing`.
- A click on `[[people/Mr. Smith]]` or `[[Version 2.0]]` opens the note; a dot in its name was taken for a file
  extension, in an exported page's link too.
- A note that is open read-only because its file is not valid UTF-8 takes no draft, no earlier version
  and no change by a script or another person. What they wrote was shown as part of the note and went
  into no file.
- A comment stays on words that `text.findReplace` writes again, as when `a` becomes `aa`. It was shown as
  a comment whose text is gone. Replacing text with itself changes nothing, and `changed` says so.
- Editing a numbered list leaves the numbered lines of a code block in it or next to it as they are. They
  were counted on as items, so `99.` in the code became `2.`.

## 0.2.2026122601

- The one-line summary of a note says what is in it, `“Plan”, 120 words, 640 characters`. It was the
  size of the page it is drawn on, `816 × 1056`, for every note.
- The editor reads the fonts a note's text needs and no others: a note in English 0.9 MB instead of
  11.6 MB. Chinese, Korean and emoji bring theirs when they are first written.

## 0.2.9

- Korean text draws in Nanum Gothic instead of as boxes, in the editor, the exports and the agent's
  previews.
- `kit.json` claims conformance level `agent-ready`.
- `note_inspect` with `preview: true` draws the note at `scale` 1 or 2 (`agent.render`), or one part
  of it with `target`: an object by its `id` (`section:2`, `task:1`), or a diagnostic's `target` as
  `note_check` gives it.
- `note_check` reports a link or an embed to a file that is not there in a headless run too, and
  `note.invalid-utf8` says the line of the first broken byte.
- Every `fix` of `note_check` is a step `note_run` takes: it names an object by its id and text by
  position. Before, five of them used parameters kept for the person's editor and were refused.
- `kit.json` says `agent.layout: false`: a note has no pages or boxes of its own that text could
  overflow; `page.layout` still tells how it would print.
- Ticking a task leaves the note's word count: the `x` of `[x]` is no word.
- `note_commands` lists the id a section, table, task or link command cannot do without as required, and
  the refusal of a call without it names the id.
- `note_check` and `note_inspect` list a stored value the schema does not allow as the warning
  `note.invalid-value`, with its object, what is stored and what is expected; the file still opens
  and saves the same bytes. A tool call with an argument the tool does not have is refused.

## 0.2.8

- A note's comments live in the document's comments part (`comments.json`): `kit.json` declares
  `.md` and `.markdown` in `collaboration.comments.home`, so the editor stores the threads there
  with the KDM state, and a note opened without its KDM state keeps them.
- Comments keep the people they mention (`Comment.mentions`, `kdm.CommentMentions`): `comment.add`,
  `comment.reply` and `comment.edit` take `mentions`, and `comment.list` gives them back.
- One comment permission rule by the person's role (KitCommon CM-C12): the comment commands run
  with the session's comment role, so a commenter changes and deletes only their own comments.
- The development host's draft flow test opens with `?kdm-state=1`; the test hosts no longer send
  `othersReadOnly`.

## 0.2.7

- Changes since 0.2.6.

## 0.2.6

- Changes since 0.2.5.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.3

- Comment ranges declare their two required fields. Both comment.add and comment.move reject unexpected range fields before editing a thread.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.

- In a read-only note, front matter keys and values are selectable text.

- Readers can copy selected passages, use Select All in tables, and follow links while reading. Cut preserves the clipboard.

- Find and Replace accept regular expressions in the shared bar.

- The export dialog lets you name an HTML or PDF file before writing it.

- A comment flag opens the local thread beside its text. Enter adds a line to a comment, and Mod+Enter or Send posts it.

## 0.1.0

- The first public version of Kition Note.
