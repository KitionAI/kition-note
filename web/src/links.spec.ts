import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/sdk/editor'
import { KitRpcError } from '@kition/sdk/host'
import { isNotFound, openFirst, wikilinkRefs, type LinkRef } from './links'

/** A host whose workspace has `files` (paths from the root), opened from a note in `folder`. */
function hostWith(files: string[], folder: string) {
  const asked: LinkRef[] = []
  const made: string[] = []
  const request = async (_method: string, params: { link: LinkRef; create?: unknown }) => {
    asked.push(params.link)
    const path = params.link.path ?? ''
    const full = path.startsWith('/') ? path.slice(1) : [folder, path].filter(Boolean).join('/')
    if (!files.includes(full)) {
      if (!params.create) throw new KitRpcError(-32000, `${full} not found`, { reason: 'not-found' })
      made.push(full)
    }
    return { opened: true }
  }
  return { host: { peer: { request } } as unknown as HostConnection, asked, made }
}

describe('wikilinkRefs', () => {
  it('names a path beside the note first, then from the workspace root', () => {
    expect(wikilinkRefs('Getting Started/Lantern Coffee/First-year budget.xlsx')).toEqual([
      { path: 'Getting Started/Lantern Coffee/First-year budget.xlsx' },
      { path: '/Getting Started/Lantern Coffee/First-year budget.xlsx' },
    ])
    expect(wikilinkRefs('Missing note.md')).toEqual([{ path: 'Missing note.md' }, { path: '/Missing note.md' }])
  })

  it('reads a path without an extension as a note', () => {
    expect(wikilinkRefs('plans/Roadmap')).toEqual([{ path: 'plans/Roadmap.md' }, { path: '/plans/Roadmap.md' }])
  })

  it('keeps a path from the root and a bare name as they are', () => {
    expect(wikilinkRefs('/plans/Roadmap.md')).toEqual([{ path: '/plans/Roadmap.md' }])
    expect(wikilinkRefs(' Plan ')).toEqual([{ name: 'Plan' }])
  })
})

describe('openFirst', () => {
  const budget = 'Getting Started/Lantern Coffee/First-year budget.xlsx'

  it('opens a wikilink written from the workspace root in a note of a folder', async () => {
    const { host, asked } = hostWith([budget], 'Getting Started')
    expect(await openFirst(host, wikilinkRefs(budget))).toBe(true)
    expect(asked).toEqual([{ path: budget }, { path: `/${budget}` }])
  })

  it('opens the file beside the note without asking further', async () => {
    const { host, asked } = hostWith(['Getting Started/Plan.md', 'Plan.md'], 'Getting Started')
    expect(await openFirst(host, wikilinkRefs('Plan.md'))).toBe(true)
    expect(asked).toEqual([{ path: 'Plan.md' }])
  })

  it('refuses as the link beside the note does when no file has it, and creates only that one', async () => {
    const { host, asked, made } = hostWith([], 'Getting Started')
    const links = wikilinkRefs('Ideas.md')
    const refusal = await openFirst(host, links).catch((error: unknown) => error)
    expect(isNotFound(refusal)).toBe(true)
    expect((refusal as Error).message).toBe('Getting Started/Ideas.md not found')
    expect(asked).toEqual([{ path: 'Ideas.md' }, { path: '/Ideas.md' }])
    expect(await openFirst(host, [links[0]!], { create: true })).toBe(true)
    expect(made).toEqual(['Getting Started/Ideas.md'])
  })

  it('passes on a refusal that is not a missing file', async () => {
    const host = { peer: { request: async () => Promise.reject(new KitRpcError(-32000, 'no kit', { reason: 'no-kit' })) } } as unknown as HostConnection
    await expect(openFirst(host, wikilinkRefs(budget))).rejects.toThrow('no kit')
  })
})
