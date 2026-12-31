/**
 * The slash menu: `/` at a line's start or after a space opens the note's block commands at the
 * caret, filtered by what is typed after it. Arrow keys move, Enter or Tab runs, Escape closes
 * (the keys are the menu's while it is open). Choosing deletes the `/query` and runs the engine
 * command on the line, or asks for a new property at the note's top (`onProperty`). The caret keeps the keyboard and the typed query goes on into the note:
 * Tessera's SuggestionList, which never takes the focus and hears the keys on the window before
 * the editor does.
 */
import { useCallback, useRef, useState, type RefObject } from 'react'
import { createKitStrings, toast, type KitCanvasView } from '@kition/base/editor'
import { SuggestionList, type ListRow } from '@kition/tessera/ui'
import { message, type NoteRun } from './useNote'

type Strings = ReturnType<typeof createKitStrings>

/** The item that asks for a new property in the properties block, which is no command of the engine. */
const PROPERTY = 'kit:property'

const ITEMS: Array<{ key: string; command: string; words: string }> = [
  { key: 'slash.heading1', command: 'format.heading1', words: 'h1 heading title' },
  { key: 'slash.heading2', command: 'format.heading2', words: 'h2 heading' },
  { key: 'slash.heading3', command: 'format.heading3', words: 'h3 heading' },
  { key: 'slash.bullet', command: 'list.bullet', words: 'bullet list ul' },
  { key: 'slash.numbered', command: 'list.numbered', words: 'numbered list ol' },
  { key: 'slash.task', command: 'list.task', words: 'task todo checkbox' },
  { key: 'slash.quote', command: 'format.quote', words: 'quote blockquote' },
  { key: 'slash.code', command: 'codeBlock.insert', words: 'code block fence' },
  { key: 'slash.table', command: 'table.insert', words: 'table grid' },
  { key: 'slash.callout', command: 'callout.insert', words: 'callout note tip' },
  { key: 'slash.math', command: 'mathBlock.insert', words: 'math formula latex' },
  { key: 'slash.divider', command: 'rule.insert', words: 'divider rule hr line' },
  { key: 'slash.image', command: 'image.insert', words: 'image picture' },
  { key: 'slash.link', command: 'format.link', words: 'link url' },
  { key: 'slash.wikilink', command: 'wikilink.insert', words: 'wikilink note link' },
  { key: 'slash.date', command: 'date.insert', words: 'date today' },
  { key: 'slash.property', command: PROPERTY, words: 'property front yaml' },
]

/** What the engine's `select.get` answers that the menu reads. */
export type Caret = { focus: number; before: string }

const SLASH = /(?:^|\s)\/([\p{L}\p{N}]*)$/u

export function SlashMenu({ caret, place, run, onProperty, t, readOnly }: { caret: Caret | null; place: CaretPlace | null; run: NoteRun; onProperty: () => Promise<void>; t: Strings; readOnly: boolean }) {
  const [dismissed, setDismissed] = useState<number | null>(null)
  const query = caret && !readOnly ? SLASH.exec(caret.before)?.[1] : undefined
  const open = query !== undefined && caret !== null && dismissed !== caret.focus
  const wanted = (query ?? '').toLowerCase()
  const items = ITEMS.filter((item) => !wanted || t(item.key).toLowerCase().includes(wanted) || item.words.includes(wanted))
  const latest = useRef(caret)
  latest.current = caret
  const mark = useRef<HTMLDivElement>(null)

  const choose = useCallback(
    async (command: string) => {
      try {
        // The caret now, not as last drawn: a key typed just before Enter may not have redrawn yet.
        const at = await run<Caret>('select.get', {})
        const typed = SLASH.exec(at.before)?.[1]
        if (typed === undefined) return
        await run('text.delete', { start: at.focus - [...typed].length - 1, end: at.focus })
        if (command === PROPERTY) await onProperty()
        else await run(command, {})
      } catch (error) {
        toast('error', t('commandFailed'), message(error))
      }
    },
    [onProperty, run, t],
  )

  if (!open || !items.length || !place) return null
  const rows: ListRow[] = items.map((item) => ({ key: item.command, label: t(item.key), testId: 'note-slash-item', data: { command: item.command } }))
  return (
    <>
      <CaretMark place={place} mark={mark} />
      <SuggestionList
        label={t('slash.label')}
        rows={rows}
        anchor={mark}
        follow
        side="below"
        align="start"
        maxHeight={SUGGESTIONS_MAX_HEIGHT}
        keysFrom="window"
        wrap
        tabActivates
        resetKey={query}
        onActivate={(command) => void choose(command)}
        // Escape closes it until the caret moves; a press elsewhere leaves it to the caret (a click
        // in the note moves the caret, which closes it when the `/query` is no longer before it).
        onClose={(why) => {
          if (why === 'escape') setDismissed(latest.current?.focus ?? null)
        }}
        id="note-slash-list"
        testId="note-slash"
      />
    </>
  )
}

/** The caret's box over the canvas, in CSS pixels from the canvas's top-left. */
export type CaretPlace = { left: number; top: number; height: number }

/** Where the caret is on the canvas, in CSS pixels. */
export function caretPlace(caret: { x: number; y: number; height: number } | null, view: KitCanvasView | null): CaretPlace | null {
  return caret && view ? { left: (caret.x - view.x) * view.zoom, top: (caret.y - view.y) * view.zoom, height: caret.height * view.zoom } : null
}

/** The slash and tag lists' greatest height (app.css), less where the window has less room. */
export const SUGGESTIONS_MAX_HEIGHT = 'var(--note-suggestions-max-height)'

/**
 * The caret's box on the canvas as an element: the slash and tag lists' anchor. A list follows it
 * every frame (`follow`), so it stays at the caret as the caret, the canvas or the page moves.
 */
export function CaretMark({ place, mark }: { place: CaretPlace; mark: RefObject<HTMLDivElement | null> }) {
  return <div ref={mark} className="note-caret-mark" aria-hidden="true" style={{ left: place.left, top: place.top, height: place.height }} />
}
