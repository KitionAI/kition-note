import { commentPresence } from './commentPresence'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { CollaborationOverlay, useKitEditor, usePresence, useHistoryAuthors, useLeases, type CollaborationLocate, type PresenceRect, type HostConnection, type KitCanvasView, type KitEngine, type KitPeerPresence, type KitPresence, type KitPresenceCaret } from '@kition/base/editor'

/** `presenceCaret`: where this person is (null fields before they click or type). */
export type SharedCaret = { selection?: unknown; caret?: unknown; anchor?: unknown }

/** One peer placed by `presenceLocate`, in document pixels. */
export type PlacedPeer = { caret: { x: number; y: number; height: number } | null; rects: Array<{ x: number; y: number; width: number; height: number }> }

/** A peer as drawn here. */
export type PeerMark = { principal: string; name: string; color: string } & PlacedPeer

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)

/** A well-formed text position, or null. */
export function textPosition(value: unknown): KitPresenceCaret | null {
  if (!isRecord(value)) return null
  const { object, field, offset } = value
  return typeof object === 'string' && typeof field === 'string' && typeof offset === 'number' && Number.isInteger(offset) && offset >= 0 ? { object, field, offset } : null
}

/** What this session shares, from the engine's answer (null before it answered). */
export function sharedPresence(shared: SharedCaret | null): KitPresence | null {
  if (!shared) return null
  const caret = textPosition(shared.caret)
  const anchor = textPosition(shared.anchor)
  const selection = Array.isArray(shared.selection) ? shared.selection.filter((id): id is string => typeof id === 'string') : []
  return { selection, ...(caret ? { caret } : {}), ...(anchor ? { viewport: { anchor } } : {}) }
}

/** What the engine places for each peer, in the peers' order. */
export function placesOf(peers: readonly KitPeerPresence[]) {
  return peers.map((peer) => {
    const anchor = peer.textRange?.anchor ?? textPosition(peer.viewport?.anchor)
    return { caret: peer.textRange?.focus ?? peer.caret ?? null, ...(anchor ? { anchor } : {}) }
  })
}

/** The peers with what the engine placed for them (`placed` answers `placesOf(peers)`); a peer placed nowhere is left out. */
export function peerMarks(peers: readonly KitPeerPresence[], placed: readonly unknown[]): PeerMark[] {
  const marks: PeerMark[] = []
  peers.forEach((peer, index) => {
    const where = placed[index]
    if (!isRecord(where)) return
    const caret = isRecord(where.caret) && [where.caret.x, where.caret.y, where.caret.height].every((n) => typeof n === 'number' && Number.isFinite(n)) ? (where.caret as PlacedPeer['caret']) : null
    const rects = (Array.isArray(where.rects) ? where.rects : []).filter((rect): rect is PlacedPeer['rects'][number] => isRecord(rect) && [rect.x, rect.y, rect.width, rect.height].every((n) => typeof n === 'number' && Number.isFinite(n)))
    if (caret || rects.length) marks.push({ principal: peer.principal, name: peer.name, color: peer.color, caret, rects })
  })
  return marks
}

/**
 * Shares this person's presence after every change and every answer of the text tool (`moved`
 * changes with them), and places the others' after every change and every new presence of theirs.
 */
export function useNotePresence(host: HostConnection, doc: KitEngine | null, revision: number, moved: unknown) {
  const [shared, setShared] = useState<SharedCaret | null>(null)
  useEffect(() => {
    if (!doc) return undefined
    let stale = false
    void doc
      .invoke<string>('presenceCaret')
      .then((answer) => {
        if (!stale) setShared(JSON.parse(answer) as SharedCaret)
      })
      .catch(() => undefined)
    return () => {
      stale = true
    }
  }, [doc, revision, moved])
  const local = useMemo(() => {
    const state = sharedPresence(shared)
    const anchor = textPosition(state?.viewport?.anchor)
    return state?.caret && anchor ? { ...state, textRange: { anchor, focus: state.caret } } : state
  }, [shared])
  const [comment, setComment] = useState<KitPresence | null>(null)
  useEffect(() => {
    const update = () => setComment(commentPresence())
    document.addEventListener('selectionchange', update)
    return () => document.removeEventListener('selectionchange', update)
  }, [])
  usePresence(host, comment ?? local)
}

const key = (position: KitPresenceCaret) => JSON.stringify([position.object, position.field, position.offset])
const rangeKey = (anchor: KitPresenceCaret, focus: KitPresenceCaret) => JSON.stringify([key(anchor), key(focus)])

/** The engine measures in document pixels. Panning and zooming only transform the cached rectangles. */
export function NoteCollaboration({ doc, revision, moved, view }: { doc: KitEngine; revision: number; moved: unknown; view: KitCanvasView | null }) {
  const { host } = useKitEditor()
  const { peers } = usePresence(host)
  const { leases } = useLeases()
  const authors = useHistoryAuthors(host.historyAuthors)
  const [rects, setRects] = useState(new Map<string, PresenceRect[]>())
  useEffect(() => {
    let current = true
    const ids = [...new Set([...peers.flatMap(peer => peer.selection), ...leases.map(lease => lease.scope), ...authors.flatMap(author => author.objects)])]
    async function measure() {
      const found = new Map<string, PresenceRect[]>()
      if (ids.length) {
        const answer = await doc.invoke<string>('objectRects', JSON.stringify(ids))
        for (const [id, boxes] of Object.entries(JSON.parse(answer) as Record<string, PresenceRect[]>)) found.set(id, boxes)
      }
      // A peer may put a caret somewhere other than the focus of its shared range.
      const positionsToPlace = peers.flatMap(peer => peer.caret && peer.textRange && key(peer.caret) !== key(peer.textRange.focus)
        ? [peer, { ...peer, textRange: undefined }] : [peer])
      for (let first = 0; first < positionsToPlace.length; first += 64) {
        const group = positionsToPlace.slice(first, first + 64)
        const places = placesOf(group)
        const answer = await doc.invoke<string>('presenceLocate', JSON.stringify(places))
        const positions = JSON.parse(answer) as PlacedPeer[]
        group.forEach((peer, i) => {
          const [mark] = peerMarks([peer], [positions[i]])
          if (!mark) return
          const { caret, anchor } = places[i]
          if (caret && mark.caret) found.set(key(caret), [{ ...mark.caret, width: 1 }])
          if (anchor && caret) found.set(rangeKey(anchor, caret), mark.rects)
        })
      }
      if (current) setRects(found)
    }
    void measure().catch(() => { if (current) setRects(new Map()) })
    return () => { current = false }
  }, [doc, revision, moved, peers, authors, leases, view?.width])

  const locate = useCallback<CollaborationLocate>(target => {
    if (!view) return null
    const id = typeof target === 'string' ? target : 'anchor' in target ? rangeKey(target.anchor, target.focus) : key(target)
    return rects.get(id)?.map(r => ({
      x: (r.x - view.x) * view.zoom, y: (r.y - view.y) * view.zoom, width: r.width * view.zoom, height: r.height * view.zoom,
    })).filter(r => r.x < view.width && r.y < view.height && r.x + r.width >= 0 && r.y + r.height >= 0) ?? null
  }, [rects, view])
  return <CollaborationOverlay locate={locate} />
}
