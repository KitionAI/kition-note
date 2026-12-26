//! The file commands every kit answers (KitCommon 1.0, section 3) that read the whole note:
//! `file.inspect` (its structure), `file.properties` (its facts; a note's metadata is its front
//! matter, which the property commands change) and `file.render` (a picture of the note for an
//! agent).

use std::ops::Range;

use base64::Engine as _;
use kition_kit::KitDocument;
use serde_json::{Value, json};

use crate::NoteDocument;
use crate::projection::{Id, Kind};

/// The largest scale `file.render` draws at, in pixels per document pixel.
const MAX_RENDER_SCALE: f64 = 2.0;
/// The range of `maxSize`, the longer side in pixels.
const MAX_SIZE: std::ops::RangeInclusive<u64> = 16..=4096;
/// How far down `file.render` draws the note, in document pixels.
const MAX_RENDER_HEIGHT: u32 = 4096;
/// What `file.render` shows above and below a `target`, in document pixels.
const TARGET_MARGIN: f64 = 16.0;
/// The most headings `file.inspect` lists.
const OUTLINE: usize = 200;

impl NoteDocument {
    /// `file.inspect`: the note's structure, from what `inspect` reads.
    pub(crate) fn inspect_file(&self) -> Result<Value, String> {
        let inspected = self.inspect()?;
        let count = |path: &[&str]| path.iter().try_fold(&inspected, |node, key| node.get(*key)).and_then(Value::as_u64).unwrap_or(0);
        let outline: Vec<Value> =
            inspected.get("outline").and_then(Value::as_array).map(|items| items.iter().take(OUTLINE).cloned().collect()).unwrap_or_default();
        Ok(json!({
            "title": inspected.get("heading").cloned().unwrap_or(Value::Null),
            "outline": outline,
            "headings": count(&["headings"]),
            "words": count(&["words"]),
            "characters": count(&["characters"]),
            "lines": count(&["lines"]),
            "pages": count(&["pages"]),
            "tables": inspected.get("tables").and_then(Value::as_array).map_or(0, Vec::len),
            "tasks": { "open": count(&["tasks", "open"]), "done": count(&["tasks", "done"]) },
            "comments": { "open": count(&["comments", "open"]), "resolved": count(&["comments", "resolved"]) },
        }))
    }

    /// `file.properties`: the note's facts as `{ key, label, value }` rows; no metadata (the
    /// note's properties are its front matter).
    pub(crate) fn file_properties(&self) -> Result<Value, String> {
        let inspected = self.inspect()?;
        let number = |path: &[&str]| path.iter().try_fold(&inspected, |node, key| node.get(*key)).and_then(Value::as_u64).unwrap_or(0).to_string();
        let fact = |key: &str, label: &str, value: String| json!({ "key": key, "label": label, "value": value });
        let mut facts = Vec::new();
        if let Some(title) = inspected.get("heading").and_then(Value::as_str) {
            facts.push(fact("title", "Title", title.to_owned()));
        }
        facts.push(fact("words", "Words", number(&["words"])));
        facts.push(fact("characters", "Characters", number(&["characters"])));
        facts.push(fact("lines", "Lines", number(&["lines"])));
        facts.push(fact("headings", "Headings", number(&["headings"])));
        facts.push(fact("tasks", "Tasks", format!("{} open, {} done", number(&["tasks", "open"]), number(&["tasks", "done"]))));
        facts.push(fact(
            "comments",
            "Comment threads",
            format!("{} open, {} resolved", number(&["comments", "open"]), number(&["comments", "resolved"])),
        ));
        facts.push(fact("bytes", "Size", format!("{} bytes", self.file_bytes(None)?.len())));
        Ok(json!({ "facts": facts, "metadata": {} }))
    }

    /// `file.render`: the top of the note as the editor draws it, or the lines of its `target`, as a
    /// PNG.
    pub(crate) fn render_file(&self, params: &Value) -> Result<Value, String> {
        let mut scale = match params.get("scale") {
            None | Some(Value::Null) => 1.0,
            Some(value) => value.as_f64().filter(|scale| scale.is_finite() && *scale > 0.0 && *scale <= MAX_RENDER_SCALE).ok_or_else(|| {
                format!("invalid-params: file.render's scale is {value}: pixels per document pixel, more than 0 and at most {MAX_RENDER_SCALE}")
            })?,
        };
        let (top, height) = match params.get("target").filter(|target| !target.is_null()) {
            Some(target) => self.band(target)?,
            None => self.whole(),
        };
        let (width, height) = (self.width().max(1), height.clamp(1, MAX_RENDER_HEIGHT));
        if let Some(value) = params.get("maxSize").filter(|value| !value.is_null()) {
            let max = value.as_u64().filter(|max| MAX_SIZE.contains(max)).ok_or_else(|| {
                format!("invalid-params: file.render's maxSize is {value}: the longer side in pixels, {} to {}", MAX_SIZE.start(), MAX_SIZE.end())
            })?;
            scale = scale.min(max as f64 / f64::from(width.max(height)));
        }
        let side = |extent: u32| ((f64::from(extent) * scale).round() as u32).clamp(1, kition_kit::MAX_RENDER_SIDE);
        let (w, h) = (side(width), side(height));
        let rgba = self.render(0.0, f64::from(top), scale, w, h)?;
        let picture = image::RgbaImage::from_raw(w, h, rgba).ok_or("file.render: the drawing has another size")?;
        let mut png = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut png, image::ImageFormat::Png).map_err(|error| format!("file.render: {error}"))?;
        Ok(json!({
            "png": base64::engine::general_purpose::STANDARD.encode(png.into_inner()),
            "mimeType": "image/png",
            "pixelWidth": w,
            "pixelHeight": h,
            "scale": scale,
        }))
    }

    /// The whole note, as [`Self::band`] answers a part of it.
    fn whole(&self) -> (u32, u32) {
        (0, self.height())
    }

    /// The lines `target` names, as the top and the height of the band of the view that shows them,
    /// in document pixels.
    fn band(&self, target: &Value) -> Result<(u32, u32), String> {
        let Some(place) = self.target_place(target)? else { return Ok(self.whole()) };
        // A large note lays out exactly only what it shows, which moves what is below it.
        let (from, to) = self.lines_band(&place);
        self.realized(from, to);
        let (from, to) = self.lines_band(&place);
        let top = (from - TARGET_MARGIN).max(0.0).floor();
        let bottom = (to + TARGET_MARGIN).min(f64::from(self.height())).ceil();
        Ok((top as u32, (bottom - top).max(1.0) as u32))
    }

    /// From the top of the first line of the bytes `place` to the bottom of the last one.
    fn lines_band(&self, place: &Range<usize>) -> (f64, f64) {
        let view = self.view();
        let line = |at: usize| view.styles().line_of(at.min(view.text().len()));
        let (first, last) = (line(place.start), line(place.end.saturating_sub(1).max(place.start)));
        let mut band: Option<(f32, f32)> = None;
        // A line a fold hides has no height.
        for shown in view.lines().get(first..=last).unwrap_or(&[]).iter().filter(|line| line.boxed.height > 0.0) {
            let (top, bottom) = (shown.y - shown.pad_top, shown.y + shown.boxed.height + shown.pad_bottom);
            band = Some(band.map_or((top, bottom), |(from, to)| (from.min(top), to.max(bottom))));
        }
        let (from, to) = band.unwrap_or_else(|| {
            let caret = view.caret(place.start);
            (caret.top, caret.top + caret.height)
        });
        (f64::from(from), f64::from(to))
    }

    /// What `file.render`'s `target` names, in bytes of the text: an object by the id the inspect
    /// lists (`id`), or what a diagnostic of `note_check` is about (`objectId`, and `path`, the
    /// line and column it gives); `None` is the whole note.
    fn target_place(&self, target: &Value) -> Result<Option<Range<usize>>, String> {
        let member = |key: &str| target.get(key).filter(|value| !value.is_null());
        if let Some(other) = target.as_object().and_then(|members| members.keys().find(|key| !["id", "objectId", "path"].contains(&key.as_str()))) {
            return Err(format!("invalid-params: file.render's `target` takes `id`, or `objectId` and `path`, not `{other}`"));
        }
        let (key, id) = match (member("id"), member("objectId")) {
            (Some(id), None) => ("id", id),
            (None, Some(id)) => ("objectId", id),
            _ => {
                return Err("invalid-params: file.render's `target` takes `id` (an id the inspect lists, as `section:2`) or a diagnostic's `objectId` and `path`".into());
            }
        };
        let object = match id.as_str() {
            Some(crate::premise::ROOT) => None,
            Some(named) => match Id::parse(named) {
                Some(id) => {
                    self.object_place(id).map(Some).ok_or_else(|| format!("not-found: file.render's `target.{key}`: the note has no {named} now"))?
                }
                None => {
                    return Err(format!("invalid-params: file.render's `target.{key}` is {id}: `note`, or an id the inspect lists, as `section:2`"));
                }
            },
            None => return Err(format!("invalid-params: file.render's `target.{key}` is {id}: `note`, or an id the inspect lists, as `section:2`")),
        };
        let Some(path) = member("path") else { return Ok(object) };
        if key == "id" {
            return Err("invalid-params: file.render's `target.path` goes with a diagnostic's `objectId`, not with `id`".into());
        }
        let number = |part: Option<&str>| part.and_then(|part| part.parse::<usize>().ok()).filter(|number| *number > 0);
        let mut parts = path.as_str().and_then(|path| path.strip_prefix("body:")).unwrap_or_default().split(':');
        let (Some(line), Some(_), None) = (number(parts.next()), number(parts.next()), parts.next()) else {
            return Err(format!(
                "invalid-params: file.render's `target.path` is {path}: `body:<line>:<column>`, both from 1, as a diagnostic gives it"
            ));
        };
        let view = self.view();
        let starts = &view.styles().starts;
        let start =
            starts.get(line - 1).copied().ok_or_else(|| format!("not-found: file.render's `target.path`: the note has no line {line} now"))?;
        Ok(Some(start..starts.get(line).copied().unwrap_or(self.text().len())))
    }

    /// Where the projection's object `id` is, in bytes of the text: a section with its subsections,
    /// any other object's own text.
    fn object_place(&self, id: Id) -> Option<Range<usize>> {
        let ids = self.ids();
        let item = ids.now().find(id)?;
        if id.kind != Kind::Section {
            return Some(item.span.clone());
        }
        let index = kition_note_markdown::index(self.text());
        let end = index.headings.iter().find(|heading| heading.range.start == item.span.start).map(|heading| heading.section.end);
        Some(item.span.start..end.unwrap_or(item.span.end))
    }
}
