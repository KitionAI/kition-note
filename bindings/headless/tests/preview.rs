//! The preview an agent gets of `conformance/basic.md` (KHP A39) is the expected one,
//! `conformance/expected/basic.png`, within the tolerance the kit states in
//! `conformance/expected/tolerance.json`, compared as `khp check` compares them: drawn by the kit's
//! own engine with the fonts it ships, through `file.render` at scale 1, the render command
//! (`agent.render`) a kits server asks for a preview.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use base64::Engine as _;
use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use kition_note_kit::NoteDocument;
use serde_json::{Map, Value};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn params() -> Map<String, Value> {
    Map::from_iter([("scale".to_owned(), 1.into())])
}

fn decode(png: &[u8]) -> image::RgbaImage {
    image::load_from_memory_with_format(png, image::ImageFormat::Png).unwrap().to_rgba8()
}

#[test]
fn the_preview_of_basic_is_the_expected_preview_within_the_stated_tolerance() {
    kition_note_kit::fonts_from_package();
    assert_eq!(kition_headless::give_resources::<NoteDocument>(&repo()), Ok(kition_note_fonts::PACKAGE.len()), "every font the kit brings");
    let root = std::env::temp_dir().join(format!("kition-note-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::copy(repo().join("conformance/basic.md"), root.join("basic.md")).unwrap();
    let mut kit = Headless::<NoteDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_note_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let opened = kit.open(OpenRequest { file: &folder.file("basic.md").unwrap(), read_only: true, create: None }).unwrap();
    let answer = kit.execute(&opened.id, "file.render", params(), Origin::System).unwrap().result.unwrap();
    let preview = decode(&base64::engine::general_purpose::STANDARD.decode(answer["png"].as_str().unwrap()).unwrap());
    let first = *preview.get_pixel(0, 0);
    assert!(preview.pixels().any(|pixel| *pixel != first), "the preview is not one colour");

    let expected = decode(&std::fs::read(repo().join("conformance/expected/basic.png")).unwrap());
    let tolerance: Value = serde_json::from_slice(&std::fs::read(repo().join("conformance/expected/tolerance.json")).unwrap()).unwrap();
    let delta = tolerance["maxChannelDelta"].as_u64().unwrap();
    let allowed = tolerance["maxDifferentPixels"].as_u64().unwrap();
    assert_eq!(preview.dimensions(), expected.dimensions());
    let different =
        preview.pixels().zip(expected.pixels()).filter(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(a, b)| u64::from(a.abs_diff(*b)) > delta)).count()
            as u64;
    assert!(different <= allowed, "{different} pixels differ from expected/basic.png, the tolerance allows {allowed}");
    let _ = std::fs::remove_dir_all(root);
}
