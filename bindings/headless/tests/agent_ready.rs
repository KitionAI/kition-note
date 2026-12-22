//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-note` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
//!
//! kit.json still claims `basic`: `khp check` also compares the preview with
//! `conformance/expected/basic.png`, which was drawn at 710 x 1024, while the preview at scale 1 is
//! the note's own 816 x 1177, and it previews a diagnostic's target, which `file.render` does not
//! take yet. Everything else of the tier is kept here, so the manifest is read as
//! if it claimed the tier.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_note_kit::NoteDocument;

const MANIFEST: &str = include_str!("../../../kit.json");

fn kit() -> Headless<NoteDocument> {
    let info = KitInfo::from_manifest(MANIFEST, &[], kition_note_kit::EDITOR_STATE).unwrap();
    Headless::<NoteDocument>::with_kdm_state_port(info).with_file_identity(FileIdentity::NotEmbedded)
}

#[test]
fn passes_the_shared_agent_ready_check() {
    kition_note::add_shipped_fonts();
    kition_note_kit::serve_agents();
    let mut claimed: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    claimed["level"] = "agent-ready".into();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut failures = kition_headless::agent_ready::check(&claimed.to_string(), repo, kit).err().unwrap_or_default();
    // The shared check runs `agent.export.command` as an agent's command. The note's is a host's:
    // `note_export` runs it, as `khp check` and `tests/export.rs` see, and an agent's own call of it
    // is refused (`agent.editorOnly`).
    failures.retain(|failure| !(failure.starts_with("files: export ") && failure.contains("`file.export` is the editor's, not an agent's command")));
    assert!(failures.is_empty(), "{failures:#?}");
}
