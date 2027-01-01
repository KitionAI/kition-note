//! `property.set`, `property.delete`, `property.rename`: lossless edits of the property block.
//! Only the key's own lines change, in the key's own style. Nested maps, block scalars, comments and the like are refused
//! (`note.property-complex`), never rewritten.

use std::collections::{HashMap, VecDeque};

use kition_note_markdown::{Entry, Frontmatter, Index, Style, Typed, sub};

use crate::{Edit, EditError, Reason, Result, eol_of, minimal, not_found};

/// A value a command may write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    /// As written in the request's JSON.
    Number(String),
    Str(String),
    List(Vec<String>),
}

fn trim_eol(s: &str) -> &str {
    s.trim_end_matches('\n').trim_end_matches('\r')
}

/// Whether `s` reads back as the same string when written plain.
fn plain_safe(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && !s.starts_with(['-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`'])
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.contains(['\n', '\r', '\t'])
        && !s.ends_with(':')
        && !matches!(s.to_ascii_lowercase().as_str(), "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off")
        && s.parse::<f64>().is_err()
        && !s.starts_with("0x")
        && !s.starts_with("0o")
}

fn double(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `s` as a scalar in `style`, falling back to double quotes when plain would change its meaning.
fn scalar_in(style: &Style, s: &str) -> String {
    match style {
        Style::Double => double(s),
        Style::Single if !s.contains(['\n', '\r']) => format!("'{}'", s.replace('\'', "''")),
        _ if plain_safe(s) => s.to_owned(),
        _ => double(s),
    }
}

fn item_style(item: &str) -> Style {
    let item = item.trim();
    if item.starts_with('"') {
        Style::Double
    } else if item.starts_with('\'') {
        Style::Single
    } else {
        Style::Plain
    }
}

fn flow_item(style: &Style, s: &str) -> String {
    match style {
        Style::Plain if s.contains([',', '[', ']', '{', '}']) => double(s),
        style => scalar_in(style, s),
    }
}

/// For each of `items`, the place in `old` of the item it is, when it is one that stays: those
/// before and after the change by their place, the others by their value.
fn stay(old: &[String], items: &[String]) -> Vec<Option<usize>> {
    let head = old.iter().zip(items).take_while(|(a, b)| a == b).count();
    let most = old.len().min(items.len()) - head;
    let tail = old.iter().rev().zip(items.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
    let mut moved: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for (at, value) in old.iter().enumerate().take(old.len() - tail).skip(head) {
        moved.entry(value).or_default().push_back(at);
    }
    let place = |(at, item): (usize, &String)| {
        let left = items.len() - at;
        if at < head {
            Some(at)
        } else if left <= tail {
            Some(old.len() - left)
        } else {
            moved.get_mut(item.as_str()).and_then(VecDeque::pop_front)
        }
    };
    items.iter().enumerate().map(place).collect()
}

/// The list `entry` with `items`: an item that stays keeps its text, and so does what is written
/// between two that stay beside each other; `write` writes a new one.
fn list_text(text: &str, entry: &Entry, items: &[String], separator: &str, write: impl Fn(&str) -> String) -> String {
    let old = match &entry.typed {
        Some(Typed::List(old)) if old.len() == entry.items.len() => old.as_slice(),
        _ => &[],
    };
    let mut out = String::new();
    let mut before: Option<usize> = None;
    for (index, (item, place)) in items.iter().zip(stay(old, items)).enumerate() {
        let written = place.and_then(|at| entry.items.get(at));
        if index > 0 {
            let beside = before.filter(|before| place == Some(before + 1)).and_then(|before| entry.items.get(before));
            out.push_str(beside.zip(written).map_or(separator, |(before, written)| sub(text, before.end..written.start)));
        }
        match written {
            Some(written) => out.push_str(sub(text, written.clone())),
            None => out.push_str(&write(item)),
        }
        before = place;
    }
    out
}

/// A key as written: plain when YAML reads it back as the same key, double-quoted otherwise.
fn key_text(key: &str) -> String {
    if plain_safe(key) && !key.contains(['#', ':']) { key.to_owned() } else { double(key) }
}

fn scalar_text(style: &Style, value: &Value) -> String {
    match value {
        Value::Str(s) => scalar_in(style, s),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.clone(),
        Value::List(items) => format!("[{}]", items.iter().map(|item| flow_item(&Style::Plain, item)).collect::<Vec<_>>().join(", ")),
    }
}

fn render_entry(key: &str, value: &Value) -> String {
    match value {
        Value::Null => format!("{}:", key_text(key)),
        other => format!("{}: {}", key_text(key), scalar_text(&Style::Plain, other)),
    }
}

fn block(ix: &Index) -> Option<&Frontmatter> {
    ix.frontmatter.as_ref()
}

fn refuse_unreadable(fm: &Frontmatter, key: &str) -> Result<()> {
    if fm.duplicates.iter().any(|duplicate| duplicate == key) {
        return Err(EditError::coded(
            Reason::Refused,
            "note.frontmatter-duplicate-key",
            format!("the key {key:?} is written more than once; delete one with property.delete and occurrence"),
        ));
    }
    if let Some(invalid) = &fm.invalid {
        return Err(EditError::coded(
            Reason::Refused,
            "note.frontmatter-invalid",
            format!("the property block is not valid YAML (line {}: {}); fix it in the text", invalid.line, invalid.message),
        ));
    }
    Ok(())
}

fn editable<'a>(fm: &'a Frontmatter, key: &str) -> Result<Option<&'a Entry>> {
    refuse_unreadable(fm, key)?;
    let Some(entry) = fm.entries.iter().find(|entry| entry.key == key) else { return Ok(None) };
    if let Style::Complex(why) = entry.style {
        return Err(EditError::coded(
            Reason::Refused,
            "note.property-complex",
            format!("the value of {key:?} is a {why}; the engine reads it but does not rewrite it, so edit it in the text"),
        ));
    }
    Ok(Some(entry))
}

/// `property.set`: writes `value` into `key`'s lines in the key's style; a new key goes last in
/// the block; a note without a block gets one.
pub fn set(text: &str, ix: &Index, key: &str, value: &Value) -> Result<Vec<Edit>> {
    if key.trim().is_empty() || key.contains('\n') {
        return Err(crate::invalid("key must be a non-empty single-line string"));
    }
    let Some(fm) = block(ix) else {
        return Ok(vec![Edit::insert(0, format!("---\n{}\n---\n", render_entry(key, value)))]);
    };
    let Some(entry) = editable(fm, key)? else {
        let close_line = ix.lines.line(ix.lines.line_of(fm.body.end)).unwrap_or(fm.body.end..fm.body.end);
        let eol = eol_of(text, close_line);
        return Ok(vec![Edit::insert(fm.body.end, format!("{}{eol}", render_entry(key, value)))]);
    };
    let eol = eol_of(text, entry.lines.clone());
    match (&entry.style, value) {
        (Style::BlockList { prefix }, Value::List(items)) => {
            let first = entry.items.first().map_or(entry.value.end, |line| line.start);
            let last = entry.items.last().map_or(entry.value.end, |line| line.end);
            if items.is_empty() {
                return Ok(vec![Edit::new(entry.value.start..last, " []")]);
            }
            let style = entry.items.first().and_then(|line| sub(text, line.clone()).strip_prefix(prefix)).map_or(Style::Plain, item_style);
            let new = list_text(text, entry, items, eol, |item| format!("{prefix}{}", scalar_in(&style, item)));
            Ok(minimal(text, first..last, &new))
        }
        (Style::FlowList, Value::List(items)) => {
            let (Some(first), Some(last), false) = (entry.items.first(), entry.items.last(), items.is_empty()) else {
                return Ok(minimal(text, entry.value.clone(), &scalar_text(&Style::Plain, value)));
            };
            let style = item_style(sub(text, first.clone()));
            let separator = entry.items.get(1).map_or(", ", |second| sub(text, first.end..second.start));
            let new = list_text(text, entry, items, separator, |item| flow_item(&style, item));
            Ok(minimal(text, first.start..last.end, &new))
        }
        (Style::BlockList { .. } | Style::FlowList, _) | (_, Value::List(_)) => {
            // The value changes kind: the entry is written anew, a list in flow style.
            let lines = entry.lines.start..entry.lines.end - if sub(text, entry.lines.clone()).ends_with('\n') { eol.len() } else { 0 };
            Ok(minimal(text, lines, &render_entry(key, value)))
        }
        (style, value) => {
            let new = scalar_text(style, value);
            if entry.value.is_empty() {
                // `key:` becomes `key: value`, on the header line only.
                let header = trim_eol(sub(text, entry.lines.clone()));
                let at = entry.lines.start + header.len();
                let space = if header.ends_with([' ', '\t']) { "" } else { " " };
                if matches!(value, Value::Null) {
                    return Ok(Vec::new());
                }
                Ok(vec![Edit::insert(at, format!("{space}{new}"))])
            } else {
                // Compare the decoded YAML string so equivalent escapes stay byte-identical.
                if matches!(style, Style::Single | Style::Double)
                    && let Value::Str(s) = value
                    && let Some(Typed::String(old) | Typed::Date(old) | Typed::DateTime(old)) = &entry.typed
                    && old == s
                {
                    return Ok(Vec::new());
                }
                Ok(minimal(text, entry.value.clone(), &new))
            }
        }
    }
}

fn occurrence_of<'a>(fm: &'a Frontmatter, key: &str, occurrence: Option<usize>) -> Result<&'a Entry> {
    let all: Vec<&Entry> = fm.entries.iter().filter(|entry| entry.key == key).collect();
    match (occurrence, all.as_slice()) {
        (_, []) => Err(not_found(format!("the note has no property {key:?}"))),
        (None, [one]) => Ok(one),
        (None, many) => Err(EditError::new(Reason::Ambiguous, format!("{key:?} is written {} times; give occurrence (from 1)", many.len()))),
        (Some(n), all) => n
            .checked_sub(1)
            .and_then(|index| all.get(index))
            .copied()
            .ok_or_else(|| EditError::new(Reason::OutOfRange, format!("{key:?} is written {} times, so there is no occurrence {n}", all.len()))),
    }
}

/// `property.delete`: removes the key's lines (one of a duplicated key's with `occurrence`).
pub fn delete(ix: &Index, key: &str, occurrence: Option<usize>) -> Result<Vec<Edit>> {
    let fm = block(ix).ok_or_else(|| not_found("the note has no properties"))?;
    let entry = occurrence_of(fm, key, occurrence)?;
    Ok(vec![Edit::delete(entry.lines.clone())])
}

/// `property.rename`: changes only the key token.
pub fn rename(ix: &Index, key: &str, to: &str) -> Result<Vec<Edit>> {
    if to.trim().is_empty() || to.contains('\n') {
        return Err(crate::invalid("to must be a non-empty single-line string"));
    }
    let fm = block(ix).ok_or_else(|| not_found("the note has no properties"))?;
    refuse_unreadable(fm, key)?;
    if to != key && fm.entries.iter().any(|entry| entry.key == to) {
        return Err(EditError::coded(Reason::Refused, "note.frontmatter-duplicate-key", format!("the note already has a property {to:?}")));
    }
    let entry = occurrence_of(fm, key, None)?;
    if to == key {
        return Ok(Vec::new());
    }
    Ok(vec![Edit::new(entry.key_range.clone(), key_text(to))])
}

#[cfg(test)]
mod tests {
    use kition_note_markdown::index;

    use super::*;
    use crate::apply;

    fn run(text: &str, key: &str, value: Value) -> String {
        apply(text, &set(text, &index(text), key, &value).unwrap())
    }

    fn refused(text: &str, key: &str) -> Option<&'static str> {
        set(text, &index(text), key, &Value::Str("B".into())).unwrap_err().code
    }

    #[test]
    fn scalars_keep_their_quotes() {
        assert_eq!(run("---\na: x\nb: \"y\"\nc: 'z'\n---\n", "b", Value::Str("q".into())), "---\na: x\nb: \"q\"\nc: 'z'\n---\n");
        assert_eq!(run("---\na: x\n---\n", "a", Value::Str("true".into())), "---\na: \"true\"\n---\n");
        assert_eq!(run("---\na:\n---\n", "a", Value::Str("v".into())), "---\na: v\n---\n");
        assert_eq!(run("---\na: 1\n---\n", "a", Value::Number("2.5".into())), "---\na: 2.5\n---\n");
        assert_eq!(run("---\na: x\n---\n", "a", Value::Bool(false)), "---\na: false\n---\n");
    }

    #[test]
    fn property_lists_with_non_scalar_items_are_read_only() {
        for source in ["name:\n  - given: Ann\n  - given: Lee", "name:\n  - Ann\n  -", "name: [given: Ann]", "name:\n  - - nested"] {
            let text = format!("---\n{source}\n---\nBody\n");
            let ix = index(&text);
            let values = Value::List(vec!["Replaced".into()]);
            assert_eq!(set(&text, &ix, "name", &values).unwrap_err().code, Some("note.property-complex"), "{source}");
        }

        let text = "---\nname:\n  - 'given: Ann'\n---\nBody\n";
        assert_eq!(run(text, "name", Value::List(vec!["Lee".into()])), "---\nname:\n  - 'Lee'\n---\nBody\n");
    }

    #[test]
    fn property_lists_with_only_blank_items_are_filled_in() {
        for list in ["  -", "  - ", "  - \n  - ", "- "] {
            let text = format!("---\nname:\n{list}\nafter: 1\n---\nBody\n");
            let indent = if list.starts_with(' ') { "  " } else { "" };
            let listed = run(&text, "name", Value::List(vec!["work".into(), "home".into()]));
            assert_eq!(listed, format!("---\nname:\n{indent}- work\n{indent}- home\nafter: 1\n---\nBody\n"), "{list:?}");
            assert_eq!(run(&text, "name", Value::Str("work".into())), "---\nname: work\nafter: 1\n---\nBody\n", "{list:?}");
        }
    }

    #[test]
    fn property_strings_round_trip_without_becoming_yaml() {
        let items = vec!["item{id}".to_owned(), "left{".into(), "right}".into(), "a[b]".into()];
        for text in ["Body\n", "---\nname: [first]\n---\nBody\n"] {
            let out = run(text, "name", Value::List(items.clone()));
            let fm = index(&out).frontmatter.unwrap();
            assert!(fm.invalid.is_none(), "{out:?}");
            assert_eq!(fm.entries[0].typed, Some(Typed::List(items.clone())));
            assert_eq!(run(&out, "name", Value::List(vec![])), "---\nname: []\n---\nBody\n");
        }

        for old in ["first", "'first'", "\"first\""] {
            let text = format!("---\nname: {old}\n---\nBody\n");
            for value in ["abc\t# xyz", "a\rb", "a\r\nb", "a:\tb"] {
                let out = run(&text, "name", Value::Str(value.into()));
                let fm = index(&out).frontmatter.unwrap();
                assert_eq!(fm.entries[0].typed, Some(Typed::String(value.into())), "{out:?}");
                assert_eq!(run(&out, "name", Value::Str(value.into())), out);
            }
        }
    }

    #[test]
    fn property_edits_compare_decoded_strings() {
        for escape in [r"\u0041", r"\x41", r"\U00000041"] {
            let literal = escape.trim_start_matches('\\');
            let text = format!("---\nname: \"{escape}\"\n---\nBody\n");
            assert_eq!(run(&text, "name", Value::Str(literal.into())), format!("---\nname: \"{literal}\"\n---\nBody\n"));
            assert_eq!(run(&text, "name", Value::Str("A".into())), text);

            let text = format!("---\nname:\n  - \"{escape}\"\n  - 'Lee'\n---\nBody\n");
            let changed = run(&text, "name", Value::List(vec![literal.into(), "Lee".into()]));
            assert_eq!(changed, format!("---\nname:\n  - \"{literal}\"\n  - 'Lee'\n---\nBody\n"));
            assert_eq!(run(&text, "name", Value::List(vec!["A".into(), "Lee".into()])), text);
        }
    }

    #[test]
    fn lists_keep_their_style() {
        let list = |items: &[&str]| Value::List(items.iter().map(|item| (*item).to_owned()).collect());
        assert_eq!(run("---\ntags:\n  - a\n  - b\nx: 1\n---\n", "tags", list(&["a", "b", "c"])), "---\ntags:\n  - a\n  - b\n  - c\nx: 1\n---\n");
        assert_eq!(run("---\ntags: [a, b]\n---\n", "tags", list(&["a", "c"])), "---\ntags: [a, c]\n---\n");
        assert_eq!(run("---\ntags:\n- \"a\"\n---\n", "tags", list(&["a", "b c"])), "---\ntags:\n- \"a\"\n- \"b c\"\n---\n");
        assert_eq!(run("---\ntags:\n  - a\n  - b\n---\n", "tags", list(&["b"])), "---\ntags:\n  - b\n---\n");
        assert_eq!(run("---\ntags:\n  - a\n---\n", "tags", list(&[])), "---\ntags: []\n---\n");
        assert_eq!(run("---\ntags: a\n---\n", "tags", list(&["a", "b"])), "---\ntags: [a, b]\n---\n");
    }

    /// The note `text` with the list `name` set to `items`, each as the value it reads as: `1.10` is `1.1`, `0x1F` is `31`.
    fn set_to(text: &str, items: &[&str]) -> String {
        run(text, "name", Value::List(items.iter().map(|item| (*item).to_owned()).collect()))
    }

    #[test]
    fn flow_list_items_that_stay_keep_their_text() {
        for (old, items, new) in [
            // One added, at the end and at the start.
            ("[1.10, 2.0]", &["1.1", "2", "beta"][..], "[1.10, 2.0, beta]"),
            ("[1.10, 2.0]", &["beta", "1.1", "2"], "[beta, 1.10, 2.0]"),
            // One taken out, one moved, one changed, nothing changed.
            ("[1.10, 2.0, 0x1F]", &["2", "31"], "[2.0, 0x1F]"),
            ("[1.10, 2.0, 0x1F]", &["31", "1.1", "2"], "[0x1F, 1.10, 2.0]"),
            ("[1.10, 2.0, 0x1F]", &["1.1", "beta", "31"], "[1.10, beta, 0x1F]"),
            ("[1.10, 2.0, 0x1F]", &["1.1", "2", "31"], "[1.10, 2.0, 0x1F]"),
            // Two that read the same are not mixed up.
            ("[1.10, beta, 1.1]", &["beta", "1.1"], "[beta, 1.1]"),
            // Quotes, commas in them, and the spaces between the items.
            (r#"['1.10', "a, b", it's]"#, &["1.10", "a, b", "it's", "c"], r#"['1.10', "a, b", it's, 'c']"#),
            ("[1.10,2.0]", &["1.1", "2", "beta"], "[1.10,2.0,beta]"),
            ("[ 1.10,  2.0, ]", &["1.1", "2", "beta"], "[ 1.10,  2.0,  beta, ]"),
        ] {
            assert_eq!(set_to(&format!("---\nname: {old}\n---\nBody\n"), items), format!("---\nname: {new}\n---\nBody\n"), "{old} to {items:?}");
        }
    }

    /// Only spaces and tabs stand around an item. A no-break or an ideographic space is the item's.
    #[test]
    fn flow_list_items_that_stay_keep_a_space_that_is_text() {
        for (old, items, new) in [
            ("[a,\u{3000}b]", &["a", "\u{3000}b", "c"][..], "[a,\u{3000}b,c]"),
            ("[a, b\u{3000}]", &["a", "b\u{3000}", "c"], "[a, b\u{3000}, c]"),
            ("[a,\u{a0}b]", &["\u{a0}b"], "[\u{a0}b]"),
            ("[a,\t\u{a0}b ]", &["\u{a0}b", "a"], "[\u{a0}b,\ta ]"),
            // Nor does one start a comment.
            ("[a\u{3000}#1, b]", &["a\u{3000}#1"], "[a\u{3000}#1]"),
        ] {
            let text = set_to(&format!("---\nname: {old}\n---\nBody\n"), items);
            assert_eq!(text, format!("---\nname: {new}\n---\nBody\n"), "{old} to {items:?}");
            let read = index(&text).frontmatter.and_then(|fm| fm.entries.into_iter().next()).and_then(|entry| entry.typed);
            assert_eq!(read, Some(Typed::List(items.iter().map(|item| (*item).to_owned()).collect())), "{new:?}");
        }
        // A quote after such a space opens nothing, so the comment behind it is seen.
        assert_eq!(refused("---\nname: [\u{3000}\"a] # \"]\n---\nBody\n", "name"), Some("note.property-complex"));
    }

    #[test]
    fn block_list_items_that_stay_keep_their_text() {
        for (items, new) in [
            (&["1.1", "2", "31", "beta"][..], &["1.10", "2.0", "0x1F", "beta"][..]),
            (&["2", "31"], &["2.0", "0x1F"]),
            (&["31", "1.1", "2"], &["0x1F", "1.10", "2.0"]),
            (&["1.1", "beta", "31"], &["1.10", "beta", "0x1F"]),
        ] {
            let block = |items: &[&str]| format!("---\nname:\n  - {}\n---\nBody\n", items.join("\n  - "));
            assert_eq!(set_to(&block(&["1.10", "2.0", "0x1F"]), items), block(new), "{items:?}");
        }
        // An empty line between two that stay beside each other stays too.
        assert_eq!(set_to("---\nname:\n  - 1.10\n\n  - 2.0\n---\n", &["1.1", "2", "beta"]), "---\nname:\n  - 1.10\n\n  - 2.0\n  - beta\n---\n");
    }

    /// An item kept as written could name an anchor that left with another item.
    #[test]
    fn flow_lists_with_an_anchor_an_alias_or_a_tag_are_refused() {
        for list in ["[&one first, *one]", "[&one first]", "[!!str 1.10, 2.0]"] {
            assert_eq!(refused(&format!("---\nname: {list}\n---\nBody\n"), "name"), Some("note.property-complex"), "{list}");
        }
    }

    #[test]
    fn complex_values_are_refused() {
        let text = "---\nauthor:\n  name: Ann\nsummary: |\n  Two\n  lines\nx: 1 # one\ny: &a 3\n---\n";
        for key in ["author", "summary", "x", "y"] {
            assert_eq!(refused(text, key), Some("note.property-complex"), "{key}");
        }
        assert_eq!(refused("---\ntags: [a]\ntags: [b]\n---\n", "tags"), Some("note.frontmatter-duplicate-key"));
        assert_eq!(refused("---\ntitle: [unclosed\n---\n", "title"), Some("note.frontmatter-invalid"));
    }

    #[test]
    fn property_comments_after_quotes() {
        for field in [
            "name: O'Brien # keep",
            r#"name: 12" ruler # keep"#,
            r#"name: "12\" ruler" # keep"#,
            "name: [O'Brien] # keep",
            "name:\n  - O'Brien # keep",
        ] {
            let text = format!("---\n{field}\n---\nBody\n");
            assert_eq!(refused(&text, "name"), Some("note.property-complex"), "{field}");
        }

        // Quoted hashes belong to the value, even after escaped quotes.
        for field in [r#"name: "12\" # ruler""#, "name: 'O''Brien # one'", r#"name: [O'Brien, "item # two"]"#] {
            let text = format!("---\n{field}\n---\nBody\n");
            assert!(set(&text, &index(&text), "name", &Value::Str("Lee".into())).is_ok(), "{field}");
        }
    }

    #[test]
    fn new_keys_and_new_blocks() {
        assert_eq!(run("---\na: 1\n---\nBody\n", "b", Value::Bool(true)), "---\na: 1\nb: true\n---\nBody\n");
        assert_eq!(run("Body\n", "b", Value::Number("2".into())), "---\nb: 2\n---\nBody\n");
        assert_eq!(run("---\r\na: x\r\n---\r\n", "a", Value::Str("y".into())), "---\r\na: y\r\n---\r\n");
        assert_eq!(run("---\r\na: x\r\n---\r\n", "b", Value::Str("y".into())), "---\r\na: x\r\nb: y\r\n---\r\n");
    }

    #[test]
    fn delete_and_rename_touch_only_their_key() {
        let text = "---\ntags: [a]\ntitle: \"T\"\ntags: [b]\n---\n";
        assert!(delete(&index(text), "tags", None).is_err());
        assert_eq!(apply(text, &delete(&index(text), "tags", Some(2)).unwrap()), "---\ntags: [a]\ntitle: \"T\"\n---\n");
        assert_eq!(delete(&index(text), "tags", Some(3)).unwrap_err().reason, Reason::OutOfRange);
        let text = "---\ntitle: T\nlist:\n  - a\n---\n";
        assert_eq!(apply(text, &delete(&index(text), "list", None).unwrap()), "---\ntitle: T\n---\n");
        assert_eq!(apply(text, &rename(&index(text), "title", "name").unwrap()), "---\nname: T\nlist:\n  - a\n---\n");
        assert_eq!(rename(&index(text), "title", "list").unwrap_err().code, Some("note.frontmatter-duplicate-key"));
        assert_eq!(apply(text, &rename(&index(text), "title", "a: b").unwrap()), "---\n\"a: b\": T\nlist:\n  - a\n---\n");
    }
}
