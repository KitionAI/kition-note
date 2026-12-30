/**
 * A test host with a workspace (tests/workspace.mjs): an in-memory folder of files, the KDM states
 * it keeps beside them (capability `kdm-state`, Kit UI protocol section 7), an asset store for the
 * pictures notes keep (`asset.put`, `asset.get`, section 7k), and two kit frames that
 * can edit one note together, their KDM states relayed as a co-editing host does. Never shipped:
 * the package builds `index.html` and `dev.html` only.
 */
import type { KitPresence, KitLease } from '@kition/base/protocol'
import { KitRpcError, mountKit, type KitConnection, type StoredKdmState } from '@kition/base/host'
import { memoryFilesStorage, resolveLink, type DevOpen } from '@kition/base/dev-host'
import manifest from '../../kit.json'

type File = { bytes: ArrayBuffer; version: number }
type Slot = 'a' | 'b'

/** A `host/open` or `host/openUrl` the editor sent, as `mountKit` checked it. */
type OpenRequest = DevOpen

type WorkspaceHost = {
  leases: KitLease[]
  notices: string[]
  requests: string[]
  files: Map<string, File>
  /** Every `host/open` and `host/openUrl` the editor sent, in order. */
  opens: OpenRequest[]
  /** The KDM states the host keeps, by path (`host/kdmStateWrite`). */
  kdmStates: Map<string, StoredKdmState>
  /** Opens `path` in frame `slot` (`a` by default). */
  open: (path: string, slot?: Slot, readOnly?: boolean) => Promise<void>
  /** Closes the editor in `slot`, as closing its tab does. */
  close: (slot?: Slot) => void
  connection: (slot?: Slot) => KitConnection | null
  /** Relays each frame's KDM state changes and presence to the other, as a co-editing host does. */
  coEdit: () => void
  /** The last presence each frame shared (capability `presence`). */
  presences: Record<Slot, KitPresence | null>
  /** Writes `text` to `path` as another program would (a new version). */
  write: (path: string, text: string) => void
  text: (path: string) => string
  /** The pictures on the web this host downloads (`host/fetchImage`), by address, one once it is `ready`; any other address fails (`io-error`). */
  web: Map<string, { bytes: ArrayBuffer; mime: 'image/png'; ready?: Promise<void> }>
  /** Every address the editor asked the host to download, in order. */
  fetched: string[]
  /** The host's asset store (`asset.put`, `asset.get`, Kit UI protocol section 7k), by SHA-256. */
  assets: Map<string, { bytes: ArrayBuffer; mime: string; name?: string }>
  /** Every `asset.put` the editor sent, in order: the hash it got. */
  puts: string[]
  /** Whether the next `open` serves the asset store (on by default). */
  servesAssets: boolean
  /**
   * The person's next choices of a workspace file (`host/pick`), one a time; none left is a cancel.
   * With a list, the next `open` also saves files the note makes beside it (KitFiles, no picker);
   * null (the default) serves neither.
   */
  picks: string[] | null
}

declare global {
  interface Window {
    workspaceHost: WorkspaceHost
  }
}

const opens: OpenRequest[] = []
const web: WorkspaceHost['web'] = new Map()
const fetched: string[] = []
const assets: WorkspaceHost['assets'] = new Map()
const puts: string[] = []
const hex = (bytes: ArrayBuffer) => [...new Uint8Array(bytes)].map((byte) => byte.toString(16).padStart(2, '0')).join('')

const status = document.getElementById('status') as HTMLElement
const frames: Record<Slot, HTMLIFrameElement> = { a: document.getElementById('kit-a') as HTMLIFrameElement, b: document.getElementById('kit-b') as HTMLIFrameElement }
const connections: Record<Slot, KitConnection | null> = { a: null, b: null }
/**
 * Each frame's `about:blank` from `close`, loaded (or a second gone by). `open` navigates only
 * after it: WebKit may otherwise finish the blank page after the kit's and leave the frame blank,
 * so the kit never announces itself.
 */
const blanked: Record<Slot, Promise<void>> = { a: Promise.resolve(), b: Promise.resolve() }
const files = new Map<string, File>()
const kdmStates = new Map<string, StoredKdmState>()
const encode = (text: string) => new TextEncoder().encode(text).buffer as ArrayBuffer
let relays: Array<() => void> = []
/** The last presence each frame shared, and whether presence goes to the other frame (`coEdit`). */
const presences: Record<Slot, KitPresence | null> = { a: null, b: null }
let sharing = false
const PEOPLE: Record<Slot, { name: string; color: string }> = { a: { name: 'Person A', color: '#e11d48' }, b: { name: 'Person B', color: '#2563eb' } }
const other = (slot: Slot): Slot => (slot === 'a' ? 'b' : 'a')
/** Tells `to` what the other frame's person shares, as a sync server's `presence/peers` would. */
function sharePresence(to: Slot) {
  const from = other(to)
  const presence = presences[from]
  if (!sharing || !connections[from]) return
  connections[to]?.peersChanged(presence ? [{ principal: `person-${from}`, ...PEOPLE[from], ...presence }] : [])
}

async function relay(from: KitConnection, to: KitConnection) {
  const since = await to.kdmState.version()
  const { changes, blobs } = await from.kdmState.exportChanges(since)
  if (changes.byteLength) await to.kdmState.importChanges(changes, blobs)
}

const host: WorkspaceHost = {
  files,
  opens,
  web,
  fetched,
  assets,
  puts,
  servesAssets: true,
  picks: null,
  kdmStates,
  connection: (slot = 'a') => connections[slot],
  write: (path, text) => {
    files.set(path, { bytes: encode(text), version: (files.get(path)?.version ?? 0) + 1 })
  },
  text: (path) => new TextDecoder().decode(new Uint8Array(files.get(path)?.bytes ?? new ArrayBuffer(0))),
  close: (slot = 'a') => {
    connections[slot]?.close()
    connections[slot] = null
    presences[slot] = null
    sharing = false
    const frame = frames[slot]
    blanked[slot] = new Promise((resolve) => {
      const timer = window.setTimeout(resolve, 1000)
      frame.addEventListener(
        'load',
        () => {
          window.clearTimeout(timer)
          resolve()
        },
        { once: true },
      )
    })
    frame.src = 'about:blank'
  },
  coEdit: () => {
    for (const stop of relays) stop()
    const a = connections.a
    const b = connections.b
    if (!a || !b) return
    relays = [a.kdmState.onChanged(() => void relay(a, b)), b.kdmState.onChanged(() => void relay(b, a))]
    sharing = true
    sharePresence('a')
    sharePresence('b')
  },
  presences,
  leases: [], notices: [], requests: [],
  open: async (path, slot = 'a', readOnly = false) => {
    connections[slot]?.close()
    const file = files.get(path)
    if (!file) throw new Error(`${path} is not in the workspace`)
    await blanked[slot]
    frames[slot].src = `../index.html?${Date.now()}`
    status.textContent = `opening ${path}…`
    connections[slot] = await mountKit(frames[slot], {
      origin: location.origin,
      liveEditing: location.search.includes('live'),
      host: { name: 'Workspace test host', version: '1' },
      document: { path, readOnly, name: path.split('/').pop() ?? path, bytes: file.bytes.slice(0), version: String(file.version) },
      theme: { colorScheme: 'light', tokens: { '--kit-primary': '#5645d4' } },
      locale: 'en-US',
      shortcuts: [],
      ...(host.picks && {
        files: { storage: memoryFilesStorage(files, () => path.split('/').slice(0, -1).join('/')), kit: manifest.id, principal: `person-${slot}`, manifest: manifest.files },
      }),
      handlers: {
        ...(host.picks && { pick: () => ({ path: host.picks?.shift() ?? null }) }),
        // The asset store, in this page's memory: what Kition keeps in the workspace's `.kition/objects/`.
        ...(host.servesAssets && {
          services: {
            'asset.put': async ({ bytes, mime, name }: { bytes: ArrayBuffer; mime: string; name?: string }) => {
              const hash = hex(await crypto.subtle.digest('SHA-256', bytes))
              if (!assets.has(hash)) assets.set(hash, { bytes: bytes.slice(0), mime, ...(name ? { name } : {}) })
              puts.push(hash)
              return { hash }
            },
            'asset.get': ({ hash }: { hash: string }) => {
              const found = assets.get(hash)
              return { asset: found ? { bytes: found.bytes.slice(0), mime: found.mime } : null }
            },
          },
        }),
        read: ({ path: wanted }) => {
          const found = files.get(wanted)
          if (!found) throw new Error(`${wanted} is not in the workspace`)
          return { bytes: found.bytes.slice(0), version: String(found.version), size: found.bytes.byteLength }
        },
        stamp: ({ path: wanted }) => ({ version: files.has(wanted) ? String(files.get(wanted)!.version) : null }),
        write: ({ path: wanted, bytes }) => {
          const version = (files.get(wanted)?.version ?? 0) + 1
          files.set(wanted, { bytes, version })
          return { path: wanted, version: String(version) }
        },
        kdmStateRead: ({ path: wanted }) => kdmStates.get(wanted) ?? null,
        kdmStateWrite: ({ path: wanted, ...stored }) => {
          kdmStates.set(wanted, stored)
        },
        changed: () => {},
        notify: notice => host.notices.push(notice.title),
        ...(location.search.includes('live') && { leases: {
          list: () => host.leases,
          acquire: ({ scope }) => {
            host.requests.push(scope)
            const lease = host.leases.find(entry => entry.scope === scope)
            if (lease) throw new KitRpcError(-32000, 'held', { reason: 'held', lease })
            return { lease: null }
          },
          release: () => {},
        } }),
        presence: (presence) => {
          presences[slot] = presence
          sharePresence(other(slot))
        },
        // Opening (KitLinks 1.0 section 5): every request is kept; a file the workspace does not
        // have is `not-found` unless the request asks to create it, which makes an empty note.
        open: async (params) => {
          opens.push({ method: 'host/open', params })
          const target = resolveLink(params.link, path, files)
          if (!target) throw new KitRpcError(-32000, 'the link is not in the workspace', { reason: 'not-found' })
          if (!target.exists) {
            if (!params.create) throw new KitRpcError(-32000, `${target.path} not found`, { reason: 'not-found' })
            files.set(target.path, { bytes: encode(''), version: 1 })
          }
          return { opened: true }
        },
        openUrl: async (params) => {
          opens.push({ method: 'host/openUrl', params })
          return { opened: true }
        },
        // Pictures pasted by their web address (section 7l), from this host's own little web.
        fetchImage: async ({ url }) => {
          fetched.push(url)
          const picture = web.get(url)
          if (!picture) throw new KitRpcError(-32000, `${url} could not be downloaded`, { reason: 'io-error' })
          await picture.ready
          return { bytes: picture.bytes.slice(0), mime: picture.mime }
        },
      },
    })
    status.textContent = `${path} open in ${slot}`
  },
}
window.workspaceHost = host
status.textContent = 'ready'
