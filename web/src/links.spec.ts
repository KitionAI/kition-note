import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/base/editor'
import { KitRpcError } from '@kition/base/host'
import { addBesideNote, droppedFileLink, dropPlan, isNotFound, openFirst, takesDrag, wikilinkRefs, type LinkRef } from './links'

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
    expect(wikilinkRefs('Mr. Smith')).toEqual([{ name: 'Mr. Smith' }])
    expect(wikilinkRefs('Version 2.0')).toEqual([{ name: 'Version 2.0' }])
    expect(wikilinkRefs('Backup.7z')).toEqual([{ path: 'Backup.7z' }, { path: '/Backup.7z' }])
    expect(wikilinkRefs('people/Mr. Smith')).toEqual([{ path: 'people/Mr. Smith.md' }, { path: '/people/Mr. Smith.md' }])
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

describe('droppedFileLink', () => {
  it('links a dropped note by its name', () => {
    expect(droppedFileLink('Plans/Roadmap.md', 'Notes/Today.md')).toBe('[[Roadmap]]')
    expect(droppedFileLink('Today.md', 'Today.md')).toBe('[[Today]]')
  })

  it('embeds any other file, beside or below the note by its relative path', () => {
    expect(droppedFileLink('Notes/Title.kmotion', 'Notes/Today.md')).toBe('![[Title.kmotion]]')
    expect(droppedFileLink('Notes/pics/dot.png', 'Notes/Today.md')).toBe('![[pics/dot.png]]')
    expect(droppedFileLink('Report Q4.pdf', 'Today.md')).toBe('![[Report Q4.pdf]]')
  })

  it('embeds a file elsewhere from the workspace root', () => {
    expect(droppedFileLink('Media/clip.mp4', 'Notes/Today.md')).toBe('![[/Media/clip.mp4]]')
    expect(droppedFileLink('/Budget.ksheet', 'Notes/Today.md')).toBe('![[/Budget.ksheet]]')
  })

  it('keeps the .md of a note whose name reads as a file with an extension', () => {
    expect(droppedFileLink('Notes/Report.v2.md', 'Notes/Today.md')).toBe('[[Report.v2.md]]')
  })

  it('links a name a wikilink cannot hold the Markdown way', () => {
    expect(droppedFileLink('Notes/Plan [draft].md', 'Notes/Today.md')).toBe('[Plan \\[draft\\]](Plan%20%5Bdraft%5D.md)')
    expect(droppedFileLink('Media/Take #2.mp4', 'Notes/Today.md')).toBe('![Take #2.mp4](/Media/Take%20%232.mp4)')
  })
})

describe('addBesideNote', () => {
  it('writes the file beside the note as a new file and answers the path the host chose', async () => {
    const writes: { path: string; mode: string; size: number }[] = []
    const request = async (method: string, params: { path: string; bytes: ArrayBuffer; mode: string }) => {
      expect(method).toBe('host/write')
      writes.push({ path: params.path, mode: params.mode, size: params.bytes.byteLength })
      return { path: params.path.replace('.pdf', ' 2.pdf'), version: '1' }
    }
    const host = { init: { document: { path: 'Notes/Today.md' } }, peer: { request } } as unknown as HostConnection
    const path = await addBesideNote(host, new File([new Uint8Array([37, 80, 68, 70])], 'report.pdf', { type: 'application/pdf' }))
    expect(writes).toEqual([{ path: 'Notes/report.pdf', mode: 'create', size: 4 }])
    expect(path).toBe('Notes/report 2.pdf')
  })

  it('saves a file of any type, an empty MIME type and no extension included', async () => {
    const writes: string[] = []
    const request = async (_method: string, params: { path: string }) => {
      writes.push(params.path)
      return { path: params.path, version: '1' }
    }
    const host = { init: { document: { path: 'Today.md' } }, peer: { request } } as unknown as HostConnection
    await addBesideNote(host, new File(['{}'], 'verification.json', { type: '' }))
    await addBesideNote(host, new File(['x'], 'Makefile'))
    expect(writes).toEqual(['verification.json', 'Makefile'])
  })

  it('names a file whose bytes cannot be read instead of failing without a word', async () => {
    const host = { init: { document: { path: 'Today.md' } }, peer: { request: async () => ({ path: 'x', version: '1' }) } } as unknown as HostConnection
    const folder = { name: 'Photos', type: '', arrayBuffer: () => Promise.reject(new Error('NotFoundError')) } as unknown as File
    await expect(addBesideNote(host, folder)).rejects.toThrow(/Photos cannot be read/)
  })
})

describe('takesDrag', () => {
  it('takes a file listed only as the type Files, with no item (WebKit before the drop)', () => {
    expect(takesDrag({ types: ['Files'], items: [] })).toBe(true)
    expect(takesDrag({ types: ['Files'] })).toBe(true)
  })

  it('takes a file item of any type, an empty MIME type included', () => {
    expect(takesDrag({ types: [], items: [{ kind: 'file' }] })).toBe(true)
  })

  it('takes a file address and text', () => {
    expect(takesDrag({ types: ['text/uri-list'], items: [] })).toBe(true)
    expect(takesDrag({ types: ['text/plain'], items: [{ kind: 'string' }] })).toBe(true)
  })

  it('refuses a drag that carries neither', () => {
    expect(takesDrag({ types: ['application/x-moz-node'], items: [{ kind: 'string' }] })).toBe(false)
    expect(takesDrag({ types: [] })).toBe(false)
  })
})

describe('dropPlan', () => {
  const isPicture = (mime: string) => mime === 'image/png' || mime === 'image/jpeg'
  const drop = (files: File[], data: Record<string, string> = {}, types: string[] = [...(files.length ? ['Files'] : []), ...Object.keys(data)]) => ({
    files,
    types,
    getData: (type: string) => data[type] ?? '',
  })

  it('saves every file whatever its type; only a picture the note keeps goes the picture way', () => {
    const json = new File(['{}'], 'verification.json', { type: '' })
    const bare = new File(['x'], 'LICENSE')
    const clip = new File(['x'], 'GoodMorning.mp4', { type: 'video/mp4' })
    const shot = new File(['x'], 'shot.png', { type: 'image/png' })
    const heic = new File(['x'], 'photo.heic', { type: 'image/heic' })
    expect(dropPlan(drop([json, bare, clip, shot, heic]), isPicture)).toEqual({ kind: 'files', pictures: [shot], files: [json, bare, clip, heic] })
  })

  it('says a drop of files it is not given cannot be read', () => {
    expect(dropPlan(drop([], {}, ['Files']), isPicture)).toEqual({ kind: 'unreadable' })
    expect(dropPlan(drop([], { 'text/uri-list': 'file:///Users/a/verification.json' }), isPicture)).toEqual({ kind: 'unreadable' })
    expect(dropPlan(drop([], { 'text/uri-list': '# from an app\nfile:///a.json', 'text/plain': 'file:///a.json' }), isPicture)).toEqual({ kind: 'unreadable' })
  })

  it('puts dropped text, a workspace path and a web address in as text', () => {
    expect(dropPlan(drop([], { 'text/plain': 'Plan.md' }), isPicture)).toEqual({ kind: 'text', text: 'Plan.md' })
    expect(dropPlan(drop([], { 'text/uri-list': 'https://example.com/a' }), isPicture)).toEqual({ kind: 'text', text: 'https://example.com/a' })
    expect(dropPlan(drop([], { 'text/uri-list': 'https://example.com/a', 'text/plain': 'A page' }), isPicture)).toEqual({ kind: 'text', text: 'A page' })
  })

  it('does nothing with a drop that carries nothing', () => {
    expect(dropPlan(drop([]), isPicture)).toEqual({ kind: 'none' })
  })
})
