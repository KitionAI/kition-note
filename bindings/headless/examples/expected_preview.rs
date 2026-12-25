//! Writes the expected preview of `conformance/basic.md`, `conformance/expected/basic.png`, that
//! `khp check` compares `note_inspect {preview: true}` with (the Kit Harness Protocol's
//! conformance check): drawn by the kit's own engine with the fonts the kit ships, through the
//! same `file.render` at scale 1 (`agent.render`) a kits server asks the headless kit for.
//!
//! `cargo run -p kition-note --example expected_preview` (with kition-resources beside the repository or
//! `KITION_RESOURCES_DIR` set, as for the executable). Review the picture before committing it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use base64::Engine as _;
use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use kition_note_kit::NoteDocument;

fn main() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    kition_note_kit::fonts_from_package();
    assert_eq!(
        kition_headless::give_resources::<NoteDocument>(&repo),
        Ok(kition_note_fonts::PACKAGE.len()),
        "every font the kit brings: set KITION_RESOURCES_DIR (docs/development.md, Fonts)"
    );
    let root = std::env::temp_dir().join(format!("kition-note-expected-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::copy(repo.join("conformance/basic.md"), root.join("basic.md")).unwrap();
    let mut kit = Headless::<NoteDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_note_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let opened = kit.open(OpenRequest { file: &folder.file("basic.md").unwrap(), read_only: true, create: None }).unwrap();
    let scale = serde_json::Map::from_iter([("scale".to_owned(), 1.into())]);
    let answer = kit.execute(&opened.id, "file.render", scale, Origin::System).unwrap().result.unwrap();
    let png = base64::engine::general_purpose::STANDARD.decode(answer["png"].as_str().unwrap()).unwrap();
    let target = repo.join("conformance/expected/basic.png");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, &png).unwrap();
    println!("conformance/expected/basic.png: {} x {}", answer["pixelWidth"], answer["pixelHeight"]);
    let _ = std::fs::remove_dir_all(root);
}
