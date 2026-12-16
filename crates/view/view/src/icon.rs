//! A kit's small icon (Tessera's `icons/kit/<name>-small.svg`, which the editor hands over), read
//! into filled shapes the view draws on a file card at any scale. Only what those icons use is
//! read: `<path d>` and `<rect x y width height rx>`, each with a `fill` colour (`#rgb` or
//! `#rrggbb`) and a `fill-opacity`, on the `viewBox` of the `<svg>`. Anything else is skipped.

use kurbo::{BezPath, Shape};

/// The most bytes of markup read, and the most shapes kept.
const MAX_BYTES: usize = 64 * 1024;
const MAX_SHAPES: usize = 64;

/// A kit icon: its shapes on a square of `size` units.
#[derive(Clone, Debug)]
pub struct KitIcon {
    pub size: f64,
    pub shapes: Vec<(BezPath, [u8; 4])>,
}

/// The value of attribute `name` in a tag's text (`name="value"` or `name='value'`).
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest.get(..at).and_then(|text| text.chars().last());
        let after = rest.get(at + name.len()..)?;
        let after_trimmed = after.trim_start();
        if before.is_some_and(char::is_whitespace)
            && let Some(value) = after_trimmed.strip_prefix('=')
        {
            let value = value.trim_start();
            let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let body = value.get(1..)?;
            return body.find(quote).and_then(|end| body.get(..end));
        }
        rest = after;
    }
    None
}

fn number(tag: &str, name: &str) -> Option<f64> {
    attribute(tag, name)?.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

/// `#rgb` or `#rrggbb` at `opacity` (0 to 1); `None` for `none` or anything else.
fn colour(fill: &str, opacity: f64) -> Option<[u8; 4]> {
    let hex = fill.trim().strip_prefix('#')?;
    let digit = |index: usize, wide: bool| -> Option<u8> {
        if wide {
            u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok()
        } else {
            u8::from_str_radix(hex.get(index..index + 1)?, 16).ok().map(|value| value * 17)
        }
    };
    let wide = match hex.len() {
        6 => true,
        3 => false,
        _ => return None,
    };
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some([digit(0, wide)?, digit(1, wide)?, digit(2, wide)?, alpha])
}

/// Reads a kit's small icon; `None` when it has no shape this reads.
pub fn read(svg: &str) -> Option<KitIcon> {
    let svg = svg.get(..svg.len().min(MAX_BYTES)).unwrap_or("");
    let mut size = 16.0;
    let mut shapes = Vec::new();
    for tag in svg.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        if name == "svg" {
            if let Some(view) = attribute(tag, "viewBox") {
                let parts: Vec<f64> = view.split([' ', ',']).filter_map(|part| part.trim().parse().ok()).collect();
                if let [_, _, width, height] = parts.as_slice()
                    && *width > 0.0
                    && *height > 0.0
                {
                    size = width.max(*height);
                }
            }
            continue;
        }
        let opacity = number(tag, "fill-opacity").unwrap_or(1.0);
        let fill = colour(attribute(tag, "fill").unwrap_or("#000"), opacity);
        let path = match name {
            "path" => attribute(tag, "d").and_then(|data| BezPath::from_svg(data).ok()),
            "rect" => {
                let (x, y) = (number(tag, "x").unwrap_or(0.0), number(tag, "y").unwrap_or(0.0));
                let (width, height) = (number(tag, "width").unwrap_or(0.0), number(tag, "height").unwrap_or(0.0));
                let radius = number(tag, "rx").unwrap_or(0.0).max(0.0);
                (width > 0.0 && height > 0.0).then(|| kurbo::RoundedRect::new(x, y, x + width, y + height, radius).to_path(0.01))
            }
            _ => None,
        };
        if let (Some(path), Some(fill)) = (path, fill) {
            shapes.push((path, fill));
            if shapes.len() == MAX_SHAPES {
                break;
            }
        }
    }
    (!shapes.is_empty()).then_some(KitIcon { size, shapes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_shapes_of_a_kit_icon() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="1" y="6" width="14" height="9" rx="1.5" fill="#2d2f3a"/><path d="M1 2H15V5H1Z" fill="#fff" fill-opacity=".6"/><circle cx="1" cy="1" r="1" fill="#000"/></svg>"##;
        let icon = read(svg).expect("an icon");
        assert_eq!(icon.size, 16.0);
        assert_eq!(icon.shapes.len(), 2, "the circle is not read");
        assert_eq!(icon.shapes[0].1, [0x2d, 0x2f, 0x3a, 255]);
        assert_eq!(icon.shapes[1].1, [255, 255, 255, 153]);
        assert!(read("<svg></svg>").is_none());
        assert!(read("not markup").is_none());
        assert!(read(r#"<svg><path d="M0 0L1 1" fill="none"/></svg>"#).is_none(), "an unfilled shape is not drawn");
    }
}
