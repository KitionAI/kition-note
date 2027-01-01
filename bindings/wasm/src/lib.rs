//! `kition-note-kit`: the Note kit's engine (`kit.note`) on the Kition SDK, engine contract 2.
//!
//! A note is a Markdown file held as a KDM state (`kition-note-kdm`): the file's text is the
//! `Note` object's `body`, so saving writes back exactly what was read plus the edits made.
//! Commands are transactions of the KDM state (`kition_kit::session::KitSession`); the same
//! document runs in the page as WebAssembly and headless as `kition-note`.

use base64::Engine as _;
use kition_kit::KitCommand;
/// The document contract used by this SDK, for native hosts without a separate SDK pin.
pub use kition_kit::KitDocument;
use kition_kit::diagnostics::Diagnostic;
pub use kition_kit::kdm::Origin;
use kition_kit::kdm::comment::CommentThread;
use kition_kit::kdm::live_port::LiveRequest;
use kition_kit::kdm::{ActorId, UndoScope};
pub use kition_kit::session::KitSessionDocument;
use kition_kit::session::{Damage, KitSession, MemoryBlobs, SavedState, history_scope};
use kition_note_kdm::NoteModel;
use kition_note_kdm::file::{BOM, Eol, InvalidUtf8, LineStyle, decode};
use serde_json::{Value, json};

mod agent_check;
mod anchors;
mod clock;
mod collab;
pub mod commands;
mod common;
mod continuity;
mod editor;
pub mod export;
mod files;
mod media;
pub mod page;
pub mod positions;
pub mod premise;
pub mod projection;
mod run;

pub use agent_check::serve_agents;
pub use collab::encode_blobs;
pub use kition_note_fonts::fonts_from_package;

/// The editor state `inspect()` reports (the kit's editor-state list, kition-headless's volatile
/// keys): `view`, and `commentsKey`, the frame's refresh key for its comment list (the KDM state's
/// version, which a saved and reread note does not keep). The selection, folds, the view's width and
/// the heading under the pointer are the editor's, and `inspect()` answers none of them; no command
/// an agent is offered reads them.
pub const EDITOR_STATE: &[&str] = &["view", "/commentsKey"];

/// The file extensions a note opens and saves.
pub const EXTENSIONS: &[&str] = &["md", "markdown"];

/// The most headings, tasks and links `inspect()` lists with their ids: beyond them an agent
/// follows the sections in `note_query` (the root's `sections`, each section's `sections`, `tasks`
/// and `links`).
const INSPECT_LIST: usize = 200;

/// The person a command from the in-page editor runs for when the host names none.
fn local_person() -> Origin {
    Origin::person("person:local")
}

/// One open note.
/// What the view shows besides the text (see `NoteDocument::painted`): the lines with the
/// caret, folds and pictures, the width, the heading under the pointer, and the color scheme.
type PaintedKey = (usize, usize, u64, u32, Option<usize>, kition_note_view::Scheme);

/// What the view was last laid out for: the revision, the caret's lines, the selection, and the
/// pictures and folds.
type ViewKey = (u64, usize, usize, usize, usize, u64);

/// What `inspect` answered: for which revision and fonts (`kition_note_fonts::revision`), at which
/// version.
type Inspected = ((u64, u64), kition_kit::kdm::Version, Value);

pub struct NoteDocument {
    session: KitSession<NoteModel>,
    /// How many letter pages the note prints on, with the fonts it was laid out for that with.
    pages: std::cell::Cell<Option<(u64, u32)>>,
    revision: u64,
    /// Whether the note has changes its file does not (engine contract E4).
    saved: SavedState,
    /// The comment threads the host keeps beside the file: a merge of the file says nothing of them
    /// (`merge_file`).
    kept_threads: Vec<CommentThread>,
    /// The text and the threads of the last save, until the host says whether it reached the file.
    given: std::cell::RefCell<Option<(std::sync::Arc<str>, Vec<CommentThread>)>>,
    /// The host said with [`NoteDocument::file_written`] that the last save reached the file: a
    /// [`KitDocument::mark_saved`] after it says nothing new.
    told: std::cell::Cell<bool>,
    /// The KDM state's version when the note last took in a change (`changed`): a model batch that
    /// moved it past this is a change the note has not taken in yet (`batch_applied`).
    accounted: kition_kit::kdm::Version,
    /// The text the file held when it was last read or written: the base of an external change
    /// merge ([`NoteDocument::merge_file`]).
    base: String,
    /// That text with every change another person made since, which the file may hold once they
    /// saved it; `None` when nobody made one.
    others: Option<String>,
    /// What other programs took out of the file that was taken out here already, newest last: an
    /// undo does not bring it back (`cut_again`).
    cuts: Vec<collab::Cut>,
    /// Which undo steps were made before each of those (`cut_again`).
    steps: collab::Steps,
    /// Whether other people edit the note with this person now, or did.
    live: bool,
    /// A file that is not valid UTF-8: its bytes, saved unchanged; the note is read-only.
    invalid: Option<(Vec<u8>, InvalidUtf8)>,
    /// The file's name, for an export's title when the note has no heading.
    name: String,
    /// The editing view, laid out again when first asked for after a change.
    view: std::cell::RefCell<kition_note_view::View>,
    /// The revision and the lines with the caret (shown with their syntax) `view` was laid out for.
    view_revision: std::cell::Cell<Option<ViewKey>>,
    /// Moves when a picture arrives, so the view lays out again.
    pictures: std::cell::Cell<u64>,
    #[cfg(target_arch = "wasm32")]
    recording: Option<media::Recording>,
    /// What the pixels show besides the text (the lines with the caret, folds, pictures, the
    /// width, the heading under the pointer) when the revision was last asked for, and how often that changed: the reported
    /// revision moves with it, so the canvas repaints when the caret moves to another line and
    /// its syntax shows, though the document did not change.
    painted: std::cell::Cell<Option<PaintedKey>>,
    /// `inspect`'s answer for a revision of the document: indexing a large note costs, and the
    /// editor asks after every click.
    inspected: std::cell::RefCell<Option<Inspected>>,
    /// The printed page count last measured for a large note, with the length it had then.
    measured_pages: std::cell::Cell<Option<(usize, u32)>>,
    /// The text and the fonts the note's needs were last found for (`package_fonts`): the
    /// revision and `kition_note_fonts::revision`.
    fonts_sought: std::cell::Cell<Option<(u64, u64)>>,
    /// The note's text for the editor's commands, shared until the next revision (a large note's
    /// copied for each of the many commands a keystroke brings was a cost of its own).
    shared_text: std::cell::RefCell<Option<(u64, std::sync::Arc<str>)>>,
    paint_epoch: std::cell::Cell<u64>,
    /// The selection and the gesture in progress.
    editor: editor::Editor,
    /// The selection (anchor, focus) another person's change left, until the person moves it: the
    /// editor keeps such a caret where it is on screen instead of scrolling to it.
    remote_selection: Option<(usize, usize)>,
    /// The projection and its ids (`projection`), followed to the text when next asked.
    tracked: std::cell::RefCell<projection::Tracked>,
    /// The texts this note held when it answered an editor state, newest last: what a state
    /// taken on an earlier text is moved along from (`continuity`).
    stated: std::cell::RefCell<continuity::Stated>,
    /// The threads whose quoted text was gone when the last change was told (`carried`).
    told_orphans: std::cell::RefCell<Vec<String>>,
    /// The saves the host may still be writing to the file, oldest first (`file_written`).
    handed: std::cell::RefCell<Vec<Handed>>,
    /// A copy the guard plans a run's steps on (`fork_for_premises`): the text the note held when
    /// it was copied, before the run's earlier steps ran on the copy.
    planning: Option<String>,
}

/// What [`KitDocument::save`] answered: the note's text then, and that text with every change
/// another person made since (`others`, once it is written).
#[derive(Debug)]
struct Handed {
    text: std::sync::Arc<str>,
    others: String,
    /// The threads the host keeps with these bytes.
    threads: Vec<CommentThread>,
}

/// The most saves kept: the bytes of some never go to the file (a copy, a draft).
const HANDED: usize = 4;

fn extension(name: &str) -> String {
    std::path::Path::new(name).extension().map(|ext| ext.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn check_name(name: &str) -> Result<(), String> {
    let ext = extension(name);
    if EXTENSIONS.contains(&ext.as_str()) { Ok(()) } else { Err(format!("a note is a .md or .markdown file, not {name:?}")) }
}

/// Why a note whose file is not valid UTF-8 refuses `change`: its bytes are saved as they were read.
fn refused_read_only(change: &str) -> String {
    format!("read-only: the file is not valid UTF-8, so {change} cannot change it")
}

/// The comment threads of the note.
fn threads_of(session: &KitSession<NoteModel>) -> Vec<CommentThread> {
    kition_kit::kdm::comment::threads(session.kdm_state()).unwrap_or_default()
}

impl NoteDocument {
    fn from_session(session: KitSession<NoteModel>) -> Self {
        let base = session.model().body().to_owned();
        let mut editor = editor::Editor::default();
        editor.follow(&base);
        let tracked = std::cell::RefCell::new(projection::Tracked::open(&base));
        let accounted = session.version();
        let saved = SavedState::opened(session.kdm_state());
        let kept_threads = threads_of(&session);
        Self {
            session,
            pages: std::cell::Cell::new(None),
            revision: 0,
            saved,
            kept_threads,
            given: std::cell::RefCell::default(),
            told: std::cell::Cell::new(false),
            accounted,
            base,
            others: None,
            cuts: Vec::new(),
            steps: collab::Steps::default(),
            live: false,
            invalid: None,
            name: "Untitled note.md".into(),
            view: std::cell::RefCell::new(kition_note_view::View::default()),
            view_revision: std::cell::Cell::new(None),
            painted: std::cell::Cell::new(None),
            inspected: std::cell::RefCell::new(None),
            measured_pages: std::cell::Cell::new(None),
            fonts_sought: std::cell::Cell::new(None),
            shared_text: std::cell::RefCell::new(None),
            paint_epoch: std::cell::Cell::new(0),
            pictures: std::cell::Cell::new(0),
            #[cfg(target_arch = "wasm32")]
            recording: None,
            editor,
            remote_selection: None,
            tracked,
            stated: std::cell::RefCell::default(),
            told_orphans: std::cell::RefCell::new(Vec::new()),
            handed: std::cell::RefCell::default(),
            planning: None,
        }
    }

    /// The projection, followed to the text now.
    fn ids(&self) -> std::cell::Ref<'_, projection::Tracked> {
        let text = self.session.model().body();
        if self.tracked.borrow().text() != text {
            self.tracked.borrow_mut().follow(text, false);
        }
        self.tracked.borrow()
    }

    /// A file that is not valid UTF-8, opened read-only: the KDM state holds the text with each
    /// invalid sequence shown as U+FFFD, and saving writes the original bytes back.
    fn read_only(bytes: &[u8], invalid: InvalidUtf8) -> Result<Self, String> {
        let kdm_state = kition_note_kdm::create_kdm_state(&invalid.lossy, LineStyle::default(), ActorId::random(), &Origin::system("import"))?;
        let mut document = Self::from_session(KitSession::from_kdm_state(kdm_state, Box::new(MemoryBlobs::default()))?);
        document.invalid = Some((bytes.to_vec(), invalid));
        Ok(document)
    }

    /// The bytes of the note's file as a save writes them.
    fn file_bytes(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        if let Some(name) = name {
            check_name(name)?;
        }
        if let Some((bytes, _)) = &self.invalid {
            return Ok(bytes.clone());
        }
        Ok(self.session.export(name.unwrap_or("note.md"))?)
    }

    /// Whether the note refuses edits (its file is not valid UTF-8).
    pub fn is_read_only(&self) -> bool {
        self.invalid.is_some()
    }

    /// The Markdown text as the KDM state holds it.
    pub fn text(&self) -> &str {
        self.session.model().body()
    }

    /// The same, under a name the `text` tool's method does not shadow.
    pub fn body(&self) -> &str {
        self.session.model().body()
    }

    /// How many letter pages the note prints on, laid out once for a text and the fonts that are here.
    fn pages(&self) -> u32 {
        let fonts = kition_note_fonts::revision();
        if let Some((with, pages)) = self.pages.get()
            && with == fonts
        {
            return pages;
        }
        let pages = page::Pages::layout(self.session.model().body()).pages();
        self.pages.set(Some((fonts, pages)));
        pages
    }

    /// Records that the document changed (`damage` other than none): a new revision and pages,
    /// the selection follows the change, and the note is unsaved.
    fn changed(&mut self, damage: &Damage) {
        self.remote_selection = None;
        if *damage != Damage::None {
            self.saved.changed();
            self.revision += 1;
            self.pages.set(None);
            let text = self.session.model().body().to_owned();
            self.editor.follow(&text);
        }
        self.accounted = self.session.version();
    }

    /// [`Self::changed`] by an undo, a redo or a step taken back: a note that is again what was saved
    /// has no unsaved changes, so a failed agent call that is taken back leaves the agent's earlier
    /// steps to undo (KHP A53).
    fn stepped(&mut self, damage: &Damage) {
        self.changed(damage);
        if self.saved.unsaved() {
            self.saved.stepped(self.session.kdm_state());
        }
    }

    /// The note took in what its file, or the comments the host keeps beside it, hold now. `same`: it
    /// is nothing but what they hold ([`SavedState::took_in`]).
    pub(crate) fn took_stored(&mut self, same: bool) {
        self.saved.took_in(self.session.kdm_state(), same);
        if same {
            self.kept_threads = threads_of(&self.session);
        }
    }

    /// Whether the comments are those the host keeps.
    pub(crate) fn threads_kept(&self) -> bool {
        threads_of(&self.session) == self.kept_threads
    }

    /// What the view shows besides the text now (`painted`).
    fn painted_key(&self) -> PaintedKey {
        let text = self.session.model().body();
        let active = self.editor.active_lines(text);
        let folds = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            self.editor.folded.hash(&mut hasher);
            // A font of the package that came lays the note out again.
            kition_note_fonts::revision().hash(&mut hasher);
            hasher.finish()
        };
        let view = self.view();
        // What the caret's lines hide: a move that shows or hides a link's or emphasis's
        // syntax repaints; one that changes nothing drawn does not.
        let shown = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            let hide = kition_note_view::style::flag::HIDE;
            if let Some(bytes) = view.styles().bytes.get(active.start.min(text.len())..active.end.min(text.len())) {
                for value in bytes {
                    (value & hide != 0).hash(&mut hasher);
                }
            }
            hasher.finish()
        };
        (active.start, active.end, self.pictures.get() ^ folds ^ shown, view.theme().width.to_bits(), view.hover(), view.theme().scheme)
    }

    /// The editing view, laid out for the current text.
    fn view(&self) -> std::cell::Ref<'_, kition_note_view::View> {
        let text = self.session.model().body();
        let active = self.editor.active_lines(text);
        let folds = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            self.editor.folded.hash(&mut hasher);
            // A font of the package that came lays the note out again.
            kition_note_fonts::revision().hash(&mut hasher);
            hasher.finish()
        };
        let selection = self.editor.selection_bytes(text);
        let key = (self.revision, active.start, active.end, selection.start, selection.end, self.pictures.get() ^ folds);
        if self.view_revision.get() != Some(key) {
            let mut view = self.view.borrow_mut();
            view.update_selected(text, active, selection, &self.editor.folded);
            view.set_marks(run::open_anchors(text, self.session.kdm_state()));
            drop(view);
            self.view_revision.set(Some(key));
        }
        self.view.borrow()
    }

    /// The view's pixels at scale 1, `width` × `height` from (`x`, `y`), straight alpha.
    fn full(&self, x: i32, y: i32, width: u32, height: u32) -> Vec<u8> {
        let (w, h) = (u16::try_from(width).unwrap_or(u16::MAX), u16::try_from(height).unwrap_or(u16::MAX));
        self.realized(f64::from(y), f64::from(y) + f64::from(height));
        self.view().frame(f64::from(x), f64::from(y), 1.0, w, h)
    }

    /// Lays out exactly the lines a large note only guessed between document heights `top` and
    /// `bottom` (what is about to be drawn).
    fn realized(&self, top: f64, bottom: f64) {
        let _ = self.view();
        self.view.borrow_mut().realize(top as f32, bottom as f32);
    }
}

/// Notes from this length on have their printed pages guessed (from their height on screen, then
/// scaled by their length), not laid out for print.
const MEASURE_PAGES_BELOW: usize = 200_000;

/// The screen height (document pixels) of one printed letter page's text, for that guess.
const ESTIMATED_PAGE_HEIGHT: f64 = 864.0;

impl NoteDocument {
    /// The note's page count when printed. Exact for a shorter note; a large one's (laying out its
    /// pages takes long) is guessed from its height on screen and scaled by its length after.
    fn page_count(&self) -> u32 {
        let length = self.text().len();
        if length < MEASURE_PAGES_BELOW {
            return self.pages();
        }
        if let Some((measured, pages)) = self.measured_pages.get() {
            let ratio = length as f64 / measured.max(1) as f64;
            return ((f64::from(pages) * ratio).round() as u32).max(1);
        }
        // Not measured: a large note's printed pages are guessed from its height on screen (a
        // letter page holds about 864 px of the column), so opening it does not lay it out for print.
        let pages = (self.view().height() as f64 / ESTIMATED_PAGE_HEIGHT).ceil().max(1.0) as u32;
        self.measured_pages.set(Some((length, pages)));
        pages
    }

    /// `inspect`'s answer, computed (see `inspected`): what the note holds in short, and the
    /// sections, tasks, tables, properties and links with the ids the commands take
    /// (`projection`), at most [`INSPECT_LIST`] of each list.
    fn inspect_now(&self, version: &kition_kit::kdm::Version) -> Result<Value, String> {
        use projection::Kind;
        let text = self.text();
        let ids = self.ids();
        let state = ids.now();
        // From the view's chunks (memoised by their text), not the whole note indexed again.
        let view = self.view();
        let summary = view.summary();
        let line_of = |at: usize| view.styles().line_of(at) + 1;
        let kdm_state = self.session.kdm_state();
        let threads = kition_kit::kdm::comment::threads(kdm_state).unwrap_or_default();
        let mut stack: Vec<(u8, String)> = Vec::new();
        let sections = projection::listed(state, Kind::Section, INSPECT_LIST);
        let outline: Vec<Value> = summary
            .headings
            .iter()
            .take(INSPECT_LIST)
            .zip(sections)
            .map(|((level, heading, at), (id, _))| {
                while stack.last().is_some_and(|(above, _)| *above >= *level) {
                    stack.pop();
                }
                stack.push((*level, heading.clone()));
                let path: Vec<&String> = stack.iter().map(|(_, text)| text).collect();
                json!({ "id": id.to_string(), "path": path, "level": level, "line": line_of(*at) })
            })
            .collect();
        let properties: Vec<Value> = summary
            .frontmatter
            .iter()
            .flat_map(|fm| fm.entries.iter())
            .zip(projection::listed(state, Kind::Property, usize::MAX))
            .map(|(entry, (id, _))| json!({ "id": id.to_string(), "key": entry.key, "type": entry.typed.as_ref().map_or("unknown", kition_note_markdown::Typed::kind), "complex": matches!(entry.style, kition_note_markdown::Style::Complex(_)) }))
            .collect();
        let links = view.links();
        let count = |kind: kition_note_markdown::LinkKind| links.iter().filter(|link| link.kind == kind).count();
        let tables: Vec<Value> = view
            .index_tables()
            .iter()
            .zip(projection::listed(state, Kind::Table, usize::MAX))
            .map(|(table, (id, _))| json!({ "id": id.to_string(), "line": line_of(table.range.start), "rows": table.rows.len(), "columns": table.columns() }))
            .collect();
        let tasks: Vec<Value> = projection::listed(state, Kind::Task, INSPECT_LIST)
            .map(|(id, item)| json!({ "id": id.to_string(), "text": item.label, "checked": item.done.unwrap_or(false), "line": item.line }))
            .collect();
        let linked: Vec<Value> = projection::listed(state, Kind::Link, INSPECT_LIST)
            .map(|(id, item)| json!({ "id": id.to_string(), "destination": item.key, "line": item.line }))
            .collect();
        let style = self.session.model().style();
        Ok(json!({
            "canUndo": self.session.can_undo(),
            "canRedo": self.session.can_redo(),
            "heading": summary.headings.first().map(|(_, heading, _)| heading.clone()),
            "outline": outline,
            "headings": summary.headings.len(),
            "properties": properties,
            "links": {
                "wikilinks": count(kition_note_markdown::LinkKind::Wikilink),
                "markdown": count(kition_note_markdown::LinkKind::Markdown) + count(kition_note_markdown::LinkKind::Reference) + count(kition_note_markdown::LinkKind::Autolink),
                "embeds": count(kition_note_markdown::LinkKind::Embed) + count(kition_note_markdown::LinkKind::Image),
                "urls": count(kition_note_markdown::LinkKind::BareUrl),
                "tags": summary.tags,
                "blockIds": summary.block_ids,
                "list": linked,
            },
            "tables": tables,
            "tasks": { "open": summary.tasks_open, "done": summary.tasks_done, "list": tasks },
            "callouts": summary.callouts,
            "words": summary.words,
            "characters": characters(text),
            "lines": if text.is_empty() { 0 } else { text.split('\n').count() },
            "pages": self.page_count(),
            // What file.setLineEndings writes, by its members.
            "lineEndings": { "eol": style.eol.as_str(), "bom": style.bom },
            // Hosts without KDM state storage still need a comment refresh key independent of the paint revision.
            "commentsKey": base64::engine::general_purpose::STANDARD.encode(version.encode()),
            "comments": { "open": threads.iter().filter(|thread| !thread.resolved).count(), "resolved": threads.iter().filter(|thread| thread.resolved).count() },
            "readOnly": self.is_read_only(),
        }))
    }
}

impl NoteDocument {
    /// Each command's parameter schema, as the catalogue offers it to agents; read once, since a
    /// command's parameters do not change with the note.
    fn parameter_schemas(&self) -> &'static std::collections::HashMap<String, Value> {
        static SCHEMAS: std::sync::OnceLock<std::collections::HashMap<String, Value>> = std::sync::OnceLock::new();
        SCHEMAS.get_or_init(|| self.commands().into_iter().filter_map(|command| Some((command.id, command.schema?))).collect())
    }
}

/// The most characters of the first heading `summary` gives.
const SUMMARY_TITLE: usize = 60;

/// How many characters `text` has, counted by the bytes that start one: the same count as
/// `chars()`, a large note's faster.
fn characters(text: &str) -> usize {
    text.bytes().filter(|byte| (byte & 0xC0) != 0x80).count()
}

impl KitDocument for NoteDocument {
    /// The projection's sections, tasks, tables, links and properties as objects of the object
    /// model (`projection::objects`), by the ids `projection.read` gives.
    fn projected_objects(&self) -> Result<Vec<kition_kit::kdm::projection::ProjectedObject>, String> {
        Ok(projection::objects(self.ids().now(), premise::ROOT))
    }

    /// A committed run of the object model's operations (`model/batch`: extensions, workspace
    /// scripts, kit-env) is a change of the note as a command's is: the open typing run ends, the
    /// revision moves (the editor draws it, and the note has unsaved changes), the pages are laid
    /// out again, the selection follows the text and the projection's ids follow it. A command
    /// inside the batch has taken in its own change already (`changed`), so it is not counted twice.
    fn batch_applied(&mut self) {
        if self.session.version() == self.accounted {
            return;
        }
        self.stop_typing();
        self.changed(&Damage::Full);
        drop(self.ids());
    }

    /// Opens a Markdown file. Every byte string is a note: valid UTF-8 opens for editing and saves
    /// back byte for byte; anything else opens read-only and saves its bytes unchanged.
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        check_name(name)?;
        // (Valid UTF-8 checked without decoding the note twice: the import decodes it.)
        let valid = std::str::from_utf8(bytes.strip_prefix(BOM).unwrap_or(bytes)).is_ok();
        let checked = if valid { Ok(()) } else { decode(bytes).map(drop) };
        let mut document = match checked {
            Err(invalid) => Self::read_only(bytes, invalid)?,
            Ok(()) => Self::from_session(KitSession::<NoteModel>::import(name, bytes, Box::new(MemoryBlobs::default()), ActorId::random())?),
        };
        document.name = name.to_owned();
        Ok(document)
    }

    /// A new, empty note. `name` is only a title (a host may pass `untitled`); saving writes
    /// Markdown whatever it is.
    fn create(_name: &str, _width: u32, _height: u32) -> Result<Self, String> {
        let kdm_state = kition_note_kdm::create_kdm_state("", LineStyle::default(), ActorId::random(), &Origin::system("create"))?;
        Ok(Self::from_session(KitSession::from_kdm_state(kdm_state, Box::new(MemoryBlobs::default()))?))
    }

    fn width(&self) -> u32 {
        // The page's width does not depend on the text: no layout for it.
        self.view.borrow().width()
    }

    fn height(&self) -> u32 {
        self.view().height()
    }

    /// What is in the note, not the size of the page it is drawn on: its first heading, its words
    /// and its characters, as `inspect` counts them.
    fn summary(&self) -> String {
        let text = self.text();
        let characters = characters(text);
        if characters == 0 {
            return "empty".to_owned();
        }
        let view = self.view();
        let summary = view.summary();
        let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        let counts = format!("{}, {}", count(summary.words, "word"), count(characters, "character"));
        let Some((_, heading, _)) = summary.headings.first().filter(|(_, heading, _)| !heading.is_empty()) else { return counts };
        let mut title: String = heading.chars().take(SUMMARY_TITLE).collect();
        if title.len() < heading.len() {
            title.push('…');
        }
        format!("“{title}”, {counts}")
    }

    /// The document's revision, moved also by every change of what the view shows without a
    /// change of the document (`painted`). Unsaved changes still follow the document's own.
    fn revision(&self) -> u64 {
        let key = self.painted_key();
        if self.painted.get() != Some(key) {
            if self.painted.get().is_some() {
                self.paint_epoch.set(self.paint_epoch.get() + 1);
            }
            self.painted.set(Some(key));
        }
        self.revision + self.paint_epoch.get()
    }

    fn dirty(&self) -> bool {
        self.saved.unsaved()
    }

    /// The kit's fonts the note needs and the engine has not got (engine
    /// contract E9c): those of its text, found before it is laid out, and those laying it out found.
    fn package_resources(&self) -> Vec<String> {
        let now = Some((self.revision, kition_note_fonts::revision()));
        if self.fonts_sought.replace(now) != now {
            kition_note_fonts::need_for(self.text());
            if kition_note_fonts::package_wants().is_empty() {
                let _ = self.view();
            }
        }
        kition_kit::resources::paths(kition_kit::resources::FONTS, kition_note_fonts::package_wants())
    }

    /// `page.layout` answers the measures of the text, so it waits for the fonts of the note.
    fn command_fonts(&self, command: &str, _params: &Value) -> Vec<kition_kit::fonts::FontUse> {
        if command != "page.layout" || self.package_resources().is_empty() {
            return Vec::new();
        }
        let wanted = kition_note_fonts::package_wants();
        let fonts = kition_note_fonts::PACKAGE.iter().filter(|font| wanted.contains(&font.file));
        fonts.map(|font| kition_kit::fonts::FontUse::family(font.family)).collect()
    }

    fn add_package_resource(path: &str, bytes: Vec<u8>) -> bool {
        kition_kit::resources::file_of(kition_kit::resources::FONTS, path).is_some_and(|file| kition_note_fonts::add_package_font(file, bytes) > 0)
    }

    /// The characters of the note whose fonts did not come yet: laying it out finds them.
    fn interim_text(&self) -> Vec<kition_kit::fonts::InterimText> {
        if self.package_resources().is_empty() {
            return Vec::new();
        }
        let _ = self.view();
        let texts = kition_note_fonts::interim_text().into_iter();
        texts
            .map(|text| kition_kit::fonts::InterimText {
                path: format!("{}/{}", kition_kit::resources::FONTS, text.file),
                family: text.family.to_owned(),
                weight: text.weight,
                italic: text.italic,
                characters: text.characters,
            })
            .collect()
    }

    fn add_interim_glyphs(path: &str, weight: u16, glyphs: &[i32]) -> bool {
        let file = kition_kit::resources::file_of(kition_kit::resources::FONTS, path);
        file.is_some_and(|file| kition_note_fonts::add_interim_glyphs(file, weight, glyphs))
    }

    /// The editing view: below scale 1 the box mean of the full-size pixels, at 1 those
    /// pixels, above 1 drawn again at the scale so text stays sharp.
    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (width, height) = (width.clamp(1, kition_kit::MAX_RENDER_SIDE), height.clamp(1, kition_kit::MAX_RENDER_SIDE));
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if scale < 1.0 {
            let (x0, y0) = (x.floor() as i32, y.floor() as i32);
            let span_x = ((f64::from(width) / scale).ceil() as i32).max(1);
            let span_y = ((f64::from(height) / scale).ceil() as i32).max(1);
            return self.render_area(x0, y0, x0.saturating_add(span_x), y0.saturating_add(span_y), width, height);
        }
        if scale == 1.0 && x.fract() == 0.0 && y.fract() == 0.0 {
            return Ok(self.full(x as i32, y as i32, width, height));
        }
        let (w, h) = (u16::try_from(width).unwrap_or(u16::MAX), u16::try_from(height).unwrap_or(u16::MAX));
        self.realized(y, y + f64::from(height) / scale);
        Ok(self.view().frame(x, y, scale, w, h))
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (width, height) = (width.clamp(1, kition_kit::MAX_RENDER_SIDE), height.clamp(1, kition_kit::MAX_RENDER_SIDE));
        let w = u32::try_from(x1.saturating_sub(x0).max(1)).unwrap_or(1).min(kition_kit::MAX_RENDER_SIDE);
        let h = u32::try_from(y1.saturating_sub(y0).max(1)).unwrap_or(1).min(kition_kit::MAX_RENDER_SIDE);
        let full = self.full(x0, y0, w, h);
        Ok(kition_kit::raster::render_area(kition_kit::raster::Frame { rgba: &full, width: w, height: h }, 0, 0, w as i32, h as i32, width, height))
    }

    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.execute_as(command, params, &local_person())
    }

    fn undo_step(&self) -> Option<u64> {
        Some(self.session.undo_step(UndoScope::Person))
    }

    /// The step's selection goes with it: the caret is where it was before the step.
    fn take_back_step(&mut self, step: u64) -> Result<bool, String> {
        if self.session.undo_step(UndoScope::Person) != step {
            return Ok(false);
        }
        self.stop_typing();
        let record = self.next_record(true).filter(|record| !record.empty);
        let (before, first) = (self.text_before_undo(), self.steps.first(&self.session, UndoScope::Person));
        let (taken, damage) = self.session.take_back_step(UndoScope::Person, step)?;
        self.stepped(&damage);
        if taken {
            self.restore_selection(true, record);
            self.editor.undone.clear();
        }
        self.cut_again(before.as_deref(), UndoScope::Person, first)?;
        Ok(taken)
    }

    /// What `note_inspect` shows: the outline, properties, links, tables, tasks and comments in
    /// short, the size, and the line style.
    fn inspect(&self) -> Result<Value, String> {
        // Comments change the KDM state's version without a new revision.
        let version = self.session.version();
        // The page count is that of the fonts that are here.
        let now = (self.revision, kition_note_fonts::revision());
        if let Some((revision, seen, value)) = self.inspected.borrow().as_ref()
            && *revision == now
            && *seen == version
        {
            let mut value = value.clone();
            if let Some(object) = value.as_object_mut() {
                object.insert("canUndo".into(), json!(self.session.can_undo()));
                object.insert("canRedo".into(), json!(self.session.can_redo()));
            }
            return Ok(value);
        }
        let value = self.inspect_now(&version)?;
        *self.inspected.borrow_mut() = Some((now, version, value.clone()));
        Ok(value)
    }

    fn commands(&self) -> Vec<KitCommand> {
        let mut commands = commands::list(self.session.can_undo(), self.session.can_redo(), self.is_read_only());
        kition_kit::files::declare(&mut commands, files::FILES);
        if agent_check::serves_agents() {
            commands::require_agent_ids(&mut commands);
        }
        commands
    }

    /// The commands an agent is offered through the person's editor, as the headless kit lists them
    /// to `note_commands`: those of the allow-list ([`commands::offered_to_agents`]), none of those
    /// kit.json keeps for a person (`agent.editorOnly`). What the agent reads (`agent_inspect`) is
    /// [`KitDocument::inspect`], as `note_inspect` answers it.
    fn agent_commands(&self) -> Vec<KitCommand> {
        self.commands().into_iter().filter(|command| commands::offered_to_agents(&command.id)).collect()
    }

    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        let bytes = self.file_bytes(name)?;
        if self.is_read_only() {
            return Ok(bytes);
        }
        let (text, threads, mut handed) = (self.editor_text(), threads_of(&self.session), self.handed.borrow_mut());
        self.given.replace(Some((text.clone(), threads.clone())));
        self.told.set(false);
        match handed.iter_mut().find(|save| save.text == text && save.others == *text) {
            Some(save) => save.threads = threads,
            None => {
                if handed.len() >= HANDED {
                    handed.remove(0);
                }
                handed.push(Handed { others: text.to_string(), text, threads });
            }
        }
        self.saved.gave(self.session.kdm_state());
        Ok(bytes)
    }

    /// The note as HTML or PDF ([`export::EXPORTS`]), as `file.export` writes it with `options`
    /// (its parameters but `format`); the note does not change.
    fn export(&self, format: &str, options: &Value) -> Result<Vec<u8>, String> {
        export::write(self.text(), &self.name, &self.card_kits(), format, options).map(|written| written.bytes)
    }

    fn exports() -> Vec<&'static str> {
        export::EXPORTS.to_vec()
    }

    fn mark_saved(&mut self) {
        if self.told.take() {
            return;
        }
        self.saved.saved(self.session.kdm_state());
        let handed = std::mem::take(self.handed.get_mut());
        let Some((text, threads)) = self.given.take() else {
            self.kept_threads = threads_of(&self.session);
            (self.base, self.others) = (self.text().to_owned(), None);
            return;
        };
        // The file holds the bytes given, also when the note has changed since.
        self.kept_threads = threads;
        if let Some(save) = handed.into_iter().rev().find(|save| save.text == text) {
            self.others = Some(save.others).filter(|others| **others != *text);
        }
        if *self.base != *text {
            self.base = text.to_string();
        }
    }

    /// The bytes of the last save did not reach the file, which holds what it held before.
    fn save_dropped(&mut self) {
        self.saved.dropped();
        self.given.take();
    }

    /// The selection and the folds, with the text they are offsets of (`continuity`).
    fn editor_state(&self) -> Value {
        self.state_now()
    }

    /// Puts back what [`KitDocument::editor_state`] answered, moved along every change since
    /// (`continuity`); no edit.
    fn restore_editor_state(&mut self, saved: &Value) -> Result<(), String> {
        self.put_back_state(saved)
    }

    /// The comment threads, the projection's ids and the text the editor state refers to, carried
    /// from the note this one replaces (`continuity`).
    fn carry_kdm_state_objects(&mut self, previous: &Self) -> Result<(), String> {
        self.carry_from(previous)
    }

    /// The file's difference taken into this session as an outside change (`continuity`).
    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        self.reconcile(fresh)
    }

    /// What a write rests on (`premise`): the root under a place in the body, held by `covers`.
    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        if let Some(scope) = history_step(command, params)? {
            // What the step it takes back or applies again wrote (kition-sdk undo footprints).
            let touches = if command == "edit.undo" { self.session.undo_touches_in(scope) } else { self.session.redo_touches_in(scope) };
            return Ok(Some(premise::history_under(&touches)));
        }
        Ok(if commands::mutates(command) { premise::under(command, params) } else { None })
    }

    /// A copy for the guard to run a run's earlier steps on before it asks what a later one rests
    /// on: the same KDM state (object ids, threads), the projection's ids and the editor's state.
    fn fork_for_premises(&self) -> Result<Self, String> {
        let session = self.session.fork(ActorId::random(), Box::new(MemoryBlobs::default()))?;
        let mut copy = Self::from_session(session);
        copy.name = self.name.clone();
        copy.invalid = self.invalid.clone();
        copy.editor = self.editor.clone();
        *copy.tracked.borrow_mut() = self.ids().clone();
        *copy.told_orphans.borrow_mut() = self.told_orphans.borrow().clone();
        copy.planning = Some(self.text().to_owned());
        Ok(copy)
    }

    fn covered(&self, command: &str, params: &Value, objects: &[kition_kit::CoveredAsk]) -> Result<Option<kition_kit::CoveredAt>, String> {
        Ok(premise::covered(self.planning.as_deref(), command, params, objects, self.text(), &self.ids()))
    }

    /// What a change of the note carries (`model.carried`): the comment threads whose quoted text
    /// went since the last change told (a change set of a file read again holds no thread), on the
    /// root's change; a thread's own change says when the text it quotes is gone. What changed in
    /// the projection is told by its objects (`projected_objects`).
    fn carried(&self, ids: &[Value], _changes: &[Value]) -> Result<Vec<kition_kit::Carried>, String> {
        let mut out = Vec::new();
        let orphans = run::orphaned(self.text(), self.session.kdm_state());
        if ids.iter().any(|id| id.as_str() == Some(premise::ROOT)) {
            let mut known = self.told_orphans.borrow_mut();
            let what: Vec<String> = orphans
                .iter()
                .filter(|(thread, _)| !known.contains(thread))
                .map(|(thread, quote)| {
                    format!("comment thread {}{thread} orphaned: the text it quotes, {quote:?}, is gone", kition_kit::comments::THREAD)
                })
                .collect();
            *known = orphans.iter().map(|(thread, _)| thread.clone()).collect();
            if !what.is_empty() {
                out.push(kition_kit::Carried {
                    id: json!(premise::ROOT),
                    carries: kition_kit::Carries { count: what.len() as u64, what: what.join("; ") },
                });
            }
        }
        for id in ids.iter().filter_map(Value::as_str) {
            // The guard names a thread by its typed id (`thread:…`), the orphans by the KDM state's.
            if let Some(quote) = orphans.iter().find(|(thread, _)| thread == premise::object_of(id)).map(|(_, quote)| quote) {
                out.push(kition_kit::Carried {
                    id: json!(id),
                    carries: kition_kit::Carries { count: 1, what: format!("orphaned: the text it quotes, {quote:?}, is not in the note now") },
                });
            }
        }
        Ok(out)
    }

    fn unproven_identities(&self, objects: &[Value]) -> Result<Vec<Value>, String> {
        let kdm_state = self.session.kdm_state();
        Ok(premise::unproven(objects, |id| kdm_state.exists(&kition_kit::kdm::ObjectId::from_string(id))))
    }

    fn content_at(&self, ask: &kition_kit::ContentAsk, _history: &dyn kition_kit::HistoricalBlobs) -> Result<Option<bool>, String> {
        Ok(premise::content_at(self.planning.as_deref(), ask, self.text(), &self.ids()))
    }

    /// `note_check`: the codes of `kition-note-check` (`agent/checks.json`); in the headless kit as
    /// an agent reads them.
    fn check(&self) -> Vec<Diagnostic> {
        if agent_check::serves_agents() { self.check_for_agent() } else { self.found() }
    }

    /// The check as an agent reads it: every fix a step `note_run` takes (`agent_check`).
    fn agent_check(&self) -> Vec<Diagnostic> {
        self.check_for_agent()
    }
}

impl NoteDocument {
    /// What the check finds, its fixes as the person's editor names places.
    fn found(&self) -> Vec<Diagnostic> {
        let text = self.text();
        let ix = kition_note_markdown::index(text);
        kition_note_check::check(&kition_note_check::Input {
            text,
            index: &ix,
            invalid_utf8: self.invalid.as_ref().map(|(bytes, invalid)| {
                // The text has no byte order mark.
                let mark = if bytes.starts_with(BOM) { BOM.len() } else { 0 };
                kition_note_check::InvalidByte { file: invalid.at, text: invalid.at - mark }
            }),
            mixed_line_endings: self.session.model().style().eol == Eol::Mixed,
            files: &files::HostFiles,
        })
    }
}

/// The scope of an `edit.undo` or `edit.redo` an agent runs: its `scope`, else the agent's own.
fn history_step(command: &str, params: &Value) -> Result<Option<UndoScope>, String> {
    if !matches!(command, "edit.undo" | "edit.redo") {
        return Ok(None);
    }
    Ok(Some(history_scope(params, &Origin::agent("premise"))?))
}

impl KitSessionDocument for NoteDocument {
    type Model = NoteModel;

    fn session(&self) -> &KitSession<NoteModel> {
        &self.session
    }

    fn session_mut(&mut self) -> &mut KitSession<NoteModel> {
        &mut self.session
    }

    fn execute_as(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        if !commands::is_known(command) {
            return Err(format!("unknown command {command}"));
        }
        // An agent runs only the commands it is offered and the shared ones listed for it: the
        // kit's own check is an allow-list (`commands::AGENT_COMMANDS`, `commands::AGENT_SHARED`).
        if origin.kind == kition_kit::kdm::OriginKind::Agent {
            commands::refuse_unoffered(command)?;
        }
        let params = if params.is_null() { json!({}) } else { params };
        if !params.is_object() {
            return Err("invalid-params: params must be an object".into());
        }
        if let Some(message) = run::top_level_range(command, &params) {
            return Err(format!("invalid-params: {message}"));
        }
        // A key the command's schema does not name is refused, naming it (platform rule E7a); the
        // refusal of an agent's names only the members an agent is offered, and the one form of a
        // member another note's or kit's spelling took.
        if let Some(schema) = self.parameter_schemas().get(command)
            && let Err(message) = kition_kit::schema::refuse_unknown(command, schema, &params)
        {
            let message = match origin.kind {
                kition_kit::kdm::OriginKind::Agent => commands::agent_refusal(command, schema, &params).unwrap_or(message),
                _ => message,
            };
            return Err(match commands::slip(command, &params) {
                Some(one) => format!("invalid-params: {message}: {one}"),
                None => format!("invalid-params: {message}"),
            });
        }
        if self.is_read_only() && commands::mutates(command) {
            return Err(refused_read_only(command));
        }
        // A command from elsewhere that changes something (the note, the selection, the view) ends
        // the person's typing run, so it is an undo step of its own. Reads do not: the editor's
        // overlays ask after every keystroke (code blocks, diagrams, properties, tables), and a run
        // they broke would undo a character at a time.
        let reads = !commands::mutates(command) && (!command.starts_with("select.") || matches!(command, "select.get" | "select.where"));
        let reads = reads && !matches!(command, "view.fold" | "view.foldAll" | "view.unfoldAll" | "view.width" | "view.scheme");
        let editors = commands::is_editor(command);
        // The step a menu took the typed text out in goes on with the command chosen there.
        let chosen = commands::mutates(command) && !command.starts_with("select.") && !matches!(command, "edit.undo" | "edit.redo");
        if chosen && !self.editor.inside && origin.kind == kition_kit::kdm::OriginKind::Person && self.keeps_step() {
            return self.in_kept_step(editors, |doc| doc.dispatch(command, params, origin));
        }
        // The editor's own commands keep the open undo step (a Cmd+B joins the word
        // typed before it).
        if !(self.editor.inside || reads || (editors && commands::mutates(command))) {
            self.stop_typing();
        }
        self.dispatch(command, params, origin)
    }

    /// Another person's changes (`kdmState/import`), followed as every change by others is
    /// (`NoteDocument::changed_outside`). A read-only note takes none, in a live session either: they
    /// come from a copy without the file, and a save writes the file as it was read. A live session's
    /// start and its receipts come through here too and change nothing, so those pass.
    fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage, String> {
        let request = LiveRequest::from_import(bytes);
        let answered = matches!(request, Some(LiveRequest::Accept(..)));
        if self.is_read_only() && !answered && !matches!(request, Some(LiveRequest::Start(_))) {
            return Err(refused_read_only("another person's change"));
        }
        self.live |= matches!(request, Some(LiveRequest::Start(_) | LiveRequest::Accept(..) | LiveRequest::Receive(..)));
        let damage = match request {
            Some(request) => request.through(|key| self.session.import_changes(key).map_err(String::from), str::to_owned)?,
            None => self.session.import_changes(bytes)?,
        };
        self.changed_outside(&damage);
        // The answer to this note's own changes may leave it as its file is, and so may another person
        // who took a change of theirs back.
        if self.live && self.saved.unsaved() {
            self.saved.stepped(self.session.kdm_state());
        }
        Ok(damage)
    }

    /// The comments part the host stored (`reconcileComments`, once the note opened): its threads
    /// become the note's (the part is their home, `kit.json` `collaboration.comments.home`),
    /// followed as every change by others is (`NoteDocument::changed_outside`).
    /// An anchor of the part that is where the note's stored anchor of that thread reads now is
    /// taken as stored (`run::part_as_stored`), so an editor opening the note writes no change.
    /// They are stored already, so a note without unsaved changes still has none.
    /// A read-only note takes them too: they are the host's part, not text of the file, and nobody
    /// would see them otherwise.
    fn reconcile_comments(&mut self, part: &kition_kit::kdm::comments_part::KitionComments) -> Result<Damage, String> {
        let part = run::part_as_stored(self.text(), self.session.kdm_state(), part);
        let same = !self.dirty();
        let damage = self.session.reconcile_comments(&part)?;
        self.changed_outside(&damage);
        self.took_stored(same);
        // They are the part's now, whatever the text's changes are.
        self.kept_threads = threads_of(&self.session);
        Ok(damage)
    }

    /// A draft merged in (`mergeChanges`, one step of the person's Undo for an agent's or a
    /// person's origin, M12a): the open typing run ends first, so the merge is a step of its own;
    /// the revision moves; the selection follows each place the draft changed and the editor
    /// records the step (`took_in`), so one Undo takes back the merge and puts the selection back;
    /// the projection's ids follow the text. A read-only note takes none: its file is saved as it
    /// was read, so what the draft wrote would be shown and never kept.
    fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage), String> {
        if self.is_read_only() {
            return Err(refused_read_only("a draft"));
        }
        self.stop_typing();
        let before = (self.editor.anchor, self.editor.focus);
        // The kit's repair of the merged state (an emptied thread deleted) is part of the step.
        let (scope, damage) = self.session.merge_changes(bytes, origin)?;
        self.took_in(&damage, before, scope == Some(UndoScope::Person));
        drop(self.ids());
        Ok((scope, damage))
    }

    /// An earlier state written over the note (`restoreState`, Kit UI protocol `kdmState/restore`),
    /// taken in as a merged draft is; a step of the person's Undo for a person's origin.
    fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage, String> {
        if self.is_read_only() {
            return Err(refused_read_only("an earlier version"));
        }
        self.stop_typing();
        let before = (self.editor.anchor, self.editor.focus);
        let damage = self.session.restore_state(snapshot, origin)?;
        self.took_in(&damage, before, UndoScope::of(origin.kind) == Some(UndoScope::Person));
        drop(self.ids());
        Ok(damage)
    }

    fn undo(&mut self) -> Result<(bool, Damage), String> {
        self.undo_in(UndoScope::Person)
    }

    fn redo(&mut self) -> Result<(bool, Damage), String> {
        self.redo_in(UndoScope::Person)
    }

    // The agent's scope keeps the revision and pages current too, as `undo` and `redo` do.
    fn undo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage), String> {
        // The open step ends first, so it is one step (a run of typing is taken back whole).
        self.stop_typing();
        if scope == UndoScope::Person && self.skip_empty(true) {
            self.stepped(&Damage::None);
            return Ok((true, Damage::None));
        }
        let record = self.next_record(true).filter(|_| scope == UndoScope::Person);
        let (before, first) = (self.text_before_undo(), self.steps.first(&self.session, scope));
        let (done, damage) = self.session.undo_in(scope)?;
        if done {
            self.steps.undone(scope, first);
        }
        self.stepped(&damage);
        // The person's step puts back the selection it had before.
        if done && scope == UndoScope::Person {
            self.restore_selection(true, record);
        }
        self.cut_again(before.as_deref(), scope, first)?;
        Ok((done, damage))
    }

    fn redo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage), String> {
        self.stop_typing();
        if scope == UndoScope::Person && self.skip_empty(false) {
            return Ok((true, Damage::None));
        }
        let record = self.next_record(false).filter(|_| scope == UndoScope::Person);
        let before = self.session.model().body().to_owned();
        let (done, damage) = self.session.redo_in(scope)?;
        if done {
            self.steps.redone(&self.session, scope);
        }
        self.stepped(&damage);
        // The person's step puts back the selection it ended with; another's, the caret after it.
        if !(done && scope == UndoScope::Person && self.restore_selection(false, record)) {
            self.caret_after_redo(&before);
        }
        Ok((done, damage))
    }
}

impl NoteDocument {
    /// Runs a command whose parameters were checked, as `origin` (`execute_as`).
    fn dispatch(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        if commands::is_editor(command) {
            let answer = self.run_editor(command, &params);
            if command.starts_with("select.") && command != "select.get" && command != "select.where" {
                self.unfold_at_caret();
            }
            return answer;
        }
        // An id of the projection stands for the address of what it names now.
        let params = if projection::named(command, &params).is_empty() { params } else { projection::resolve(command, &params, self.ids().now())? };
        // The person's New Comment without a place is on the selection the editor knows.
        let params = self.with_comment_place(command, params, origin);
        match command {
            "file.export" | "file.print" | "page.layout" => export::run(self.text(), &self.name, &self.card_kits(), command, &params),
            "file.inspect" => self.inspect_file(),
            "file.properties" => self.file_properties(),
            "file.render" => self.render_file(&params),
            // In the scope its `scope` parameter names, else the origin's (E14a, M12a).
            "edit.undo" => {
                let (done, damage) = KitSessionDocument::undo_in(self, history_scope(&params, origin)?)?;
                Ok(json!({ "done": done, "damage": damage }))
            }
            "edit.redo" => {
                let (done, damage) = KitSessionDocument::redo_in(self, history_scope(&params, origin)?)?;
                Ok(json!({ "done": done, "damage": damage }))
            }
            _ if !commands::mutates(command) => {
                let ids = self.ids();
                Ok(run::read(self.session.model(), self.session.kdm_state(), command, &params, ids.now())?)
            }
            _ => {
                // A comment command runs with the person's comment role (CM-C12).
                let caller = self.session.comment_caller(origin);
                let (mut value, damage) = self.session.execute(origin, |model, tx| run::write(model, tx, command, &params, origin, &caller))?;
                self.changed(&damage);
                // Every state an agent's write leaves is one its next write may rest on.
                let ids = self.ids();
                // A new table answers its id, as the table commands take it.
                if command == "table.add"
                    && let Some(answer) = value.as_object_mut()
                    && let Some(at) = answer.remove("table").and_then(|at| at.as_u64())
                {
                    let id = projection::listed(ids.now(), projection::Kind::Table, usize::MAX).nth(usize::try_from(at).unwrap_or(usize::MAX));
                    answer.insert("id".into(), id.map_or(Value::Null, |(id, _)| json!(id.to_string())));
                }
                Ok(value)
            }
        }
    }
}

impl NoteDocument {
    /// The text changed by others (an imported change, the file read again): the caret, the
    /// selection, folds and the undo records move with the change exactly
    /// (`Editor::follow_remote`). A change to the text ends the open typing run, as the KDM state's
    /// undo group ends there (an import that changes what the group changed closes it), so each
    /// Undo takes back what its record says; the KDM state's last local step is still the editor's
    /// last record.
    fn changed_outside(&mut self, damage: &Damage) {
        let text = self.session.model().body().to_owned();
        let selection = (self.editor.anchor, self.editor.focus);
        if self.editor.text() != text {
            let others = editor::rebase(self.others.as_deref().unwrap_or(&self.base), self.editor.text(), &text);
            self.others = (others != self.base).then_some(others);
            for save in self.handed.get_mut() {
                save.others = editor::rebase(&save.others, self.editor.text(), &text);
            }
            self.editor.follow_remote(&text);
            self.stop_typing();
        }
        let moved = (self.editor.anchor, self.editor.focus) != selection;
        let remote = self.remote_selection;
        let revision = self.revision;
        self.changed(damage);
        self.editor.keep_records(revision, self.revision);
        // A caret another change moved, or one it had moved before that the person has not moved since.
        let still = remote == Some(selection);
        self.remote_selection = (moved || still).then_some((self.editor.anchor, self.editor.focus));
    }
}

impl NoteDocument {
    /// After a Redo the caret goes to the end of what it brought back.
    fn caret_after_redo(&mut self, before: &str) {
        let after = self.session.model().body();
        if before == after {
            return;
        }
        let prefix = before.bytes().zip(after.bytes()).take_while(|(a, b)| a == b).count();
        let suffix = before.bytes().rev().zip(after.bytes().rev()).take_while(|(a, b)| a == b).count().min(before.len().min(after.len()) - prefix);
        let mut end = after.len() - suffix;
        while end > 0 && !after.is_char_boundary(end) {
            end -= 1;
        }
        self.editor.anchor = end;
        self.editor.focus = end;
    }
}

kition_kit::export_kit_document!(NoteDocument as "NoteDocument");
kition_kit::export_kit_tools!(NoteDocument as "NoteDocument");
kition_kit::export_comment_members!(__kition_kit_export::WebDocument as "NoteDocument");

/// The editor's extras on the exported class (`KitEngine.invoke`): the caret and selection the page needs for scrolling and the clipboard.
#[cfg(target_arch = "wasm32")]
mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;

    #[wasm_bindgen(js_class = "NoteDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// Preserve the rendered layout while the reader selects text.
        #[wasm_bindgen(js_name = setReadingView)]
        pub fn set_reading_view(&mut self, reading: bool) {
            self.0.editor.reading_view = reading;
        }

        #[wasm_bindgen(js_name = openRecording)]
        pub fn open_recording(&mut self, bytes: Vec<u8>) -> Result<String, JsError> {
            self.0.recording = None;
            let recording = crate::media::Recording::open(bytes).map_err(|e| JsError::new(&e))?;
            let info = recording.info.to_string();
            self.0.recording = Some(recording);
            Ok(info)
        }

        #[wasm_bindgen(js_name = recordingSamples)]
        pub fn recording_samples(&mut self) -> Result<Vec<f32>, JsError> {
            Ok(self.0.recording.as_mut().ok_or_else(|| JsError::new("no recording"))?.samples())
        }

        #[wasm_bindgen(js_name = recordingFrame)]
        pub fn recording_frame(&mut self, seconds: f64) -> Result<Vec<u8>, JsError> {
            self.0.recording.as_mut().ok_or_else(|| JsError::new("no recording"))?.frame(seconds).map_err(|e| JsError::new(&e))
        }

        #[wasm_bindgen(js_name = closeRecording)]
        pub fn close_recording(&mut self) {
            self.0.recording = None;
        }

        #[wasm_bindgen(js_name = readerHit)]
        pub fn reader_hit(&self, x: f32, y: f32) -> String {
            self.0.reader_hit(x, y).to_string()
        }

        /// `{ x, y, height }` of the caret, in document pixels.
        #[wasm_bindgen(js_name = caretRect)]
        pub fn caret_rect(&self) -> String {
            self.0.caret_rect().to_string()
        }

        /// The text column's edges, `{ left, right }` in document pixels.
        #[wasm_bindgen(js_name = textColumn)]
        pub fn text_column(&self) -> String {
            self.0.text_column().to_string()
        }

        /// The selected text, for copy and cut.
        #[wasm_bindgen(js_name = selectedText)]
        pub fn selected_text(&self) -> String {
            self.0.selected_text()
        }

        /// Holds the selection's place for what comes later (a pasted picture being kept), followed
        /// through every change: `select.replace` with this id puts text there.
        #[wasm_bindgen(js_name = holdSelection)]
        pub fn hold_selection(&mut self) -> u32 {
            self.0.hold_selection()
        }

        /// Lets a held place go.
        #[wasm_bindgen(js_name = releaseSelection)]
        pub fn release_selection(&mut self, held: u32) {
            self.0.release_selection(held);
        }

        /// What this person shares as presence: `{ selection, caret, anchor }` (JSON).
        #[wasm_bindgen(js_name = presenceCaret)]
        pub fn presence_caret(&self) -> String {
            self.0.presence_caret().to_string()
        }

        /// Where other people's carets and selections are in this view: `places` is JSON
        /// `[{ caret, anchor? }]`; the answer one `{ caret, rects }` per place (JSON).
        #[wasm_bindgen(js_name = objectRects)]
        pub fn object_rects(&self, targets: &str) -> String {
            let targets = serde_json::from_str(targets).unwrap_or(serde_json::Value::Null);
            self.0.object_rects(&targets).to_string()
        }

        #[wasm_bindgen(js_name = presenceLocate)]
        pub fn presence_locate(&self, places: &str) -> String {
            let places = serde_json::from_str(places).unwrap_or(serde_json::Value::Null);
            self.0.presence_locate(&places).to_string()
        }
    }
}

#[cfg(test)]
mod coedit_tests;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod round_trip_tests;
#[cfg(test)]
mod tests;
