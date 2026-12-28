import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/base/editor'
import { localRecordingPath, imageMarkdown, inlineAssetImages, keepFetchedImage, keepImage, loadWantedImages, NoAssetStore, workspaceImagePath } from './workspaceImages'
import { keepRemoteImages } from './remoteImages'

const PNG = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGMIc70CRAwQCgAmOgW99kNaOgAAAABJRU5ErkJggg=='), (character) => character.charCodeAt(0))
const hex = (bytes: ArrayBuffer) => [...new Uint8Array(bytes)].map((byte) => byte.toString(16).padStart(2, '0')).join('')

/**
 * A host for the note at `Notes/Pictures.md`: its workspace `files`, the web pictures it downloads,
 * and (unless `assets` is false) an asset store as `asset.put` and `asset.get` serve it. Every
 * request the kit sends is recorded.
 */
function fakeHost({ assets = true, files = {} as Record<string, Uint8Array>, web = {} as Record<string, Uint8Array> } = {}) {
  const store = new Map<string, { bytes: ArrayBuffer; mime: string; name?: string }>()
  const requests: Array<[string, unknown]> = []
  const services = assets ? ['asset.put', 'asset.get'] : []
  const host = {
    init: { document: { path: 'Notes/Pictures.md' }, capabilities: ['fetch-image', ...services.map((id) => `service:${id}`)] },
    hasService: (id: string) => services.includes(id),
    service: async (id: string, params: Record<string, unknown>) => {
      requests.push([`service:${id}`, params])
      if (id === 'asset.put') {
        const { bytes, mime, name } = params as { bytes: ArrayBuffer; mime: string; name?: string }
        const hash = hex(await crypto.subtle.digest('SHA-256', bytes))
        store.set(hash, { bytes, mime, name })
        return { hash }
      }
      if (id === 'asset.get') {
        const found = store.get((params as { hash: string }).hash)
        return { asset: found ? { bytes: found.bytes, mime: found.mime } : null }
      }
      throw new Error(`no ${id}`)
    },
    peer: {
      request: async (method: string, params: Record<string, unknown>) => {
        requests.push([method, params])
        if (method === 'host/read') {
          const found = files[(params as { path: string }).path]
          if (!found) throw new Error('not found')
          return { bytes: found.slice().buffer }
        }
        if (method === 'host/fetchImage') {
          const found = web[(params as { url: string }).url]
          if (!found) throw new Error('io-error')
          return { bytes: found.slice().buffer, mime: 'image/png' }
        }
        throw new Error(`unexpected ${method}`)
      },
    },
    kitFiles: { served: true },
  }
  return { host: host as unknown as HostConnection, store, requests }
}

const PNG_HASH = hex(await crypto.subtle.digest('SHA-256', PNG))

describe('keeping a pasted or dropped picture', () => {
  it('puts it in the host asset store and links it as kition-asset:<sha256>, named by its file', async () => {
    const { host, store, requests } = fakeHost()
    const file = new File([PNG], 'dot.png', { type: 'image/png' })
    const target = await keepImage(host, file, 1)
    expect(target).toMatch(/^kition-asset:[0-9a-f]{64}$/)
    expect(imageMarkdown(target, file)).toBe(`![dot](${target})`)
    const hash = target.slice('kition-asset:'.length)
    expect(store.get(hash)).toMatchObject({ mime: 'image/png', name: 'dot.png' })
    expect(new Uint8Array(store.get(hash)!.bytes)).toEqual(PNG)
    // The note's bytes never go to the workspace: no host/write, no files/create.
    expect(requests.map(([method]) => method)).toEqual(['service:asset.put'])
  })

  it('gives a picture without a file name a pasted name and an empty alt', async () => {
    const { host, store } = fakeHost()
    const blob = new Blob([PNG], { type: 'image/png' })
    const target = await keepImage(host, blob, 2)
    expect(imageMarkdown(target, blob)).toBe(`![](${target})`)
    expect(store.get(target.slice('kition-asset:'.length))?.name).toMatch(/^pasted-[a-z0-9]+-2\.png$/)
  })

  it('refuses a picture where the host keeps no assets, writing nothing', async () => {
    const { host, requests } = fakeHost({ assets: false })
    await expect(keepImage(host, new File([PNG], 'dot.png', { type: 'image/png' }), 1)).rejects.toBeInstanceOf(NoAssetStore)
    expect(requests).toEqual([])
  })

  it('refuses a file that is not a picture the note keeps', async () => {
    const { host, requests } = fakeHost()
    await expect(keepImage(host, new File(['x'], 'a.txt', { type: 'text/plain' }), 1)).rejects.toThrow('text/plain is not an image the note keeps')
    expect(requests).toEqual([])
  })
})

describe('keeping a picture pasted by its web address', () => {
  it('downloads it through the host and links the kept asset in place of the address', async () => {
    const url = 'https://docs.example/x.png?token=1'
    const { host, requests } = fakeHost({ web: { [url]: PNG } })
    const { text, failed } = await keepRemoteImages(`![chart](${url})`, (address, index) => keepFetchedImage(host, address, index))
    expect(failed).toEqual([])
    expect(text).toBe(`![chart](kition-asset:${PNG_HASH})`)
    expect(requests.map(([method]) => method)).toEqual(['host/fetchImage', 'service:asset.put'])
  })

  it('leaves the address and downloads nothing where the host keeps no assets', async () => {
    const url = 'https://docs.example/x.png'
    const { host, requests } = fakeHost({ assets: false, web: { [url]: PNG } })
    const { text, failed } = await keepRemoteImages(`![](${url})`, (address, index) => keepFetchedImage(host, address, index))
    expect(text).toBe(`![](${url})`)
    expect(failed).toHaveLength(1)
    expect(failed[0]?.error).toBeInstanceOf(NoAssetStore)
    expect(requests).toEqual([])
  })
})

describe('loadWantedImages', () => {
  it('reads kition-asset: pictures from the asset store and relative paths from the workspace', async () => {
    const other = Uint8Array.from([1, 2, 3])
    const { host, store, requests } = fakeHost({ files: { 'Notes/pics/dot.png': other } })
    store.set(PNG_HASH, { bytes: PNG.slice().buffer, mime: 'image/png' })
    const set: Array<{ name: string; data: string }> = []
    const run = async (command: string, params: Record<string, unknown>) => {
      expect(command).toBe('image.set')
      set.push(params as { name: string; data: string })
    }
    const missing = `kition-asset:${'f'.repeat(64)}`
    await loadWantedImages(host, [`kition-asset:${PNG_HASH}`, 'pics/dot.png', missing, 'https://a.example/x.png'], run, new Set())
    expect(set).toEqual([
      { name: `kition-asset:${PNG_HASH}`, data: btoa(String.fromCharCode(...PNG)) },
      { name: 'pics/dot.png', data: btoa(String.fromCharCode(...other)) },
      // Unknown to the store, or a web address the kit never loads: recorded as missing.
      { name: missing, data: '' },
      { name: 'https://a.example/x.png', data: '' },
    ])
    expect(requests).toEqual([
      ['service:asset.get', { hash: PNG_HASH }],
      ['host/read', { path: 'Notes/pics/dot.png' }],
      ['service:asset.get', { hash: 'f'.repeat(64) }],
    ])
  })

  it('reads nothing for a kition-asset: picture where the host keeps no assets', async () => {
    const { host, requests } = fakeHost({ assets: false })
    const set: unknown[] = []
    await loadWantedImages(host, [`kition-asset:${PNG_HASH}`], async (_, params) => void set.push(params), new Set())
    expect(set).toEqual([{ name: `kition-asset:${PNG_HASH}`, data: '' }])
    expect(requests).toEqual([])
  })

  it('never takes a kition-asset: link for a workspace path', () => {
    expect(workspaceImagePath(`kition-asset:${PNG_HASH}`, 'Notes/Pictures.md')).toBeNull()
    expect(workspaceImagePath('../attachments/a%20b.png', 'Notes/Pictures.md')).toBe('attachments/a b.png')
  })
})

describe('inlineAssetImages', () => {
  it('writes each picture the host keeps into the exported HTML as a data: address', async () => {
    const { host, store } = fakeHost()
    store.set(PNG_HASH, { bytes: PNG.slice().buffer, mime: 'image/png' })
    const unknown = `kition-asset:${'e'.repeat(64)}`
    const html = `<p><img src="kition-asset:${PNG_HASH}" alt="dot"></p><p><img src="${unknown}" alt="gone"></p><p><img src="pics/b.png" alt="b"></p><a href="kition-asset:${PNG_HASH}">x</a>`
    const out = await inlineAssetImages(host, html)
    expect(out).toBe(
      `<p><img src="data:image/png;base64,${btoa(String.fromCharCode(...PNG))}" alt="dot"></p><p><img src="${unknown}" alt="gone"></p><p><img src="pics/b.png" alt="b"></p><a href="kition-asset:${PNG_HASH}">x</a>`,
    )
  })
})

describe('local recording paths', () => {
  it('resolves files beside the note and never opens a network or outside address', () => {
    const local = (source: string) => localRecordingPath(source, 'notes/Meeting.md')
    expect(local('audio/Voice%201.WAV')).toBe('notes/audio/Voice 1.WAV')
    expect(local('../film.mov')).toBe('film.mov')
    for (const source of ['//example.org/a.mp4', 'https://example.org/a.mp4', 'file:///clip.mp4', '%2e%2e/../a.mp3', 'clip.txt', 'C:\\clip.mp4', 'picture.jpg']) {
      expect(local(source)).toBeNull()
    }
  })
})
