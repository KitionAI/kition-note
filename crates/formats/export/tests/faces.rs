//! The pages set in the note's own faces: a process that registers them (the editor and the
//! headless kit always have them), unlike the unit tests of `src/`, which pin the standard PDF
//! faces of a process without any.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_note_export::layout::{Mark, Page};
use kition_note_export::{Options, export_pdf, pages};

fn fonts() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources");
    let dir = std::env::var_os("KITION_RESOURCES_DIR").map_or(dir, std::path::PathBuf::from);
    assert!(kition_note_fonts::register_dir(&dir) > 0, "needs the fonts: set KITION_RESOURCES_DIR (docs/development.md, Fonts)");
}

fn marks(pages: &[Page]) -> impl Iterator<Item = &Mark> {
    pages.iter().flat_map(|page| &page.marks)
}

/// The PDF's objects by number: each one's bytes, and its stream inflated when it has one.
fn objects(pdf: &[u8]) -> Vec<(usize, String, Option<Vec<u8>>)> {
    let find = |needle: &[u8]| pdf.windows(needle.len()).rposition(|window| window == needle);
    let start = find(b"startxref\n").map(|at| at + "startxref\n".len()).unwrap();
    let xref: usize = String::from_utf8_lossy(&pdf[start..]).lines().next().unwrap().parse().unwrap();
    assert!(pdf[xref..].starts_with(b"xref\n"), "startxref points at the table");
    let table = String::from_utf8_lossy(&pdf[xref..]).into_owned();
    let entries: Vec<&str> = table.lines().skip(3).take_while(|line| line.ends_with(" n ")).collect();
    let mut out = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let offset: usize = entry[..10].parse().unwrap();
        let head = format!("{} 0 obj\n", index + 1);
        assert!(pdf[offset..].starts_with(head.as_bytes()), "the table's offset of object {} points at it", index + 1);
        let body = &pdf[offset + head.len()..];
        let dictionary_end = body.windows(8).position(|window| window == b"\nstream\n");
        let object_end = body.windows(8).position(|window| window == b"\nendobj\n").unwrap();
        match dictionary_end.filter(|end| *end < object_end) {
            Some(end) => {
                let dictionary = String::from_utf8_lossy(&body[..end]).into_owned();
                let length: usize = dictionary.split("/Length ").nth(1).unwrap().split([' ', '>']).next().unwrap().parse().unwrap();
                let data = &body[end + 8..end + 8 + length];
                let data =
                    if dictionary.contains("/FlateDecode") { miniz_oxide::inflate::decompress_to_vec_zlib(data).unwrap() } else { data.to_vec() };
                out.push((index + 1, dictionary, Some(data)));
            }
            None => out.push((index + 1, String::from_utf8_lossy(&body[..object_end]).into_owned(), None)),
        }
    }
    out
}

fn streams(pdf: &[u8]) -> Vec<String> {
    objects(pdf).into_iter().filter_map(|(_, _, data)| data.map(|data| String::from_utf8_lossy(&data).into_owned())).collect()
}

/// `cases/regressions/issue-pdf-chinese-boxes`: Chinese is set in the note's faces and drawn with
/// their glyphs, not as boxes; the lines stay in the column.
#[test]
fn chinese_is_set_in_the_faces_not_boxes() {
    fonts();
    let note = format!("# 中文标题\n\n{}\n\n- 列表 **加粗** item\n", "中文段落，混合 English 和文字。".repeat(30));
    let laid = pages(&note, Options::default());
    assert_eq!(laid.unsupported.missing_glyphs, 0, "{:?}", laid.unsupported.missing_sample);
    assert!(!marks(&laid.pages).any(|mark| matches!(mark, Mark::Missing { .. })), "no boxes");
    assert!(!marks(&laid.pages).any(|mark| matches!(mark, Mark::Text { .. })), "no standard-face text");
    let right = laid.size.width - 72.0;
    let mut rows = std::collections::BTreeSet::new();
    for mark in marks(&laid.pages) {
        if let Mark::Glyphs { x, y, width, .. } = mark {
            assert!(*x >= 72.0 - 0.01 && x + width <= right + 0.5, "inside the column: {x} + {width}");
            rows.insert((*y * 10.0).round() as i64);
        }
    }
    assert!(rows.len() > 5, "the paragraph wraps into lines");
    // A character no face has is still a box, and is counted.
    let laid = pages("a\u{F0000}b\n", Options::default());
    assert_eq!(laid.unsupported.missing_glyphs, 1);
    assert_eq!(marks(&laid.pages).filter(|mark| matches!(mark, Mark::Missing { .. })).count(), 1);
}

/// The PDF draws the text with Type 3 fonts of the faces' glyphs, maps them back to the text,
/// and is well formed and the same every time.
#[test]
fn the_pdf_draws_the_faces_glyphs_and_maps_them_to_text() {
    fonts();
    let note = "# 计划\n\n中文 and **中** text 😀.\n";
    let (pdf, laid) = export_pdf(note, "plan.md", Options::default());
    assert!(pdf.starts_with(b"%PDF-1.4\n") && pdf.ends_with(b"%%EOF\n"));
    assert_eq!(export_pdf(note, "plan.md", Options::default()).0, pdf, "the same note gives the same bytes");
    let objects = objects(&pdf);
    assert!(objects.iter().any(|(_, dictionary, _)| dictionary.contains("/Subtype /Type3")));
    assert_eq!(objects.iter().filter(|(_, dictionary, _)| dictionary.contains("/Type /Page ")).count(), laid.pages.len());
    // A ToUnicode map takes a code to 中 (U+4E2D).
    let maps: Vec<usize> = objects
        .iter()
        .filter_map(|(_, dictionary, _)| dictionary.split("/ToUnicode ").nth(1).map(|rest| rest.split(' ').next().unwrap().parse().unwrap()))
        .collect();
    assert!(!maps.is_empty());
    let mapped = maps.iter().any(|id| {
        let (_, _, data) = &objects[id - 1];
        String::from_utf8_lossy(data.as_ref().unwrap()).lines().any(|line| line.starts_with('<') && line.ends_with("> <4E2D>"))
    });
    assert!(mapped, "a code maps to 4E2D");
    let streams = streams(&pdf);
    // Bold Chinese (a face without a weight axis) is filled and stroked; an emoji paints colours.
    assert!(
        streams.iter().any(|procedure| procedure.contains(" d1\n") && procedure.contains(" w 1 j\n") && procedure.ends_with("B\n")),
        "a bold glyph"
    );
    assert!(streams.iter().any(|procedure| procedure.contains(" d1\n") && procedure.ends_with("f\n")), "a plain glyph");
    assert!(streams.iter().any(|procedure| procedure.contains(" 0 d0\n")), "a colour glyph");
    let content = streams.iter().find(|stream| stream.contains(" Tf\n")).unwrap();
    assert!(content.contains(" TJ\n") && content.contains("/T1 "));
}

/// Latin and Chinese on one line are one or a few text objects, not one per character.
#[test]
fn a_mixed_line_is_a_few_text_objects() {
    fonts();
    let laid = pages("Hello 世界 and 中文字 together on one line\n", Options::default());
    let count = marks(&laid.pages).filter(|mark| matches!(mark, Mark::Glyphs { .. })).count();
    assert!(count <= 2, "{count} text marks: {:?}", laid.pages);
    let (pdf, _) = export_pdf("Hello 世界 and 中文字 together on one line\n", "x.md", Options::default());
    let streams = streams(&pdf);
    let content = streams.iter().find(|stream| stream.contains(" Tf\n")).unwrap();
    assert!(content.matches("BT ").count() <= 2, "{content}");
}

/// The right end of the first page's glyphs.
fn right_end(text: &str) -> f64 {
    marks(&pages(text, Options::default()).pages[..1])
        .map(|mark| if let Mark::Glyphs { x, width, .. } = mark { x + width } else { 0.0 })
        .fold(0.0, f64::max)
}

/// `cases/regressions/issue-pdf-space-after-chinese`: in the note's faces too, a space after a
/// wide character stays (`打开 AI` read `打开AI`).
#[test]
fn a_space_after_a_wide_character_stays_in_the_faces() {
    fonts();
    for (spaced, joined) in [("打开 AI playground\n", "打开AI playground\n"), ("今天 / 7 天内\n", "今天/ 7 天内\n")] {
        let gap = right_end(spaced) - right_end(joined);
        assert!(gap > 2.0 && gap < 4.0, "{spaced:?}: the space takes {gap} pt");
    }
    let laid = pages("打开 AI\n", Options::default());
    assert!(marks(&laid.pages).any(|mark| matches!(mark, Mark::Glyphs { text, .. } if text == "打开 AI")), "one text object, with its space");
}
