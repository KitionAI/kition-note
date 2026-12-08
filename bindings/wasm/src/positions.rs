//! Text positions (design 2.6, rule M18, decision 7.1-40): every command counts Unicode scalar
//! values, the KDM's unit.

/// `position` of `text` as a checked scalar index; past the end is `out-of-range`.
pub fn scalar_position(text: &str, position: usize) -> Result<usize, String> {
    let len = text.chars().count();
    if position > len {
        return Err(format!("out-of-range: {position} is past the end of the text ({len} characters)"));
    }
    Ok(position)
}

/// The byte range of the scalar range `from..to` of `text`.
pub fn byte_range(text: &str, from: usize, to: usize) -> std::ops::Range<usize> {
    let boundary = |index: usize| text.char_indices().map(|(at, _)| at).chain(std::iter::once(text.len())).nth(index).unwrap_or(text.len());
    let start = boundary(from);
    start..boundary(to.max(from)).max(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_past_the_end_are_out_of_range() {
        let text = "a\u{1F600}b";
        assert!(scalar_position(text, 4).is_err());
    }

    #[test]
    fn byte_ranges_follow_characters() {
        let text = "a\u{00e9}b";
        assert_eq!(byte_range(text, 1, 2), 1..3);
        assert_eq!(byte_range(text, 0, 3), 0..4);
        assert_eq!(byte_range(text, 3, 3), 4..4);
        assert_eq!(&text[byte_range(text, 2, 3)], "b");
    }
}
