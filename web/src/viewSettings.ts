/**
 * How this person looks at notes (the View menu's own settings), kept in the browser's storage for
 * every note this editor opens: never in a note, and nobody else's.
 */
import { useCallback, useState } from 'react'
import { readKitStore, writeKitStore } from '@kition/sdk/editor'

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
