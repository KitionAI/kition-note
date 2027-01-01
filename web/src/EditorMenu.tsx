/**
 * The editor's context menu (`popup:context`, its rows in `popups.ts`): first the shared Cut, Copy
 * and Paste (KitCommon CM-S4, `clipboardItems`, over the note's own clipboard); then Add link and
 * Add external link; Format, Paragraph (the caret line's kind checked), and Insert submenus of the
 * engine's commands; New Comment; Paste as plain text and Select all, or what the host's list and
 * the person's say. A read-only note keeps Copy, New Comment (for a person who may comment) and
 * Select all.
 */
import { useEffect, useState } from 'react'
import { KitPopup, clipboardItems, type ContextMenuPoint } from '@kition/base/editor'
import type { NoteClipboard } from './clipboard'
import { isEditRow } from './menus'
import { HEADING_LEVELS } from './popups'
import type { NoteRun } from './useNote'

export function EditorMenu({
  at,
  onClose,
  run,
  clipboard,
  readOnly,
  comments,
}: {
  at: (ContextMenuPoint & { readerText?: string }) | null
  onClose: () => void
  run: NoteRun
  clipboard: NoteClipboard
  readOnly: boolean
  /** The person may start a comment: in the note's own threads, or in a host's that keeps them. */
  comments: boolean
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
  return (
    <KitPopup
      id="popup:context"
      at={at}
      onClose={onClose}
      testId="note-context-menu"
      top={clipboardItems({
        cut: readOnly ? false : { onSelect: () => void clipboard.cut(), shortcut: 'Cmd+X' },
        copy: readOnly && !at?.readerText ? false : { onSelect: () => void clipboard.copy(at?.readerText), shortcut: 'Cmd+C' },
        paste: readOnly ? false : { onSelect: () => void clipboard.paste(false), shortcut: 'Cmd+V' },
        delete: false,
      })}
      // The frame leaves a reader's edits out; a note that is not valid UTF-8 is read-only here alone.
      hidden={(row) => (readOnly && isEditRow(row.command)) || (row.command === 'comment.add' && !comments)}
      checked={(command) => (level === null || !(command in HEADING_LEVELS) ? undefined : level === HEADING_LEVELS[command])}
    />
  )
}
