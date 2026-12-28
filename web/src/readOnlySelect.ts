import { useEffect, useMemo, useRef } from 'react'
import type { KitEngine, KitPointer, KitTool } from '@kition/base/editor'
import type { LinkRequest } from './links'
import type { NoteRun } from './useNote'

type Hit = { offset: number; link: LinkRequest | null; task: boolean }

/**
 * The canvas handles focus and pointer capture. Only a click follows a link, so its label can also be selected.
 * A click's caret is placed once the worker has found where the click landed; a key pressed before then (Mod+A
 * right after the click) acts on the selection first, so the click's late caret is dropped instead of undoing it.
 */
export function useReadOnlySelect(doc: KitEngine | null, run: NoteRun, follow: (link: LinkRequest) => Promise<void>) {
  const gestures = useRef(0)
  useEffect(() => {
    if (!doc) return
    // A modifier alone (Shift held for a Shift+click, or during a drag) moves nothing.
    const supersede = (event: KeyboardEvent) => {
      if (!['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) gestures.current++
    }
    document.addEventListener('keydown', supersede, true)
    return () => document.removeEventListener('keydown', supersede, true)
  }, [doc])
  return useMemo<KitTool | undefined>(() => {
    if (!doc) return undefined
    const hit = async ({ x, y }: KitPointer) => JSON.parse(await doc.invoke<string>('readerHit', x, y)) as Hit
    return {
      id: 'read',
      cursor: 'text',
      begin(start) {
        const id = ++gestures.current
        const origin = hit(start).catch(() => null)
        const selectRange = (anchor: number, focus = anchor) => {
          window.getSelection()?.removeAllRanges()
          return run('select.set', { anchor, focus })
        }
        let dragged = false
        let busy = false
        let latest: KitPointer | null = null

        // Coalesce moves while the worker places the range, keeping the release point.
        const select = async () => {
          if (busy) return
          busy = true
          try {
            const from = await origin
            while (from && latest && id === gestures.current) {
              const point = latest
              latest = null
              const to = await hit(point)
              if (id === gestures.current) await selectRange(from.offset, to.offset)
            }
          } finally {
            busy = false
          }
        }
        const move = (point: KitPointer) => {
          dragged ||= Math.hypot(point.clientX - start.clientX, point.clientY - start.clientY) >= 3
          if (!dragged) return
          latest = point
          void select().catch(() => undefined)
        }
        return {
          move,
          end(point) {
            move(point)
            if (dragged) return
            void origin.then(async target => {
              if (!target || gestures.current !== id || target.task) return
              if (target.link && !start.shift) await follow(target.link)
              else await selectRange(target.offset)
            }).catch(() => undefined)
          },
          cancel() { gestures.current++ },
        }
      },
    }
  }, [doc, follow, run])
}
