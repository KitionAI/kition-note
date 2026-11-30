---
title: Field trip planning
description: Notes for the spring field trip to the coast.
author: "[[Robin Hale]]"
status: draft
rating: 4.5
attendees: 23
confirmed: false
date: 2026-04-18
departure: 2026-04-18T07:45:00
tags:
  - school
  - trip/coast
aliases: [Coast trip, Spring trip]
cssclasses:
  - wide-page
related:
  - "[[Bus timetable]]"
  - "[[Packing list]]"
budget:
  transport: 640
  food: 210
empty:
quoted: 'single quotes, with a # inside'
multiline: |
  The first line of a block.
  The second line.
folded: >
  A folded value that the parser
  joins into one line.
---

# Field trip planning

The lines between the two `---` markers at the top of the file are the note's properties, written in YAML. Each line is a name, a colon, and a value.

## Property types

| Type | Example in this note |
|---|---|
| Text | `status: draft` |
| List | `tags`, `aliases` and `related` |
| Number | `rating: 4.5` and `attendees: 23` |
| Checkbox | `confirmed: false` |
| Date | `date: 2026-04-18` |
| Date and time | `departure: 2026-04-18T07:45:00` |

A list can be written as one item per line, each after a dash, or on one line between brackets. A link in a property needs quotes, because a bare `[[` would start a YAML list.

## Special properties

- `tags` gives the note its tags, the same as #school written in the text.
- `aliases` gives the note other names to be found and linked by.
- `cssclasses` names styles that apply to this note only.

Values the editor cannot show as a field, such as the nested `budget` map or the `multiline` block, stay in the file exactly as written and can be edited as text.

## Plan

- Book the bus by the end of March.
- Collect the forms.
- Check the tide tables for the day.

Bring a packed lunch and water. The beach has no shop, and the nearest café opens at ten.

Remember that the property block must be the very first thing in the file, with nothing before the opening dashes.
