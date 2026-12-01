//! The pages as a PDF 1.4 file: the layout's marks in each page's content stream, links as URI
//! annotations. Deterministic: the same note and options give the same bytes (no dates, no ids,
//! fonts and glyphs numbered in order of first use).
//!
//! Text set in the note's faces ([`Mark::Glyphs`]) is drawn with Type 3 fonts built from the
//! faces' own glyphs: one font per face and weight, in chunks of up to 256 glyphs, each glyph a
//! procedure that fills its outline (and strokes it as well where the face is drawn bold by
//! stroking, [`kition_note_fonts::embolden`]). An emoji's procedure paints its colour layers:
//! solid fills, linear and radial gradients as axial and radial shadings, a sweep gradient as the
//! mean of its colours; the layers' composite modes and alpha are not applied. Each font has a
//! `ToUnicode` map from its codes to the text its glyphs stand for, so the text can be selected,
//! copied and searched. Such a PDF compresses every stream (zlib).
//!
//! Text in the standard faces ([`Mark::Text`], when no face of the note is registered) is
//! Helvetica and Courier (Windows-1252, not embedded: every reader has them), and such a PDF's
//! streams are not compressed.

use std::collections::HashMap;

use kition_note_fonts::{Brush, FaceId, Paint, Step};
use kurbo::{PathEl, Shape};

use crate::layout::{Color, Layout, Mark, TEXT};
use crate::metrics::{Face, win_ansi};

/// A number for a content stream: at most two decimals, no trailing zeros.
fn num(value: f64) -> String {
    if !value.is_finite() {
        return "0".into();
    }
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() { "0".into() } else { text.to_owned() }
}

fn color(color: Color) -> String {
    format!("{} {} {}", num(f64::from(color.0) / 255.0), num(f64::from(color.1) / 255.0), num(f64::from(color.2) / 255.0))
}

/// A PDF literal string of Windows-1252 bytes; characters it cannot hold become `?` (the layout
/// draws those as boxes and never puts them in text marks).
fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('(');
    for c in text.chars() {
        let byte = win_ansi(c).unwrap_or(b'?');
        match byte {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(char::from(byte));
            }
            0x20..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\{byte:03o}")),
        }
    }
    out.push(')');
    out
}

/// A PDF text string for any Unicode text (the document title): UTF-16BE with a byte order mark.
fn unicode_string(text: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in text.encode_utf16() {
        out.push_str(&format!("{unit:04X}"));
    }
    out.push('>');
    out
}

fn font_name(face: Face) -> &'static str {
    match face {
        Face::Regular => "F1",
        Face::Bold => "F2",
        Face::Italic => "F3",
        Face::BoldItalic => "F4",
        Face::Mono => "F5",
        Face::MonoBold => "F6",
    }
}

/// A Type 3 font: up to 256 glyphs of one face at one weight, by code.
struct Type3 {
    face: FaceId,
    weight: u16,
    /// Per code: the glyph, its advance in font units (as first seen), and the text it stands for.
    glyphs: Vec<(u32, f32, String)>,
}

/// The Type 3 fonts of a PDF, in order of first use, and each glyph's font and code.
#[derive(Default)]
struct Fonts {
    list: Vec<Type3>,
    codes: HashMap<(FaceId, u16, u32), (usize, u8)>,
    /// The font that takes a face and weight's next new glyph.
    open: HashMap<(FaceId, u16), usize>,
}

impl Fonts {
    /// The font and code of glyph `id` of `face` at `weight`, given one the first time it is used.
    /// `text` is what the glyph stands for (empty for a glyph after the first of its cluster).
    fn code(&mut self, face: FaceId, weight: u16, id: u32, advance: f32, text: &str) -> (usize, u8) {
        if let Some(&(index, code)) = self.codes.get(&(face, weight, id)) {
            if let Some(slot) = self.list.get_mut(index).and_then(|font| font.glyphs.get_mut(usize::from(code)))
                && slot.2.is_empty()
            {
                slot.2 = text.to_owned();
            }
            return (index, code);
        }
        let open = self.open.get(&(face, weight)).copied().filter(|index| self.list.get(*index).is_some_and(|font| font.glyphs.len() < 256));
        let index = open.unwrap_or_else(|| {
            self.list.push(Type3 { face, weight, glyphs: Vec::new() });
            self.open.insert((face, weight), self.list.len() - 1);
            self.list.len() - 1
        });
        let code = self.list.get_mut(index).map_or(0, |font| {
            font.glyphs.push((id, advance, text.to_owned()));
            u8::try_from(font.glyphs.len() - 1).unwrap_or(u8::MAX)
        });
        self.codes.insert((face, weight, id), (index, code));
        (index, code)
    }

    /// The advance code `code` of font `index` was given, in font units.
    fn advance(&self, index: usize, code: u8) -> f64 {
        self.list.get(index).and_then(|font| font.glyphs.get(usize::from(code))).map_or(0.0, |glyph| f64::from(glyph.1))
    }
}

/// A shaped mark's text object: the glyphs as codes of the Type 3 fonts, positioned where shaping
/// put them (a `TJ` adjustment wherever the font's own advance would put a glyph elsewhere).
fn glyphs_text(out: &mut String, fonts: &mut Fonts, mark: (f64, f64, f64, Face, Color, &str, &[kition_note_fonts::Run])) {
    let (x, y, size, face, fill, text, runs) = mark;
    let weight = face.weight();
    let slant = if face.italic() { 0.2 } else { 0.0 };
    // A cluster's text runs to the next cluster.
    let mut clusters: Vec<usize> = runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| glyph.cluster)).collect();
    clusters.sort_unstable();
    clusters.dedup();
    let cluster_text = |at: usize| {
        let end = clusters.iter().copied().find(|next| *next > at).unwrap_or(text.len());
        text.get(at..end).unwrap_or("")
    };
    let mut seen: Vec<usize> = Vec::new();
    out.push_str(&format!("BT {} rg {} RG 1 0 {} 1 {} {} Tm\n", color(fill), color(fill), num(slant), num(x), num(y)));
    let mut font: Option<usize> = None;
    let mut array = String::new();
    let mut hex = String::new();
    // Where shaping puts the pen, and where the PDF's own advances have put it, in ems.
    let (mut pen, mut at) = (0.0_f64, 0.0_f64);
    let flush = |array: &mut String, hex: &mut String| {
        if !hex.is_empty() {
            array.push('<');
            array.push_str(hex);
            array.push('>');
            hex.clear();
        }
    };
    for run in runs {
        let upem = f64::from(run.upem.max(1.0));
        for glyph in &run.glyphs {
            let first = !seen.contains(&glyph.cluster);
            if first {
                seen.push(glyph.cluster);
            }
            let (index, code) = fonts.code(run.face, weight, glyph.id, glyph.advance, if first { cluster_text(glyph.cluster) } else { "" });
            if font != Some(index) {
                flush(&mut array, &mut hex);
                if font.is_some() {
                    out.push_str(&format!("[{array}] TJ\n"));
                    array.clear();
                }
                out.push_str(&format!("/T{} {} Tf\n", index + 1, num(size)));
                font = Some(index);
            }
            let delta = pen + f64::from(glyph.x_offset) / upem - at;
            if (delta * upem).abs() > 0.5 {
                flush(&mut array, &mut hex);
                array.push_str(&format!(" {} ", num(-delta * 1000.0)));
                at += delta;
            }
            hex.push_str(&format!("{code:02X}"));
            // The width the font gives the code, as written in its `/Widths` (whole font units).
            at += fonts.advance(index, code).round() / upem;
            pen += f64::from(glyph.advance) / upem;
        }
    }
    flush(&mut array, &mut hex);
    if font.is_some() {
        out.push_str(&format!("[{array}] TJ\n"));
    }
    out.push_str("ET\n");
}

/// A number in font units for a glyph procedure: an integer.
fn unit(value: f64) -> String {
    if value.is_finite() { format!("{}", value.round() as i64) } else { "0".into() }
}

/// A path's operators, `flip` negating y (the faces' outlines are y-down, PDF's glyph space y-up);
/// quadratic segments become cubic ones.
fn path_ops(path: &kurbo::BezPath, flip: bool) -> String {
    let sign = if flip { -1.0 } else { 1.0 };
    let point = |p: kurbo::Point| format!("{} {}", unit(p.x), unit(p.y * sign));
    let mut out = String::new();
    let mut last = kurbo::Point::ZERO;
    let mut start = kurbo::Point::ZERO;
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(p) => {
                out.push_str(&format!("{} m\n", point(p)));
                (last, start) = (p, p);
            }
            PathEl::LineTo(p) => {
                out.push_str(&format!("{} l\n", point(p)));
                last = p;
            }
            PathEl::QuadTo(c, p) => {
                let c1 = last + (c - last) * (2.0 / 3.0);
                let c2 = p + (c - p) * (2.0 / 3.0);
                out.push_str(&format!("{} {} {} c\n", point(c1), point(c2), point(p)));
                last = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                out.push_str(&format!("{} {} {} c\n", point(c1), point(c2), point(p)));
                last = p;
            }
            PathEl::ClosePath => {
                out.push_str("h\n");
                last = start;
            }
        }
    }
    out
}

/// A colour step's RGB; the text's colour (`Paint::Foreground`) is the layout's text colour.
fn paint_rgb(paint: Paint) -> [f64; 3] {
    match paint {
        Paint::Rgba([r, g, b, _]) => [r, g, b].map(|channel| f64::from(channel) / 255.0),
        Paint::Foreground(_) => [TEXT.0, TEXT.1, TEXT.2].map(|channel| f64::from(channel) / 255.0),
    }
}

fn rgb(channels: [f64; 3]) -> String {
    channels.map(num).join(" ")
}

/// A gradient's colours along 0..1: a function of exponential pieces between its stops, stitched.
fn gradient_function(stops: &[(f32, Paint)]) -> String {
    let mut sorted: Vec<(f64, [f64; 3])> = stops.iter().map(|(offset, paint)| (f64::from(*offset).clamp(0.0, 1.0), paint_rgb(*paint))).collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let constant = |c: [f64; 3]| format!("<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>", rgb(c), rgb(c));
    let (Some(first), Some(last)) = (sorted.first().copied(), sorted.last().copied()) else { return constant([0.0; 3]) };
    if first.0 > 0.0 {
        sorted.insert(0, (0.0, first.1));
    }
    if last.0 < 1.0 {
        sorted.push((1.0, last.1));
    }
    let pieces: Vec<(f64, String)> = sorted
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] if b.0 > a.0 => Some((b.0, format!("<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>", rgb(a.1), rgb(b.1)))),
            _ => None,
        })
        .collect();
    match pieces.as_slice() {
        [] => constant(first.1),
        [(_, only)] => only.clone(),
        _ => {
            let bounds: Vec<String> = pieces.iter().take(pieces.len() - 1).map(|(end, _)| num(*end)).collect();
            let functions: Vec<&str> = pieces.iter().map(|(_, function)| function.as_str()).collect();
            let encode = vec!["0 1"; pieces.len()].join(" ");
            format!("<< /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{}] /Encode [{encode}] >>", functions.join(" "), bounds.join(" "))
        }
    }
}

/// A gradient brush as a shading dictionary; `None` for a solid or a sweep (drawn as one colour).
fn shading(brush: &Brush) -> Option<String> {
    match brush {
        Brush::Linear { p0, p1, stops, .. } => Some(format!(
            "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [{} {} {} {}] /Function {} /Extend [true true] >>",
            num(f64::from(p0.0)),
            num(f64::from(p0.1)),
            num(f64::from(p1.0)),
            num(f64::from(p1.1)),
            gradient_function(stops)
        )),
        Brush::Radial { c0, r0, c1, r1, stops, .. } => Some(format!(
            "<< /ShadingType 3 /ColorSpace /DeviceRGB /Coords [{} {} {} {} {} {}] /Function {} /Extend [true true] >>",
            num(f64::from(c0.0)),
            num(f64::from(c0.1)),
            num(f64::from(*r0)),
            num(f64::from(c1.0)),
            num(f64::from(c1.1)),
            num(f64::from(*r1)),
            gradient_function(stops)
        )),
        Brush::Solid(_) | Brush::Sweep { .. } => None,
    }
}

/// The colour operator of a solid or sweep brush (empty for the text's own colour, which a
/// coloured glyph inherits from the text object).
fn solid_colour(brush: &Brush) -> String {
    match brush {
        Brush::Solid(Paint::Foreground(_)) => String::new(),
        Brush::Solid(paint) => format!("{} rg ", rgb(paint_rgb(*paint))),
        Brush::Sweep { stops, .. } if !stops.is_empty() => {
            let count = stops.len() as f64;
            let sum = stops.iter().map(|(_, paint)| paint_rgb(*paint)).fold([0.0; 3], |sum, c| [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]]);
            format!("{} rg ", rgb(sum.map(|channel| channel / count)))
        }
        _ => String::new(),
    }
}

fn matrix(m: &[f32; 6]) -> String {
    m.map(|value| num_precise(f64::from(value))).join(" ")
}

/// A number with up to six decimals (a colour glyph's transforms).
fn num_precise(value: f64) -> String {
    if !value.is_finite() {
        return "0".into();
    }
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() { "0".into() } else { text.to_owned() }
}

/// A colour glyph's procedure: its steps (font units, y up), with the shadings it uses added to
/// `shadings` (named `/Sh<n>` in the font's resources).
fn colour_procedure(advance: f32, steps: &[Step], shadings: &mut Vec<String>) -> String {
    let mut out = format!("{} 0 d0\n", unit(f64::from(advance)));
    let mut depth = 0usize;
    let shade = |brush: &Brush, shadings: &mut Vec<String>| {
        shading(brush).map(|dictionary| {
            shadings.push(dictionary);
            format!("/Sh{} sh", shadings.len() - 1)
        })
    };
    for step in steps {
        match step {
            Step::PushTransform(m) => {
                out.push_str(&format!("q {} cm\n", matrix(m)));
                depth += 1;
            }
            Step::PushClip(path) => {
                out.push_str(&format!("q\n{}W n\n", path_ops(path, false)));
                depth += 1;
            }
            Step::PushClipBox([x0, y0, x1, y1]) => {
                let (x0, y0, x1, y1) = (f64::from(*x0), f64::from(*y0), f64::from(*x1), f64::from(*y1));
                out.push_str(&format!("q {} {} {} {} re W n\n", unit(x0), unit(y0), unit(x1 - x0), unit(y1 - y0)));
                depth += 1;
            }
            Step::PopTransform | Step::PopClip => {
                if depth > 0 {
                    out.push_str("Q\n");
                    depth -= 1;
                }
            }
            Step::FillPath { path, brush_transform, brush } => match shade(brush, shadings) {
                Some(paint) => {
                    let moved = brush_transform.as_ref().map(|m| format!("{} cm ", matrix(m))).unwrap_or_default();
                    out.push_str(&format!("q\n{}W n {moved}{paint} Q\n", path_ops(path, false)));
                }
                None => out.push_str(&format!("q {}\n{}f Q\n", solid_colour(brush), path_ops(path, false))),
            },
            Step::Fill(brush) => match shade(brush, shadings) {
                Some(paint) => out.push_str(&format!("q {paint} Q\n")),
                None => out.push_str(&format!("q {}-32768 -32768 65536 65536 re f Q\n", solid_colour(brush))),
            },
            Step::PushLayer(_) | Step::PopLayer => {}
        }
    }
    for _ in 0..depth {
        out.push_str("Q\n");
    }
    out
}

/// A plain glyph's procedure (font units): its outline filled, and stroked as wide as
/// [`kition_note_fonts::embolden`] says where the face is drawn bold by stroking.
fn outline_procedure(face: FaceId, weight: u16, id: u32, advance: f32) -> String {
    let path = kition_note_fonts::outline(face, weight, id);
    let advance = unit(f64::from(advance));
    if path.elements().is_empty() {
        return format!("{advance} 0 0 0 0 0 d1\n");
    }
    let stroke = f64::from(kition_note_fonts::embolden(face, weight));
    let bounds = path.bounding_box();
    let (llx, lly, urx, ury) =
        ((bounds.x0 - stroke).floor(), (-bounds.y1 - stroke).floor(), (bounds.x1 + stroke).ceil(), (-bounds.y0 + stroke).ceil());
    let mut out = format!("{advance} 0 {} {} {} {} d1\n", unit(llx), unit(lly), unit(urx), unit(ury));
    if stroke > 0.0 {
        out.push_str(&format!("{} w 1 j\n", num(stroke)));
    }
    out.push_str(&path_ops(&path, true));
    out.push_str(if stroke > 0.0 { "B\n" } else { "f\n" });
    out
}

/// A font's `ToUnicode` CMap: each code to the UTF-16BE of the text its glyph stands for.
fn to_unicode(font: &Type3) -> String {
    let rows: Vec<String> = font
        .glyphs
        .iter()
        .enumerate()
        .filter(|(_, glyph)| !glyph.2.is_empty())
        .map(|(code, glyph)| format!("<{code:02X}> <{}>", glyph.2.encode_utf16().map(|unit| format!("{unit:04X}")).collect::<String>()))
        .collect();
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n",
    );
    for block in rows.chunks(100) {
        out.push_str(&format!("{} beginbfchar\n{}\nendbfchar\n", block.len(), block.join("\n")));
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

/// A stream object: compressed with zlib (at a fixed level, so the bytes are the same every time)
/// in a PDF with shaped text, else as written.
fn stream(data: &str, compress: bool) -> Vec<u8> {
    if compress {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(data.as_bytes(), 6);
        let mut out = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", packed.len()).into_bytes();
        out.extend_from_slice(&packed);
        out.extend_from_slice(b"\nendstream");
        out
    } else {
        format!("<< /Length {} >>\nstream\n{data}endstream", data.len()).into_bytes()
    }
}

/// A page's links: each one's rectangle (PDF coordinates) and URI.
type Links = Vec<([f64; 4], String)>;

/// One page's content stream and its links.
fn content(marks: &[Mark], height: f64, fonts: &mut Fonts) -> (String, Links) {
    let mut out = String::new();
    let mut links = Vec::new();
    let flip = |y: f64| height - y;
    for mark in marks {
        match mark {
            Mark::Rect { x, y, w, h, fill } => {
                out.push_str(&format!("{} rg {} {} {} {} re f\n", color(*fill), num(*x), num(flip(y + h)), num(*w), num(*h)))
            }
            Mark::Line { x1, y1, x2, y2, width, color: stroke } => {
                out.push_str(&format!(
                    "{} w {} RG {} {} m {} {} l S\n",
                    num(*width),
                    color(*stroke),
                    num(*x1),
                    num(flip(*y1)),
                    num(*x2),
                    num(flip(*y2))
                ));
            }
            Mark::Text { x, y, size, face, color: fill, text } => {
                out.push_str(&format!(
                    "BT /{} {} Tf {} rg {} {} Td {} Tj ET\n",
                    font_name(*face),
                    num(*size),
                    color(*fill),
                    num(*x),
                    num(flip(*y)),
                    literal(text)
                ));
            }
            Mark::Glyphs { x, y, size, face, color: fill, text, runs, .. } => {
                glyphs_text(&mut out, fonts, (*x, flip(*y), *size, *face, *fill, text, runs));
            }
            Mark::Missing { x, y, w, h, color: stroke } => {
                out.push_str(&format!("0.6 w {} RG {} {} {} {} re S\n", color(*stroke), num(*x), num(flip(y + h)), num(*w), num(*h)));
            }
            Mark::Link { x, y, w, h, uri } => links.push(([*x, flip(y + h), x + w, flip(*y)], uri.clone())),
        }
    }
    (out, links)
}

/// A URI for a link annotation: printable ASCII only, escaped as a literal string.
fn uri_literal(uri: &str) -> String {
    let mut out = String::from("(");
    for byte in uri.bytes() {
        match byte {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(char::from(byte));
            }
            0x21..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out.push(')');
    out
}

/// Writes `layout` as a PDF; `title` goes into the document information.
pub fn write(layout: &Layout, title: &str) -> Vec<u8> {
    let (width, height) = (layout.size.width, layout.size.height);
    // Objects 1 catalog, 2 pages, 3 information, 4..=9 fonts; then per page its page, content and
    // links; then per Type 3 font the font, its ToUnicode map and its glyphs' procedures.
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(Vec::new());
    objects.push(format!("<< /Title {} /Producer (Kition Note) >>", unicode_string(title)).into_bytes());
    for face in Face::ALL {
        objects.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>", face.base_font()).into_bytes());
    }
    let pages: Vec<&[Mark]> = if layout.pages.is_empty() { vec![&[]] } else { layout.pages.iter().map(|page| page.marks.as_slice()).collect() };
    let compress = pages.iter().any(|marks| marks.iter().any(|mark| matches!(mark, Mark::Glyphs { .. })));
    // Every page's content first: it numbers the glyphs the Type 3 fonts hold.
    let mut glyph_fonts = Fonts::default();
    let contents: Vec<(String, Links)> = pages.iter().map(|marks| content(marks, height, &mut glyph_fonts)).collect();
    let mut first_type3 = objects.len() + 1 + contents.iter().map(|(_, links)| 2 + links.len()).sum::<usize>();
    let mut type3_ids = Vec::with_capacity(glyph_fonts.list.len());
    for font in &glyph_fonts.list {
        type3_ids.push(first_type3);
        first_type3 += 2 + font.glyphs.len();
    }
    let mut fonts =
        Face::ALL.iter().enumerate().map(|(index, face)| format!("/{} {} 0 R", font_name(*face), index + 4)).collect::<Vec<_>>().join(" ");
    for (index, id) in type3_ids.iter().enumerate() {
        fonts.push_str(&format!(" /T{} {id} 0 R", index + 1));
    }
    let mut kids = Vec::new();
    for (stream_text, links) in contents {
        let page_id = objects.len() + 1;
        let content_id = page_id + 1;
        let link_ids: Vec<usize> = (0..links.len()).map(|index| content_id + 1 + index).collect();
        let annots = if link_ids.is_empty() {
            String::new()
        } else {
            format!(" /Annots [{}]", link_ids.iter().map(|id| format!("{id} 0 R")).collect::<Vec<_>>().join(" "))
        };
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << {fonts} >> >> /Contents {content_id} 0 R{annots} >>",
                num(width),
                num(height)
            )
            .into_bytes(),
        );
        objects.push(stream(&stream_text, compress));
        for (rect, uri) in links {
            objects.push(
                format!(
                    "<< /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] /A << /S /URI /URI {} >> >>",
                    num(rect[0]),
                    num(rect[1]),
                    num(rect[2]),
                    num(rect[3]),
                    uri_literal(&uri)
                )
                .into_bytes(),
            );
        }
        kids.push(page_id);
    }
    for (font, id) in glyph_fonts.list.iter().zip(&type3_ids) {
        let upem = f64::from(kition_note_fonts::upem(font.face).max(1.0));
        // The font matrix's 1/upem, with enough decimals for any face's units.
        let scale = format!("{:.12}", 1.0 / upem);
        let scale = scale.trim_end_matches('0');
        let mut shadings: Vec<String> = Vec::new();
        let procedures: Vec<String> = font
            .glyphs
            .iter()
            .map(|(glyph, advance, _)| match kition_note_fonts::color_steps(font.face, *glyph) {
                Some(steps) => colour_procedure(*advance, &steps, &mut shadings),
                None => outline_procedure(font.face, font.weight, *glyph, *advance),
            })
            .collect();
        let names: Vec<String> = (0..font.glyphs.len()).map(|code| format!("/g{code}")).collect();
        let char_procs: Vec<String> = names.iter().enumerate().map(|(code, name)| format!("{name} {} 0 R", id + 2 + code)).collect();
        let widths: Vec<String> = font.glyphs.iter().map(|(_, advance, _)| unit(f64::from(*advance))).collect();
        let shading_names: Vec<String> = shadings.iter().enumerate().map(|(index, dictionary)| format!("/Sh{index} {dictionary}")).collect();
        let resources = if shading_names.is_empty() { "<< >>".to_owned() } else { format!("<< /Shading << {} >> >>", shading_names.join(" ")) };
        objects.push(
            format!(
                "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 0 0] /FontMatrix [{scale} 0 0 {scale} 0 0] /CharProcs << {} >> /Encoding << /Type /Encoding /Differences [0 {}] >> /FirstChar 0 /LastChar {} /Widths [{}] /Resources {resources} /ToUnicode {} 0 R >>",
                char_procs.join(" "),
                names.join(" "),
                font.glyphs.len().saturating_sub(1),
                widths.join(" "),
                id + 1
            )
            .into_bytes(),
        );
        objects.push(stream(&to_unicode(font), compress));
        for procedure in &procedures {
            objects.push(stream(procedure, compress));
        }
    }
    if let Some(pages) = objects.get_mut(1) {
        *pages =
            format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.iter().map(|id| format!("{id} 0 R")).collect::<Vec<_>>().join(" "), kids.len())
                .into_bytes();
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}
