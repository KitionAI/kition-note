//! `kition-note` draws with the fonts the kit brings (KHP A39), wherever it runs: its previews and
//! exports lay the note out with the faces its editor gives the engine (Inter, JetBrains Mono, Droid
//! Sans Fallback, Nanum Gothic and Noto Color Emoji), with no environment variable naming a font
//! folder. Before, the executable registered no face, so previews drew the note's text as bars. They
//! are files the kit's lock lists, beside the executable or in the machine's folder for all kits, and
//! the executable holds none of them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_note_kit::NoteDocument;
use serde_json::json;

const PROGRAM: &str = env!("CARGO_BIN_EXE_kition-note");
/// Prose, Chinese, Korean, an emoji and code: every face the kit has.
const TEXT: &str = "# Plan\n\nSales \u{8ba1}\u{5212} \u{d55c}\u{ad6d}\u{c5b4} \u{1F600} `make`\n";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The PDF `kition-note` exports of the note; a kit's process is started with an empty environment.
async fn exported() -> Vec<u8> {
    let dir = folder();
    std::fs::write(dir.join("Plan.md"), TEXT).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(dir.clone()), vec![(kit, Some(PathBuf::from(PROGRAM)))]);
    let input = json!({ "path": "Plan.md", "to": "Plan.pdf" });
    let answer = tools::call_as(&kits, "note_export", &input, CallOptions::default(), "agent-fonts").await.expect("a tool");
    answer.unwrap_or_else(|error| panic!("note_export: {error:?}"));
    kits.shutdown().await;
    let pdf = std::fs::read(dir.join("Plan.pdf")).unwrap();
    let _ = std::fs::remove_dir_all(dir);
    pdf
}

fn folder() -> PathBuf {
    let root = std::env::temp_dir().join(format!("kition-note-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::canonicalize(root).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn issue_headless_shipped_fonts_the_executable_has_its_fonts_without_an_environment_variable() {
    let executable = exported().await;

    kition_note_kit::fonts_from_package();
    let page = NoteDocument::open("Plan.md", TEXT.as_bytes()).unwrap();
    let pdf = || page.export("pdf", &json!({})).unwrap();
    assert!(pdf() != executable, "no text until the files came");
    assert_eq!(kition_headless::give_resources::<NoteDocument>(&repo()), Ok(kition_note_fonts::PACKAGE.len()));
    assert!(pdf() == executable, "the page and the executable draw alike");
}

#[test]
fn the_kit_lists_the_fonts_the_engine_asks_for() {
    let files = kition_resources::RepositoryFiles::of(&repo()).unwrap();
    let mut listed: Vec<&str> = files.paths().collect();
    let mut asked = kition_kit::resources::paths(kition_kit::resources::FONTS, kition_note_fonts::PACKAGE.iter().map(|font| font.file));
    listed.sort_unstable();
    asked.sort_unstable();
    assert_eq!(listed, asked);
}

#[test]
fn the_executable_holds_no_font() {
    let program = std::fs::read(PROGRAM).unwrap();
    let files = kition_resources::RepositoryFiles::of(&repo()).unwrap();
    for path in files.paths() {
        let font = files.read(path).unwrap();
        // A stretch from its middle, where outlines are: no other file has the same.
        let part = &font[font.len() / 2..font.len() / 2 + 64];
        assert!(!program.windows(part.len()).any(|window| window == part), "{path} is compiled in");
    }
}
