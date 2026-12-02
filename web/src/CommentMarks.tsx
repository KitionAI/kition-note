/**
 * Where comment threads are on the note (KitCommon CM-C8): Tessera's `CommentMarker` (`range`, a
 * flag at the start of the text) at each open thread's text. The editor frame lists the note's
 * threads (`comment.list`, `useFrameComments`) and the engine tints their text itself; a host that
 * keeps threads itself (`comment-anchors`, `HostComments`) has its threads tinted here, and a press
 * on one of its markers opens it in the host (`comments/activated`). The engine places each
 * thread's text (`presenceLocate`, document pixels), after every change and every answer of the text
 * tool. Resolved threads have no marker.
 *
 * Also the comments panel's part of co-editing: the other people's selections in comment texts
 * (`CollaborationOverlay` over the frame's panel), and a notice when the thread being answered is
 * deleted by someone else.
 */
import { useEffect, useMemo, useState } from 'react'
import { createPortal } from 'react-dom'
import { CollaborationOverlay, CommentMarker, useFrameComments, type HostConnection, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import { locateComment } from './commentPresence'
import { NOTE_BODY, NOTE_ROOT_ID } from './commentAnchors'
import type { ThreadMark } from './HostComments'
import type { Strings } from './App'

type Rect = { x: number; y: number; width: number; height: number }

const isRect = (value: unknown): value is Rect => {
  if (typeof value !== 'object' || value === null) return false
  const rect = value as Record<string, unknown>
  return [rect.x, rect.y, rect.width, rect.height].every((n) => typeof n === 'number' && Number.isFinite(n))
}

/**
 * The note's own open threads placed on its text: their rectangles in document pixels, in the
 * frame's list order.
 */
function useThreadPlaces(doc: KitEngine | null, revision: number, moved: unknown): ThreadMark[] {
  const comments = useFrameComments()
  const open = useMemo(() => (comments?.threads ?? []).filter((thread) => !thread.resolved && thread.anchor.range && thread.anchor.range.end > thread.anchor.range.start), [comments?.threads])
  const [marks, setMarks] = useState<ThreadMark[]>([])
  useEffect(() => {
    if (!doc || !open.length) {
      setMarks([])
      return undefined
    }
    let stale = false
    const at = (offset: number) => ({ object: NOTE_ROOT_ID, field: NOTE_BODY, offset })
    void doc
      .invoke<string>('presenceLocate', JSON.stringify(open.map((thread) => ({ caret: at(thread.anchor.range!.end), anchor: at(thread.anchor.range!.start) }))))
      .then((answer) => {
        if (stale) return
        const placed = JSON.parse(answer) as unknown
        const places = Array.isArray(placed) ? placed : []
        setMarks(
          open.flatMap((thread, index) => {
            const where = places[index] as { rects?: unknown } | undefined
            const rects = (Array.isArray(where?.rects) ? where.rects : []).filter(isRect)
            return rects.length ? [{ id: thread.id, count: thread.comments.length, rects }] : []
          }),
        )
      })
      .catch(() => undefined)
    return () => {
      stale = true
    }
  }, [doc, moved, open, revision])
  return marks
}

/**
 * The markers over the canvas, each at the start of its thread's text, positioned from the canvas
 * view so they follow scrolling. `hosted` are the host's threads (tinted here; a press opens them in
 * the host).
 */
export function CommentMarks({ doc, revision, moved, view, hosted, onActivate }: { doc: KitEngine | null; revision: number; moved: unknown; view: KitCanvasView | null; hosted: readonly ThreadMark[]; onActivate: (id: string) => void }) {
  const comments = useFrameComments()
  const own = useThreadPlaces(doc, revision, moved)
  if (!view || (!own.length && !hosted.length)) return null
  const inView = (rect: Rect) => ({
    x: (rect.x - view.x) * view.zoom,
    y: (rect.y - view.y) * view.zoom,
    width: rect.width * view.zoom,
    height: rect.height * view.zoom,
  })
  return (
    <div className="note-threads" data-testid="note-threads">
      {own.map((mark) => {
        const props = comments?.markerProps(mark.id)
        if (!props) return null
        // The engine paints the tint below the glyphs. Place just the flag and its thread here.
        const first = inView(mark.rects[0])
        return <CommentMarker key={mark.id} {...props} style={{ position: 'absolute', left: first.x, top: first.y }} />
      })}
      {hosted.map((mark) => (
        <span key={mark.id} onMouseDown={(event) => event.preventDefault()}>
          <CommentMarker
            variant="range"
            rects={mark.rects.map(inView)}
            count={mark.count}
            style={{ position: 'absolute', left: 0, top: 0 }}
            onPress={() => onActivate(mark.id)}
            testId={`note-host-marker-${mark.id}`}
          />
        </span>
      ))}
    </div>
  )
}

/**
 * The comments panel's co-editing (the frame draws the panel): the other people's selections in the
 * comment texts drawn over it (`CollaborationOverlay`, from the comment bodies the panel shows), and
 * a notice when the thread being answered goes away.
 */
export function CommentsPresence({ host, t }: { host: HostConnection; t: Strings }) {
  const comments = useFrameComments()
  const shown = comments?.shown === true
  const [panel, setPanel] = useState<HTMLElement | null>(null)
  useEffect(() => {
    const found = shown ? document.querySelector<HTMLElement>('.kui-comments-panel') : null
    // The frame's panel names no Kit UI element of its own: its controls are the note's
    // `panel:comments` (declared in main.tsx), as the note's own panel was.
    found?.setAttribute('data-kit-ui-id', 'panel:comments')
    setPanel(found)
  }, [shown])
  const threads = comments?.threads
  // The thread whose reply (or edit) field has the keyboard, as the list is read again.
  const [answering, setAnswering] = useState<string | null>(null)
  useEffect(() => {
    if (!panel) return undefined
    const update = () => {
      const active = document.activeElement
      setAnswering(active instanceof HTMLTextAreaElement && panel.contains(active) ? (active.closest<HTMLElement>('[data-thread]')?.dataset.thread ?? null) : null)
    }
    panel.addEventListener('focusin', update)
    panel.addEventListener('focusout', update)
    return () => {
      panel.removeEventListener('focusin', update)
      panel.removeEventListener('focusout', update)
    }
  }, [panel])
  useEffect(() => {
    if (!answering || !threads || threads.some((thread) => thread.id === answering)) return
    host.notify({ level: 'info', title: t('editedObjectRemoved') })
    setAnswering(null)
  }, [answering, host, t, threads])
  return panel ? createPortal(<CollaborationOverlay locate={(target) => locateComment(panel, target)} />, panel) : null
}
