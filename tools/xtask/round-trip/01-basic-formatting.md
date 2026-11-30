---
aliases:
  - Formatting basics
  - Markdown basics
description: A tour of the inline and block formatting a note can hold.
publish: true
---

This note walks through the formatting a plain Markdown file can carry. For tables, math and diagrams, see [[02-advanced-formatting|the advanced note]].

## Paragraphs and line breaks

A paragraph is one or more lines of text. Lines that follow each other
without a blank line belong to the same paragraph.

Two spaces at the end of a line  
end the line without ending the paragraph.
A backslash does the same\
on the next line.

Leave a blank line to start a new paragraph.

## Headings

# A first-level heading
## A second-level heading
### A third-level heading
#### A fourth-level heading
##### A fifth-level heading
###### A sixth-level heading

Setext headings
===============

Also work at level two
----------------------

#Not a heading, because there is no space after the hash.

## Emphasis

| Style | Syntax | Result |
|---|---|---|
| Bold | `**bold**` or `__bold__` | **bold** |
| Italic | `*italic*` or `_italic_` | *italic* |
| Bold and italic | `***both***` | ***both*** |
| Strikethrough | `~~struck~~` | ~~struck~~ |
| Highlight | `==marked==` | ==marked== |
| Nested | `**bold with _italic_ inside**` | **bold with _italic_ inside** |

Emphasis works in the middle of a word with stars, as in un*frigging*believable, but not with underscores, as in snake_case_name.

## Escaping

Put a backslash before a character to print it as it is: \*not italic\*, \_not italic\_, \# not a heading, \[not a link\], 1\. not a list, \`not code\`, \==not marked\==, and a literal backslash \\.

## Links and images

An external link: [the CommonMark spec](https://spec.commonmark.org/ "CommonMark").
An autolink: <https://example.org/notes>. A bare address such as https://example.com/path?query=1 also turns into a link.
A link with spaces in its target: [Meeting notes](Meeting%20notes.md) or [Meeting notes](<Meeting notes.md>).
An internal link: [[03-properties]], and one with another label: [[03-properties|the properties note]].

An image from the web: ![A grey square](https://example.org/images/square.png "A square")

A reference link: [the reference][ref], and a collapsed one: [ref][].

[ref]: https://example.org/reference "Reference target"

## Quotes

> A quote is a paragraph after a greater-than sign.
>
> It can hold several paragraphs, **formatting**, and lists:
> - one
> - two
>
> > And a quote inside a quote.

\- A dash after a backslash is a plain dash.

## Lists

- Bullet item one
- Bullet item two
  - Nested bullet
    - Nested twice
- Bullet item three

* Star bullets make a separate list
* with two items

+ Plus bullets too

1. First step
2. Second step
   1. A sub-step
   2. Another sub-step
3. Third step

7. A list may start at seven
8. and keep counting

1) Parentheses work as delimiters
2) as well

- A loose list item, with a paragraph below it.

  The paragraph is indented to stay in the item.

- Another loose item.

## Tasks

- [ ] A task to do
- [x] A task done
- [X] Done with a capital X
- [ ] A task with sub-tasks
  - [ ] The first sub-task
  - [x] The second sub-task
- [-] A cancelled task
- [?] A question
- [>] A task moved on

1. [ ] Tasks in an ordered list
2. [x] count as tasks too

## Horizontal rules

Three or more stars, dashes or underscores on their own line:

***

---

___

* * *

## Code

Inline code sits between backticks: `let x = 1;`. Use two backticks when the code holds one: ``a `quoted` word``.

```js
function greet(name) {
  return `Hello, ${name}!`;
}
```

~~~python
def area(width, height):
    """The area of a rectangle."""
    return width * height
~~~

````md
A fence of four backticks can show a fence of three:
```
code
```
````

    An indented block is code too.
    It keeps    its spacing.

## Footnotes

Footnotes keep asides out of the text.[^1] A footnote label may be a word.[^note] An inline footnote is written in place.^[This one has no label at all.]

[^1]: The first footnote.
[^note]: A footnote that spans
    more than one line, indented under its label.

## Comments

Text between double percent signs is hidden in reading view: %%a short comment%%.

%%
A comment can also cover
several lines.
%%

<!-- An HTML comment stays in the file as well. -->

## Inline HTML

Press <kbd>Ctrl</kbd> + <kbd>S</kbd> to save. Some text is <u>underlined</u>, some is <sup>raised</sup> or <sub>lowered</sub>, and a line can break<br>in the middle.

<details>
<summary>A section that opens on a click</summary>

Hidden text, shown when the reader opens the section.

</details>
