/**
 * The note's menus: one catalog of rows, drawn by kit-editor's `EditorFrame` in each display mode:
 * drop-down menus in Menus, the generated ribbon in Classic. The File menu is kit-editor's
 * (`fileTab`, KitCommon CM-S1) with the note's own Line endings… row. Rows that edit run as engine
 * commands on the engine's selection (`format.bold`, `table.insert`; their shortcuts are the
 * engine's); the shared actions (Find…, Replace…, New Comment, Comments) have the SDK's shared
 * labels (CM-T1) and open the frame's find bar and comments panel; Previous and Next comment beside
 * New Comment select the open threads in turn; `kit:` rows run here (a new property of a type, a
 * callout of a kind, the outline, the column's width, the document's theme, go to line, AI).
 */
import type { MenuRow } from '@kition/base/editor'
import { PROPERTY_KINDS, type PropertyKind } from './Properties'

const row = (path: string[], label: string, command: string, shortcut: string | null = null): MenuRow => ({ path, label, command, shortcut })
const kit = (path: string[], label: string, name: string, shortcut: string | null = null) => row(path, label, `kit:${name}`, shortcut)
const SEPARATOR = (path: string[]): MenuRow => ({ path, label: '---', command: '---' })

/** Rows the app runs itself (a new property of a type, a callout of a kind, the outline, the column's width, the document's theme, go to line, AI). */
export const APP_COMMANDS = ['outline', 'full-width', 'document-theme-app', 'document-theme-light', 'document-theme-dark', 'goto-line', 'ai-improve', 'ai-shorten', 'ai-expand', 'ai-agent', 'ai-design'] as const
export type AppCommand = (typeof APP_COMMANDS)[number] | `callout-${string}` | `property-${PropertyKind}`

const EDIT = ['Edit']
const FORMAT = ['Format']
const HEADING = ['Format', 'Heading']
const INSERT = ['Insert']
const PROPERTY = ['Insert', 'Property']
const CALLOUT = ['Insert', 'Callout']
const VIEW = ['View']
const DOCUMENT_THEME = ['View', 'Document theme']
const AI = ['AI']

/** The Document theme rows' names, before the choice (`app`, `light`, `dark`: `documentTheme.ts`). */
export const DOCUMENT_THEME_ROW = 'document-theme-'

/**
 * Insert > Callout: a row for each kind of callout (`callout.insert`'s kinds), those that other
 * places show as alerts first.
 */
const CALLOUTS: ReadonlyArray<readonly [string, string | null]> = [
  ['Note', 'note'],
  ['Tip', 'tip'],
  ['Important', 'important'],
  ['Warning', 'warning'],
  ['Caution', 'caution'],
  ['---', null],
  ['Abstract', 'abstract'],
  ['Info', 'info'],
  ['To-do', 'todo'],
  ['Success', 'success'],
  ['Question', 'question'],
  ['Failure', 'failure'],
  ['Danger', 'danger'],
  ['Bug', 'bug'],
  ['Example', 'example'],
  ['Quote', 'quote'],
]
/** The kinds of callout that have a row. */
export const CALLOUT_KINDS = CALLOUTS.flatMap(([, kind]) => (kind ? [kind] : []))
/** The callout rows' names, before the kind. */
export const CALLOUT_ROW = 'callout-'

/** Insert > Property: a row for each type a new property can have. */
const PROPERTY_LABELS: Record<PropertyKind, string> = {
  text: 'Text',
  list: 'List',
  tags: 'Tags',
  number: 'Number',
  checkbox: 'Checkbox',
  date: 'Date',
  datetime: 'Date and time',
}
/** The property rows' names, before the type. */
export const PROPERTY_ROW = 'property-'
/** The key that asks for a new property (a text, until another type is chosen beside its name). */
const PROPERTY_KEY = 'Cmd+;'

/** The File menu's own row (the fourth group of CM-S1). */
export const LINE_ENDINGS = { label: 'Line endings…', command: 'file.setLineEndings' }

/**
 * Every menu row but File's, in menu order (declared in `defineKitUi`, so each has a Kit UI id);
 * `t` gives the shared actions their shared labels in the host's locale.
 */
export function noteMenus(t: (key: string) => string): readonly MenuRow[] {
  return [
    row(EDIT, 'Undo', 'edit.undo'),
    row(EDIT, 'Redo', 'edit.redo'),
    SEPARATOR(EDIT),
    row(EDIT, t('commonFind'), 'edit.find', 'Cmd+F'),
    row(EDIT, t('commonReplace'), 'edit.replace', 'Cmd+Alt+F'),
    kit(EDIT, 'Go to line…', 'goto-line', 'Cmd+Alt+L'),
    row(EDIT, 'Select section', 'edit.selectSection'),
    SEPARATOR(EDIT),
    row(EDIT, 'Move line up', 'edit.moveLineUp'),
    row(EDIT, 'Move line down', 'edit.moveLineDown'),
    row(EDIT, 'Delete paragraph', 'edit.deleteParagraph'),
    row(EDIT, 'Sort lines', 'edit.sortLines'),
    row(EDIT, 'Trim trailing spaces', 'edit.trimWhitespace'),

    row(FORMAT, 'Bold', 'format.bold'),
    row(FORMAT, 'Italic', 'format.italic'),
    row(FORMAT, 'Strikethrough', 'format.strike'),
    row(FORMAT, 'Inline code', 'format.code'),
    row(FORMAT, 'Highlight', 'format.highlight'),
    row(FORMAT, 'Comment', 'format.comment'),
    SEPARATOR(FORMAT),
    row(FORMAT, 'Bullet list', 'list.bullet'),
    row(FORMAT, 'Numbered list', 'list.numbered'),
    row(FORMAT, 'Task list', 'list.task'),
    row(FORMAT, 'Toggle checkbox', 'list.toggleCheckbox'),
    row(FORMAT, 'Indent', 'edit.indent'),
    row(FORMAT, 'Outdent', 'edit.outdent'),
    row(FORMAT, 'Quote', 'format.quote'),
    row(HEADING, 'Body text', 'format.paragraph'),
    row(HEADING, 'Heading 1', 'format.heading1'),
    row(HEADING, 'Heading 2', 'format.heading2'),
    row(HEADING, 'Heading 3', 'format.heading3'),
    row(HEADING, 'Heading 4', 'format.heading4'),
    row(HEADING, 'Heading 5', 'format.heading5'),
    row(HEADING, 'Heading 6', 'format.heading6'),
    row(HEADING, 'Promote heading', 'format.headingUp'),
    row(HEADING, 'Demote heading', 'format.headingDown'),

    row(INSERT, 'Link', 'format.link'),
    row(INSERT, 'Wikilink', 'wikilink.insert'),
    row(INSERT, 'Embed', 'embed.insert'),
    row(INSERT, 'Image', 'image.insert'),
    row(INSERT, 'Tag', 'tag.insert'),
    ...PROPERTY_KINDS.map((kind) => kit(PROPERTY, PROPERTY_LABELS[kind], `${PROPERTY_ROW}${kind}`, kind === 'text' ? PROPERTY_KEY : null)),
    SEPARATOR(INSERT),
    row(INSERT, 'Table', 'table.insert'),
    row(INSERT, 'Code block', 'codeBlock.insert'),
    row(INSERT, 'Math block', 'mathBlock.insert'),
    row(INSERT, 'Footnote', 'footnote.insert'),
    row(INSERT, 'Divider', 'rule.insert'),
    ...CALLOUTS.map(([label, kind]) => (kind ? kit(CALLOUT, label, `${CALLOUT_ROW}${kind}`) : SEPARATOR(CALLOUT))),
    SEPARATOR(INSERT),
    row(INSERT, 'Date', 'date.insert'),
    row(INSERT, 'Date and time', 'timestamp.insert'),
    SEPARATOR(INSERT),
    row(INSERT, t('commonNewComment'), 'comment.add', 'Cmd+Alt+M'),
    row(INSERT, 'Previous comment', 'comment.previous'),
    row(INSERT, 'Next comment', 'comment.next'),

    kit(VIEW, 'Outline', 'outline'),
    row(VIEW, t('commonComments'), 'view.comments'),
    kit(VIEW, 'Full width', 'full-width'),
    SEPARATOR(VIEW),
    // The document area alone, light or dark: the person's choice, never written into the note.
    kit(DOCUMENT_THEME, 'Same as the app', `${DOCUMENT_THEME_ROW}app`),
    kit(DOCUMENT_THEME, 'Light', `${DOCUMENT_THEME_ROW}light`),
    kit(DOCUMENT_THEME, 'Dark', `${DOCUMENT_THEME_ROW}dark`),
    SEPARATOR(VIEW),
    row(VIEW, 'Fold heading', 'view.fold'),
    row(VIEW, 'Fold all headings', 'view.foldAll'),
    row(VIEW, 'Unfold all', 'view.unfoldAll'),
    row(VIEW, 'Fold more', 'view.foldMore'),
    row(VIEW, 'Fold less', 'view.foldLess'),

    kit(AI, 'Improve selection', 'ai-improve'),
    kit(AI, 'Shorten selection', 'ai-shorten'),
    kit(AI, 'Expand selection', 'ai-expand'),
    SEPARATOR(AI),
    kit(AI, 'Ask the agent…', 'ai-agent'),
    kit(AI, 'Make a design from this note…', 'ai-design'),
  ]
}

/** The tab the note opens on in Classic: its ribbon is the Markdown toolbar (`FormatRibbon`). */
export const FORMAT_TAB = 'Format'

/** Menus kept in a read-only document (File keeps its exports, Print… and Properties…). */
export const VIEW_MENUS = ['View']

/** Rows that only look (kept in a read-only note). */
const LOOKING = new Set(['kit:outline', 'kit:full-width', 'kit:document-theme-app', 'kit:document-theme-light', 'kit:document-theme-dark', 'view.comments', 'comment.add', 'comment.previous', 'comment.next', 'edit.find', 'kit:goto-line', 'edit.selectAll', 'edit.selectSection', 'view.fold', 'view.foldAll', 'view.unfoldAll', 'view.foldMore', 'view.foldLess'])

/** The rows that change the note: hidden in a read-only note (the frame keeps only View there). */
export function isEditRow(command: string) {
  return !LOOKING.has(command)
}
