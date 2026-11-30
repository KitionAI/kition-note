---
description: Search terms, operators and patterns for finding text in notes.
aliases:
---

Search finds notes by their text, their names and their properties.

## Search terms

A term is a word or a phrase. Every word must match, in any order: `garden shed` finds notes with both words.

- Use quotes for an exact phrase: `"garden shed"`.
- Use `OR` for either word: `shed OR greenhouse`.
- Use a minus sign to leave a word out: `shed -paint`.
- Use brackets to group: `shed (paint OR varnish)`.
- Escape a quote inside a phrase with a backslash: `"a \"quoted\" word"`.

## Operators

| Operator | Finds | Example |
|---|---|---|
| `file:` | text in the file name | `file:.jpg` |
| `path:` | text in the file's path | `path:"Daily notes/2026"` |
| `content:` | text in the note's body only | `content:"happy cat"` |
| `tag:` | a tag | `tag:#work` |
| `line:` | terms on one line | `line:(mix flour)` |
| `block:` | terms in one block | `block:(dog cat)` |
| `section:` | terms under one heading | `section:(dog cat)` |
| `task:` | text in a task | `task:call` |
| `task-todo:` | text in an open task | `task-todo:call` |
| `task-done:` | text in a done task | `task-done:call` |
| `match-case:` | case-sensitive text | `match-case:HappyCat` |
| `[property]` | a property | `[status:draft]` |

Operators can nest: `task:(call OR email)` finds tasks with either word.

## Properties

- `[aliases]` finds notes that have the property at all.
- `[status:draft]` finds notes whose `status` is `draft`.
- `[rating:>3]` compares a number.
- `[status:null]` finds notes where the property is empty.

## Regular expressions

Put a regular expression between slashes: `/\d{4}-\d{2}-\d{2}/` finds dates such as 2026-04-18.

```
/^#{2,3} .*$/
/\bcolou?r\b/
path:/^Projects\/(Garden|House)/
```

Inside a pattern, `.`, `*`, `+`, `?`, `(`, `)`, `[`, `]`, `{`, `}`, `|`, `^`, `$` and `\` have their special meaning; escape one with a backslash to match it as itself.

## Embedding a search

A `query` code block in a note shows the results of its search where the block stands:

```query
task-todo:"" path:Projects
```

## Sorting and options

1. Sort by file name, by modified time or by created time.
2. Turn on **Match case** to tell `Shed` from `shed`.
3. Turn on **Explain search terms** to see how the query is read:
   - each term is listed
   - with the operator it belongs to

Search results update as you type, so a long query can be built one term at a time and checked at each step.
