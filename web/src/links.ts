/**
 * Opening what a note links (KitLinks 1.0 section 5, Kit UI protocol section 7i): a wikilink or a
 * Markdown link to another file asks the host to open it (`host/open`, capability `open-file`),
 * with the heading or block it names as the opened note's view; a web address goes to the host
 * (`host/openUrl`, capability `open-url`); a link to a heading of this note shows it here. The kit
 * opens no window itself (UI-K8): without the host's capability, a click on such a link does
 * nothing. Requests go only from the person's click or key (OP1, OP6).
 *
 * Link targets are sent as the note stores them (HC-P2): a path relative to the note's folder (or
 * from the workspace root with a leading `/`), or a bare name (`[[Plan]]`), which the host
 * resolves (LR4).
 */
import { openErrorReason, type HostConnection, type KitLinkRef, type KitOpenParams, type KitView } from '@kition/base/editor'

/** A link's target as `host/open` takes it (Kit UI protocol section 7i): a path or a bare name. */
export type LinkRef = Pick<KitLinkRef, 'path' | 'name'>

/** A link hit in the rendered note, as resolved by the engine. */
export type LinkRequest = { kind: string; destination: string; file: string; heading: string | null; blockId: string | null; external: boolean; card?: boolean; beside?: boolean }

const WEB = /^(https?:|mailto:)/i
const SCHEME = /^[a-z][a-z\d+.-]*:/i

export const canOpenFiles = (host: HostConnection) => host.init.capabilities.includes('open-file')
export const canOpenUrls = (host: HostConnection) => host.init.capabilities.includes('open-url')

/** Whether the host refused an open because the target does not exist (`not-found`). */
export function isNotFound(error: unknown) {
  return openErrorReason(error) === 'not-found'
}

function decode(value: string) {
  try {
    return decodeURIComponent(value)
  } catch {
    return value
  }
}

/**
 * Whether a wikilink's target ends in a file extension, as the engine reads it (`has_extension`):
 * `Plan.pdf` does; a dot in a name is none (`Mr. Smith`), nor is a number (`Version 2.0`).
 */
const hasExtension = (target: string) => /\.(?=\d*[a-z])[a-z0-9]{1,8}$/i.test(target)

/**
 * A wikilink target as the link refs to ask the host for, in order: a bare name the host resolves
 * (`[[Plan]]`); else its path beside the note and then from the workspace root, as the engine's
 * link check looks it up, with `.md` when it names no extension (`[[plans/Roadmap]]`).
 */
export function wikilinkRefs(target: string): LinkRef[] {
  const clean = target.trim()
  const extension = hasExtension(clean)
  if (!clean.includes('/') && !extension) return [{ name: clean }]
  const path = extension ? clean : `${clean}.md`
  return path.startsWith('/') ? [{ path }] : [{ path }, { path: `/${path}` }]
}

/** The view a wikilink's `#heading` or `#^block` part names in its target. */
export function wikilinkView(link: { heading?: string | null; blockId?: string | null }): KitView | undefined {
  if (link.blockId) return { blockId: link.blockId }
  if (link.heading) return { heading: link.heading.split('#').map((part) => part.trim()).filter(Boolean) }
  return undefined
}

/** Asks the host to open `link`; `create` makes a missing note first (OP4). Answers whether it opened. */
export async function openLink(host: HostConnection, link: LinkRef, options: { view?: KitView; beside?: boolean; create?: boolean } = {}) {
  const params: KitOpenParams = { link, ...(options.view ? { view: options.view } : {}), placement: options.beside ? 'beside' : 'tab', ...(options.create ? { create: { kit: 'kit.note' } } : {}) }
  const answer = await host.peer.request('host/open', params)
  return answer?.opened !== false
}

/**
 * Opens the first of `links` the workspace has. When no file has any of them, the refusal of the
 * first link is passed on: that link is the one to offer to create (`create` makes its file).
 */
export async function openFirst(host: HostConnection, links: readonly LinkRef[], options: { view?: KitView; beside?: boolean; create?: boolean } = {}) {
  const [first, ...others] = links
  if (!first) return false
  try {
    return await openLink(host, first, options)
  } catch (missing) {
    if (options.create || !isNotFound(missing)) throw missing
    for (const link of others) {
      try {
        return await openLink(host, link, options)
      } catch (error) {
        if (!isNotFound(error)) throw error
      }
    }
    throw missing
  }
}

/** Asks the host to open a web address (OP7: `https:`, `http:`, `mailto:` only). */
export async function openUrl(host: HostConnection, url: string) {
  const answer = await host.peer.request('host/openUrl', { url })
  return answer?.opened !== false
}

/** What a Markdown link's `href` is: a web address, a heading of this note, or another file (with its section). */
export type MarkdownTarget = { kind: 'web'; url: string } | { kind: 'here'; section: string } | { kind: 'file'; path: string; section?: string } | { kind: 'other' }

export function markdownTarget(href: string): MarkdownTarget {
  let value = href.trim()
  if (value.startsWith('<') && value.endsWith('>')) value = value.slice(1, -1).trim()
  if (WEB.test(value)) return { kind: 'web', url: value }
  if (!value || value.startsWith('//') || SCHEME.test(value)) return { kind: 'other' }
  const hash = value.indexOf('#')
  const query = value.indexOf('?')
  const end = [hash, query].filter((index) => index >= 0).reduce((least, index) => Math.min(least, index), value.length)
  const path = decode(value.slice(0, end))
  const section = hash >= 0 ? decode(value.slice(hash + 1)) : ''
  if (!path) return section ? { kind: 'here', section } : { kind: 'other' }
  return { kind: 'file', path, ...(section ? { section } : {}) }
}

/** What a wikilink cannot hold in its target: these files are linked the Markdown way instead. */
const NOT_IN_WIKILINK = /[[\]|#^]/

/** `path` written as a Markdown destination: the characters a bare destination or a path part cannot hold, percent-encoded. */
const markdownPath = (path: string) => path.replace(/[%\s()<>#?[\]^|]/g, (character) => `%${character.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}`)

/**
 * The link the note writes for the workspace file at `path` (from the workspace root) dropped on
 * the note at `documentPath`: a note as `[[Name]]`, which the host resolves by name (LR4); any
 * other file (a picture, a recording, a PDF, another kit's document) embedded as `![[path]]`, its
 * path relative to the note's folder when the file is there or below, else from the workspace
 * root (`/`), as `wikilinkRefs` and the pictures read it. A name a wikilink cannot hold
 * (`[`, `]`, `|`, `#`, `^`) is linked the Markdown way, `[Name](path)` or `![Name](path)`.
 */
export function droppedFileLink(path: string, documentPath: string): string {
  const file = path.replace(/^\/+/, '')
  const folder = documentPath.replace(/^\/+/, '').split('/').slice(0, -1).join('/')
  const relative = !folder ? file : file.startsWith(`${folder}/`) ? file.slice(folder.length + 1) : `/${file}`
  const name = file.split('/').pop() ?? file
  const note = /\.md$/i.test(name)
  const title = note ? name.slice(0, -3) : name
  if (NOT_IN_WIKILINK.test(relative)) return `${note ? '' : '!'}[${title.replace(/[[\]]/g, '\\$&')}](${markdownPath(relative)})`
  // A note's name that reads as a file with an extension keeps its `.md` (`wikilinkRefs`).
  if (note) return `[[${hasExtension(title) ? relative : title}]]`
  return `![[${relative}]]`
}

/**
 * Writes `file`, dropped on the note from outside Kition and not a picture, into the workspace
 * beside the note as a new file (`host/write` mode `create`: the host picks a name not taken), so
 * the note can link it and the host can open it. Answers its workspace path. Any file goes, of any
 * type or none; one whose bytes cannot be read (a folder, a file not on this computer yet) throws
 * an error naming it.
 */
export async function addBesideNote(host: HostConnection, file: File) {
  const folder = host.init.document.path.replace(/^\/+/, '').split('/').slice(0, -1).join('/')
  const name = file.name.replace(/[\\/]/g, '-') || 'file'
  const bytes = await file.arrayBuffer().catch((error: unknown) => {
    throw new Error(`${file.name || 'The file'} cannot be read (a folder, or a file not downloaded to this computer yet)${error instanceof Error && error.message ? `: ${error.message}` : ''}`)
  })
  const answer = await host.peer.request('host/write', { path: folder ? `${folder}/${name}` : name, bytes, mode: 'create' })
  return answer.path
}

/** What a drag over the note shows: its `types`, and its `items` where the browser lists them. */
type DragData = { types: ArrayLike<string> | Iterable<string>; items?: ArrayLike<{ kind: string }> | Iterable<{ kind: string }> | null }

/**
 * Whether the note takes a drag over it: one that carries files, a file's address
 * (`text/uri-list`) or text. While the drag is over the page a browser may list a file only as the
 * type `Files`, with no item, or with an item only for some kinds of file (WebKit lists only
 * pictures and recordings before the drop), so `Files` alone is enough: any file is taken.
 */
export function takesDrag(data: DragData): boolean {
  const types = [...Array.from(data.types)]
  return (
    types.includes('Files') ||
    types.includes('text/uri-list') ||
    types.includes('text/plain') ||
    [...Array.from(data.items ?? [])].some((item) => item.kind === 'file')
  )
}

/** What the note does with a drop. */
export type DropPlan =
  /** Files: `pictures` kept as pictures (their MIME type one the note keeps), every other file added beside the note. */
  | { kind: 'files'; pictures: File[]; files: File[] }
  /** Text, or a workspace file's path dragged from the host's file list. */
  | { kind: 'text'; text: string }
  /** Files were dropped but none can be read here (a promised file, a file only given by its `file:` address). */
  | { kind: 'unreadable' }
  | { kind: 'none' }

/** What a drop carries: its files, its types and its string data. */
type DropData = { files: ArrayLike<File> | Iterable<File>; types: ArrayLike<string> | Iterable<string>; getData: (type: string) => string }

/**
 * What the note does with a drop (`takesDrag` took it): every file is saved whatever its type,
 * extension or MIME type (none included), a picture by the note's picture path only when its MIME
 * type is a picture the note keeps (`isPicture`); text goes in as text. A drop that names files it
 * does not give (the type `Files` with no file, or only `file:` addresses) is `unreadable`, never
 * nothing.
 */
export function dropPlan(data: DropData, isPicture: (mime: string) => boolean): DropPlan {
  const files = [...Array.from(data.files)]
  if (files.length) return { kind: 'files', pictures: files.filter((file) => isPicture(file.type)), files: files.filter((file) => !isPicture(file.type)) }
  const types = [...Array.from(data.types)]
  const read = (type: string) => {
    try {
      return data.getData(type)
    } catch {
      return ''
    }
  }
  const uris = read('text/uri-list')
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith('#'))
  const text = read('text/plain')
  const localFiles = uris.length > 0 && uris.every((uri) => /^file:/i.test(uri))
  if (types.includes('Files') || (localFiles && (!text || /^file:/i.test(text.trim())))) return { kind: 'unreadable' }
  if (text) return { kind: 'text', text }
  if (uris.length) return { kind: 'text', text: uris.join('\n') }
  return { kind: 'none' }
}
