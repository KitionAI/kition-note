import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/base/editor'
import { atHeldPlace, insertPictures, keepPastedPictures, pastesIntoNote, type HoldingNote } from './paste'

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGMIc70CRAwQCgAmOgW99kNaOgAAAABJRU5ErkJggg=='
const bytes = (base64: string) => Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
const ref = (letter: string) => `kition-asset:${letter.repeat(64)}`

/** A note whose person selects something else whenever they like; it writes text where the engine does: at the held place, or at the selection. */
function fakeNote(text: string, start: number, end: number) {
  const places = new Map<number, [number, number]>()
  const note = {
    text,
    selection: [start, end] as [number, number],
    places,
    hold: async () => {
      places.set(places.size + 1, [...note.selection])
      return places.size
    },
    release: async (held: number) => places.delete(held),
    run: async (command: string, params: Record<string, unknown>) => {
      if (command !== 'select.replace') throw new Error(`unexpected ${command}`)
      const inserted = params.text as string
      const [from, to] = params.held === undefined ? note.selection : (places.get(params.held as number) ?? [0, 0])
      note.text = note.text.slice(0, from) + inserted + note.text.slice(to)
      if (params.held !== undefined) places.set(params.held as number, [from + inserted.length, from + inserted.length])
      return {}
    },
  }
  return note satisfies HoldingNote
}

/** A host whose asset store answers each `asset.put` when `allow` says so. */
function fakeHost({ assets = true, fetches = false } = {}) {
  let kept = 0
  let open: () => void = () => undefined
  const ready = new Promise<void>((resolve) => (open = resolve))
  const puts: Array<{ mime: string; size: number }> = []
  const host = {
    init: { document: { path: 'Note.md' }, capabilities: fetches ? ['fetch-image'] : [] },
    hasService: () => assets,
    service: async (_id: string, params: { bytes: ArrayBuffer; mime: string }) => {
      puts.push({ mime: params.mime, size: params.bytes.byteLength })
      await ready
      kept += 1
      return { hash: 'abcdef'[kept - 1]?.repeat(64) }
    },
    peer: { request: async () => { throw new Error('io-error') } },
  }
  return { host: host as unknown as HostConnection, allow: open, puts }
}

describe('a paste whose pictures take a moment to keep', () => {
  it('goes in where it was pasted, over what was selected then, whatever is selected since', async () => {
    const note = fakeNote('keep PASTE HERE and this paragraph', 5, 15)
    const { host, allow } = fakeHost()
    const pasted = atHeldPlace(note, (insert) => insertPictures(host, insert, [new File([bytes(PNG)], 'dot.png', { type: 'image/png' })], (error) => { throw error }))
    // The person selects another paragraph while the picture is being kept.
    await Promise.resolve()
    note.selection = [20, 34]
    allow()
    await pasted
    expect(note.text).toBe(`keep ![dot](${ref('a')}) and this paragraph`)
    expect(note.places.size).toBe(0)
  })

  it('links several pictures one after the other, and goes on after one that is not kept', async () => {
    const note = fakeNote('ab', 1, 1)
    const { host, allow } = fakeHost()
    allow()
    const failed: unknown[] = []
    const files = [new File([bytes(PNG)], 'one.png', { type: 'image/png' }), new File(['?'], 'two.tiff', { type: 'image/tiff' }), new File([bytes(PNG)], 'three.png', { type: 'image/png' })]
    await atHeldPlace(note, (insert) => insertPictures(host, insert, files, (error) => failed.push(error)))
    expect(note.text).toBe(`a![one](${ref('a')})![three](${ref('b')})b`)
    expect(failed).toHaveLength(1)
  })

  it('lets the place go when the paste fails', async () => {
    const note = fakeNote('ab', 1, 1)
    await expect(atHeldPlace(note, async () => { throw new Error('no clipboard') })).rejects.toThrow('no clipboard')
    expect(note.places.size).toBe(0)
  })
})

describe('the pictures pasted HTML holds in itself', () => {
  const small = `data:image/png;base64,${PNG}`
  const large = `data:image/png;base64,${btoa(String.fromCharCode(...new Uint8Array(1200)))}`
  const pasted = (...pictures: string[]) => ({ pictures, markdown: (links: ReadonlyArray<string | null>) => links.map((link) => (link ? `![](${link})` : '')).join('|') })

  it('are kept in the host asset store and linked, one picture once', async () => {
    const { host, allow, puts } = fakeHost()
    allow()
    const kept = await keepPastedPictures(host, pasted(large, small, large, 'data:image/svg+xml;utf8,%3Csvg%2F%3E'))
    expect(kept).toEqual({ text: `![](${ref('a')})|![](${ref('b')})|![](${ref('a')})|![](${ref('c')})`, linked: [], leftOut: [] })
    expect(puts).toEqual([{ mime: 'image/png', size: 1200 }, { mime: 'image/png', size: bytes(PNG).length }, { mime: 'image/svg+xml', size: 6 }])
  })

  it('are counted when they cannot be kept; only a short address is written in the note', async () => {
    const { host } = fakeHost({ assets: false })
    const kept = await keepPastedPictures(host, pasted(small, large, `data:image/png;base64,${'%'.repeat(2000)}`))
    expect(kept.text).toBe(`![](${small})||`)
    expect(kept.leftOut).toHaveLength(2)
    expect(kept.linked, 'the short one, which the note shows as an address only').toHaveLength(1)
  })

  it('are not read where the host keeps none, nor past the most one paste reads', async () => {
    // Reading any of these would fail with a message of its own: the address is no picture.
    const unread = 'data:text/plain,'
    const none = await keepPastedPictures(fakeHost({ assets: false }).host, pasted(unread.padEnd(2000, 'x')))
    expect(none.leftOut).toEqual([expect.objectContaining({ name: 'NoAssetStore' })])
    const { host, allow, puts } = fakeHost()
    allow()
    const huge = unread.padEnd(64 * 1024 * 1024, 'x')
    const kept = await keepPastedPictures(host, pasted(large, huge, small))
    expect(kept.text).toBe(`![](${ref('a')})||![](${ref('b')})`)
    expect(kept.leftOut).toEqual([new Error('the pictures of the paste are too large')])
    expect(puts).toHaveLength(2)
  })

  it('and those given by a web address that cannot be downloaded stay linked, counted apart', async () => {
    const { host, allow } = fakeHost({ fetches: true })
    allow()
    const gone = 'https://docs.example/gone.png'
    const kept = await keepPastedPictures(host, { pictures: [large], markdown: ([link]) => `![](${link ?? ''}) ![](${gone})` })
    expect(kept.text).toBe(`![](${ref('a')}) ![](${gone})`)
    expect(kept.linked).toHaveLength(1)
    expect(kept.leftOut).toHaveLength(0)
  })
})

describe('which pastes are the note\'s', () => {
  /** An element inside `fields`, each a selector `closest` finds. */
  const inside = (...fields: string[]) => ({ closest: (selectors: string) => (selectors.split(/,\s*/).some((selector) => fields.includes(selector)) ? {} : null) }) as unknown as EventTarget

  it('not one in a comment, the find bar or a property', () => {
    expect(pastesIntoNote(inside('input'))).toBe(false)
    expect(pastesIntoNote(inside('textarea:not(.kui-text-sink)'))).toBe(false)
    expect(pastesIntoNote(inside('[contenteditable]:not([contenteditable="false"])'))).toBe(false)
  })

  it('one in the note\'s own field, or with the focus nowhere', () => {
    expect(pastesIntoNote(inside('textarea.kui-text-sink'))).toBe(true)
    expect(pastesIntoNote(null)).toBe(true)
  })
})
