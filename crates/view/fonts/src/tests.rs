use super::*;

/// The `kition-resources` checkout: `KITION_RESOURCES_DIR`, else the sibling of this repository.
pub fn checkout() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../kition-resources"));
    dir.join("fonts").join(PACKAGE[0].file).exists().then_some(dir)
}

fn registered() -> bool {
    match checkout() {
        Some(dir) => register_dir(&dir) == PACKAGE.len(),
        None => {
            eprintln!("skipped: no kition-resources checkout (set KITION_RESOURCES_DIR)");
            false
        }
    }
}

#[test]
fn faces_take_their_roles_and_a_mixed_line_shapes_in_runs() {
    if !registered() {
        return;
    }
    let runs = shape("Hello 世界 again", Family::Sans, REGULAR);
    assert_eq!(runs.len(), 3, "Latin, CJK, Latin: {runs:?}");
    let clusters: Vec<usize> = runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| glyph.cluster)).collect();
    assert!(clusters.windows(2).all(|pair| pair.first() <= pair.get(1)), "clusters in text order");
    assert!(runs.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.id != 0)), "no missing glyphs");
    let mono = shape("let x = 1;", Family::Mono, REGULAR);
    assert_eq!(mono.len(), 1);
    let widths: Vec<f32> = mono.iter().flat_map(|run| run.glyphs.iter().map(|glyph| glyph.advance)).collect();
    assert!(widths.windows(2).all(|pair| pair.first() == pair.get(1)), "monospace advances are equal");
}

#[test]
fn korean_shapes_in_its_own_face_and_chinese_keeps_the_fallback() {
    if !registered() {
        return;
    }
    for family in [Family::Sans, Family::Mono] {
        let runs = shape("abc 한국어 世界", family, REGULAR);
        assert_eq!(runs.len(), 3, "Latin, Korean, Chinese: {runs:?}");
        assert!(runs.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.id != 0)), "no missing glyphs: {runs:?}");
        assert_ne!(runs[1].face, runs[2].face, "two faces");
        assert_eq!(shape("世界", family, REGULAR)[0].face, runs[2].face, "Chinese draws as it does without Korean beside it");
        assert!(!outline(runs[1].face, REGULAR, runs[1].glyphs[0].id).elements().is_empty(), "the syllable is drawn");
        assert!(embolden(runs[1].face, BOLD) > 0.0, "bold Korean is stroked: its face has one weight");
    }
}

#[test]
fn bold_is_heavier_and_outlines_are_cached() {
    if !registered() {
        return;
    }
    let regular = shape("m", Family::Sans, REGULAR);
    let bold = shape("m", Family::Sans, BOLD);
    let (Some(r), Some(b)) = (regular.first().and_then(|run| run.glyphs.first()), bold.first().and_then(|run| run.glyphs.first())) else {
        panic!("no glyphs");
    };
    assert!(b.advance > r.advance, "bold m is wider ({} vs {})", b.advance, r.advance);
    let face = regular.first().map(|run| run.face).unwrap_or(FaceId(0));
    let first = outline(face, BOLD, b.id);
    assert!(!first.elements().is_empty());
    assert!(Arc::ptr_eq(&first, &outline(face, BOLD, b.id)), "cached");
    assert_ne!(outline(face, REGULAR, r.id).elements(), first.elements(), "weights draw differently");
}

#[test]
fn bytes_that_are_not_a_font_are_refused() {
    assert!(add_font(b"not a font".to_vec()).is_err());
}

#[test]
fn emoji_shape_in_the_color_face_and_sequences_are_one_glyph() {
    if !registered() {
        return;
    }
    let runs = shape("a\u{1F600}b", Family::Sans, REGULAR);
    assert_eq!(runs.len(), 3, "text, emoji, text: {runs:?}");
    let spaced = shape("a \u{2728} b", Family::Sans, REGULAR);
    assert_eq!(spaced.len(), 3, "the space after an emoji is the text's: {spaced:?}");
    assert_eq!(spaced[0].face, spaced[2].face);
    let emoji = runs.get(1).unwrap();
    assert!(color_steps(emoji.face, emoji.glyphs[0].id).is_some_and(|steps| !steps.is_empty()), "the emoji has color layers");
    assert!(color_steps(runs[0].face, runs[0].glyphs[0].id).is_none(), "a letter has none");
    // Digits and # are text, unless an emoji variation selector or a keycap mark follows.
    assert_eq!(shape("# 1 2", Family::Sans, REGULAR).len(), 1);
    let keycap = shape("1\u{FE0F}\u{20E3}", Family::Sans, REGULAR);
    assert_eq!((keycap.len(), keycap[0].glyphs.iter().filter(|glyph| glyph.advance > 0.0).count()), (1, 1), "a keycap: {keycap:?}");
    let family = shape("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}", Family::Sans, REGULAR);
    assert_eq!(family.len(), 1);
    assert_eq!(family[0].glyphs.iter().filter(|glyph| glyph.advance > 0.0).count(), 1, "a ZWJ family is one glyph: {family:?}");
    // A text variation selector keeps a symbol as text.
    let text = shape("\u{2764}\u{FE0E}", Family::Sans, REGULAR);
    assert!(text.iter().all(|run| color_steps(run.face, run.glyphs[0].id).is_none()));
}

#[test]
fn a_static_face_is_emboldened_and_a_variable_one_is_not() {
    if !registered() {
        return;
    }
    let face_of = |text: &str| shape(text, Family::Sans, REGULAR).first().map(|run| (run.face, run.upem)).unwrap();
    let (fallback, upem) = face_of("中");
    assert!(embolden(fallback, SEMIBOLD) > 0.0, "the fallback face has no wght axis: bold is drawn");
    assert!(embolden(fallback, BOLD) > embolden(fallback, SEMIBOLD), "bolder strokes wider");
    assert!((embolden(fallback, BOLD) - upem * 300.0 / 6600.0).abs() < 1e-3, "about upem/22 at 700");
    assert_eq!(embolden(fallback, REGULAR), 0.0, "regular is drawn as it is");
    let (inter, _) = face_of("a");
    assert_ne!(inter, fallback);
    assert_eq!(embolden(inter, BOLD), 0.0, "a variable face is bold by its wght axis");
}
