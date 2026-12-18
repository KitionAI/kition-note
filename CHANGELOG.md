# Changelog

Changes to Kition Note, newest first. A version is the kit package version in `kit.json`.

## Unreleased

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
