/**
 * File cards: a line whose only content is an embed of another kind of file (`![[Title.kmotion]]`,
 * a slide deck, a PDF) draws as a card with the icon and title of the kit that opens it and the
 * file's name. The engine lays out and draws the card; this module tells it what the host knows of
 * each card's file (`card.wanted` / `card.set`): whether it exists, and which kit opens it.
 *
 * Which kit opens a file only the host knows (its kits' manifests), so the host is asked
 * (`host/describe`, capability `describe-file`, Kit UI protocol section 7i); the kit's small icon is
 * Tessera's (`@kition/tessera/icons/kit/<name>-small.svg`). A host without `describe-file` is asked
 * the file's version instead (`host/stamp`): the card shows a generic file icon and the file's
 * extension, and a missing file still shows as missing. A card opens its file through the host
 * (`host/open`, see `links.ts`), and turns muted when the host answers `not-found`.
 *
 * The card's file is written as the note writes any embed: a path from the note's folder, or from
 * the workspace root with a leading `/`. A bare name (`![[Title.kmotion]]`) is looked for beside the
 * note first, then at the workspace root, as `wikilinkRefs` opens it.
 */
import type { HostConnection } from '@kition/base/editor'
import { canOpenFiles, isNotFound, openFirst, wikilinkRefs, type LinkRef } from './links'
import { workspaceImagePath } from './workspaceImages'
import board from '@kition/tessera/icons/kit/board-small.svg?raw'
import cad from '@kition/tessera/icons/kit/cad-small.svg?raw'
import design from '@kition/tessera/icons/kit/design-small.svg?raw'
import doc from '@kition/tessera/icons/kit/doc-small.svg?raw'
import film from '@kition/tessera/icons/kit/film-small.svg?raw'
import html from '@kition/tessera/icons/kit/html-small.svg?raw'
import layout from '@kition/tessera/icons/kit/layout-small.svg?raw'
import motion from '@kition/tessera/icons/kit/motion-small.svg?raw'
import note from '@kition/tessera/icons/kit/note-small.svg?raw'
import pdf from '@kition/tessera/icons/kit/pdf-small.svg?raw'
import photo from '@kition/tessera/icons/kit/photo-small.svg?raw'
import scene from '@kition/tessera/icons/kit/scene-small.svg?raw'
import sheet from '@kition/tessera/icons/kit/sheet-small.svg?raw'
import slide from '@kition/tessera/icons/kit/slide-small.svg?raw'
import table from '@kition/tessera/icons/kit/table-small.svg?raw'
import vector from '@kition/tessera/icons/kit/vector-small.svg?raw'

/** Tessera's small kit icons (SVG markup), by the kit's short name. */
export const KIT_ICONS: Readonly<Record<string, string>> = { board, cad, design, doc, film, html, layout, motion, note, pdf, photo, scene, sheet, slide, table, vector }

/** What the host knows of a file: whether it exists, and the kit that opens it. */
export type DescribedFile = { exists: boolean; kit?: { name: string; title: string } }

/** Whether the host says which kit opens a file (`host/describe`). */
export const canDescribeFiles = (host: Pick<HostConnection, 'init'>) => host.init.capabilities.includes('describe-file')

/** A `host/describe` answer checked: `exists` a boolean; `kit` kept only with a one-line name and title. */
export function describedFile(value: unknown): DescribedFile | null {
  if (typeof value !== 'object' || value === null || typeof (value as { exists?: unknown }).exists !== 'boolean') return null
  const { exists, kit } = value as { exists: boolean; kit?: { name?: unknown; title?: unknown } }
  const line = (text: unknown) => (typeof text === 'string' && text.trim() && !/[\u0000-\u001f\u007f]/.test(text) ? text.trim().slice(0, 100) : null)
  const name = line(kit?.name)
  const title = line(kit?.title)
  return { exists, ...(name && title ? { kit: { name, title } } : {}) }
}

/**
 * Asks the host about the workspace file at `path` (`host/describe`). The request goes as the Kit
 * UI protocol names it; the SDK this editor is built on may not type it yet.
 */
async function describe(host: Pick<HostConnection, 'peer'>, path: string): Promise<DescribedFile | null> {
  const request = host.peer.request as unknown as (method: string, params: { path: string }) => Promise<unknown>
  return describedFile(await request.call(host.peer, 'host/describe', { path }))
}

/**
 * The workspace paths a card's file may be at, in order: beside the note (or from the workspace
 * root, with a leading `/`); for a bare name, the workspace root next.
 */
export function cardPaths(name: string, documentPath: string): string[] {
  const beside = workspaceImagePath(name, documentPath)
  const root = name.includes('/') ? null : workspaceImagePath(`/${name}`, documentPath)
  return [...new Set([beside, root].filter((path): path is string => Boolean(path)))]
}

/** What the host knows of a card's file: the first of its paths that exists, else the first path's answer. */
export async function describeCard(host: Pick<HostConnection, 'init' | 'peer'>, name: string): Promise<DescribedFile> {
  const paths = cardPaths(name, host.init.document.path)
  let first: DescribedFile | null = null
  for (const path of paths) {
    const known = canDescribeFiles(host)
      ? await describe(host, path).catch(() => null)
      : await host.peer.request('host/stamp', { path }).then((answer) => ({ exists: answer?.version != null }), () => null)
    if (known?.exists) return known
    first ??= known
  }
  return first ?? { exists: false }
}

type Run = (command: string, params: Record<string, unknown>) => Promise<unknown>

/** The engine's `card.set` params for a card's file: with the kit's title and Tessera's icon when the host named one. */
export function cardParams(name: string, file: DescribedFile) {
  const icon = file.kit ? KIT_ICONS[file.kit.name] : undefined
  return { name, exists: file.exists, ...(file.kit ? { kit: { name: file.kit.name, title: file.kit.title, ...(icon ? { icon } : {}) } } : {}) }
}

/** Describes each of `names` to the engine, one after the other. */
export async function describeCards(host: Pick<HostConnection, 'init' | 'peer'>, names: readonly string[], run: Run) {
  for (const name of names) {
    const file = await describeCard(host, name)
    await run('card.set', cardParams(name, file)).catch(() => undefined)
  }
}

/**
 * Opens a card's file in the host (`host/open`), beside the note with `beside`: a wikilink embed
 * by the paths `wikilinkRefs` names, a Markdown one by its path. Answers `opened`; `missing` when the
 * host has no such file (the card is told so and turns muted); `not-offered` when the host opens no
 * files (a card opens nothing then). Any other refusal is thrown.
 */
export async function openCard(host: HostConnection, card: { kind: string; file: string; beside?: boolean }, run: Run): Promise<'opened' | 'missing' | 'not-offered'> {
  if (!canOpenFiles(host)) return 'not-offered'
  const links: LinkRef[] = card.kind === 'embed' ? wikilinkRefs(card.file) : [{ path: card.file }]
  try {
    await openFirst(host, links, card.beside ? { beside: true } : {})
    return 'opened'
  } catch (error) {
    if (!isNotFound(error)) throw error
    await run('card.set', { name: card.file, exists: false }).catch(() => undefined)
    return 'missing'
  }
}
