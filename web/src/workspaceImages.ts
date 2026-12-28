/**
 * The note's pictures. The engine draws an image-only line's picture; this module hands it the
 * bytes: every picture the engine asks for (`image.wanted`) is read and given to the engine
 * (`image.set`). A picture the host keeps for the note is linked as `kition-asset:<sha256>` and
 * read from the host's asset store (Kit UI protocol section 7k, `asset.get`); a picture written
 * with a path relative to the note's folder (or from the workspace root with a leading `/`), as
 * Markdown from other programs links pictures, is read through the host (`host/read`).
 *
 * A pasted or dropped picture goes to the host's asset store (`asset.put`) and the note links it
 * as `![name](kition-asset:<sha256>)`: the note never holds its bytes, and a copy that leaves
 * Kition has its links made relative by the host. A host without the asset store takes no new
 * pictures. The kit loads nothing from the network (UI-K1): a picture pasted by its web address is
 * downloaded by the host (`host/fetchImage`, capability `fetch-image`) and kept the same way.
 */
import { assetHashOf, getAsset, hostKeepsAssets, putAsset, type HostConnection } from '@kition/base/editor'

const EXTENSIONS: Record<string, string> = { 'image/png': '.png', 'image/jpeg': '.jpg', 'image/gif': '.gif', 'image/webp': '.webp', 'image/svg+xml': '.svg', 'image/avif': '.avif' }
const SCHEME = /^[a-z][a-z\d+.-]*:/i

/** Whether the note keeps a file of MIME type `mime` as a picture (`keepImage`); any other file is added as a file. */
export const keepsImageType = (mime: string) => Object.hasOwn(EXTENSIONS, mime)

/** The folder of the workspace file at `path` (`''` at the root). */
const folderOf = (path: string) => path.split('/').filter(Boolean).slice(0, -1).join('/')

/**
 * The workspace path of an image written as `source` in the note at `documentPath`: relative to
 * the note's folder, or from the workspace root with a leading `/`. `null` for an address (a
 * scheme, `//host`), an empty source, or a path above the workspace.
 */
export function workspaceImagePath(source: string, documentPath: string): string | null {
  let raw = source.trim()
  if (raw.startsWith('<') && raw.endsWith('>')) raw = raw.slice(1, -1).trim()
  raw = raw.split(/[?#]/)[0] ?? ''
  if (!raw || raw.startsWith('//') || SCHEME.test(raw)) return null
  try {
    raw = decodeURIComponent(raw)
  } catch {
    // A stray `%` stays as written.
  }
  const parts: string[] = []
  for (const part of `${raw.startsWith('/') ? '' : folderOf(documentPath)}/${raw}`.split('/')) {
    if (!part || part === '.') continue
    if (part === '..') {
      if (!parts.length) return null
      parts.pop()
    } else parts.push(part)
  }
  return parts.length ? parts.join('/') : null
}

const RECORDING = /\.(mp4|m4v|mov|webm|m4a|wav|mp3|flac|ogg|opus|aac)$/i

/** Only an explicit local recording embed can open the player. */
export function localRecordingPath(source: string, documentPath: string): string | null {
  if (/[:\\\x00-\x1f]/.test(source)) return null
  const path = workspaceImagePath(source, documentPath)
  return path && RECORDING.test(path) && !/[:\\\x00-\x1f]/.test(path) ? path : null
}

/** Base64 of `bytes`, in chunks (a large picture is beyond one `String.fromCharCode` call). */
function base64(bytes: Uint8Array) {
  let binary = ''
  for (let at = 0; at < bytes.length; at += 0x8000) binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000))
  return btoa(binary)
}

type Run = (command: string, params: Record<string, unknown>) => Promise<unknown>

/** Hands the engine the pictures it asks for, each once (a failed read is recorded, not retried until reopened). */
export async function loadWantedImages(host: HostConnection, wanted: string[], run: Run, tried: Set<string>) {
  const documentPath = host.init.document.path
  for (const name of wanted) {
    if (tried.has(name)) continue
    tried.add(name)
    let data = ''
    if (assetHashOf(name)) {
      const asset = await getAsset(host, name).catch(() => null)
      data = asset ? base64(new Uint8Array(asset.bytes)) : ''
    } else {
      const path = workspaceImagePath(name, documentPath)
      if (path) data = await host.peer.request('host/read', { path }).then(({ bytes }) => {
        const view = new Uint8Array(bytes as ArrayBuffer)
        if (RECORDING.test(path) && view.length > 32 * 1024 * 1024) return ''
        return base64(view)
      }, () => '')
    }
    await run('image.set', { name, data }).catch(() => undefined)
  }
}

/** The error of a picture kept where the host keeps no pictures for the note. */
export class NoAssetStore extends Error {
  constructor() {
    super('the host keeps no pictures for the note (asset.put)')
    this.name = 'NoAssetStore'
  }
}

/** A name for the `index`th picture kept now without one of its own, with `mime`'s extension. */
const pastedName = (mime: string, index: number) => `pasted-${Date.now().toString(36)}-${index.toString(36)}${EXTENSIONS[mime] ?? ''}`

/**
 * Keeps `file` (an image) in the host's asset store and answers the link target the note writes
 * (`kition-asset:<sha256>`). Throws `NoAssetStore` when the host keeps none.
 */
export async function keepImage(host: HostConnection, file: Blob, index: number) {
  const mime = file.type || 'image/png'
  if (!EXTENSIONS[mime]) throw new Error(`${mime} is not an image the note keeps`)
  if (!hostKeepsAssets(host)) throw new NoAssetStore()
  const name = file instanceof File && file.name ? file.name : pastedName(mime, index)
  const ref = await putAsset(host, await file.arrayBuffer(), mime, name)
  if (!ref) throw new NoAssetStore()
  return ref
}

/** The picture a `data:` address holds. Throws when it holds no picture that can be read. */
export function dataPicture(address: string): Blob {
  const comma = address.indexOf(',')
  const [mime = '', ...rest] = address.slice('data:'.length, Math.max(comma, 0)).split(';')
  const type = mime.trim().toLowerCase()
  if (comma < 0 || !type.startsWith('image/')) throw new Error('the picture could not be read')
  const text = decodeURIComponent(address.slice(comma + 1))
  if (!rest.some((part) => part.trim().toLowerCase() === 'base64')) return new Blob([text], { type })
  return new Blob([Uint8Array.from(atob(text), (character) => character.charCodeAt(0))], { type })
}

/** The Markdown that links a kept image from the note: `![name](target)`, named by the file's name. */
export function imageMarkdown(target: string, file: File | Blob) {
  const alt = file instanceof File ? file.name.replace(/\.[^.]+$/, '') : ''
  return `![${alt}](${target})`
}

/** Whether the host downloads pictures pasted by their web address (Kit UI protocol section 7l). */
export const canFetchImages = (host: HostConnection) => host.init.capabilities.includes('fetch-image')

/** Downloads the picture at `url` through the host and keeps it as `keepImage` does; answers its link target. */
export async function keepFetchedImage(host: HostConnection, url: string, index: number) {
  if (!hostKeepsAssets(host)) throw new NoAssetStore()
  const { bytes, mime } = await host.peer.request('host/fetchImage', { url })
  return keepImage(host, new Blob([bytes], { type: mime }), index)
}

/** An `<img>`'s `src` naming a host-kept picture, as the engine's HTML export writes it. */
const ASSET_SRC = /(<img\b[^>]*?\bsrc=")(kition-asset:[0-9a-fA-F]{64})(")/g

/**
 * `html` (the note exported as HTML) with each picture the host keeps (`src="kition-asset:…"`)
 * written into the file as a `data:` address, so the exported file shows it outside Kition. A
 * picture the host does not have stays as written.
 */
export async function inlineAssetImages(host: Pick<HostConnection, 'hasService' | 'service'>, html: string) {
  const refs = [...new Set([...html.matchAll(ASSET_SRC)].map((match) => match[2] as string))]
  if (!refs.length) return html
  const found = new Map<string, string>()
  for (const ref of refs) {
    const asset = await getAsset(host, ref).catch(() => null)
    const mime = /^[\w.+-]+\/[\w.+-]+$/.test(asset?.mime ?? '') ? asset!.mime : 'application/octet-stream'
    if (asset) found.set(ref, `data:${mime};base64,${base64(new Uint8Array(asset.bytes))}`)
  }
  return html.replace(ASSET_SRC, (whole, before: string, ref: string, after: string) => {
    const data = found.get(ref)
    return data ? `${before}${data}${after}` : whole
  })
}
