/**
 * The slash menu (`popup:slash`, its rows in `popups.ts`): `/` at a line's start or after a space
 * offers the note's block commands at the caret, filtered by what is typed after it, or what the
 * host's list and the person's say. Arrow keys move, Enter or Tab runs, Escape closes (the keys are
 * the menu's while it is open). Choosing takes the `/query` out and runs the row on the line, one
 * undo step for both; a row that is refused, fails or is cancelled puts the text back (UI-C16). The
 * caret keeps the keyboard and the typed query goes on into the note: Tessera's SuggestionList,
 * which never takes the focus and hears the keys on the window before the editor does.
 */
import { useCallback, useRef, useState, type RefObject } from 'react'
import { createKitStrings, toast, usePopupRows, type KitCanvasView, type PopupRow } from '@kition/base/editor'
import { SuggestionList, type ListRow } from '@kition/tessera/ui'
import { message, type TypedText } from './useNote'

type Strings = ReturnType<typeof createKitStrings>

/** What the engine's `select.get` answers that the menu reads. */
export type Caret = { focus: number; before: string }

const SLASH = /(?:^|\s)\/([\p{L}\p{N}]*)$/u

/** The rows `query` finds, by their names in the person's language and their other words; all of them without one. */
export function slashMatches<Row extends Pick<PopupRow, 'label' | 'keywords'>>(rows: readonly Row[], query: string) {
  const wanted = query.toLowerCase()
  return rows.filter((row) => !wanted || row.label.toLowerCase().includes(wanted) || row.keywords?.includes(wanted))
}

/**
 * Takes the `/query` before the caret out and runs `row` in its place. The engine finds the text as
 * it is when it gets there, so a key typed just before Enter is part of it and one typed after comes
 * after it, and makes the two one undo step. A row that answers `null` did nothing, and one that
 * throws failed: that step is taken back, which puts the text and the caret back (UI-C16).
 */
export async function runSlashRow(row: Pick<PopupRow, 'run' | 'disabled'>, { takeTyped, putTypedBack }: TypedText) {
  if (row.disabled) return 'refused'
  const step = await takeTyped('/')
  if (!step) return 'gone'
  let done = false
  try {
    done = (await row.run()) !== null
  } finally {
    if (!done) await putTypedBack(step)
  }
  return done ? 'done' : 'refused'
}

export function SlashMenu({ caret, place, typed, onKitCommand, t, readOnly }: { caret: Caret | null; place: CaretPlace | null; typed: TypedText & { caretNow: () => Promise<number> }; onKitCommand: (command: string) => unknown; t: Strings; readOnly: boolean }) {
  const [dismissed, setDismissed] = useState<number | null>(null)
  const [running, setRunning] = useState(false)
  const offered = usePopupRows('popup:slash', { onKitCommand })
  const query = caret && !readOnly ? SLASH.exec(caret.before)?.[1] : undefined
  const open = !running && query !== undefined && caret !== null && dismissed !== caret.focus
  const items = open ? slashMatches(offered, query) : []
  const latest = useRef(caret)
  latest.current = caret
  const mark = useRef<HTMLDivElement>(null)

  const choose = useCallback(
    async (row: PopupRow) => {
      // Put back, the text does not open the menu again until the caret moves: from where it is in
      // the note, as the last keys before Enter may not have been drawn when the row was chosen.
      const shut = async () => setDismissed(await typed.caretNow().catch(() => latest.current?.focus ?? null))
      setRunning(true)
      try {
        if ((await runSlashRow(row, typed)) === 'refused') await shut()
      } catch (error) {
        await shut()
        toast('error', t('commandFailed'), message(error))
      } finally {
        setRunning(false)
      }
    },
    [t, typed],
  )

  if (!open || !items.length || !place) return null
  const rows: ListRow[] = items.map((item) => ({ key: item.id, label: item.label, disabled: item.disabled, testId: 'note-slash-item', uiId: item.id, data: { command: item.id.replace(/^command:/, '') } }))
  return (
    <>
      <CaretMark place={place} mark={mark} />
      <SuggestionList
        label={t('slashMenu')}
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
        onActivate={(key) => {
          const row = items.find((item) => item.id === key)
          if (row) void choose(row)
        }}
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
