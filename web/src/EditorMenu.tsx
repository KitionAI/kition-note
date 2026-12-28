/**
 * The editor's context menu: first the shared Cut, Copy and Paste (KitCommon CM-S4,
 * `clipboardItems`, over the note's own clipboard); then Add link and Add external link; Format,
 * Paragraph (the caret line's kind checked), and Insert submenus of the engine's commands; New
 * Comment; Paste as plain text and Select all. A read-only note keeps Copy, New Comment (for a
 * person who may comment) and Select all. Clipboard reads and writes go through the browser's
 * clipboard (a host that withholds it leaves the keyboard's Cmd+C, Cmd+X, and Cmd+V).
 */
import { useEffect, useState } from 'react'
import { ContextMenu, MenuItem, MenuSeparator, SubMenu, clipboardItems, createKitStrings, toast, type ContextMenuPoint } from '@kition/base/editor'
import type { Phrases } from '@kition/base/editor'
import type { Insert } from './paste'
import { pastedMarkdown, type PastedNote } from './pasteHtml'
import { message, type NoteRun } from './useNote'

type Strings = ReturnType<typeof createKitStrings>
type Row = [string, string, string | null] | null

const FORMAT: Row[] = [
  ['Bold', 'format.bold', 'Mod+B'],
  ['Italic', 'format.italic', 'Mod+I'],
  ['Strikethrough', 'format.strike', null],
  ['Highlight', 'format.highlight', null],
  null,
  ['Code', 'format.code', null],
  ['Maths', 'format.math', null],
  ['Comment', 'format.comment', 'Mod+/'],
  null,
  ['Clear formatting', 'format.clear', null],
]
const HIGHLIGHT_COLORS: Array<[string, string]> = [
  ['Red', 'red'],
  ['Orange', 'orange'],
  ['Yellow', 'yellow'],
  ['Green', 'green'],
  ['Blue', 'blue'],
  ['Purple', 'purple'],
]
const LISTS: Row[] = [
  ['Bullet list', 'list.bullet', null],
  ['Numbered list', 'list.numbered', null],
  ['Task list', 'list.task', null],
]
const HEADINGS: Array<[string, string, number]> = [
  ['Heading 1', 'format.heading1', 1],
  ['Heading 2', 'format.heading2', 2],
  ['Heading 3', 'format.heading3', 3],
  ['Heading 4', 'format.heading4', 4],
  ['Heading 5', 'format.heading5', 5],
  ['Heading 6', 'format.heading6', 6],
  ['Body', 'format.paragraph', 0],
]
const INSERT: Row[] = [
  ['Footnote', 'footnote.insert', null],
  ['Table', 'table.insert', null],
  ['Callout', 'callout.insert', null],
  ['Horizontal rule', 'rule.insert', null],
  null,
  ['Code block', 'codeBlock.insert', null],
  ['Maths block', 'mathBlock.insert', null],
]

const MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform)

/** A shortcut as the platform writes it: `⌘B` on a Mac, `Ctrl+B` elsewhere. */
export function shortcutLabel(shortcut: string | null) {
  if (!shortcut) return null
  if (!MAC) return shortcut.replace(/\b(Mod|Cmd)\b/g, 'Ctrl')
  const glyphs: Record<string, string> = { Mod: '⌘', Cmd: '⌘', Ctrl: '⌃', Alt: '⌥', Shift: '⇧' }
  return shortcut
    .split('+')
    .map((part) => glyphs[part] ?? part)
    .join('')
}

/** Copies `text` with the clipboard API, or the page's copy command where that is withheld. */
export async function writeClipboard(text: string) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    const field = document.createElement('textarea')
    field.value = text
    field.style.position = 'fixed'
    field.style.opacity = '0'
    document.body.append(field)
    field.select()
    document.execCommand('copy')
    field.remove()
  }
}

export function EditorMenu({
  at,
  onClose,
  run,
  atPlace,
  pasteMarkdown,
  selectedText,
  readOnly,
  onComment,
  phrase,
  t,
}: {
  at: (ContextMenuPoint & { readerText?: string }) | null
  onClose: () => void
  run: NoteRun
  /** Runs `work` with the selection's place held: what it inserts goes there (`atHeldPlace`). */
  atPlace: (work: (insert: Insert) => Promise<void>) => Promise<void>
  /** Puts pasted Markdown in, its pictures kept first. */
  pasteMarkdown: (pasted: PastedNote, insert: Insert) => Promise<void>
  selectedText: () => Promise<string>
  readOnly: boolean
  /** New Comment on the selection (the person allowed to comment): the comments panel's new thread, or a new thread in a host that keeps them. */
  onComment?: () => void
  phrase: Phrases
  t: Strings
}) {
  // The caret line's heading level (0: body text), for Paragraph's check.
  const [level, setLevel] = useState<number | null>(null)
  useEffect(() => {
    if (!at || readOnly) return
    setLevel(null)
    void run<{ before?: string }>('select.get', {})
      .then((answer) => {
        const hashes = /^(#{1,6}) /.exec(answer.before ?? '')
        const marked = /^(?:\s*(?:[-*+]|\d+[.)])\s|>)/.test(answer.before ?? '')
        setLevel(hashes ? hashes[1].length : marked ? -1 : 0)
      })
      .catch(() => setLevel(null))
  }, [at, readOnly, run])
  const command = (id: string) => () => {
    if (readOnly && id === 'edit.selectAll') window.getSelection()?.removeAllRanges()
    void run(id, {}).catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
  }
  const colored = (color: string) => () => {
    void run('format.highlightColor', { color }).catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
  }
  const rows = (list: Row[]) =>
    list.map((row, index) => (row ? <MenuItem key={row[1]} label={phrase(row[0])} shortcut={shortcutLabel(row[2])} onSelect={command(row[1])} testId={`note-menu-${row[1]}`} /> : <MenuSeparator key={`separator-${index}`} />))
  const copy = async () => writeClipboard(at?.readerText ?? await selectedText())
  const cut = async () => {
    const text = await selectedText()
    if (!text) return
    await writeClipboard(text)
    await run('edit.cut', {})
  }
  // Paste takes a web page's HTML as Markdown (as a paste does); Paste as plain text its text.
  // The clipboard is asked at the press itself (WebKit answers nothing later), and the place is the
  // selection's of that moment: the browser may ask the person before it answers.
  const paste = async (plain: boolean) => {
    const read = plain || !navigator.clipboard.read ? null : navigator.clipboard.read().catch(() => [])
    const only = read ? null : navigator.clipboard.readText()
    try {
      await atPlace(async (insert) => {
        for (const item of (await read) ?? []) {
          if (!item.types.includes('text/html')) continue
          const html = await (await item.getType('text/html')).text()
          const data = new DataTransfer()
          data.setData('text/html', html)
          const pasted = pastedMarkdown(data)
          if (pasted) return pasteMarkdown(pasted, insert)
        }
        const text = await (only ?? navigator.clipboard.readText())
        if (text) await insert(text, { paste: true })
      })
    } catch (error) {
      toast('error', t('commandFailed'), message(error))
    }
  }
  return (
    <ContextMenu at={at} onClose={onClose} label={phrase('Edit')} testId="note-context-menu">
      {clipboardItems({
        cut: readOnly ? false : { onSelect: () => void cut(), shortcut: 'Cmd+X' },
        copy: readOnly && !at?.readerText ? false : { onSelect: () => void copy(), shortcut: 'Cmd+C' },
        paste: readOnly ? false : { onSelect: () => void paste(false), shortcut: 'Cmd+V' },
        delete: false,
      })}
      {readOnly ? null : (
        <>
          <MenuItem label={phrase('Add link')} onSelect={command('wikilink.insert')} testId="note-menu-wikilink.insert" />
          <MenuItem label={phrase('Add external link')} shortcut={shortcutLabel('Mod+K')} onSelect={command('format.link')} testId="note-menu-format.link" />
          <MenuSeparator />
          <SubMenu label="Format" path="context/format" testId="note-menu-format">
            {rows(FORMAT.slice(0, 3))}
            {/* Highlight: the plain one, then its six colours. */}
            <SubMenu label={phrase('Highlight')} path="context/format/highlight" testId="note-menu-highlight">
              <MenuItem label={phrase('Default')} onSelect={command('format.highlight')} testId="note-menu-format.highlight" />
              {HIGHLIGHT_COLORS.map(([label, color]) => (
                <MenuItem key={color} label={phrase(label)} onSelect={colored(color)} testId={`note-menu-highlight-${color}`} />
              ))}
            </SubMenu>
            {rows(FORMAT.slice(4))}
          </SubMenu>
          <SubMenu label="Paragraph" path="context/paragraph" testId="note-menu-paragraph">
            {rows(LISTS)}
            <MenuSeparator />
            {HEADINGS.map(([label, id, heading]) => (
              <MenuItem key={id} label={phrase(label)} checked={level === null ? undefined : level === heading} onSelect={command(id)} testId={`note-menu-${id}`} />
            ))}
            <MenuSeparator />
            <MenuItem label={phrase('Quote')} onSelect={command('format.quote')} testId="note-menu-format.quote" />
          </SubMenu>
          <SubMenu label="Insert" path="context/insert" testId="note-menu-insert">
            {rows(INSERT)}
          </SubMenu>
          <MenuSeparator />
        </>
      )}
      {onComment ? (
        <>
          <MenuItem label={t('commonNewComment')} shortcut={shortcutLabel('Mod+Alt+M')} onSelect={onComment} testId="note-menu-comment-add" />
          <MenuSeparator />
        </>
      ) : null}
      {readOnly ? null : <MenuItem label={phrase('Paste as plain text')} shortcut={shortcutLabel('Mod+Shift+V')} onSelect={() => void paste(true)} testId="note-menu-paste-plain" />}
      <MenuItem label={phrase('Select all')} shortcut={shortcutLabel('Mod+A')} onSelect={command('edit.selectAll')} testId="note-menu-select-all" />
    </ContextMenu>
  )
}
