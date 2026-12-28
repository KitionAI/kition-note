/**
 * Where comment threads are on the note (KitCommon CM-C8): Tessera's `CommentMarker` (`range`, a
 * flag at the start of the text) at each open thread's text. The editor frame lists the note's
 * threads (`comment.list`, `useFrameComments`) and the engine tints their text itself; a host that
 * keeps threads itself (`comment-anchors`, `HostComments`) has its threads tinted here, and a press
 * on one of its markers opens it in the host (`comments/activated`). The engine places each
 * thread's text (`presenceLocate`, document pixels), after every change and every answer of the text
 * tool. Resolved threads, and threads whose text is gone (orphaned), have no marker.
 *
 * The note's own threads, as a person uses them (H5, H6 of the comments plan): the flag opens the
 * thread beside it; a press on the tinted text puts the caret there as on any text and opens the
 * thread beside it too, the keyboard staying in the note (with the panel open the thread is the
 * selected one there as well); and the selected thread's, the open one's and the hovered one's text
 * is tinted stronger.
 *
 * Also the comments panel's part of co-editing: the other people's selections in comment texts
 * (`CollaborationOverlay` over the frame's panel), and a notice when the thread being answered is
 * deleted by someone else.
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { CollaborationOverlay, CommentMarker, useFrameComments, type HostConnection, type KitCanvasView, type KitEngine } from '@kition/base/editor'
import { CommentThread, Popover, PopoverAnchor, PopoverContent, type CommentThreadProps } from '@kition/tessera/ui'
import { locateComment } from './commentPresence'
import { NOTE_BODY, NOTE_ROOT_ID } from './commentAnchors'
import type { ThreadMark } from './HostComments'
import type { NoteRun } from './useNote'
import type { Strings } from './App'

type Rect = { x: number; y: number; width: number; height: number }

const isRect = (value: unknown): value is Rect => {
  if (typeof value !== 'object' || value === null) return false
  const rect = value as Record<string, unknown>
  return [rect.x, rect.y, rect.width, rect.height].every((n) => typeof n === 'number' && Number.isFinite(n))
}

/**
 * The note's own open threads placed on its text: their rectangles in document pixels, in list
 * order. The ranges are the engine's own after every change (`comment.list`, read straight from the
 * engine with the places): the frame's list is read again only once the typing rests, and a mark
 * drawn from it would lag behind text typed inside a thread. A thread whose text is gone
 * (orphaned) is listed in the panel only.
 */
function useThreadPlaces(doc: KitEngine | null, revision: number, moved: unknown): ThreadMark[] {
  const comments = useFrameComments()
  const listed = comments?.threads.length ?? 0
  const [marks, setMarks] = useState<ThreadMark[]>([])
  useEffect(() => {
    if (!doc || !listed) {
      setMarks([])
      return undefined
    }
    let stale = false
    const at = (offset: number) => ({ object: NOTE_ROOT_ID, field: NOTE_BODY, offset })
    void (async () => {
      const answer = JSON.parse(await doc.execute('comment.list', {})) as { threads?: unknown }
      const open = (Array.isArray(answer.threads) ? answer.threads : []).flatMap((thread: { id?: unknown; resolved?: unknown; orphaned?: unknown; anchor?: { range?: { start?: unknown; end?: unknown } }; comments?: unknown }) => {
        const range = thread.anchor?.range
        const ok = typeof thread.id === 'string' && thread.resolved !== true && thread.orphaned !== true && typeof range?.start === 'number' && typeof range.end === 'number' && range.end > range.start
        return ok ? [{ id: thread.id as string, start: range!.start as number, end: range!.end as number, count: Array.isArray(thread.comments) ? thread.comments.length : 1 }] : []
      })
      if (stale) return
      if (!open.length) return setMarks([])
      const placed = JSON.parse(await doc.invoke<string>('presenceLocate', JSON.stringify(open.map((thread) => ({ caret: at(thread.end), anchor: at(thread.start) }))))) as unknown
      if (stale) return
      const places = Array.isArray(placed) ? placed : []
      setMarks(
        open.flatMap((thread, index) => {
          const where = places[index] as { rects?: unknown } | undefined
          const rects = (Array.isArray(where?.rects) ? where.rects : []).filter(isRect)
          return rects.length ? [{ id: thread.id, count: thread.count, rects }] : []
        }),
      )
    })().catch(() => undefined)
    return () => {
      stale = true
    }
  }, [doc, moved, listed, comments?.threads, revision])
  return marks
}

/** The thread whose text holds the document point (`x`, `y`). */
const threadAt = (marks: readonly ThreadMark[], x: number, y: number) =>
  marks.find((mark) => mark.rects.some((rect) => x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height))?.id ?? null

/** A press that is a click: the primary button, no modifier, the pointer kept in place. */
const CLICK_SLOP = 4

/**
 * The markers over the canvas, each at the start of its thread's text, positioned from the canvas
 * view so they follow scrolling. `hosted` are the host's threads (tinted here; a press opens them in
 * the host). `run` is the note's ordered run, which keeps the person's caret where their press on a
 * thread's text put it when the panel selects that thread too; `column` the text column's right edge.
 */
export function CommentMarks({
  doc,
  revision,
  moved,
  view,
  hosted,
  onActivate,
  run,
  column,
}: {
  doc: KitEngine | null
  revision: number
  moved: unknown
  view: KitCanvasView | null
  hosted: readonly ThreadMark[]
  onActivate: (id: string) => void
  run: NoteRun
  /** The right edge of the text column (document pixels): a thread opened from its text shows in the margin beside it. */
  column: number | null
}) {
  const comments = useFrameComments()
  const own = useThreadPlaces(doc, revision, moved)
  const layer = useRef<HTMLDivElement>(null)
  /** The thread open beside its text: from its flag (the keyboard goes to it) or from its text (`kept`: the keyboard stays in the note). */
  const [open, setOpen] = useState<{ id: string; kept: boolean } | null>(null)
  const [hovered, setHovered] = useState<string | null>(null)
  const latest = useRef({ own, view, comments, run })
  latest.current = { own, view, comments, run }

  // A thread that went (resolved, deleted, its text gone) closes.
  useEffect(() => {
    if (open && !own.some((mark) => mark.id === open.id)) setOpen(null)
    if (hovered && !own.some((mark) => mark.id === hovered)) setHovered(null)
  }, [hovered, open, own])

  // Presses and hovers on the note's text, read where they land (the canvas takes them as always).
  useEffect(() => {
    const area = layer.current?.parentElement
    if (!area) return undefined
    /** The document point under the pointer. */
    const point = (event: PointerEvent) => {
      const { view: shown } = latest.current
      const box = layer.current?.getBoundingClientRect()
      if (!shown || !box) return null
      return { x: shown.x + (event.clientX - box.left) / shown.zoom, y: shown.y + (event.clientY - box.top) / shown.zoom }
    }
    const onMarker = (event: Event) => event.target instanceof Element && event.target.closest('.note-threads') !== null && event.target.closest('.kui-comment-flag') !== null
    let down: { x: number; y: number; id: string | null } | null = null
    const press = (event: PointerEvent) => {
      if (event.button !== 0 || event.shiftKey || event.metaKey || event.ctrlKey || event.altKey || onMarker(event)) {
        down = null
        return
      }
      const at = point(event)
      down = { x: event.clientX, y: event.clientY, id: at ? threadAt(latest.current.own, at.x, at.y) : null }
    }
    const release = (event: PointerEvent) => {
      const pressed = down
      down = null
      if (!pressed?.id || Math.hypot(event.clientX - pressed.x, event.clientY - pressed.y) >= CLICK_SLOP) return
      const id = pressed.id
      setOpen({ id, kept: true })
      const { comments: frame, run: ordered } = latest.current
      if (!frame?.shown) return
      // With the panel open the thread is the selected one there. Selecting it shows its text
      // (`comment.goto`, which selects it); the caret the press put goes back after it, in order.
      window.setTimeout(() => {
        void (async () => {
          const placed = await ordered<{ anchor: number; focus: number }>('select.get', {})
          latest.current.comments?.select(id)
          await ordered('select.set', { anchor: placed.anchor, focus: placed.focus })
        })().catch(() => undefined)
      }, 60)
    }
    let frameAsked = 0
    const hover = (event: PointerEvent) => {
      if (frameAsked) return
      frameAsked = window.requestAnimationFrame(() => {
        frameAsked = 0
        const at = point(event)
        const id = at ? threadAt(latest.current.own, at.x, at.y) : null
        setHovered((was) => (was === id ? was : id))
      })
    }
    const leave = () => setHovered(null)
    area.addEventListener('pointerdown', press, true)
    area.addEventListener('pointerup', release, true)
    area.addEventListener('pointermove', hover, true)
    area.addEventListener('pointerleave', leave)
    return () => {
      window.cancelAnimationFrame(frameAsked)
      area.removeEventListener('pointerdown', press, true)
      area.removeEventListener('pointerup', release, true)
      area.removeEventListener('pointermove', hover, true)
      area.removeEventListener('pointerleave', leave)
    }
  }, [view !== null])

  const close = useCallback(() => setOpen(null), [])
  if (!view) return null
  const inView = (rect: Rect) => ({
    x: (rect.x - view.x) * view.zoom,
    y: (rect.y - view.y) * view.zoom,
    width: rect.width * view.zoom,
    height: rect.height * view.zoom,
  })
  const shownMark = open ? own.find((mark) => mark.id === open.id) : undefined
  const shownThread = shownMark ? comments?.threadProps(shownMark.id) : null
  const shownLine = shownMark ? inView(shownMark.rects[0]) : null
  // In the margin right of the text, level with the thread's first line (beside its text when the
  // column's edge is not known).
  const shownAt = shownLine && column !== null ? { ...shownLine, x: Math.max(shownLine.x + shownLine.width, (column - view.x) * view.zoom + 8), width: 1 } : shownLine
  return (
    <div className="note-threads" data-testid="note-threads" ref={layer}>
      {own.map((mark) => {
        const rects = mark.rects.map(inView)
        const strong = comments?.selected === mark.id || hovered === mark.id || open?.id === mark.id
        // The engine paints the tint below the glyphs; the marker's own tint over it shows only
        // when the thread is strong (selected, open or hovered), so the marker keeps one shape.
        const props = comments?.markerProps(mark.id, { rects, style: { position: 'absolute', left: 0, top: 0 }, selected: strong })
        if (!props) return null
        // The flag selects the thread (and shows its text) as the frame does, and opens it in the
        // margin here: one place for a thread opened from its flag or its text, which the note's
        // taking the keyboard back after selecting does not close.
        const { renderThread: _framed, ...marker } = props
        const press: typeof props.onPress = (event) => {
          props.onPress?.(event)
          setOpen((was) => (was?.id === mark.id && !was.kept ? null : { id: mark.id, kept: false }))
        }
        return (
          <span key={mark.id} className="note-own-thread" onPointerEnter={() => setHovered(mark.id)} onPointerLeave={() => setHovered((was) => (was === mark.id ? null : was))} data-strong={strong || undefined}>
            <CommentMarker {...marker} onPress={press} />
          </span>
        )
      })}
      {shownMark && shownThread && shownAt ? (
        <Popover open onOpenChange={(shown) => (shown ? undefined : close())}>
          <PopoverAnchor asChild>
            <span className="note-thread-anchor" style={{ position: 'absolute', left: shownAt.x, top: shownAt.y, width: shownAt.width, height: shownAt.height }} />
          </PopoverAnchor>
          <PopoverContent
            className="kui-comment-popover"
            side="right"
            align="start"
            sideOffset={6}
            // Opened from its text the keyboard stays in the note (typing in the thread's text); from
            // its flag it goes to the reply. A press elsewhere or Escape closes it.
            keepFocus={open!.kept}
            returnFocus={false}
            onFocusOutside={(event) => event.preventDefault()}
            onClick={(event) => event.stopPropagation()}
            data-testid={`note-comment-marker-${shownMark.id}-popover`}
          >
            <CommentThread {...(shownThread as unknown as CommentThreadProps)} autoFocus={!open!.kept} onClose={close} />
          </PopoverContent>
        </Popover>
      ) : null}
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
  const [panel, setPanel] = useState<HTMLElement | null>(null)
  const mount = useCallback((anchor: HTMLSpanElement | null) => setPanel(anchor?.parentElement ?? null), [])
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
  return (
    <>
      <span hidden ref={mount} />
      {panel && <CollaborationOverlay locate={(target) => locateComment(panel, target)} />}
    </>
  )
}
