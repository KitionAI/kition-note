/**
 * What the picture menu does with a picture of the note (`PictureMenu`): reads its bytes, puts it on
 * the clipboard, and finds its source in the note's text again when the text changed meanwhile (a
 * picture being chosen takes the person a while, and another person may write above it).
 */
import { assetHashOf, getAsset, type HostConnection } from '@kition/base/editor'
import { workspaceImagePath } from './workspaceImages'

/** A picture drawn at a point, as the engine answers it (`readerHit`): the file its link names, and its source with where that is in the note (Unicode characters). */
export type Picture = { file: string; source: string; start: number; end: number }

/** A picture's bytes, its MIME type, and a name to save it under. */
export type PictureFile = { bytes: Uint8Array<ArrayBuffer>; mime: string; name: string }

/** The pictures the note draws, by extension. */
const TYPES: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', bmp: 'image/bmp' }

/** The extensions of the pictures a person can choose in place of another: those the note keeps and draws. */
export const CHOSEN_PICTURES = ['png', 'jpg', 'jpeg', 'gif', 'webp']

/** The MIME type a picture's file name says; empty for a file that is no picture the note draws. */
export const pictureType = (name: string) => TYPES[name.split('.').pop()?.toLowerCase() ?? ''] ?? ''

/** The text a picture's link shows (`![text](…)`, `![[file|text]]`); an embed's size is none. */
function altOf(source: string) {
  const alt = /^!\[\[/.test(source) ? (/\|([^\]]*)\]\]$/.exec(source)?.[1] ?? '') : (/^!\[((?:\\.|[^\]\\])*)\]/.exec(source)?.[1] ?? '').replace(/\\(.)/g, '$1')
  return /^\d+(x\d+)?$/.test(alt.trim()) ? '' : alt.trim()
}

/** The name a picture is saved under: its file's own (`.jpg` for a `.jpeg`), or, for one the host keeps by its hash, its link's text. */
export function pictureName(picture: Pick<Picture, 'file' | 'source'>, mime: string) {
  if (!assetHashOf(picture.file)) return (picture.file.split('/').pop() || 'picture.png').replace(/\.jpeg$/i, '.jpg')
  const extension = Object.keys(TYPES).find((key) => TYPES[key] === mime) ?? 'png'
  const base = altOf(picture.source).replace(/[\\/:*?"<>|\x00-\x1f]/g, ' ').replace(/\s+/g, ' ').trim().replace(/^\.+/, '').slice(0, 80)
  if (!base) return `picture.${extension}`
  return `${pictureType(base) === mime ? base.replace(/\.[^.]+$/, '') : base}.${extension}`
}

/** Reads `picture` through the host: from its asset store, or the workspace file its link names. */
export async function readPicture(host: HostConnection, picture: Pick<Picture, 'file' | 'source'>): Promise<PictureFile> {
  if (assetHashOf(picture.file)) {
    const asset = await getAsset(host, picture.file)
    if (!asset) throw new Error('the picture is not in the workspace any more')
    return { bytes: new Uint8Array(asset.bytes.slice(0)), mime: asset.mime, name: pictureName(picture, asset.mime) }
  }
  const path = workspaceImagePath(picture.file, host.init.document.path)
  if (!path) throw new Error('the picture is not in the workspace')
  const { bytes } = await host.peer.request('host/read', { path })
  const mime = pictureType(path) || 'image/png'
  return { bytes: new Uint8Array(bytes), mime, name: pictureName(picture, mime) }
}

/** `file` as a PNG, the one picture type every browser puts on the clipboard. */
async function asPng({ bytes, mime }: PictureFile): Promise<Blob> {
  const blob = new Blob([bytes], { type: mime })
  if (mime === 'image/png') return blob
  const bitmap = await createImageBitmap(blob)
  const canvas = document.createElement('canvas')
  canvas.width = bitmap.width
  canvas.height = bitmap.height
  canvas.getContext('2d')?.drawImage(bitmap, 0, 0)
  bitmap.close()
  return new Promise((resolve, reject) => canvas.toBlob((png) => (png ? resolve(png) : reject(new Error('the picture could not be read'))), 'image/png'))
}

/**
 * Puts the picture `read` answers on the clipboard. Call it in the press itself: the write starts
 * there with the picture still to come, which WebKit asks for.
 */
export async function copyPicture(read: () => Promise<PictureFile>) {
  if (typeof ClipboardItem === 'undefined' || !navigator.clipboard?.write) throw new Error('this app does not let the note write pictures to the clipboard')
  const png = read().then(asPng)
  // A picture that cannot be read is told by its own error, not by the clipboard's.
  const write = navigator.clipboard.write([new ClipboardItem({ 'image/png': png })])
  await Promise.all([png, write])
}

/** Where `picture` is in `text` now: where it was, or the only place that has its source; null when that is gone or not the only one. */
export function findPicture(text: string, picture: Pick<Picture, 'source' | 'start' | 'end'>): { start: number; end: number } | null {
  const characters = Array.from(text)
  if (characters.slice(picture.start, picture.end).join('') === picture.source) return { start: picture.start, end: picture.end }
  const at = text.indexOf(picture.source)
  if (at < 0 || text.indexOf(picture.source, at + 1) >= 0) return null
  const start = Array.from(text.slice(0, at)).length
  return { start, end: start + Array.from(picture.source).length }
}

/**
 * What goes from `text` with the picture at `start` to `end`: its whole line, and one of the two
 * blank lines that would be left where it was. A picture in a list item or a quote goes alone: its
 * bullet or bar stays for what is written there next.
 */
export function pictureRemoval(text: string, { start, end }: { start: number; end: number }): { start: number; end: number } {
  const characters = Array.from(text)
  const blank = (from: number, to: number) => characters.slice(from, to).every((character) => /\s/.test(character))
  /** Where the line that holds `at` starts, and where the next one does (the text's end for the last). */
  const lineStart = (at: number) => (at > 0 ? characters.lastIndexOf('\n', at - 1) + 1 : 0)
  const lineAfter = (at: number) => characters.indexOf('\n', at) + 1 || characters.length
  const from = lineStart(start)
  const to = lineAfter(end)
  if (!blank(from, start) || !blank(end, to)) return { start, end }
  const before = from > 0 ? lineStart(from - 1) : 0
  const blankBefore = from > 0 && blank(before, from)
  if (to < characters.length) {
    const after = lineAfter(to)
    return { start: from, end: (from === 0 || blankBefore) && blank(to, after) ? after : to }
  }
  // The note's last line: the blank line before it goes with it, or else the line break that would be left hanging.
  if (blankBefore) return { start: before, end: to }
  return { start: from > 0 && characters[to - 1] !== '\n' ? from - 1 : from, end: to }
}
