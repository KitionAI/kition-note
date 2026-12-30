/**
 * How this person looks at notes (the View menu's own settings), kept in the browser's storage for
 * every note this editor opens: never in a note, and nobody else's.
 */
import { useCallback, useState } from 'react'
import { readKitStore, useKitStore, writeKitStore } from '@kition/base/editor'

const KIT = 'kit.note'

/** The narrowest editor a note opens in with its outline: narrower, the note keeps the room. */
export const OUTLINE_MIN_EDITOR = 720

const onOrOff = (raw: unknown) => (typeof raw === 'boolean' ? raw : undefined)

/**
 * Whether a note opens with its outline: as View > Outline was left last, off at first. An editor
 * too narrow for both opens without it and keeps the choice (a width of 0 is one not laid out yet).
 */
export function outlineAtOpen(kept: boolean | undefined, editorWidth: number) {
  return kept === true && (editorWidth <= 0 || editorWidth >= OUTLINE_MIN_EDITOR)
}

/**
 * View > Outline: as it was left last when a note opens, and what the person sets it to is kept for
 * the next one. Notes already open stay as they are.
 */
export function useOutline() {
  const [open, setOpen] = useState(() => outlineAtOpen(readKitStore(KIT, 'outline', onOrOff), window.innerWidth))
  const set = useCallback((next: boolean) => {
    setOpen(next)
    writeKitStore(KIT, 'outline', next)
  }, [])
  return [open, set] as const
}

/** The outline's width in CSS pixels, and what dragging its edge can make it. */
export const OUTLINE_WIDTH = { initial: 280, min: 180, max: 640 }

/** A width the outline can have, from a drag or the storage; undefined for what is no width. */
export function outlineWidthOf(raw: unknown) {
  return typeof raw === 'number' && Number.isFinite(raw) ? Math.round(Math.min(OUTLINE_WIDTH.max, Math.max(OUTLINE_WIDTH.min, raw))) : undefined
}

/** The outline's width, as the person dragged it last. */
export const useOutlineWidth = () => useKitStore<number>(KIT, 'outlineWidth', { initial: OUTLINE_WIDTH.initial, validate: outlineWidthOf })

/**
 * View > Full width: the text column fills the editor between its side margins instead of keeping a
 * readable line length. The export and the print keep their pages.
 */
export const useFullWidth = () => useKitStore<boolean>(KIT, 'fullWidth', { initial: false, validate: onOrOff })

/**
 * The first of a note's `length` characters drawn at document height `y` or below it, `top` giving
 * the height a character is drawn at (text further on is never drawn higher, but for the cells of a
 * table's row, which are near enough). What is at the top of the view keeps its place by it when
 * the column's width changes.
 */
export async function characterAt(y: number, length: number, top: (at: number) => Promise<number>) {
  let from = 0
  let to = Math.max(0, length)
  while (from < to) {
    const middle = Math.floor((from + to) / 2)
    if ((await top(middle)) < y) from = middle + 1
    else to = middle
  }
  return from
}

/**
 * Runs one task at a time. One asked for while another runs waits for it, and of those waiting only
 * the last runs: laying the column out asks the engine several things, and a layout for a width the
 * editor no longer has must not end after the newer one.
 */
export class LastWaits {
  private running = false
  private waiting: ((waited: boolean) => Promise<void>) | null = null

  /** Runs `task`, now or once the one running ends (`waited`), whether that one worked or not. */
  run(task: (waited: boolean) => Promise<void>) {
    if (this.running) this.waiting = task
    else void this.start(task)
  }

  private async start(first: (waited: boolean) => Promise<void>) {
    this.running = true
    await first(false).catch(() => undefined)
    while (this.waiting) {
      const next = this.waiting
      this.waiting = null
      await next(true).catch(() => undefined)
    }
    this.running = false
  }
}
