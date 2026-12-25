//! `kition-note`: the Note kit for Kition's agent. The same document the in-page editor runs
//! (`kition-note-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model (`model.describe`, `model.batch`) and the KDM state
//! methods (`model.open`, `model.import`, `model.export`, `model.save`) over the document's change
//! exchange (engine contract 2), and the identity a file carries (`file.identity`,
//! `file.fork`): a `.md` file is the note's text and embeds no KDM state, so it carries none.

use kition_headless::{FileIdentity, Headless, KitInfo};

/// Commands whose file parameters the engine reads through lent files: none.
const SANDBOXED: &[&str] = &[];

fn main() -> std::process::ExitCode {
    // Its fonts are files the kit brings, asked of the host once a note's text needs one.
    kition_note_kit::fonts_from_package();
    // An agent reaches the note through this process: its check names what an agent names.
    kition_note_kit::serve_agents();
    let kit = KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, kition_note_kit::EDITOR_STATE)
        .and_then(|kit| kit.with_resources(include_str!("../../../resources.lock.json")));
    let kit = match kit {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    // `kition mcp` and `kition serve` keep the comments part (the home of a `.md` note's comments) in `.kition/data/<fileId>/`:
    // it is brought into the document opened from the file and written with each save.
    let backend = Headless::<kition_note_kit::NoteDocument>::with_kdm_state_port(kit.clone())
        .with_file_identity(FileIdentity::NotEmbedded)
        .with_document_data();
    kition_headless::serve_backend(&kit, backend)
}
