//! The file commands every kit answers (KitCommon 1.0, section 3) that read the whole note:
//! `file.inspect` (its structure), `file.properties` (its facts; a note's metadata is its front
//! matter, which the property commands change) and `file.render` (a picture of the note for an
//! agent).

use base64::Engine as _;
use kition_kit::KitDocument;
use serde_json::{Value, json};

use crate::NoteDocument;

/// The largest scale `file.render` draws at, in pixels per document pixel.
const MAX_RENDER_SCALE: f64 = 2.0;
/// The range of `maxSize`, the longer side in pixels.
const MAX_SIZE: std::ops::RangeInclusive<u64> = 16..=4096;
/// How far down `file.render` draws the note, in document pixels.
const MAX_RENDER_HEIGHT: u32 = 4096;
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
        facts.push(fact("bytes", "Size", format!("{} bytes", self.save(None)?.len())));
        Ok(json!({ "facts": facts, "metadata": {} }))
    }

    /// `file.render`: the top of the note as the editor draws it, as a PNG.
    pub(crate) fn render_file(&self, params: &Value) -> Result<Value, String> {
        let mut scale = match params.get("scale") {
            None | Some(Value::Null) => 1.0,
            Some(value) => value.as_f64().filter(|scale| scale.is_finite() && *scale > 0.0 && *scale <= MAX_RENDER_SCALE).ok_or_else(|| {
                format!("invalid-params: file.render's scale is {value}: pixels per document pixel, more than 0 and at most {MAX_RENDER_SCALE}")
            })?,
        };
        let (width, height) = (self.width().max(1), self.height().clamp(1, MAX_RENDER_HEIGHT));
        if let Some(value) = params.get("maxSize").filter(|value| !value.is_null()) {
            let max = value.as_u64().filter(|max| MAX_SIZE.contains(max)).ok_or_else(|| {
                format!("invalid-params: file.render's maxSize is {value}: the longer side in pixels, {} to {}", MAX_SIZE.start(), MAX_SIZE.end())
            })?;
            scale = scale.min(max as f64 / f64::from(width.max(height)));
        }
        let side = |extent: u32| ((f64::from(extent) * scale).round() as u32).clamp(1, kition_kit::MAX_RENDER_SIDE);
        let (w, h) = (side(width), side(height));
        let rgba = self.render(0.0, 0.0, scale, w, h)?;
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
}
