import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/base/editor'
import { KitRpcError } from '@kition/base/host'
import { cardParams, cardPaths, describeCard, describeCards, describedFile, KIT_ICONS, openCard } from './fileCards'

/**
 * A host for the note at `Notes/Today.md` with the workspace `files`; with `describe`, it serves
 * `host/describe` (capability `describe-file`) and names the kit of `.kmotion` files; with `open`,
 * `host/open` (capability `open-file`). Every request is recorded.
 */
function fakeHost({ files = [] as string[], describe = false, open = true } = {}) {
  const requests: Array<[string, unknown]> = []
  const capabilities = [...(describe ? ['describe-file'] : []), ...(open ? ['open-file'] : [])]
  const host = {
    init: { document: { path: 'Notes/Today.md' }, capabilities },
    peer: {
      request: async (method: string, params: Record<string, unknown>) => {
        requests.push([method, params])
        const path = params.path as string
        if (method === 'host/describe') return { exists: files.includes(path), ...(path.endsWith('.kmotion') ? { kit: { name: 'motion', title: 'Motion' } } : {}) }
        if (method === 'host/stamp') return { version: files.includes(path) ? '1' : null }
        if (method === 'host/open') {
          const link = params.link as { path?: string }
          const wanted = link.path?.startsWith('/') ? link.path.slice(1) : `Notes/${link.path}`
          if (!files.includes(wanted)) throw new KitRpcError(-32000, 'not found', { reason: 'not-found' })
          return { opened: true }
        }
        throw new Error(`unexpected ${method}`)
      },
    },
  }
  return { host: host as unknown as HostConnection, requests }
}

describe('file cards', () => {
  it('look for a card file beside the note, then at the workspace root for a bare name', () => {
    expect(cardPaths('Title.kmotion', 'Notes/Today.md')).toEqual(['Notes/Title.kmotion', 'Title.kmotion'])
    expect(cardPaths('films/Cut.kfilm', 'Notes/Today.md')).toEqual(['Notes/films/Cut.kfilm'])
    expect(cardPaths('/Decks/Pitch.pptx', 'Notes/Today.md')).toEqual(['Decks/Pitch.pptx'])
    expect(cardPaths('Title.kmotion', 'Today.md')).toEqual(['Title.kmotion'])
  })

  it('ask the host which kit opens the file when it describes files', async () => {
    const { host, requests } = fakeHost({ files: ['Title.kmotion'], describe: true })
    expect(await describeCard(host, 'Title.kmotion')).toEqual({ exists: true, kit: { name: 'motion', title: 'Motion' } })
    expect(requests).toEqual([
      ['host/describe', { path: 'Notes/Title.kmotion' }],
      ['host/describe', { path: 'Title.kmotion' }],
    ])
    expect(await describeCard(host, 'Gone.kmotion')).toEqual({ exists: false, kit: { name: 'motion', title: 'Motion' } })
  })

  it('without describe-file, learn only whether the file exists, from its version', async () => {
    const { host, requests } = fakeHost({ files: ['Notes/Report.pdf'] })
    expect(await describeCard(host, 'Report.pdf')).toEqual({ exists: true })
    expect(await describeCard(host, 'Gone.pdf')).toEqual({ exists: false })
    expect(requests.map(([method]) => method)).toEqual(['host/stamp', 'host/stamp', 'host/stamp'])
  })

  it('hand the engine the kit with its Tessera icon, and a generic card without a kit', async () => {
    expect(cardParams('Title.kmotion', { exists: true, kit: { name: 'motion', title: 'Motion' } })).toEqual({ name: 'Title.kmotion', exists: true, kit: { name: 'motion', title: 'Motion', icon: KIT_ICONS.motion } })
    expect(KIT_ICONS.motion).toMatch(/^<svg[^>]*viewBox="0 0 16 16"/)
    expect(Object.keys(KIT_ICONS)).toHaveLength(16)
    for (const [name, colour] of [['design', '#be185d'], ['mockup', '#00a676'], ['music', '#0f766e']] as const) {
      expect(cardParams('File', { exists: true, kit: { name, title: name } }).kit?.icon, name).toContain(`fill="${colour}"`)
    }
    expect(cardParams('Third.party', { exists: true, kit: { name: 'third', title: 'Third' } })).toEqual({ name: 'Third.party', exists: true, kit: { name: 'third', title: 'Third' } })
    expect(cardParams('Report.pdf', { exists: false })).toEqual({ name: 'Report.pdf', exists: false })
    const { host } = fakeHost({ files: ['Title.kmotion'], describe: true })
    const runs: Array<[string, unknown]> = []
    await describeCards(host, ['Title.kmotion'], async (command, params) => void runs.push([command, params]))
    expect(runs).toEqual([['card.set', { name: 'Title.kmotion', exists: true, kit: { name: 'motion', title: 'Motion', icon: KIT_ICONS.motion } }]])
  })

  it('check what the host describes', () => {
    expect(describedFile({ exists: true, kit: { name: 'motion', title: 'Motion' } })).toEqual({ exists: true, kit: { name: 'motion', title: 'Motion' } })
    expect(describedFile({ exists: true, kit: { name: 'motion' } })).toEqual({ exists: true })
    expect(describedFile({ exists: true, kit: { name: 'motion', title: 'Mo\ntion' } })).toEqual({ exists: true })
    expect(describedFile({ exists: 'yes' })).toBeNull()
    expect(describedFile(null)).toBeNull()
  })

  it('open the card file in the host, beside the note when asked, and turn a missing one muted', async () => {
    const { host, requests } = fakeHost({ files: ['Notes/Title.kmotion', 'Decks/Pitch.pptx'] })
    const runs: Array<[string, unknown]> = []
    const run = async (command: string, params: unknown) => void runs.push([command, params])
    expect(await openCard(host, { kind: 'embed', file: 'Title.kmotion' }, run)).toBe('opened')
    expect(await openCard(host, { kind: 'image', file: '/Decks/Pitch.pptx', beside: true }, run)).toBe('opened')
    expect(requests).toEqual([
      ['host/open', { link: { path: 'Title.kmotion' }, placement: 'tab' }],
      ['host/open', { link: { path: '/Decks/Pitch.pptx' }, placement: 'beside' }],
    ])
    expect(runs).toEqual([])
    expect(await openCard(host, { kind: 'embed', file: 'Gone.kmotion' }, run)).toBe('missing')
    expect(runs).toEqual([['card.set', { name: 'Gone.kmotion', exists: false }]])
  })

  it('open nothing where the host opens no files', async () => {
    const { host, requests } = fakeHost({ files: ['Notes/Title.kmotion'], open: false })
    expect(await openCard(host, { kind: 'embed', file: 'Title.kmotion' }, async () => undefined)).toBe('not-offered')
    expect(requests).toEqual([])
  })
})
