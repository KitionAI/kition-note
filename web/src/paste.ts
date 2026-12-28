/**
 * What goes into the note once it is ready. A pasted or dropped picture is kept in the host's asset
 * store first, and a picture given by its web address is downloaded before that, which takes a
 * moment; the person goes on in the note meanwhile. So the place is held from the moment of the
 * paste: what comes goes in there, over what was selected then, never over what is selected (or
 * was typed) since.
 */
import { hostKeepsAssets, type HostConnection } from '@kition/base/editor'
import type { PastedNote } from './pasteHtml'
import { keepRemoteImages } from './remoteImages'
import { NoAssetStore, canFetchImages, dataPicture, imageMarkdown, keepFetchedImage, keepImage } from './workspaceImages'

/** The note a paste goes into (`useNote`). */
export interface HoldingNote {
  /** Holds the selection's place, which the note follows through every change until `release`. */
  hold: () => Promise<number>
  release: (held: number) => Promise<unknown>
  run: (command: string, params: Record<string, unknown>) => Promise<unknown>
}

/** Puts `text` at the held place; the next text goes after it. */
export type Insert = (text: string, options?: { paste?: boolean }) => Promise<unknown>

/** Runs `work` with the selection's place held from now; what it inserts goes there. */
export async function atHeldPlace<T>(note: HoldingNote, work: (insert: Insert) => Promise<T>): Promise<T> {
  const held = await note.hold()
  try {
    return await work((text, options) => note.run('select.replace', { ...options, text, held }))
  } finally {
    await note.release(held).catch(() => undefined)
  }
}

/** Keeps picture `files` in the host's asset store and links each as soon as it is kept, one undo step each; `failed` hears of one that was not. */
export async function insertPictures(host: HostConnection, insert: Insert, files: File[], failed: (error: unknown) => void) {
  for (const [index, file] of files.entries()) {
    try {
      const target = await keepImage(host, file, index + 1)
      await insert(imageMarkdown(target, file))
    } catch (error) {
      failed(error)
    }
  }
}

/** A picture's `data:` address above this many characters is never written in the note. */
const LONG_ADDRESS = 1000

/** The most characters of `data:` addresses one paste reads: about 48 MB of pictures. The rest is left out. */
const READ_ADDRESSES = 64 * 1024 * 1024

/** The pictures of a paste that were not kept: linked by their address still, or left out. */
export interface NotKept {
  linked: unknown[]
  leftOut: unknown[]
}

/**
 * The text a paste puts in the note, its pictures kept in the host's asset store: those it holds in
 * itself, and those given by web address when the host downloads them, so the note never depends
 * on an address that expires.
 */
export async function keepPastedPictures(host: HostConnection, pasted: PastedNote): Promise<{ text: string } & NotKept> {
  const [linked, leftOut]: [unknown[], unknown[]] = [[], []]
  const links = new Map<string, string | null>()
  let room = READ_ADDRESSES
  for (const address of pasted.pictures) {
    if (links.has(address)) continue
    try {
      // Asked before a picture is read, which takes several times its size.
      if (!hostKeepsAssets(host)) throw new NoAssetStore()
      if (address.length > room) throw new Error('the pictures of the paste are too large')
      room -= address.length
      links.set(address, await keepImage(host, dataPicture(address), links.size + 1))
    } catch (error) {
      const long = address.length > LONG_ADDRESS
      links.set(address, long ? null : address)
      ;(long ? leftOut : linked).push(error)
    }
  }
  const markdown = pasted.markdown(pasted.pictures.map((address) => links.get(address) ?? null))
  if (!canFetchImages(host)) return { text: markdown, linked, leftOut }
  const kept = await keepRemoteImages(markdown, (url, index) => keepFetchedImage(host, url, index))
  return { text: kept.text, linked: [...linked, ...kept.failed.map(({ error }) => error)], leftOut }
}

/** The fields that keep what is pasted in them: every field but the note's own (`kui-text-sink`). */
const OTHER_FIELDS = 'input, select, textarea:not(.kui-text-sink), [contenteditable]:not([contenteditable="false"])'

/** Whether a paste at `target` is the note's: one in a comment, the find bar or a property stays there. */
export const pastesIntoNote = (target: EventTarget | null) => !(target as Partial<Element> | null)?.closest?.(OTHER_FIELDS)
