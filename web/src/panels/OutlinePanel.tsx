/**
 * The note's outline (Kition's `DocumentOutlinePanel`): the engine's `outline.read`, one row
 * per heading, indented by level, in Tessera's Panel and ListBox; a row (a click, or the arrow
 * keys moving to it) puts the caret at its heading's end and shows it. Its right edge, dragged (or
 * Left and Right with the keyboard, Shift for bigger steps), makes it wider or narrower; the width is
 * the person's, kept for the next note.
 */
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { Panel } from '@kition/base/editor'
import { ListBox, type ListRow } from '@kition/tessera/ui'
import type { NoteRun, Session } from '../useNote'
import { OUTLINE_WIDTH, outlineWidthOf, useOutlineWidth } from '../viewSettings'

type Heading = { path: string[]; level: number; line: number; words: number }

/** The panel's right edge: what it does, and the panel's width while it is dragged. */
function useEdge() {
  const [kept, keep] = useOutlineWidth()
  const [dragged, setDragged] = useState<number | null>(null)
  const drag = useRef<{ pointer: number; from: number; width: number } | null>(null)
  const width = dragged ?? kept
  const at = (event: PointerEvent, from: { from: number; width: number }) => outlineWidthOf(from.width + event.clientX - from.from) ?? kept
  const end = () => {
    drag.current = null
    setDragged(null)
  }
  return {
    width,
    edge: {
      onPointerDown: (event: PointerEvent<HTMLDivElement>) => {
        if (event.button !== 0) return
        // The press starts no text selection and takes no focus from the note.
        event.preventDefault()
        event.currentTarget.setPointerCapture(event.pointerId)
        drag.current = { pointer: event.pointerId, from: event.clientX, width }
      },
      onPointerMove: (event: PointerEvent<HTMLDivElement>) => {
        const current = drag.current
        if (current?.pointer !== event.pointerId) return
        // A move with no button held: the press ended where the edge did not hear it.
        if ((event.buttons & 1) === 0) end()
        else setDragged(at(event, current))
      },
      onPointerUp: (event: PointerEvent<HTMLDivElement>) => {
        const current = drag.current
        if (current?.pointer !== event.pointerId) return
        keep(at(event, current))
        end()
      },
      onPointerCancel: end,
      onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => {
        if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
        event.preventDefault()
        event.stopPropagation()
        const step = event.shiftKey ? 64 : 16
        keep(outlineWidthOf(width + (event.key === 'ArrowRight' ? step : -step)) ?? kept)
      },
    },
  }
}

export function OutlinePanel({ session, run, onShown, title, empty, resize }: { session: Session; run: NoteRun; onShown: () => void; title: string; empty: string; resize: string }) {
  const { width, edge } = useEdge()
  const [headings, setHeadings] = useState<Heading[]>([])
  const doc = session.doc
  const revision = session.change.revision
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    void doc
      .execute('outline.read', { limit: 1000 })
      .then((answer) => {
        if (current) setHeadings((JSON.parse(answer) as { headings: Heading[] }).headings)
      })
      .catch(() => {
        if (current) setHeadings([])
      })
    return () => {
      current = false
    }
  }, [doc, revision])

  const reveal = async (heading: Heading) => {
    // A column past the line's end puts the caret at its end.
    await run('select.set', { line: Math.max(1, heading.line), column: Number.MAX_SAFE_INTEGER })
    onShown()
  }

  /** Shows the heading of the row `key`. */
  const show = (key: string | null) => {
    const heading = headings.find((one, index) => `${one.line}:${index}` === key)
    if (heading) void reveal(heading)
  }

  const top = headings.reduce((least, heading) => Math.min(least, heading.level), 6)
  const rows: ListRow[] = headings.map((heading, index) => ({
    key: `${heading.line}:${index}`,
    label: heading.path.at(-1) || '—',
    title: heading.path.join(' › '),
    style: { paddingLeft: 8 + (heading.level - top) * 14 },
    data: { level: heading.level },
    testId: 'note-outline-row',
  }))
  return (
    <Panel
      side="left"
      width={width}
      title={title}
      testId="note-outline"
      className="note-outline-panel"
      after={
        <div
          className="note-outline-edge"
          role="separator"
          aria-orientation="vertical"
          aria-label={resize}
          aria-valuenow={width}
          aria-valuemin={OUTLINE_WIDTH.min}
          aria-valuemax={OUTLINE_WIDTH.max}
          tabIndex={0}
          data-testid="note-outline-edge"
          {...edge}
        />
      }
    >
      <ListBox
        label={title}
        rows={rows}
        // Nothing stays selected: a row shows its heading, as the outline's buttons did.
        selected={[]}
        onSelect={(_keys, { key }) => show(key)}
        // Enter, as on the outline's buttons before.
        onActivate={show}
        empty={empty}
        className="note-kit-outline"
      />
    </Panel>
  )
}
