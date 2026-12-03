import { useMemo } from 'react'
import type { KitEngine, KitPointer, KitTool } from '@kition/sdk/editor'
import type { LinkRequest } from './links'
import type { NoteRun } from './useNote'

type Hit = { offset: number; link: LinkRequest | null; task: boolean }

/** The canvas handles focus and pointer capture. Only a click follows a link, so its label can also be selected. */
export function useReadOnlySelect(doc: KitEngine | null, run: NoteRun, follow: (link: LinkRequest) => Promise<void>) {
  return useMemo<KitTool | undefined>(() => {
    if (!doc) return undefined
    let gesture = 0
    const hit = async ({ x, y }: KitPointer) => JSON.parse(await doc.invoke<string>('readerHit', x, y)) as Hit
    return {
      id: 'read',
      cursor: 'text',
      begin(start) {
        const id = ++gesture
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
            while (from && latest && id === gesture) {
              const point = latest
              latest = null
              const to = await hit(point)
              if (id === gesture) await selectRange(from.offset, to.offset)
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
              if (!target || gesture !== id || target.task) return
              if (target.link && !start.shift) await follow(target.link)
              else await selectRange(target.offset)
            }).catch(() => undefined)
          },
          cancel() { gesture++ },
        }
      },
    }
  }, [doc, follow, run])
}
