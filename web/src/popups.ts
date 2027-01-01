/**
 * The note's pop-up menus as rows (Kit UI protocol section 9a): declared once in `main.tsx`, drawn
 * by kit-editor in the order the host and the person gave them. `popup:context` is the right-click
 * menu of the text, `popup:slash` the block commands `/` offers, `popup:picture`, `popup:table` and
 * `popup:property` the menus of those things. A row's label is its English phrase (`strings.ts`);
 * engine rows run as commands on the selection, `kit:` rows are the note's own controls.
 */
import type { KitUiControl, KitUiPopup, MenuRow } from '@kition/base/editor'
import { CALLOUT_KINDS, CALLOUT_ROW, PROPERTY_ROW } from './menus'
import { PROPERTY_KINDS } from './Properties'

const row = (path: string[], label: string, command: string, shortcut: string | null = null): MenuRow => ({ path, label, command, shortcut })
const SEPARATOR = (path: string[]): MenuRow => ({ path, label: '---', command: '---' })

const TOP: string[] = []
const FORMAT = ['Format']
const HIGHLIGHT = ['Format', 'Highlight']
const PARAGRAPH = ['Paragraph']
const INSERT = ['Insert']

/** The colours of a highlight (`format.highlightColor`), each a control of its own. */
const HIGHLIGHT_COLORS = [
  ['Red', 'red'],
  ['Orange', 'orange'],
  ['Yellow', 'yellow'],
  ['Green', 'green'],
  ['Blue', 'blue'],
  ['Purple', 'purple'],
] as const

/** Paste as plain text, a control the app registers (`useKitActions`): it reads the clipboard. */
export const PASTE_PLAIN = 'paste-plain'

/** The heading level each Paragraph row gives the caret's line (0: body text), for its check. */
export const HEADING_LEVELS: Readonly<Record<string, number>> = {
  'format.heading1': 1,
  'format.heading2': 2,
  'format.heading3': 3,
  'format.heading4': 4,
  'format.heading5': 5,
  'format.heading6': 6,
  'format.paragraph': 0,
}

/** The text's menu, after the clipboard rows it starts with (KitCommon CM-S4). */
const CONTEXT: readonly MenuRow[] = [
  row(TOP, 'Add link', 'wikilink.insert'),
  row(TOP, 'Add external link', 'format.link'),
  SEPARATOR(TOP),
  row(FORMAT, 'Bold', 'format.bold'),
  row(FORMAT, 'Italic', 'format.italic'),
  row(FORMAT, 'Strikethrough', 'format.strike'),
  row(HIGHLIGHT, 'Default', 'format.highlight'),
  ...HIGHLIGHT_COLORS.map(([label, color]) => row(HIGHLIGHT, label, `kit:highlight-${color}`)),
  SEPARATOR(FORMAT),
  row(FORMAT, 'Code', 'format.code'),
  row(FORMAT, 'Maths', 'format.math'),
  row(FORMAT, 'Comment', 'format.comment'),
  SEPARATOR(FORMAT),
  row(FORMAT, 'Clear formatting', 'format.clear'),
  row(PARAGRAPH, 'Bullet list', 'list.bullet'),
  row(PARAGRAPH, 'Numbered list', 'list.numbered'),
  row(PARAGRAPH, 'Task list', 'list.task'),
  SEPARATOR(PARAGRAPH),
  ...[1, 2, 3, 4, 5, 6].map((level) => row(PARAGRAPH, `Heading ${level}`, `format.heading${level}`)),
  row(PARAGRAPH, 'Body', 'format.paragraph'),
  SEPARATOR(PARAGRAPH),
  row(PARAGRAPH, 'Quote', 'format.quote'),
  row(INSERT, 'Footnote', 'footnote.insert'),
  row(INSERT, 'Table', 'table.insert'),
  row(INSERT, 'Callout', 'callout.insert'),
  row(INSERT, 'Horizontal rule', 'rule.insert'),
  SEPARATOR(INSERT),
  row(INSERT, 'Code block', 'codeBlock.insert'),
  row(INSERT, 'Maths block', 'mathBlock.insert'),
  SEPARATOR(TOP),
  row(TOP, 'New Comment', 'comment.add', 'Cmd+Alt+M'),
  SEPARATOR(TOP),
  row(TOP, 'Paste as plain text', `kit:${PASTE_PLAIN}`, 'Cmd+Shift+V'),
  row(TOP, 'Select all', 'edit.selectAll'),
]

/** What `/` offers: each row is found by its name and by `keywords`. */
const SLASH: readonly MenuRow[] = (
  [
    ['Heading 1', 'format.heading1', 'h1 heading title'],
    ['Heading 2', 'format.heading2', 'h2 heading'],
    ['Heading 3', 'format.heading3', 'h3 heading'],
    ['Bulleted list', 'list.bullet', 'bullet list ul'],
    ['Numbered list', 'list.numbered', 'numbered list ol'],
    ['Task list', 'list.task', 'task todo checkbox'],
    ['Quote', 'format.quote', 'quote blockquote'],
    ['Code block', 'codeBlock.insert', 'code block fence'],
    ['Table', 'table.insert', 'table grid'],
    ['Callout', 'callout.insert', 'callout note tip'],
    ['Math block', 'mathBlock.insert', 'math formula latex'],
    ['Divider', 'rule.insert', 'divider rule hr line'],
    ['Image', 'image.insert', 'image picture'],
    ['Link', 'format.link', 'link url'],
    ['Wikilink', 'wikilink.insert', 'wikilink note link'],
    ['Today’s date', 'date.insert', 'date today'],
    // A new property in the properties block, a text until another type is chosen beside its name.
    ['Property', `kit:${PROPERTY_ROW}text`, 'property front yaml'],
  ] as const
).map(([label, command, keywords]) => ({ ...row(TOP, label, command), keywords }))

/** A picture's menu, after Copy and Delete of the picture itself. */
const PICTURE: readonly MenuRow[] = [
  row(TOP, 'Change picture…', 'kit:picture-change'),
  row(TOP, 'Open picture', 'kit:picture-open'),
  row(TOP, 'Save picture as…', 'kit:picture-save'),
  SEPARATOR(TOP),
  row(TOP, 'Copy link', 'kit:picture-copy-link'),
]

/** A table cell's menu: its row's items (none for the header), then its column's. */
const TABLE: readonly MenuRow[] = [
  row(TOP, 'Insert row above', 'kit:table-insert-above'),
  row(TOP, 'Insert row below', 'kit:table-insert-below'),
  row(TOP, 'Move row up', 'kit:table-move-up'),
  row(TOP, 'Move row down', 'kit:table-move-down'),
  row(TOP, 'Delete row', 'kit:table-delete-row'),
  row(TOP, 'Insert column left', 'kit:table-insert-left'),
  row(TOP, 'Insert column right', 'kit:table-insert-right'),
  row(TOP, 'Move column left', 'kit:table-move-left'),
  row(TOP, 'Move column right', 'kit:table-move-right'),
  row(TOP, 'Align left', 'kit:table-align-left'),
  row(TOP, 'Align center', 'kit:table-align-center'),
  row(TOP, 'Align right', 'kit:table-align-right'),
  row(TOP, 'Delete column', 'kit:table-delete-column'),
]

export const POPUPS: readonly KitUiPopup[] = [
  { id: 'popup:context', label: 'contextMenu', rows: CONTEXT },
  { id: 'popup:slash', label: 'slashMenu', rows: SLASH },
  { id: 'popup:picture', label: 'pictureMenu', rows: PICTURE },
  { id: 'popup:table', label: 'tableMenu', rows: TABLE },
  { id: 'popup:property', label: 'propertyMenu', rows: [row(TOP, 'Remove', 'kit:property-remove')] },
]

/**
 * The controls that are a command with parameters of its own, or that end in one: hidden, disabled
 * and refused with it (UI-C10), also in the menu rows that draw them (`kit:callout-tip` is
 * `control:callout-tip`).
 */
export const CONTROLS: KitUiControl[] = [
  ...HIGHLIGHT_COLORS.map(([, color]) => ({ id: `control:highlight-${color}`, label: `highlight.${color}`, command: 'format.highlightColor', params: { color } })),
  ...CALLOUT_KINDS.map((kind) => ({ id: `control:${CALLOUT_ROW}${kind}`, label: 'callout', command: 'callout.insert', params: { kind } })),
  ...PROPERTY_KINDS.map((kind) => ({ id: `control:${PROPERTY_ROW}${kind}`, label: 'property', command: 'property.set' })),
]
