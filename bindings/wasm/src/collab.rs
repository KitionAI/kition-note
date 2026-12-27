//! The members a host uses to keep a note's KDM state beside its file (engine contract 2): open a
//! file with the KDM state the host stored for it, the KDM state's id, and the blob exchange (a note
//! has no blobs). The object model is served over the change exchange (`KdmStatePort`).

use std::sync::Arc;

use kition_kit::kdm::{ActorId, Origin, Schema, UndoScope};
use kition_kit::session::model::{ModelError, session_batch};
use kition_kit::session::{KitModel, KitSession, KitSessionDocument, MemoryBlobs};
use kition_kit::{KitCommand, KitDocument};
use kition_note_kdm::file::merge::{TextEdit, diff_text, merge_edits};
use kition_note_kdm::file::{self, decode};
use kition_note_kdm::{NoteModel, apply_text_edits, merge_external, set_style, write_body};
use serde_json::{Value, json};

use crate::continuity::{moved_anchors, set_anchors};
use crate::editor::merged;
use crate::{NoteDocument, check_name, refused_read_only};

/// An empty blob bundle: a note references no blobs.
pub fn encode_blobs() -> Vec<u8> {
    Vec::new()
}

/// A note takes no blobs: an empty bundle is fine, anything else is refused.
fn check_no_blobs(blobs: &[u8]) -> Result<(), String> {
    if blobs.is_empty() { Ok(()) } else { Err("a note references no blobs; the bundle must be empty".into()) }
}

/// Text that another program took out of the file and that was taken out here too: the file's text
/// `from` before, and `to`, that without it.
pub(crate) struct Cut {
    from: String,
    to: String,
    /// The last undo step of the person and of an agent when the file changed: one of these steps or of
    /// those before them took the text out here, and no later one brings it back.
    person: u64,
    agent: u64,
}

/// The most [`Cut`]s remembered.
const CUTS: usize = 32;

/// The number each undo step had when it was made (`KdmState::undo_step`), for both undo histories:
/// a redo makes the step anew, with a number of its own.
#[derive(Default)]
pub(crate) struct Steps {
    person: Made,
    agent: Made,
}

#[derive(Default)]
struct Made {
    /// The steps undone and not redone, oldest undo first.
    undone: Vec<u64>,
    /// Of a step a redo made anew, by its number now.
    again: std::collections::BTreeMap<u64, u64>,
}

impl Steps {
    fn of(&mut self, scope: UndoScope) -> &mut Made {
        match scope {
            UndoScope::Person => &mut self.person,
            UndoScope::Agent => &mut self.agent,
        }
    }

    /// The number the last undo step of `scope` had when it was made.
    pub(crate) fn first(&mut self, session: &KitSession<NoteModel>, scope: UndoScope) -> u64 {
        let made = self.of(scope);
        // A new step leaves nothing to redo.
        if !session.kdm_state().can_redo_in(scope) {
            made.undone.clear();
        }
        let step = session.undo_step(scope);
        made.again.get(&step).copied().unwrap_or(step)
    }

    /// The step made as `first` was undone.
    pub(crate) fn undone(&mut self, scope: UndoScope, first: u64) {
        self.of(scope).undone.push(first);
    }

    /// The step undone last was redone.
    pub(crate) fn redone(&mut self, session: &KitSession<NoteModel>, scope: UndoScope) {
        let made = self.of(scope);
        if let Some(first) = made.undone.pop() {
            made.again.insert(session.undo_step(scope), first);
        }
    }
}

impl Cut {
    /// What both `incoming` and the note's text `current` took out of `base`; `None` for nothing, and
    /// when the file is the note's own text.
    fn of(base: &str, incoming: &str, session: &KitSession<NoteModel>) -> Option<Self> {
        let current = session.model().body();
        if incoming == base || incoming == current || current == base {
            return None;
        }
        let to = file::merge::shared_text(base, incoming, current);
        let (person, agent) = (session.undo_step(UndoScope::Person), session.undo_step(UndoScope::Agent));
        (to != base).then(|| Self { from: base.to_owned(), to, person, agent })
    }

    /// Whether the undo step of `scope` made as `first` may have taken this out here.
    fn after(&self, scope: UndoScope, first: u64) -> bool {
        first <= if scope == UndoScope::Agent { self.agent } else { self.person }
    }

    /// The parts of `now`, which an undo made of `before`, that it brought back of this.
    fn back(&self, before: &[char], now: &[char]) -> Vec<TextEdit> {
        let mut shift = 0isize;
        let brought: Vec<(usize, usize)> = diff_text(before, now)
            .iter()
            .map(|edit| {
                let (from, inserted) = (edit.from.saturating_add_signed(shift), edit.insert.chars().count());
                shift += inserted as isize - (edit.to - edit.from) as isize;
                (from, from + inserted)
            })
            .collect();
        let chars = |text: &str| text.chars().collect::<Vec<char>>();
        let gone = merge_edits(&chars(&self.from), &chars(&self.to), now);
        let parts = gone.iter().flat_map(|edit| brought.iter().map(|(from, to)| (edit.from.max(*from), edit.to.min(*to))));
        parts.filter(|(from, to)| from < to).map(|(from, to)| TextEdit::new(from, to, "")).collect()
    }
}

impl NoteDocument {
    /// The text before an undo, for [`NoteDocument::cut_again`]; `None` when no undo has anything to
    /// leave out.
    pub(crate) fn text_before_undo(&self) -> Option<String> {
        (!self.cuts.is_empty()).then(|| self.text().to_owned())
    }

    /// After an undo, on the note's text `before`, of the step of `scope` made as `first`: what it brought
    /// back that another program took out of the file since goes again, as that change of the file did, in
    /// no undo history. What was written after the file changed is the person's, whatever its words are.
    pub(crate) fn cut_again(&mut self, before: Option<&str>, scope: UndoScope, first: u64) -> Result<(), String> {
        let Some(before) = before.map(|before| before.chars().collect::<Vec<char>>()) else { return Ok(()) };
        for at in 0..self.cuts.len() {
            let now: Vec<char> = self.text().chars().collect();
            let edits = self.cuts.get(at).filter(|cut| cut.after(scope, first)).map(|cut| cut.back(&before, &now)).unwrap_or_default();
            if edits.is_empty() {
                continue;
            }
            let ((), damage) = self.session.execute(&Origin::system("import"), |_, tx| apply_text_edits(tx, &edits))?;
            self.changed_outside(&damage);
            self.remote_selection = None;
        }
        Ok(())
    }

    /// Opens the file `bytes` with the KDM state the host stored for it (`snapshot`): the note keeps
    /// its KDM identity (document id, comments, history) across sessions. What the file holds that
    /// the KDM state does not is recorded as one `system` import change (a line diff refined to
    /// characters, never a whole replace), and so is the file's line style: the file is the
    /// document. Empty `bytes` open the KDM state alone, without a file (a file that is there and
    /// empty: [`NoteDocument::open_file_with_kdm_state`]). A KDM state that does not open (damaged, of
    /// another kit, a newer schema) is ignored and the file opens as [`KitDocument::open`] opens
    /// it; so does a file that is not valid UTF-8 (read-only).
    pub fn open_with_kdm_state(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_stored(name, (!bytes.is_empty()).then_some(bytes), snapshot, blobs)
    }

    /// The same for a file the host read: an empty one was emptied, and its note is empty.
    pub fn open_file_with_kdm_state(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_stored(name, Some(bytes), snapshot, blobs)
    }

    fn open_stored(name: &str, read: Option<&[u8]>, snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        check_name(name)?;
        check_no_blobs(blobs)?;
        let mut session = match KitSession::<NoteModel>::open_snapshot(snapshot, Box::new(MemoryBlobs::default()), ActorId::random()) {
            Ok(session) => session,
            Err(error) => {
                return match read {
                    Some(bytes) if !bytes.is_empty() => Self::open(name, bytes),
                    _ => Err(format!("the stored KDM state does not open: {error}")),
                };
            }
        };
        if let Some(bytes) = read {
            let Ok((incoming, style)) = decode(bytes) else { return Self::open(name, bytes) };
            let (current, current_style) = (session.model().body().to_owned(), session.model().style());
            if current != incoming || current_style != style {
                // The comments of an emptied file have lost their text, whatever is written next.
                let anchors = if incoming.is_empty() { moved_anchors(session.kdm_state(), &current, &incoming)? } else { Vec::new() };
                session.execute(&Origin::system("import"), |_, tx| {
                    set_style(tx, current_style, style)?;
                    write_body(tx, &current, &incoming)?;
                    set_anchors(tx, &anchors)
                })?;
            }
        }
        let mut document = Self::from_session(session);
        document.name = name.to_owned();
        Ok(document)
    }

    /// The file changed on disk to `bytes`: merges the change since the file was last read or
    /// written into the note as one `system` change, keeping the edits made here meanwhile (every
    /// insertion of both sides survives; `docs/architecture.md` 2.5). Never overwrites unsaved edits.
    /// What other people changed meanwhile is brought in no second time by the file one of them
    /// saved, and a file without it takes none of it away.
    /// Answers `{ "changed": bool }`; a file that is not valid UTF-8 is refused. A note that ends up
    /// holding exactly the file (it had no unsaved edits, or the file took them) and the comments the
    /// host keeps is saved: there is nothing left to write (Kit UI protocol `document/fileChanged`, a
    /// reload of a clean note).
    pub fn merge_file(&mut self, bytes: &[u8]) -> Result<Value, String> {
        if self.is_read_only() {
            return Err("read-only: the note's file is not valid UTF-8".into());
        }
        let (incoming, style) = decode(bytes).map_err(|error| format!("note.invalid-utf8: {error}"))?;
        let (base, others) = (std::mem::take(&mut self.base), self.others.take());
        // What other people changed is in the note already, and in the file as far as it was saved.
        let agreed = others.as_deref().map(|others| file::merge::shared_text(&base, others, &incoming));
        let agreed = agreed.as_deref().unwrap_or(&base);
        let cut = if self.live { None } else { Cut::of(agreed, &incoming, &self.session) };
        let current_style = self.session.model().style();
        let moved = incoming != base || style != current_style;
        let result = self.session.execute(&Origin::system("import"), |model, tx| {
            set_style(tx, current_style, style)?;
            merge_external(tx, agreed, &incoming, model.body())
        });
        match result {
            Ok((changed, damage)) => {
                self.others = others.map(|others| merged(&others, agreed, &incoming)).filter(|others| *others != incoming);
                self.base = incoming;
                self.changed(&damage);
                // A change made in the file: the projection's ids follow it as such (`projection`).
                self.tracked.borrow_mut().follow(self.session.model().body(), true);
                if let Some(cut) = cut {
                    if self.cuts.len() >= CUTS {
                        self.cuts.remove(0);
                    }
                    self.cuts.push(cut);
                }
                // The file says nothing of the comments: one the host does not keep yet is unsaved.
                let same = self.session.model().body() == self.base && self.session.model().style() == style && self.threads_kept();
                if same || moved {
                    self.took_stored(same);
                }
                Ok(json!({ "changed": changed || current_style != style }))
            }
            Err(error) => {
                (self.base, self.others) = (base, others);
                Err(error.to_string())
            }
        }
    }

    /// The host wrote `bytes`, what [`KitDocument::save`] answered, to the note's file: a later
    /// change of the file is merged against them, also when the note was edited while they were
    /// written (which leaves it unsaved, so [`KitDocument::mark_saved`] does not hear of them).
    pub fn file_written(&mut self, bytes: &[u8]) {
        let Ok((written, _)) = decode(bytes) else { return };
        let handed = std::mem::take(self.handed.get_mut());
        // Another person's changes since the save are in the note, not in the file.
        self.others = None;
        if let Some(save) = handed.into_iter().rev().find(|save| *save.text == *written) {
            self.others = Some(save.others).filter(|others| *others != written);
            self.kept_threads = save.threads;
        }
        // Of a note edited meanwhile the host says nothing else: what was given is in the file.
        if self.given.get_mut().take_if(|(text, _)| **text == *written).is_some() {
            self.saved.saved(self.session.kdm_state());
            self.told.set(true);
        }
        self.base = written;
    }

    /// The KDM state's document id (stable across saves; never the file's path).
    pub fn doc_id(&self) -> String {
        self.session.kdm_state().doc_id().to_string()
    }

    /// Every blob the KDM state references: none.
    pub fn blobs(&self) -> Vec<u8> {
        encode_blobs()
    }

    /// `model/batch` on the open note, one undo step. A read-only note takes no operation that writes
    /// its text; a command refuses for itself (`execute_as`), and one that only reads still runs.
    pub fn model_batch(&mut self, request: &Value) -> Result<Value, ModelError> {
        let ops = request.get("ops").and_then(Value::as_array);
        let writes = ops.is_some_and(|ops| ops.iter().any(|op| op.get("op").and_then(Value::as_str) != Some("command")));
        let refuse = writes && self.is_read_only();
        session_batch(self, request, refuse)
    }

    /// Takes a peer's blobs: a note has none, so only an empty bundle is accepted.
    pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), String> {
        check_no_blobs(bytes)
    }
}

/// The object model (`KitObjectModel 1.0`) headless, over the document's change exchange.
impl kition_kit::session::model::KdmStatePort for NoteDocument {
    fn model_schema(&self) -> Arc<Schema> {
        NoteModel::schema()
    }

    fn model_export(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        kition_kit::session::__export_changes(self, since)
    }

    fn model_import(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.is_read_only() {
            return Err(refused_read_only("the object model"));
        }
        KitSessionDocument::import_changes(self, bytes).map(|_| ())
    }

    fn model_command(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        self.execute_as(command, params, origin)
    }

    fn model_commands(&self) -> Vec<KitCommand> {
        self.commands()
    }

    /// A shared note with no file yet: the KDM state alone, failing rather than falling back to an
    /// empty note.
    fn model_open_kdm_state(name: &str, snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        check_name(name)?;
        check_no_blobs(blobs)?;
        let session = KitSession::<NoteModel>::open_snapshot(snapshot, Box::new(MemoryBlobs::default()), ActorId::random())?;
        let mut document = Self::from_session(session);
        document.name = name.to_owned();
        Ok(document)
    }
}

/// The comment members (`reconcileComments`, `setCommentRole`, `setCommentName`), exported by
/// `kition_kit::export_comment_members!` beside `export_kit_document!`: the session answers them.
impl kition_kit::comments::CommentMembers for NoteDocument {
    fn reconcile_comments(&mut self, part: &kition_kit::kdm::comments_part::KitionComments) -> Result<Value, String> {
        KitSessionDocument::reconcile_comments(self, part).map(|damage| serde_json::to_value(damage).unwrap_or(Value::Null))
    }

    fn set_comment_role(&mut self, role: kition_kit::comments::Role) {
        self.session_mut().set_comment_role(role);
    }

    fn set_comment_name(&mut self, name: &str) {
        self.session_mut().set_comment_name(name);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;
    use crate::NoteDocument;

    // The SDK's live and history readers dispatch through export_changes on &mut WebDocument.
    // Match that receiver so Rust calls the document port. The SDK session helpers implement
    // each contract member, including the kit's overrides for import, undo and redo.
    use kition_kit::session;
    use serde_json::json;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    #[wasm_bindgen(js_class = "NoteDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        pub fn version(&self) -> Vec<u8> {
            session::__version(&self.0)
        }

        #[wasm_bindgen(js_name = exportChanges)]
        pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            session::__export_changes(&self.0, since).map_err(error)
        }

        #[wasm_bindgen(js_name = importChanges)]
        pub fn import_changes(&mut self, bytes: &[u8]) -> Result<String, JsError> {
            session::__import_changes(&mut self.0, bytes).map_err(error)
        }

        pub fn snapshot(&self) -> Result<Vec<u8>, JsError> {
            session::__snapshot(&self.0).map_err(error)
        }

        pub fn undo(&mut self) -> Result<String, JsError> {
            session::__undo(&mut self.0).map_err(error)
        }

        pub fn redo(&mut self) -> Result<String, JsError> {
            session::__redo(&mut self.0).map_err(error)
        }

        #[wasm_bindgen(js_name = canUndo)]
        pub fn can_undo(&self) -> bool {
            session::__can_undo(&self.0)
        }

        #[wasm_bindgen(js_name = canRedo)]
        pub fn can_redo(&self) -> bool {
            session::__can_redo(&self.0)
        }

        #[wasm_bindgen(js_name = schemaVersion)]
        pub fn schema_version(&self) -> u32 {
            session::__schema_version(&self.0)
        }

        #[wasm_bindgen(js_name = authorSchemaVersion)]
        pub fn author_schema_version(&self) -> Option<u32> {
            session::__author_schema_version(&self.0)
        }

        #[wasm_bindgen(js_name = executeAs)]
        pub fn execute_as(&mut self, command: &str, params: &str, origin: &str) -> Result<String, JsError> {
            session::__execute_as(&mut self.0, command, params, origin).map_err(error)
        }

        #[wasm_bindgen(js_name = modelDescribe)]
        pub fn model_describe(&self) -> String {
            session::__model_describe(&self.0)
        }

        #[wasm_bindgen(js_name = modelBatch)]
        pub fn model_batch(&mut self, request: &str) -> Result<String, JsError> {
            let request = serde_json::from_str(request).map_err(|failure| {
                error(json!({ "code": "invalid-op", "index": null, "message": format!("the batch is not JSON: {failure}") }).to_string())
            })?;
            self.0.model_batch(&request).map(|answer| answer.to_string()).map_err(|failure| error(failure.to_json().to_string()))
        }

        #[wasm_bindgen(js_name = mergeChanges)]
        pub fn merge_changes(&mut self, changes: &[u8], origin: &str) -> Result<String, JsError> {
            session::__merge_changes(&mut self.0, changes, origin).map_err(error)
        }

        #[wasm_bindgen(js_name = compareChanges)]
        pub fn compare_changes(&self, changes: &[u8]) -> Result<String, JsError> {
            session::__compare_changes(&self.0, changes).map_err(error)
        }

        #[wasm_bindgen(js_name = restoreState)]
        pub fn restore_state(&mut self, snapshot: &[u8], origin: &str) -> Result<String, JsError> {
            session::__restore_state(&mut self.0, snapshot, origin).map_err(error)
        }

        #[wasm_bindgen(js_name = modelReply)]
        pub fn model_reply(&self, value: &str) -> Result<String, JsError> {
            session::__model_reply(&self.0, value).map_err(error)
        }

        #[wasm_bindgen(js_name = changesSince)]
        pub fn changes_since(&self, since: &[u8]) -> String {
            session::__changes_since(&self.0, since)
        }

        /// `file_unchanged` comes with a file the host read, and says whether it is as it was when
        /// the KDM state was stored; without it there is no file.
        #[wasm_bindgen(js_name = openWithKdmState)]
        pub fn open_with_kdm_state(
            name: &str,
            bytes: &[u8],
            snapshot: &[u8],
            blobs: &[u8],
            file_unchanged: Option<bool>,
        ) -> Result<WebDocument, JsError> {
            let open = if file_unchanged == Some(false) { NoteDocument::open_file_with_kdm_state } else { NoteDocument::open_with_kdm_state };
            open(name, bytes, snapshot, blobs).map(WebDocument).map_err(|error| JsError::new(&error))
        }

        #[wasm_bindgen(getter, js_name = hasKdmState)]
        pub fn has_kdm_state(&self) -> bool {
            true
        }

        #[wasm_bindgen(getter, js_name = docId)]
        pub fn doc_id(&self) -> String {
            self.0.doc_id()
        }

        pub fn blobs(&self) -> Vec<u8> {
            self.0.blobs()
        }

        #[wasm_bindgen(js_name = blobsSince)]
        pub fn blobs_since(&self, _since: &[u8]) -> Vec<u8> {
            self.0.blobs()
        }

        /// The file changed on disk: merges it, keeping the edits made here. `{ "changed": bool }`.
        #[wasm_bindgen(js_name = mergeFile)]
        pub fn merge_file(&mut self, bytes: &[u8]) -> Result<String, JsError> {
            self.0.merge_file(bytes).map(|value| value.to_string()).map_err(|error| JsError::new(&error))
        }

        /// The host wrote `bytes` (a save) to the file: what it is merged against from now on.
        #[wasm_bindgen(js_name = fileWritten)]
        pub fn file_written(&mut self, bytes: &[u8]) {
            self.0.file_written(bytes);
        }

        #[wasm_bindgen(js_name = addBlobs)]
        pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), JsError> {
            self.0.add_blobs(bytes).map_err(|error| JsError::new(&error))
        }
    }
}
