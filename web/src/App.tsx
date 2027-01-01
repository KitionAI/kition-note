/**
 * The Note kit's editor: kit-editor's frame around the engine's own canvas. The engine
 * lays out and draws the note and edits it through its `text` tool (caret, selection, typing,
 * keys), so this page holds no text editor: it adds the menus, the outline, the comment markers,
 * the AI review, autosave, links the person opens, and the clipboard (the engine's selection goes
 * to the system clipboard on copy and cut; paste arrives as typed text). The actions every kit
 * shares (KitCommon 1.0) are the frame's: the File menu, the export dialog, Print…, Properties…,
 * the find bar and the comments panel, over the engine's common commands.
 */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent as ReactMouseEvent } from 'react'
import { MenuFocusDefaults } from '@kition/tessera/ui'
import {
  Button,
  Checkbox,
  Dialog,
  EditorFrame,
  KitDocumentCanvas,
  KitEditorProvider,
  KitElement,
  catalogTabs,
  editsDocument,
  exportedFiles,
  fileTab,
  hostKeepsAssets,
  toast,
  createKitStrings,
  useEngineTools,
  useFrameFind,
  useKitActions,
  useKitEditorState,
  useKitSession,
  type CommentsOptions,
  type ExportOptions,
  type FindOptionsOfKit,
  type HostConnection,
  type KitCanvasHandle,
  type KitCanvasView,
  type KitOwnKey,
  type KitView,
  type MenuRow,
  type RasterView,
} from '@kition/base/editor'
import { DESIGN_ACTION, MAX_SELECTION_CHARS, canAct, canGenerate, generateSuggestion, type AssistKind } from './ai/assist'
import { ReviewBar, SelectionBar, type Review } from './ai/ReviewBar'
import manifest from '../../kit.json'
import { describe, engineManifest } from './engine'
import { ExportPages, type PageSize } from './ExportPages'
import { GoToLine } from './GoToLine'
import { TableControls, TableMenu, backToText, textSink, type MenuState as TableMenuState, type TableGeometry } from './TableControls'
import { SlashMenu, caretPlace, type Caret } from './SlashMenu'
import { TagMenu } from './TagMenu'
import { NoteScrollbar, scrollBounds, wheelPixels } from './NoteScroll'
import { CodeFlairs, type CodeBlock } from './CodeFlair'
import { EditorMenu } from './EditorMenu'
import { useNoteClipboard, writeClipboard } from './clipboard'
import { PASTE_PLAIN } from './popups'
import { PictureMenu, type PictureMenuState } from './PictureMenu'
import type { Picture } from './pictures'
import { Properties, type PropertiesBlock, type PropertyKind, type PropertyRequest } from './Properties'
import { Diagrams, type DiagramsView } from './Diagrams'
import { pastedMarkdown, type PastedNote } from './pasteHtml'
import { atHeldPlace, insertPictures, keepPastedPictures, pastesIntoNote, type Insert } from './paste'
import { RecordingDialog } from './RecordingDialog'
import { describeCards, openCard } from './fileCards'
import { localRecordingPath, inlineAssetImages, keepsImageType, loadWantedImages } from './workspaceImages'
import { addBesideNote, canOpenFiles, canOpenUrls, droppedFileLink, dropPlan, isNotFound, markdownTarget, openFirst, openUrl, takesDrag, wikilinkRefs, wikilinkView, type LinkRef, type LinkRequest } from './links'
import { headingNamed, revealView, showPlace } from './reveal'
import { FirstView } from './firstView'
import { FormatRibbon } from './FormatRibbon'
import { CALLOUT_ROW, DOCUMENT_THEME_ROW, FORMAT_TAB, LINE_ENDINGS, PROPERTY_ROW, VIEW_MENUS, isEditRow, noteMenus } from './menus'
import { OutlinePanel } from './panels/OutlinePanel'
import { CATALOGS, phrasesFor } from './strings'
import { NoteSessionBridge, findSettled, message, useNote, usePersonSession } from './useNote'
import { NoteAutosave } from './autosave'
import { NoteCollaboration, useNotePresence } from './Presence'
import { canCreateComment, useHostComments } from './HostComments'
import { CommentMarks, CommentsPresence } from './CommentMarks'
import { NOTE_BODY, NOTE_ROOT_ID, plainQuote, wordAt } from './commentAnchors'
import { useReadOnlySelect } from './readOnlySelect'
import { documentThemeOf, useDocumentTheme } from './documentTheme'
import { LastWaits, characterAt, useFullWidth, useOutline } from './viewSettings'

type Strings = ReturnType<typeof createKitStrings>

/** The engine's `select.get`: Unicode character positions. */
type Selection = { start: number; end: number; text: string }
/** The width the selection bar needs beside the text: its New Comment alone, or with the rewrites. */
const BAR_ROOM = { comment: 180, rewrites: 460 }
/** How long a selection rests before its bar is placed. */
const BAR_DELAY_MS = 200

/** Room kept above and below the caret when it is scrolled into view, in document pixels: 5,
 * scrolled the nearest way. */
const CARET_MARGIN = 5

/** The foot of the properties block, where a new property is asked for, in document pixels. */
const ADD_PROPERTY_ROOM = 72

const MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)
/** The Control keys that move the caret, and those that edit the note. */
const CONTROL_MOVES = new Set(['a', 'e', 'b', 'f', 'p', 'n', 'v'])
const CONTROL_EDITS = new Set(['d', 'h', 'k', 'o', 't'])

function selectedPropertyText() {
  const selection = window.getSelection()
  const node = selection?.anchorNode
  const element = node instanceof Element ? node : node?.parentElement
  return element?.closest('.note-properties') ? selection?.toString() : ''
}

export function App({ host }: { host: HostConnection }) {
  const t = useMemo(() => createKitStrings(CATALOGS, host.init.locale), [host])
  const phrase = useMemo(() => phrasesFor(host.init.locale), [host])
  const engine = useMemo(engineManifest, [])
  const bridge = useMemo(() => new NoteSessionBridge(host), [host])
  const session = usePersonSession(useKitSession(host, engine, describe, bridge.options), host)
  const note = useNote(session, host, bridge, t)
  const editor = useKitEditorState(session, host, t, 'note', phrase)
  const name = host.init.document.name
  const { doc, change, state } = session
  const canvas = useRef<KitCanvasHandle>(null)
  const scrollBox = useRef<HTMLDivElement>(null)
  // The page opens at its natural size from the top, never fitted whole: a remembered view is one
  // kit-editor's canvas starts from (the first placement then centers it).
  const viewMemory = useRef<RasterView | null>({ zoom: 1, x: 0, y: 0 })
  const [outlineOpen, setOutlineOpen] = useOutline()
  const [fullWidth, setFullWidth] = useFullWidth()
  const [regex, setRegex] = useState(false)
  const [goToLine, setGoToLine] = useState(false)
  const readOnly = host.readOnly === true || state?.readOnly === true
  const [selected, setSelected] = useState(false)
  /** The engine's selected text after its last answer (for copy and cut). */
  const selectedText = useRef('')
  /** Asks the properties block for a new property (Insert > Property, the slash menu, Mod+;). */
  const [addProperty, setAddProperty] = useState<PropertyRequest>({ count: 0, kind: 'text' })
  /** A note with no front matter: the empty properties block shown at its top until a new property is
   * named (then the front matter is written). */
  const [pendingProperties, setPendingProperties] = useState<PropertiesBlock | null>(null)
  const [review, setReview] = useState<Review | null>(null)
  /** The suggestion asked last: an answer to an earlier one (cancelled, asked again) is dropped. */
  const asked = useRef(0)
  const generates = canGenerate(host) && !readOnly

  // Links (KitLinks 1.0 section 5): other files and web addresses open in the host, from the
  // person's Cmd+click; a heading of this note shows here. A missing note is offered to create.
  const opensFiles = canOpenFiles(host)
  const opensUrls = canOpenUrls(host)
  const [missing, setMissing] = useState<{ link: LinkRef; view?: KitView; beside?: boolean } | null>(null)
  const open = useCallback(
    async (links: readonly LinkRef[], options: { view?: KitView; beside?: boolean; create?: boolean } = {}) => {
      try {
        await openFirst(host, links, options)
      } catch (error) {
        const [link] = links
        if (link && !readOnly && isNotFound(error) && !options.create) setMissing({ link, ...(options.view ? { view: options.view } : {}), ...(options.beside ? { beside: true } : {}) })
        else toast('error', t('linkFailed'), message(error))
      }
    },
    [host, readOnly, t],
  )
  const [recording, setRecording] = useState<string | null>(null)
  /**
   * A file card's click or Enter (the engine's `openLink` with `card`): its file opens in the host,
   * beside the note with Cmd or Ctrl; a file the host does not have turns the card muted. Without
   * `open-file`, a card opens nothing.
   */
  const followCard = useCallback(
    async (request: LinkRequest) => {
      await openCard(host, request, (command, params) => session.run(command, params)).catch((error: unknown) => toast('error', t('linkFailed'), message(error)))
    },
    [host, session, t],
  )
  const followLink = useCallback(
    async (request: LinkRequest) => {
      if (request.card) return followCard(request)
      if (request.kind === 'embed' || request.kind === 'image') {
        const path = localRecordingPath(request.file, host.init.document.path)
        if (path) {
          setRecording(path)
          return
        }
      }
      const wiki = request.kind === 'wikilink' || request.kind === 'embed'
      if (wiki) {
        const shown = wikilinkView({ heading: request.heading, blockId: request.blockId })
        if (!request.file.trim()) {
          // `[[#Heading]]`, `[[#^block]]`: a place of this note.
          return shown ? revealView(shown, note.run) : false
        }
        if (opensFiles) await open(wikilinkRefs(request.file), shown ? { view: shown } : {})
        return
      }
      const target = markdownTarget(request.destination)
      if (target.kind === 'web' && opensUrls) await openUrl(host, target.url).catch((error: unknown) => toast('error', t('linkFailed'), message(error)))
      else if (target.kind === 'here') return showPlace(await headingNamed(target.section, note.run), note.run)
      else if (target.kind === 'file' && opensFiles) await open([{ path: target.path }], target.section ? { view: { heading: [target.section] } } : {})
    },
    [host, note.run, open, followCard, opensFiles, opensUrls, t],
  )

  const tools = useEngineTools(session.tool, doc != null && !readOnly, change, {
    initial: 'text',
    hostTools: {},
    onDialog: (dialog, params) => {
      if (dialog === 'openLink') void followLink(params as LinkRequest)
    },
  })

  /** The caret in document pixels, after the text tool's last answer (for the input method). */
  const [caretAt, setCaretAt] = useState<{ x: number; y: number; height: number } | null>(null)
  const [slashCaret, setSlashCaret] = useState<Caret | null>(null)
  /** The note's tags, for the tag menu (a read: it does not refresh the canvas). */
  const noteTags = useCallback(async () => {
    if (!doc) return []
    const answer = JSON.parse(await doc.execute('link.list', { kinds: ['tag'] })) as { links: Array<{ name: string }> }
    return answer.links.map((link) => link.name)
  }, [doc])
  /** The caret the last follow saw (in document pixels). */
  const followed = useRef<{ x: number; y: number; height: number } | null>(null)
  /** Brings the caret into view when it left it (typing at the bottom, a search hit, a heading). */
  const followCaret = useCallback(async () => {
    const box = canvas.current
    const view = box?.view()
    if (!doc || !box || !view) return
    let caret: { x: number; y: number; height: number; remote?: boolean }
    try {
      caret = JSON.parse(await doc.invoke<string>('caretRect')) as typeof caret
    } catch {
      return
    }
    setCaretAt(caret)
    // The line before the caret, for the slash menu.
    void doc
      .execute('select.get', {})
      .then((answer) => {
        const got = JSON.parse(answer) as { focus: number; end: number; start: number; before: string }
        setSlashCaret(got.start === got.end ? { focus: got.focus, before: got.before } : null)
      })
      .catch(() => setSlashCaret(null))
    // Only a caret that moved is brought back: an answer that leaves it where it was (a hover, a
    // repaint) never pulls the note back to it while the person scrolls elsewhere.
    const last = followed.current
    followed.current = caret
    if (last && last.x === caret.x && last.y === caret.y && last.height === caret.height) return
    const height = view.height / view.zoom
    // Another person's change moved the caret (text came in above it): a caret in view stays where
    // it is on screen, the note moving under the person's eyes no more than the change needs; a
    // caret out of view is left there (the person reads elsewhere).
    if (caret.remote) {
      const shown = last !== null && last.y + last.height > view.y && last.y < view.y + height
      if (shown && caret.y !== last.y) box.panTo(view.x, Math.max(0, view.y + caret.y - last.y))
      return
    }
    if (caret.y < view.y + CARET_MARGIN) box.panTo(view.x, Math.max(0, caret.y - CARET_MARGIN))
    else if (caret.y + caret.height > view.y + height - CARET_MARGIN) box.panTo(view.x, caret.y + caret.height + CARET_MARGIN - height)
  }, [doc])

  // After every answer of the text tool (its overlays move with the caret), the caret stays in view
  // and the selection bar follows whether text is selected.
  const overlays = tools.decorate
  useEffect(() => {
    if (!doc || !overlays) return
    void followCaret()
    void doc
      .invoke<string>('selectedText')
      .then((text) => {
        selectedText.current = text
        setSelected(Boolean(text))
      })
      .catch(() => setSelected(false))
  }, [doc, followCaret, overlays])

  // Presence (Kit UI protocol section 7e): this person's caret and selection shared after every
  // change and every answer of the text tool, and the other people's drawn over the canvas.
  useNotePresence(host, doc, change.revision, overlays)
  // A host that keeps comment threads itself (Kit UI protocol section 7k): its threads marked on
  // the text, and a new one on the selection is the host's at once (`comment.create`; the host asks
  // for its text). Otherwise the note's own: New Comment opens the frame's comments panel with a
  // new thread on the selection (`comment.add` without parameters).
  const hostComments = useHostComments(host, doc, note.run, change.revision, overlays, t)
  const commentable = canCreateComment(host)
  const comments = host.init.document.comments
  const commentsHere = !hostComments.on && (comments ? comments.canComment : !readOnly)
  const newComment = useCallback(() => void editor.run('comment.add'), [editor])
  // A selection offers New Comment beside it to a person who may comment (H3), in the note's own
  // threads and in a host's, with the rewrites when the host writes them.
  const offersComment = commentable || commentsHere

  const [shownView, setShownView] = useState<KitCanvasView | null>(null)
  // The document heights whose tables the controls need: the screen in view and one around it,
  // moved a screen at a time so a scroll asks again only when it leaves them.
  const screen = shownView ? shownView.height / shownView.zoom : 0
  const band = shownView && screen > 0 ? Math.floor(shownView.y / screen) : 0
  const tableRange = useMemo<[number, number] | null>(() => (screen > 0 ? [(band - 1) * screen, (band + 3) * screen] : null), [band, screen])

  // The tables' grids, for the table controls: after every change and every answer of the text
  // tool (the caret's row shows its syntax, which can widen a column). Read straight from the
  // engine, so reading is no change.
  const [tables, setTables] = useState<TableGeometry[]>([])
  // The note's text for assistive technology (see below); its size picks how soon it is read.
  const [mirror, setMirror] = useState<{ text: string; pictures: string[] }>({ text: '', pictures: [] })
  const mirrorSize = useRef(0)
  mirrorSize.current = mirror.text.length
  useEffect(() => {
    // Asked once the band in view is known: the whole of a large note's is large.
    if (!doc || !tableRange) return undefined
    let current = true
    // A note that is not large has its accessible text read with the grids and shown with them,
    // so a table's row count and the text it is drawn from never disagree (a host's test reads
    // one, then the other).
    const small = mirrorSize.current <= 200_000
    void Promise.all([
      // The tables in view and a screen around it (a large note has thousands).
      doc.execute('table.geometry', { top: tableRange[0], bottom: tableRange[1] }),
      small ? doc.execute('text.read', {}) : Promise.resolve(null),
    ])
      .then(([answer, read]) => {
        if (!current) return
        setTables((JSON.parse(answer) as { tables: TableGeometry[] }).tables)
        if (read !== null) {
          const text = (JSON.parse(read) as { text: string }).text
          setMirror((shown) => (shown.text === text ? shown : { ...shown, text }))
        }
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change.revision, overlays, tableRange])
  // The code blocks in view, for their language labels and copy buttons.
  const [codeBlocks, setCodeBlocks] = useState<CodeBlock[]>([])
  useEffect(() => {
    // Asked once the band in view is known: the whole of a large note's is large.
    if (!doc || !tableRange) return undefined
    let current = true
    void doc
      .execute('code.blocks', { top: tableRange[0], bottom: tableRange[1] })
      .then((answer) => {
        if (current) setCodeBlocks((JSON.parse(answer) as { blocks: CodeBlock[] }).blocks)
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change.revision, tableRange])
  // The front matter as a properties block (null while it is edited as its source).
  const [properties, setProperties] = useState<PropertiesBlock | null>(null)
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    void doc
      .execute('property.view', {})
      .then((answer) => {
        if (!current) return
        const block = JSON.parse(answer) as PropertiesBlock | null
        const activeRow = document.activeElement?.closest<HTMLElement>('[data-testid="note-property"]')?.dataset.key
        if (activeRow && !block?.rows.some(row => row.key === activeRow)) {
          host.notify({ level: 'info', title: t('editedObjectRemoved') })
        }
        setProperties(block)
        if (block) setPendingProperties(null)
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change.revision, host, t])
  // The note's color scheme, the host's or the person's choice for the document area alone (View >
  // Document theme): the engine paints the note in its palette (nothing moves), at open and
  // whenever either changes.
  // (The session is read through a ref: it is a new object on each render, and running the
  // command on each render would never settle.)
  // An engine opens in the light palette, so the canvas shows a document only once the engine has
  // its scheme: its first frame is already in that scheme (no light paper for a frame in a dark
  // host). That is one command in the worker after the open; a later change repaints in place.
  const { theme: documentTheme, setTheme: setDocumentTheme, scheme } = useDocumentTheme('kit.note')
  const schemeSession = useRef(session)
  schemeSession.current = session
  const [schemedDoc, setSchemedDoc] = useState<typeof doc>(null)
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    void (async () => {
      if (readOnly) await doc.invoke('setReadingView', true)
      await schemeSession.current.run('view.scheme', { scheme })
    })()
      .catch(() => undefined)
      .then(() => {
        if (current) setSchemedDoc(doc)
      })
    return () => {
      current = false
    }
  }, [doc, readOnly, scheme])
  const schemeSet = doc !== null && schemedDoc === doc
  // The shell keeps a focus target for shortcuts and menu dismissal. A native read-only
  // textarea also tells the OS that the viewer does not accept keyboard or IME input.
  useLayoutEffect(() => {
    if (!schemeSet || !readOnly) return
    const sink = scrollBox.current?.querySelector<HTMLTextAreaElement>('.kui-text-sink')
    if (!sink) return
    sink.readOnly = true
    return () => { sink.readOnly = false }
  }, [schemeSet, readOnly])
  // Mermaid diagrams: those to draw, and where the drawn ones are (in view and a screen around).
  const [diagrams, setDiagrams] = useState<DiagramsView | null>(null)
  useEffect(() => {
    // Asked once the band in view is known: the whole of a large note's is large.
    if (!doc || !tableRange) return undefined
    let current = true
    void doc
      .execute('diagram.view', { top: tableRange[0], bottom: tableRange[1] })
      .then((answer) => {
        if (current) setDiagrams(JSON.parse(answer) as DiagramsView)
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change.revision, tableRange])
  const sizeDiagram = useCallback((source: string, width: number, height: number) => session.run('diagram.set', { source, width, height }), [session])
  const readText = useCallback(
    async (start: number, end: number) => (doc ? (JSON.parse(await doc.execute('text.read', { start, end })) as { text: string }).text : ''),
    [doc],
  )
  // Pictures: the engine asks for the image-only lines' pictures it does not have; the host reads them.
  // A recording whose cover cannot be made turns into a file card then, which the cards' effect
  // below describes (`imagesTried`).
  const triedImages = useRef(new Set<string>())
  const [imagesTried, setImagesTried] = useState(0)
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    void doc
      .execute('image.wanted', {})
      .then((answer) => {
        const wanted = (JSON.parse(answer) as { images: string[] }).images.filter((name) => !triedImages.current.has(name))
        if (current && wanted.length)
          void loadWantedImages(host, wanted, (command, params) => session.run(command, params), triedImages.current).then(() => setImagesTried((count) => count + 1))
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change.revision, host, session])

  // File cards: the engine asks what the host knows of the files its cards name (fileCards.ts);
  // when the window comes back (the person may have made or removed a file meanwhile), every card
  // drawn is asked about again.
  const [cardsChecked, setCardsChecked] = useState(0)
  useEffect(() => {
    const again = () => setCardsChecked((count) => count + 1)
    window.addEventListener('focus', again)
    return () => window.removeEventListener('focus', again)
  }, [])
  const askedCards = useRef({ checked: 0, names: new Set<string>() })
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    void doc
      .execute('card.wanted', {})
      .then((answer) => {
        const { files, drawn } = JSON.parse(answer) as { files: string[]; drawn: string[] }
        // An answer for a revision gone by asks nothing: the next one's effect asks.
        if (!current) return
        const asked = askedCards.current
        if (asked.checked !== cardsChecked) asked.names.clear()
        asked.checked = cardsChecked
        const names = [...new Set([...files, ...(cardsChecked ? drawn : [])])].filter((name) => !asked.names.has(name))
        for (const name of names) asked.names.add(name)
        if (names.length) void describeCards(host, names, (command, params) => session.run(command, params))
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, change.revision, host, session, cardsChecked, imagesTried])

  /** Keeps image files in the host's asset store and links them where `insert` puts them; a host that keeps none takes none. */
  const insertImages = useCallback(
    async (files: File[], insert: Insert) => {
      if (hostKeepsAssets(host)) await insertPictures(host, insert, files, (error) => toast('error', t('imageFailed'), message(error)))
      else toast('error', t('imagesNoStore'))
    },
    [host, t],
  )
  /** Puts pasted Markdown where `insert` does, its pictures kept in the host's asset store first; says which were not. */
  const pasteMarkdown = useCallback(
    async (pasted: PastedNote, insert: Insert) => {
      const { text, linked, leftOut } = await keepPastedPictures(host, pasted)
      if (linked.length) toast('error', t('imagesNotKept', { count: linked.length }), message(linked[0]))
      if (leftOut.length) toast('error', t('imagesLeftOut', { count: leftOut.length }), message(leftOut[0]))
      if (text) await insert(text)
    },
    [host, t],
  )
  // A pasted image (from the clipboard's files) is kept and linked; text paste stays the text field's.
  useEffect(() => {
    if (!doc || readOnly) return undefined
    const paste = (event: ClipboardEvent) => {
      if (!pastesIntoNote(event.target)) return
      const failed = (error: unknown) => toast('error', t('commandFailed'), message(error))
      // HTML from a web page goes in as Markdown.
      const pasted = pastedMarkdown(event.clipboardData)
      if (pasted) {
        event.preventDefault()
        event.stopPropagation()
        void atHeldPlace(note, (insert) => pasteMarkdown(pasted, insert)).catch(failed)
        return
      }
      const files = [...(event.clipboardData?.files ?? [])].filter((file) => file.type.startsWith('image/'))
      if (!files.length) {
        // Plain text pasted in the note goes in as a paste, an undo step of its own that the
        // typing after it joins, not as typed text.
        const plain = event.clipboardData?.getData('text/plain') ?? ''
        const target = event.target
        if (!plain || !(target instanceof HTMLTextAreaElement) || !target.classList.contains('kui-text-sink')) return
        event.preventDefault()
        event.stopPropagation()
        void note.run('select.replace', { text: plain, paste: true }).catch(failed)
        return
      }
      event.preventDefault()
      event.stopPropagation()
      void atHeldPlace(note, (insert) => insertImages(files, insert)).catch(failed)
    }
    document.addEventListener('paste', paste, true)
    return () => document.removeEventListener('paste', paste, true)
  }, [doc, insertImages, note, pasteMarkdown, readOnly, t])
  /**
   * A drop goes in where it was dropped: a picture from outside (its MIME type one the note keeps)
   * is kept and linked as a paste is; any other file from outside, of any type, is added beside
   * the note and linked; a workspace file dragged from the host's file list (its path as
   * `text/plain`) is linked, a note as `[[Name]]` and any other file embedded (`droppedFileLink`);
   * other dropped text goes in as text. A drop of files that cannot be read says so (`dropPlan`).
   */
  const onDrop = useCallback(
    (event: DragEvent<HTMLDivElement>) => {
      if (readOnly) {
        event.preventDefault()
        return
      }
      const view = canvas.current?.view()
      if (event.defaultPrevented || !view) return
      const plan = dropPlan(event.dataTransfer, keepsImageType)
      if (plan.kind === 'none') return
      event.preventDefault()
      if (plan.kind === 'unreadable') {
        toast('error', t('fileFailed'), t('fileUnreadable'))
        return
      }
      const surface = (event.currentTarget.querySelector('[data-testid="kit-canvas-surface"]') ?? event.currentTarget).getBoundingClientRect()
      // Dropped in a margin: the nearest place in the note.
      const x = view.x + (Math.min(Math.max(event.clientX, surface.left), surface.right) - surface.left) / view.zoom
      const y = view.y + (Math.min(Math.max(event.clientY, surface.top), surface.bottom) - surface.top) / view.zoom
      const documentPath = host.init.document.path
      const workspaceFile = async (path: string) =>
        !/[\r\n]/.test(path) && path.trim() === path && (await host.peer.request('host/stamp', { path: path.replace(/^\/+/, '') }).then(({ version }) => version !== null, () => false))
      void note
        .run('select.set', { x, y })
        .then(() => atHeldPlace(note, async (insert) => {
          const link = (path: string) => insert(droppedFileLink(path, documentPath))
          if (plan.kind === 'text') {
            if (await workspaceFile(plan.text)) await link(plan.text)
            else await insert(plan.text, { paste: true })
            return
          }
          if (plan.pictures.length) await insertImages(plan.pictures, insert)
          for (const file of plan.files) {
            await addBesideNote(host, file).then(link, (error: unknown) => toast('error', t('fileFailed'), message(error)))
          }
        }))
        .catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
    },
    [host, insertImages, note, readOnly, t],
  )
  // A file dragged over the rest of the editor (its bars, a panel) is refused there, never
  // opened by the browser in place of the editor; over the note it is taken (above).
  useEffect(() => {
    if (readOnly) return undefined
    const refuse = (event: globalThis.DragEvent) => {
      if (event.defaultPrevented || !event.dataTransfer || ![...event.dataTransfer.types].includes('Files')) return
      if (event.target instanceof Element && event.target.closest('input, textarea:not(.kui-text-sink), [contenteditable="true"]')) return
      event.preventDefault()
      if (event.type === 'dragover') event.dataTransfer.dropEffect = 'none'
    }
    document.addEventListener('dragover', refuse)
    document.addEventListener('drop', refuse)
    return () => {
      document.removeEventListener('dragover', refuse)
      document.removeEventListener('drop', refuse)
    }
  }, [readOnly])

  // The note's text for assistive technology (the canvas has none): a visually hidden document,
  // and the pictures drawn, named by their alt text's source. Updated a moment after each change
  // (a large note's text is read once the typing pauses, and the same text renders nothing).
  // A large note's text is read after a longer pause (reading a megabyte is not free).
  const mirrorDelay = mirror.text.length > 200_000 ? 1000 : 200
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    const timer = window.setTimeout(() => {
      void Promise.all([doc.execute('text.read', {}), doc.execute('image.wanted', {})])
        .then(([text, images]) => {
          if (!current) return
          const next = { text: (JSON.parse(text) as { text: string }).text, pictures: (JSON.parse(images) as { drawn: string[] }).drawn }
          setMirror((shown) => (shown.text === next.text && shown.pictures.join('\n') === next.pictures.join('\n') ? shown : next))
        })
        .catch(() => undefined)
    }, mirrorDelay)
    return () => {
      current = false
      window.clearTimeout(timer)
    }
  }, [doc, change.revision, mirrorDelay])

  const [tableMenu, setTableMenu] = useState<TableMenuState | null>(null)
  const [editorMenu, setEditorMenu] = useState<{ x: number; y: number; readerText?: string } | null>(null)
  const [pictureMenu, setPictureMenu] = useState<PictureMenuState | null>(null)
  const atPlace = useCallback(<T,>(work: (insert: Insert) => Promise<T>) => atHeldPlace(note, work), [note])
  const menuSelectedText = useCallback(async () => (doc ? doc.invoke<string>('selectedText').catch(() => '') : ''), [doc])
  const clipboard = useNoteClipboard({ run: note.run, atPlace, pasteMarkdown, selectedText: menuSelectedText, t })
  // Registered here, not in the menu that has its row: a person may put it in the quick access bar (UI-C18).
  useKitActions(editor, { [`control:${PASTE_PLAIN}`]: { hidden: readOnly, run: () => clipboard.paste(true) } })
  /** A right click on a picture opens the picture's menu, on a table cell its column's. */
  const onContextMenu = useCallback(
    (event: ReactMouseEvent<HTMLDivElement>) => {
      const at = { x: event.clientX, y: event.clientY }
      const view = canvas.current?.view()
      const surface = (event.currentTarget.querySelector('[data-testid="kit-canvas-surface"]') ?? event.currentTarget).getBoundingClientRect()
      const x = view ? view.x + (event.clientX - surface.left) / view.zoom : 0
      const y = view ? view.y + (event.clientY - surface.top) / view.zoom : 0
      // Asked before anything moves the caret: with the caret on its line a picture shows its source.
      const pictureThere = async () => {
        if (!doc || !view) return null
        return (JSON.parse(await doc.invoke<string>('readerHit', x, y)) as { picture?: Picture | null }).picture ?? null
      }
      if (readOnly) {
        event.preventDefault()
        const propertyText = selectedPropertyText()
        void (async () => {
          const picture = await pictureThere().catch(() => null)
          if (picture) setPictureMenu({ ...at, picture })
          else setEditorMenu({ ...at, readerText: propertyText || (await menuSelectedText()) })
        })()
        return
      }
      if (!view) return
      for (const table of tables) {
        const top = table.rows[0]?.top ?? 0
        const bottom = table.rows.at(-1)?.bottom ?? top
        if (y < top || y > bottom) continue
        const column = table.columns.findIndex((edge, index) => index + 1 < table.columns.length && x >= edge && x < (table.columns[index + 1] ?? edge))
        if (column < 0) continue
        // The row under the point: 0 is the header (the column's menu only).
        const row = Math.max(0, table.rows.findIndex((candidate) => y >= candidate.top && y < candidate.bottom))
        event.preventDefault()
        setTableMenu({ table: table.table, column, row, x: event.clientX, y: event.clientY })
        return
      }
      // Elsewhere, the editor's menu; a click away from a selection puts the caret there first.
      event.preventDefault()
      void (async () => {
        const picture = await pictureThere().catch(() => null)
        if (picture) return setPictureMenu({ ...at, picture })
        // A callout drawn as one (the caret outside it) opens no menu.
        const block = await note.run<{ callout?: boolean; active?: boolean }>('view.blockAt', { x, y }).catch(() => ({ callout: false, active: false }))
        if (block.callout && !block.active) return
        const selected = doc ? await doc.invoke<string>('selectedText').catch(() => '') : ''
        if (!selected) await note.run('select.set', { x, y }).catch(() => undefined)
        setEditorMenu(at)
      })()
    },
    [doc, menuSelectedText, note, readOnly, tables],
  )

  // On a Mac, Ctrl+Backspace deletes a character back and Ctrl+Delete nothing;
  // the frame would take Control for Command, so they are caught before it.
  useEffect(() => {
    if (!MAC || !doc) return undefined
    const keydown = (event: globalThis.KeyboardEvent) => {
      if (!event.ctrlKey || event.metaKey || event.altKey || (event.key !== 'Backspace' && event.key !== 'Delete')) return
      const target = event.target
      if (!(target instanceof HTMLTextAreaElement) || !target.classList.contains('kui-text-sink')) return
      event.preventDefault()
      event.stopPropagation()
      if (event.key === 'Backspace' && !readOnly) {
        void note
          .run('select.controlKey', { key: 'h' })
          .then(() => tools.refresh())
          .catch(() => undefined)
      }
    }
    window.addEventListener('keydown', keydown, true)
    return () => window.removeEventListener('keydown', keydown, true)
  }, [doc, note, readOnly, tools])

  // A reader's Backspace deletes nothing. WebKit takes Backspace in a read-only field as the
  // browser's Back, which would leave the note's page; it is kept from the browser here.
  useEffect(() => {
    if (!readOnly) return undefined
    const keydown = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Backspace' && event.target instanceof HTMLTextAreaElement && event.target.readOnly) event.preventDefault()
    }
    window.addEventListener('keydown', keydown, true)
    return () => window.removeEventListener('keydown', keydown, true)
  }, [readOnly])

  /** After a command moved the selection without changing the note: new overlays, and the caret shown. */
  const shown = useCallback(() => {
    tools.refresh()
    window.setTimeout(() => void followCaret(), 0)
  }, [followCaret, tools])

  // A person who may not edit selects with the mouse all the same (to copy, or to comment on).
  // The engine's tool draws no selection where it takes no gestures, so the selection is drawn here.
  const [readOnlyRects, setReadOnlyRects] = useState<Array<{ x: number; y: number; width: number; height: number }>>([])
  useEffect(() => {
    if (!doc || !readOnly) return
    let current = true
    void (async () => {
      const { start, end, text } = JSON.parse(await doc.execute('select.get', {})) as Selection
      if (!current) return
      selectedText.current = text
      setSelected(Boolean(text))
      const at = (offset: number) => ({ object: 'note', field: 'body', offset })
      const placed = JSON.parse(await doc.invoke<string>('presenceLocate', JSON.stringify([{ caret: at(end), anchor: at(start) }]))) as Array<{ rects?: Array<{ x: number; y: number; width: number; height: number }> }>
      if (current) setReadOnlyRects(placed[0]?.rects ?? [])
    })().catch(() => { if (current) setReadOnlyRects([]) })
    return () => { current = false }
  }, [doc, readOnly, change.revision])
  // The selection bar sits beside the selection: in the margin right of the text column, level
  // with the selection's first line, covering no text; where the margin is too narrow (the panel
  // open in a small window), above the selection's first line, or below its last when there is no
  // room above. Document pixels here, placed in the view as it scrolls.
  const showsBar = (generates || offersComment) && selected && !review
  const [barPlace, setBarPlace] = useState<{ x: number; top: number; bottom: number } | null>(null)
  // Placed once the selection rests (a quick Shift+Arrow run, or New Comment pressed at once,
  // waits for nothing here).
  useEffect(() => {
    if (!doc || !showsBar) {
      setBarPlace(null)
      return undefined
    }
    let current = true
    const timer = window.setTimeout(() => {
      void (async () => {
        const { start, end } = JSON.parse(await doc.execute('select.get', {})) as Selection
        if (end <= start) return void (current && setBarPlace(null))
        const at = (offset: number) => ({ object: NOTE_ROOT_ID, field: NOTE_BODY, offset })
        const placed = JSON.parse(await doc.invoke<string>('presenceLocate', JSON.stringify([{ caret: at(end), anchor: at(start) }]))) as Array<{ rects?: Array<{ x: number; y: number; width: number; height: number }> }>
        const rects = placed[0]?.rects ?? []
        const first = rects[0]
        const last = rects.at(-1)
        if (current) setBarPlace(first && last ? { x: first.x, top: first.y, bottom: last.y + last.height } : null)
      })().catch(() => current && setBarPlace(null))
    }, BAR_DELAY_MS)
    return () => {
      current = false
      window.clearTimeout(timer)
    }
  }, [doc, showsBar, overlays, change.revision])
  // The text column's right edge (document pixels), read again when the view's width changes, or
  // the column's in it (`columnChanged`, counted once the engine laid the note out for it).
  const [columnRight, setColumnRight] = useState<number | null>(null)
  const [columnChanged, setColumnChanged] = useState(0)
  const viewWidth = shownView ? Math.round(shownView.width / shownView.zoom) : 0
  useEffect(() => {
    if (!doc || !viewWidth) return undefined
    let current = true
    void doc
      .invoke<string>('textColumn')
      .then((answer) => {
        const right = (JSON.parse(answer) as { right?: unknown }).right
        if (current) setColumnRight(typeof right === 'number' && Number.isFinite(right) ? right : null)
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, viewWidth, columnChanged])
  const barStyle = useMemo(() => {
    const box = scrollBox.current
    const body = box?.parentElement
    const surface = box?.querySelector<HTMLElement>('[data-testid="note-canvas"]')
    if (!barPlace || !shownView || !box || !body || !surface) return undefined
    const room = body.getBoundingClientRect()
    const area = surface.getBoundingClientRect()
    const x = (at: number) => area.left - room.left + (at - shownView.x) * shownView.zoom
    const y = (at: number) => area.top - room.top + (at - shownView.y) * shownView.zoom
    const top = y(barPlace.top)
    if (y(barPlace.bottom) < area.top - room.top || top > area.bottom - room.top) return undefined
    const needs = generates ? BAR_ROOM.rewrites : BAR_ROOM.comment
    const margin = columnRight === null ? Number.POSITIVE_INFINITY : x(columnRight) + 16
    if (area.right - room.left - margin >= needs) return { left: margin, top: Math.max(area.top - room.top + 4, top - 6), bottom: 'auto', transform: 'none' } as const
    const above = top - 6
    const fitsAbove = above - 44 >= area.top - room.top
    return {
      left: Math.max(8, Math.min(x(barPlace.x), room.width - needs)),
      top: fitsAbove ? above : y(barPlace.bottom) + 6,
      bottom: 'auto',
      transform: fitsAbove ? 'translateY(-100%)' : 'none',
    } as const
  }, [barPlace, columnRight, generates, shownView])
  const followReaderLink = useCallback(async (request: LinkRequest) => {
    // Local links move the selection. The reader has no text tool to scroll it into view.
    if (await followLink(request)) await followCaret()
  }, [followCaret, followLink])
  const readOnlySelect = useReadOnlySelect(readOnly ? doc : null, note.run, followReaderLink)

  // The first view: the column at its natural size, centered, from the top.
  const placed = useRef(false)
  const firstView = useRef(new FirstView())
  // The document is as wide as the canvas, and the engine keeps its text column centered in it: a
  // readable line at most, or the whole width (View > Full width).
  const fitted = useRef(0)
  const fittedHeight = useRef(0)
  const fittedFull = useRef(fullWidth)
  // One layout at a time: another width asked for meanwhile is laid out after it, never before, for
  // the width the person wants by then.
  const fitting = useMemo(() => new LastWaits(), [doc])
  const wantsFull = useRef(fullWidth)
  wantsFull.current = fullWidth
  const fitView = useCallback(
    (reported: KitCanvasView) => {
      if (!doc) return
      fitting.run(async (waited) => {
        // The layout it waited for may have moved the view.
        const view = (waited ? canvas.current?.view() : null) ?? reported
        const fullWidth = wantsFull.current
        if (!view.width) return
        const wanted = Math.round(view.width / view.zoom)
        // The visible height sets the room below the note (half of it).
        const tall = Math.round(view.height / view.zoom)
        const refilled = fullWidth !== fittedFull.current
        const rewraps = refilled || Math.abs(wanted - fitted.current) >= 2
        if (!rewraps && Math.abs(tall - fittedHeight.current) < 2) return
        fitted.current = wanted
        fittedHeight.current = tall
        fittedFull.current = fullWidth
        const caret = followed.current
        const caretShown = caret === null || (caret.y + caret.height > view.y && caret.y < view.y + tall)
        const drawnAt = async (at: number) => (JSON.parse(await doc.execute('select.where', { at })) as { y: number }).y
        // Another column width wraps the text anew: what is at the top of the view stays there.
        const length = refilled && view.y > 0 ? (JSON.parse(await doc.execute('text.read', { start: 0, end: 0 })) as { length: number }).length : 0
        const first = length ? await characterAt(view.y, length, drawnAt) : 0
        const above = first ? (await drawnAt(first)) - view.y : 0
        const laid = JSON.parse(String(await session.run('view.width', { width: wanted, height: tall, fullWidth }))) as { width?: number; caret?: typeof caret }
        // A caret out of view is not brought in because the text around it was wrapped anew. (Where
        // the engine put it then, not where it is by now: a thread or a match selected meanwhile is shown.)
        if (rewraps && !caretShown && laid.caret && followed.current === caret) followed.current = laid.caret
        const y = first ? (await drawnAt(first)) - above : null
        // The page stays centered in the canvas.
        const width = laid.width ?? wanted
        const box = canvas.current
        const now = box?.view()
        if (box && now) box.panTo(width / 2 - now.width / now.zoom / 2, Math.max(0, y ?? now.y))
        if (refilled) setColumnChanged((count) => count + 1)
      })
    },
    [doc, fitting, session],
  )
  useEffect(() => {
    if (latestView.current && fittedFull.current !== fullWidth) fitView(latestView.current)
  }, [fitView, fullWidth])
  /**
   * Places the first view of a document. Marked placed only once it is: the canvas's handle or the
   * document can come a frame after the first view, so it tries again then.
   */
  const latestView = useRef<KitCanvasView | null>(null)
  const place = useCallback(() => {
    const view = latestView.current
    if (placed.current || !view?.width) return
    const box = canvas.current
    if (!doc || !box) {
      requestAnimationFrame(() => place())
      return
    }
    placed.current = true
    box.zoomTo(1)
    box.panTo(doc.info.width / 2 - view.width / 2, 0)
    firstView.current.placed()
  }, [doc])
  /** Scrolls to document height `y`, kept in the note's bounds (see NoteScroll). */
  const scrollTo = useCallback(
    (y: number) => {
      const box = canvas.current
      const view = box?.view()
      if (!doc || !box || !view) return
      const to = scrollBounds(view, doc, y)
      box.panTo(to.x, to.y)
    },
    [doc],
  )
  /**
   * Asks for a new property of `kind` in the properties block (Insert > Property, the slash menu,
   * Mod+;): the block, opened when it is folded, or an empty one at the top of a note that has none,
   * with the place the name is asked in in view.
   */
  const askProperty = useCallback(
    async (kind: PropertyKind = 'text') => {
      let block = await note.run<PropertiesBlock | null>('property.view', {})
      if (block?.collapsed) {
        await note.run('view.foldProperties', {})
        block = await note.run<PropertiesBlock | null>('property.view', {})
      }
      if (!block) {
        const at = await note.run<{ x: number; y: number }>('select.where', { at: 0 })
        const column = await note.run<{ column?: number }>('diagram.view', { top: 0, bottom: 0 }).then((answer) => answer.column ?? 700)
        block = { top: at.y - 8, bottom: at.y + 92, left: at.x, width: column, end: 0, rows: [] }
        setPendingProperties(block)
      }
      const view = canvas.current?.view()
      const height = view ? view.height / view.zoom : 0
      if (view && (block.bottom > view.y + height || block.bottom - ADD_PROPERTY_ROOM < view.y)) scrollTo(Math.max(0, block.bottom - height))
      setAddProperty(({ count }) => ({ count: count + 1, kind }))
    },
    [note, scrollTo],
  )
  /** No property was named: the empty block goes, and what the slash menu took out stays out. */
  const cancelProperty = useCallback(() => {
    setPendingProperties(null)
    void note.leaveTypedOut().catch(() => undefined)
  }, [note])
  const onView = useCallback(
    (view: KitCanvasView) => {
      latestView.current = view
      setShownView(view)
      fitView(view)
      place()
      // A view out of the note's bounds (a zoom about the pointer, a pan the canvas made itself) comes back in.
      if (doc && placed.current) {
        const to = scrollBounds(view, doc)
        if (Math.abs(to.x - view.x) > 0.5 || Math.abs(to.y - view.y) > 0.5) canvas.current?.panTo(to.x, to.y)
      }
    },
    [doc, fitView, place],
  )
  // The wheel scrolls the note up and down, never sideways, and a pinch does not zoom it.
  // Taken before kit-editor's canvas, which would pan and zoom it as a drawing.
  useEffect(() => {
    const element = scrollBox.current
    if (!element) return undefined
    const wheel = (event: WheelEvent) => {
      if (!(event.target instanceof HTMLCanvasElement)) return
      event.preventDefault()
      event.stopPropagation()
      if (event.ctrlKey || event.metaKey) return
      const view = canvas.current?.view()
      if (!view) return
      scrollTo(view.y + wheelPixels(event, view.height / view.zoom) / view.zoom)
    }
    element.addEventListener('wheel', wheel, { capture: true, passive: false })
    return () => element.removeEventListener('wheel', wheel, { capture: true })
  }, [scrollTo])
  // Another document in this editor opens at the top again.
  useEffect(() => {
    followed.current = null
    placed.current = false
    fitted.current = 0
    viewMemory.current = { zoom: 1, x: 0, y: 0 }
  }, [doc])

  // The browser can target the focused frame itself for a paste or a file drop. Keep
  // native editing and file navigation out of the viewer, including its canvas margins.
  useEffect(() => {
    if (!readOnly) return
    const prevent = (event: Event) => {
      const field = event.target instanceof Element ? event.target.closest('input, textarea, select, [contenteditable="true"]') : null
      if (field && !field.classList.contains('kui-text-sink')) return
      event.preventDefault()
      event.stopPropagation()
      if (event.type === 'dragover' && event instanceof globalThis.DragEvent && event.dataTransfer) event.dataTransfer.dropEffect = 'none'
    }
    const events = ['beforeinput', 'compositionstart', 'compositionupdate', 'compositionend', 'paste', 'dragover', 'drop']
    for (const name of events) document.addEventListener(name, prevent, true)
    return () => {
      for (const name of events) document.removeEventListener(name, prevent, true)
    }
  }, [readOnly])

  // The clipboard: copy and cut take the engine's selection (kept after every answer of the text
  // tool, so the event can carry it at once); paste reaches the engine as typed text through
  // kit-editor's text field, so it needs nothing here.
  useEffect(() => {
    if (!doc) return undefined
    const copy = (event: ClipboardEvent, cut: boolean) => {
      const target = event.target
      if (target instanceof HTMLInputElement || (target instanceof HTMLTextAreaElement && !target.classList.contains('kui-text-sink'))) return
      if (readOnly && target instanceof HTMLElement && target.isContentEditable) return
      if (readOnly && cut) {
        event.preventDefault()
        return
      }
      const text = (readOnly && selectedPropertyText()) || selectedText.current
      if (!text || !event.clipboardData) return
      event.preventDefault()
      event.clipboardData.setData('text/plain', text)
      if (cut) void session.run('edit.cut', {}).catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
    }
    const onCopy = (event: ClipboardEvent) => copy(event, false)
    const onCut = (event: ClipboardEvent) => copy(event, true)
    document.addEventListener('copy', onCopy)
    document.addEventListener('cut', onCut)
    return () => {
      document.removeEventListener('copy', onCopy)
      document.removeEventListener('cut', onCut)
    }
  }, [doc, readOnly, session, t])

  /** The engine's selection, or `null` without one. */
  const selection = useCallback(async () => {
    try {
      const answer = await note.run<Selection>('select.get', {})
      return answer.end > answer.start ? answer : null
    } catch {
      return null
    }
  }, [note])

  /** Asks the host's model to rewrite the selection; the note changes only on Accept. */
  const assist = useCallback(
    async (kind: AssistKind, range?: { start: number; end: number }) => {
      const current = range ? null : await selection()
      const start = range?.start ?? current?.start
      const end = range?.end ?? current?.end
      if (start === undefined || end === undefined || start === end) {
        toast('info', t('aiSelectFirst'))
        return
      }
      if (end - start > MAX_SELECTION_CHARS) {
        toast('info', t('aiTooLong'))
        return
      }
      const read = async (a: number, b: number) => (await note.run<{ text: string }>('text.read', { start: a, end: b }).catch(() => ({ text: '' }))).text ?? ''
      const original = current?.text ?? (await read(start, end))
      const ticket = ++asked.current
      setReview({ kind, start, end, original, status: 'running' })
      const [before, after] = await Promise.all([read(Math.max(0, start - 1200), start), read(end, end + 1200)])
      const outcome = await generateSuggestion(host, { kind, text: original, before, after, title: name })
      if (ticket !== asked.current) return
      if ('text' in outcome) setReview({ kind, start, end, original, status: 'ready', suggestion: outcome.text, model: outcome.model })
      else setReview({ kind, start, end, original, status: 'failed', reason: outcome.reason, message: outcome.message })
    },
    [host, name, note, selection, t],
  )

  /** Accept: one engine command over the reviewed text; refused when the text there changed. */
  const accept = useCallback(async () => {
    const shownReview = review
    if (!shownReview || shownReview.suggestion === undefined) return
    try {
      await note.run('text.replace', { start: shownReview.start, end: shownReview.end, text: shownReview.suggestion, expected: shownReview.original })
      asked.current += 1
      setReview(null)
    } catch (error) {
      toast('error', String(error).includes('stale') ? t('aiStale') : t('commandFailed'), message(error))
    }
  }, [note, review, t])
  const reject = useCallback(() => {
    asked.current += 1
    setReview(null)
  }, [])

  /** Ask the agent (capability `agent`), about the selection when there is one. */
  const askAgent = useCallback(async () => {
    const current = await selection()
    void host.openAgent(current ? `${t('aiAgentPrompt', { name })}\n\n${current.text}` : undefined)
  }, [host, name, selection, t])

  /** The host action `design.fromRecord`: a design from the note's title and properties, from this click only. */
  const makeDesign = useCallback(async () => {
    let fields: Record<string, unknown> = {}
    try {
      const answer = await note.run<{ properties: Array<{ key: string; value: unknown }> }>('property.list', {})
      fields = Object.fromEntries(answer.properties.map((property) => [property.key, property.value]))
    } catch {
      fields = {}
    }
    try {
      const answer = (await host.peer.request('host/action', { id: DESIGN_ACTION, params: { title: state?.heading || name.replace(/\.(md|markdown)$/i, ''), fields } })) as { done: boolean; message?: string }
      if (answer.done) toast('success', answer.message || t('aiDesignDone'))
      else toast('error', t('aiActionFailed'), answer.message)
    } catch (error) {
      toast('error', t('aiActionFailed'), message(error))
    }
  }, [host, name, note, state?.heading, t])

  // Where the host shows the note (Kit UI protocol section 7i, OP3): the view it opened the note
  // at, once the note is open, then each `document/reveal` (a search hit, a diagnostic, a link).
  const openingView = useRef(host.view)
  useEffect(() => {
    if (!doc) return undefined
    const first = openingView.current
    openingView.current = null
    if (first) firstView.current.whenPlaced(() => void revealView(first, note.run).then((done) => done && shown()))
    return host.onReveal((view) => void revealView(view, note.run).then((done) => done && shown()))
  }, [doc, host, note.run, shown])

  const onKitCommand = useCallback(
    (command: string) => {
      const kitName = command.slice('kit:'.length)
      /** Settles once `work` is done: `null` when it failed, which the person is told (UI-C16). */
      const attempt = (work: Promise<unknown>) =>
        work.then(
          () => undefined,
          (error: unknown) => {
            toast('error', t('commandFailed'), message(error))
            return null
          },
        )
      if (kitName.startsWith(PROPERTY_ROW)) return attempt(askProperty(kitName.slice(PROPERTY_ROW.length) as PropertyKind))
      if (kitName.startsWith(CALLOUT_ROW)) return attempt(note.run('callout.insert', { kind: kitName.slice(CALLOUT_ROW.length) }))
      if (kitName === 'outline') setOutlineOpen(!outlineOpen)
      else if (kitName === 'full-width') setFullWidth(!fullWidth)
      else if (kitName === 'goto-line') setGoToLine(true)
      else if (kitName.startsWith(DOCUMENT_THEME_ROW)) setDocumentTheme(documentThemeOf(kitName.slice(DOCUMENT_THEME_ROW.length)) ?? 'app')
      else if (kitName === 'ai-improve' || kitName === 'ai-shorten' || kitName === 'ai-expand') void assist(kitName.slice('ai-'.length) as AssistKind)
      else if (kitName === 'ai-agent') void askAgent()
      else if (kitName === 'ai-design') void makeDesign()
      return undefined
    },
    [askAgent, askProperty, assist, fullWidth, makeDesign, note.run, outlineOpen, setDocumentTheme, setFullWidth, setOutlineOpen, t],
  )
  const agent = host.init.capabilities.includes('agent')
  const designs = canAct(host, DESIGN_ACTION) && !readOnly
  const hidden = useCallback(
    (row: MenuRow) => {
      if (hostComments.on && (row.command === 'view.comments' || (row.command === 'comment.add' && !commentable))) return true
      if (readOnly && isEditRow(row.command)) return true
      if (row.command === 'kit:ai-improve' || row.command === 'kit:ai-shorten' || row.command === 'kit:ai-expand') return !generates
      if (row.command === 'kit:ai-agent') return !agent
      if (row.command === 'kit:ai-design') return !designs
      return false
    },
    [agent, commentable, designs, generates, hostComments.on, readOnly],
  )
  const checked = useCallback(
    (command: string) => {
      if (command === 'kit:outline') return outlineOpen
      if (command === 'kit:full-width') return fullWidth
      if (command.startsWith(`kit:${DOCUMENT_THEME_ROW}`)) return command === `kit:${DOCUMENT_THEME_ROW}${documentTheme}`
      return undefined
    },
    [documentTheme, fullWidth, outlineOpen],
  )
  // File first (the shared File menu, KitCommon CM-S1: Export…, Print…, the note's Line endings…,
  // Properties…; kept in a read-only note). Format, the tab the note opens on, is a Markdown
  // editor's toolbar in Classic (FormatRibbon); in Menus it stays the Format menu. The other tabs
  // are their menus' rows.
  const { byId } = editor
  const menus = useMemo(() => noteMenus(t), [t])
  const tabs = useMemo(
    () => [
      { ...fileTab({ byId, host, t }, { own: readOnly ? [] : [{ label: phrase(LINE_ENDINGS.label), command: LINE_ENDINGS.command }] }), view: true },
      ...catalogTabs(menus, { phrase, hidden, onKitCommand, checked, view: VIEW_MENUS }).map((tab) => (tab.id === FORMAT_TAB ? { ...tab, ribbon: <FormatRibbon /> } : tab)),
    ],
    [byId, checked, hidden, host, menus, onKitCommand, phrase, readOnly, t],
  )

  // The export dialog (KitCommon CM-F): HTML and PDF, the formats of kit.json `exports`; its
  // fields are file.export's parameters. Beside them, how many pages the PDF has and what its pages
  // cannot draw (`page.layout`).
  const pageLayout = useCallback(async (paper: PageSize) => (doc ? JSON.parse(await doc.execute('page.layout', { paper, page: 1 })) : null), [doc])
  // An HTML export carries the pictures the host keeps (`kition-asset:` links) inside the file.
  const exportOptions = useMemo<ExportOptions>(
    () => ({
      formatLabels: { html: 'HTML', pdf: 'PDF' },
      preview: (value) => ({ content: <ExportPages format={value.format} pageSize={value.paper === 'a4' ? 'a4' : 'letter'} layout={pageLayout} t={t} /> }),
      run: async (params, { editor }) => {
        const answer = await editor.session.run('file.export', params)
        if (answer === null) throw new Error('the export did not run')
        const files = await exportedFiles(JSON.parse(answer), { format: String(params.format), baseName: '', dataField: 'data' })
        if (params.format !== 'html') return files
        return Promise.all(files.map(async (file) => ({ ...file, bytes: new TextEncoder().encode(await inlineAssetImages(host, new TextDecoder().decode(file.bytes))) })))
      },
    }),
    [host, pageLayout, t],
  )
  // A new thread of the note's own is on the selected text; with nothing selected, on the word at
  // the caret, which is selected so it stays marked while the thread is written (H2, H4). Only
  // where the caret touches no word (a blank line) is it on the whole note, named so in the panel.
  // A host composer needs a selected text range.
  const localAnchor = useCallback(async () => {
    const anchor = { ids: [NOTE_ROOT_ID], field: NOTE_BODY }
    const current = await note.run<Selection>('select.get', {}).catch(() => null)
    if (current && current.end > current.start) return { ...anchor, range: { start: current.start, end: current.end }, quote: current.text }
    const word = current ? wordAt((await note.run<{ text: string }>('text.read', {})).text, current.start) : null
    if (!word) return { ...anchor, label: t('commentWholeNote') }
    await note.run('select.set', { anchor: word.start, focus: word.end })
    return { ...anchor, range: { start: word.start, end: word.end }, quote: word.text }
  }, [note.run, t])
  const commentOptions = useMemo<CommentsOptions>(
    () => ({
      revisionKey: state?.commentsKey,
      selectionAnchor: hostComments.on ? hostComments.selectionAnchor : localAnchor,
      onNew: commentable ? hostComments.onNew : undefined,
      panel: !hostComments.on,
      overlay: <CommentsPresence host={host} t={t} />,
      markers: 'kit',
      markerVariant: () => 'range',
      quoteText: plainQuote,
    }),
    [commentable, host, hostComments.on, hostComments.onNew, hostComments.selectionAnchor, localAnchor, state?.commentsKey, t],
  )
  const keyboardTarget = useCallback(() => readOnly ? document.querySelector<HTMLElement>('.kui-app') : backToText(), [readOnly])
  // Find (CM-S7): Mod+F finds the selected text (on one line); each match the engine selects is
  // shown, and closing the bar gives the keyboard back to the note once its last step is done.
  const findOptions = useMemo<FindOptionsOfKit>(
    () => ({
      options: <RegexOption checked={regex} onChange={setRegex} label={t('findRegex')} />,
      params: () => ({ regex }),
      selectionText: () => {
        const text = selectedText.current
        return text && !text.includes('\n') ? text : null
      },
      onMatch: (match) => {
        if (match) shown()
      },
      onOpenChange: (open) => {
        if (open) return
        void findSettled().then(() => window.requestAnimationFrame(() => keyboardTarget()?.focus({ preventScroll: true })))
      },
    }),
    [keyboardTarget, regex, shown, t],
  )
  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (readOnly && (event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey) {
      if (event.code === 'KeyX') return true
      if (event.code === 'KeyC') {
        const text = selectedPropertyText() || selectedText.current
        if (text) void writeClipboard(text)
        return Boolean(text)
      }
      if (event.code === 'KeyA' && selectedPropertyText()) window.getSelection()?.removeAllRanges()
    }
    // macOS's Control editing keys (Ctrl+A, E, B, F, P, N, V, D, H, K, O, T) edit the note;
    // the frame's text field hands Control keys to the shortcuts, so they come here.
    if (MAC && event.ctrlKey && !event.metaKey && !event.altKey && doc) {
      const letter = event.code.startsWith('Key') ? event.code.slice(3).toLowerCase() : event.key.toLowerCase()
      if (CONTROL_MOVES.has(letter) || (!readOnly && CONTROL_EDITS.has(letter))) {
        void note
          .run('select.controlKey', { key: letter })
          .then(shown)
          .catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
        return true
      }
    }
    // Page Up and Page Down move the caret a page (to the note's start or end past it);
    // the frame does not hand them to the engine.
    if ((event.key === 'PageUp' || event.key === 'PageDown') && !event.metaKey && !event.ctrlKey && !event.altKey && doc) {
      void note
        .run('select.controlKey', { key: event.key === 'PageUp' ? 'pageUp' : 'pageDown', shift: event.shiftKey })
        .then(shown)
        .catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
      return true
    }
    // Cmd+U and Cmd+Shift+U undo and redo the selection (CodeMirror's keys); on a
    // Mac, Ctrl+Alt+H deletes a group back.
    const undoSelection = (event.metaKey || (!MAC && event.ctrlKey)) && !event.altKey && event.code === 'KeyU'
    const groupBack = MAC && event.ctrlKey && event.altKey && !event.metaKey && event.code === 'KeyH'
    if ((undoSelection || groupBack) && doc && !(groupBack && readOnly)) {
      const key = groupBack ? 'groupH' : event.shiftKey ? 'redoSelection' : 'undoSelection'
      void note
        .run('select.controlKey', { key })
        .then(shown)
        .catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
      return true
    }
    // Mod+; asks for a new property (Insert > Property > Text).
    if ((event.metaKey || (!MAC && event.ctrlKey)) && !event.altKey && !event.shiftKey && event.key === ';' && doc && !readOnly) {
      void askProperty().catch(() => undefined)
      return true
    }
    const command = event.metaKey || event.ctrlKey
    // Actual size, not the whole note fitted in the window (kit-editor's canvas default).
    if (command && !event.altKey && event.key === '0') {
      canvas.current?.zoomTo(1)
      return true
    }
    if (command && event.altKey && (event.key === 'l' || event.key === 'L' || event.code === 'KeyL')) {
      setGoToLine(true)
      return true
    }
    return false
  }

  // The outline is a panel to navigate with: on the left (CM-S9). The comments panel is the frame's, on the right.
  const sidebar =
    doc && outlineOpen ? (
      <KitElement id="panel:outline">
        <OutlinePanel session={session} run={note.run} onShown={shown} title={t('outline')} empty={t('outlineEmpty')} resize={t('outlineResize')} />
      </KitElement>
    ) : null

  // The palette and shortcut list take their rows from the frame's command catalogue.
  const readerCommands = useMemo(() => {
    if (!readOnly) return editor.commands
    return editor.commands.filter(command => {
      const commentHistory = editor.comments.size > 0 && (command.id === 'edit.undo' || command.id === 'edit.redo')
      return !editsDocument(command) || editor.comments.has(command.id) || commentHistory
    })
  }, [editor.commands, editor.comments, readOnly])
  return (
    <KitEditorProvider editor={readOnly ? { ...editor, commands: readerCommands } : editor} tools={tools}>
      <NoteAutosave waiting={note.diskChanged} t={t} />
      {/*
        Every menu Note opens over the page (the editor's, the table's, the property's) keeps the
        keyboard while open (in WebKit kit-editor's text field at times took it back after the right
        click; in Chromium after the press on a property's icon) and gives it back to the text field,
        so the caret shows again: what had the focus as it opened can be the editor's frame.
      */}
      <MenuFocusDefaults holdFocus={textSink} returnFocus={keyboardTarget}>
        <EditorFrame
          tabs={tabs}
          defaultTab={FORMAT_TAB}
          canvas={canvas}
          zoomControl={{ fit: false }}
          // The note asks about a file changed on disk itself, offering a merge (note-disk-changed).
          fileChangedBar={false}
          onKeyDown={keyDown}
          exportOptions={exportOptions}
          commentOptions={commentOptions}
          findOptions={findOptions}
          ownKeys={manifest.ui.keys as KitOwnKey[]}
          status={
            state ? (
              <>
                <span data-testid="note-words">{t('words', { count: state.words })}</span>
                <span>{t('summary', { characters: state.characters, lines: state.lines })}</span>
              </>
            ) : null
          }
          sidebar={sidebar}
        >
          <div className="note-kit-body" data-testid="note-body">
            {state?.readOnly ? (
              <div className="kui-message kui-muted" data-testid="note-read-only">
                {t('readOnly')}
              </div>
            ) : null}
            {note.diskChanged ? (
              <div className="note-disk-changed" role="alert" data-testid="note-disk-changed">
                <span>{t('diskChanged')}</span>
                <span className="note-ai-review-spacer" />
                <Button variant="ghost" onClick={note.keepMine} data-testid="note-disk-keep">
                  {t('diskKeep')}
                </Button>
                <Button variant="primary" onClick={() => void note.mergeFromDisk()} data-testid="note-disk-merge">
                  {t('diskMerge')}
                </Button>
              </div>
            ) : null}
            {goToLine ? (
              <GoToLine
                run={note.run}
                t={t}
                onShown={shown}
                onClose={() => {
                  setGoToLine(false)
                  // The keyboard goes back to the note.
                  window.requestAnimationFrame(() => keyboardTarget()?.focus({ preventScroll: true }))
                }}
              />
            ) : null}
            <div className="note-a11y" role="document" aria-label={name} aria-readonly={readOnly} data-testid="note-text" data-pictures={mirror.pictures.join('\n')}>
              {mirror.text}
            </div>
            {review ? <ReviewBar review={review} t={t} onAccept={() => void accept()} onReject={reject} onRetry={() => void assist(review.kind, { start: review.start, end: review.end })} /> : null}
            <div
              onContextMenuCapture={onContextMenu}
              onPasteCapture={readOnly ? event => event.preventDefault() : undefined}
              onDragOver={(event) => {
                if (readOnly) {
                  event.preventDefault()
                  event.dataTransfer.dropEffect = 'none'
                  return
                }
                // Files of any kind (WebKit lists them only as the type `Files` until the drop), a
                // file's address, and a workspace file's path dragged from the host's file list (text).
                if (!takesDrag(event.dataTransfer)) return
                event.preventDefault()
                event.dataTransfer.dropEffect = 'copy'
              }}
              onDrop={onDrop}
              // The pointer gone, no line shows its fold chevron.
              onPointerLeave={() => void session.run('view.hoverOut', {}, null, { refresh: 'repaint' }).catch(() => undefined)}
              ref={scrollBox}
              className="note-kit-canvas"
              data-testid="note-editor"
              data-read-only={readOnly ? 'true' : undefined}
              // The document area in view (document pixels), for tests and for the host's look at the editor.
              data-view={shownView ? `${Math.round(shownView.x)},${Math.round(shownView.y)},${Math.round(shownView.width / shownView.zoom)},${Math.round(shownView.height / shownView.zoom)},${shownView.zoom.toFixed(3)}` : undefined}
            >
              {schemeSet ? (
                <KitDocumentCanvas canvas={canvas} tool={readOnlySelect} viewMemory={viewMemory} framed={false} onView={onView} testId="note-canvas">
                  <TableControls tables={tables} view={shownView} run={note.run} readOnly={readOnly} t={t} />
                  {readOnly ? null : <Composition caret={caretAt} view={shownView} />}
                  <CommentMarks doc={doc} revision={change.revision} moved={overlays} view={shownView} hosted={hostComments.marks} onActivate={hostComments.activate} run={note.run} column={columnRight} />
                  <NoteCollaboration doc={doc} revision={change.revision} moved={overlays} view={shownView} />
                  {readOnly && shownView && readOnlyRects.length ? (
                    <div className="note-readonly-selection" data-testid="note-readonly-selection">
                      {readOnlyRects.map((rect, index) => (
                        <div key={index} style={{ left: (rect.x - shownView.x) * shownView.zoom, top: (rect.y - shownView.y) * shownView.zoom, width: rect.width * shownView.zoom, height: rect.height * shownView.zoom }} />
                      ))}
                    </div>
                ) : null}
                <Caret caret={caretAt} view={shownView} readOnly={readOnly} />
                <CodeFlairs blocks={codeBlocks} view={shownView} read={readText} t={t} />
                <Properties block={properties ?? pendingProperties} view={shownView} run={note.run} readOnly={readOnly} t={t} addRequest={addProperty} onCancel={cancelProperty} />
                <Diagrams view={shownView} diagrams={diagrams} sizes={sizeDiagram} run={note.run} readOnly={readOnly} scheme={scheme} t={t} />
                <SlashMenu caret={slashCaret} place={caretPlace(caretAt, shownView)} typed={note} onKitCommand={onKitCommand} t={t} readOnly={readOnly} />
                <TagMenu caret={slashCaret} place={caretPlace(caretAt, shownView)} run={note.run} tags={noteTags} t={t} readOnly={readOnly} />
              </KitDocumentCanvas>
              ) : null}
              <NoteScrollbar view={shownView} docHeight={doc?.height ?? 0} onScroll={scrollTo} />
            </div>
            <TableMenu at={readOnly ? null : tableMenu} run={note.run} t={t} onClose={() => setTableMenu(null)} />
            <PictureMenu at={pictureMenu} onClose={() => setPictureMenu(null)} host={host} run={note.run} readOnly={readOnly} t={t} />
            <EditorMenu at={editorMenu} onClose={() => setEditorMenu(null)} run={note.run} clipboard={clipboard} readOnly={readOnly} comments={offersComment} />
            {showsBar && barStyle ? (
              <SelectionBar
                t={t}
                {...(generates ? { onAssist: (kind: AssistKind) => void assist(kind) } : {})}
                {...(offersComment ? { onComment: newComment } : {})}
                style={barStyle}
                testId={generates || commentable ? 'note-ai-selection' : 'note-comment-selection'}
              />
            ) : null}
          </div>
          {recording && doc ? <RecordingDialog key={recording} path={recording} doc={doc} host={host} t={t} close={() => setRecording(null)} /> : null}
          {missing ? (
            <Dialog
              title={t('linkMissingTitle')}
              testId="note-link-missing"
              onClose={() => setMissing(null)}
              actions={
                <>
                  <Button variant="ghost" data-testid="note-link-cancel" onClick={() => setMissing(null)}>
                    {t('cancel')}
                  </Button>
                  <Button
                    variant="primary"
                    data-testid="note-link-create"
                    onClick={() => {
                      const wanted = missing
                      setMissing(null)
                      void open([wanted.link], { ...wanted, create: true })
                    }}
                  >
                    {t('linkCreate')}
                  </Button>
                </>
              }
            >
              <p data-testid="note-link-missing-message">{t('linkMissing', { name: missing.link.path ?? missing.link.name ?? '' })}</p>
            </Dialog>
          ) : null}
        </EditorFrame>
      </MenuFocusDefaults>
    </KitEditorProvider>
  )
}

/**
 * The input method at the caret: kit-editor's text field (where typing goes) moves to the caret, so the
 * system's candidate window opens there, and the text being composed is drawn at the caret,
 * underlined, until the input method commits it (the engine gets the committed text).
 */
/**
 * The caret, blinking: drawn over the canvas at the engine's caret, shown while
 * the editor has the keyboard, and steady for a moment after every move (the blink restarts).
 */
function Caret({ caret, view, readOnly }: { caret: { x: number; y: number; height: number } | null; view: KitCanvasView | null; readOnly: boolean }) {
  const [focused, setFocused] = useState(false)
  useEffect(() => {
    const sink = document.querySelector('[data-testid="kit-text-sink"]') as HTMLTextAreaElement | null
    if (!sink) return undefined
    const update = () => setFocused(document.activeElement === sink && document.hasFocus())
    update()
    sink.addEventListener('focus', update)
    sink.addEventListener('blur', update)
    window.addEventListener('focus', update)
    window.addEventListener('blur', update)
    return () => {
      sink.removeEventListener('focus', update)
      sink.removeEventListener('blur', update)
      window.removeEventListener('focus', update)
      window.removeEventListener('blur', update)
    }
  }, [view !== null])
  if (!caret || !view || !focused || readOnly) return null
  const left = (caret.x - view.x) * view.zoom
  const top = (caret.y - view.y + 2) * view.zoom
  const height = Math.max(1, (caret.height - 4) * view.zoom)
  // Keyed by place, so each move starts the blink again from shown.
  return <div key={`${left},${top}`} className="note-caret" data-testid="note-caret" style={{ left, top, height }} />
}

function Composition({ caret, view }: { caret: { x: number; y: number; height: number } | null; view: KitCanvasView | null }) {
  const [composing, setComposing] = useState<string | null>(null)
  useEffect(() => {
    const sink = document.querySelector('[data-testid="kit-text-sink"]') as HTMLTextAreaElement | null
    if (!sink) return undefined
    const start = () => setComposing('')
    const update = (event: CompositionEvent) => setComposing(event.data ?? '')
    const end = () => setComposing(null)
    sink.addEventListener('compositionstart', start)
    sink.addEventListener('compositionupdate', update)
    sink.addEventListener('compositionend', end)
    return () => {
      sink.removeEventListener('compositionstart', start)
      sink.removeEventListener('compositionupdate', update)
      sink.removeEventListener('compositionend', end)
    }
  }, [view !== null])
  const place = caret && view ? { left: (caret.x - view.x) * view.zoom, top: (caret.y - view.y) * view.zoom, height: caret.height * view.zoom } : null
  // The text field follows the caret (inline style over kit-editor's), for the candidate window.
  useEffect(() => {
    const sink = document.querySelector('[data-testid="kit-text-sink"]') as HTMLTextAreaElement | null
    if (!sink || !place) return
    sink.style.left = `${place.left}px`
    sink.style.top = `${place.top + place.height}px`
  }, [place?.left, place?.top, place?.height])
  if (!place || !composing) return null
  return (
    <div className="note-composition" data-testid="note-composition" style={{ left: place.left, top: place.top, height: place.height, lineHeight: `${place.height}px`, fontSize: Math.round(place.height * 0.62) }}>
      {composing}
    </div>
  )
}

export type { Strings }

/** Re-run the current query when its syntax changes, just like the bar's Match Case option. */
function RegexOption({ checked, onChange, label }: { checked: boolean; onChange: (value: boolean) => void; label: string }) {
  const find = useFrameFind()
  return <Checkbox label={label} checked={checked} onChange={(value) => {
    onChange(value)
    if (find?.query) find.setQuery(find.query)
  }} />
}
