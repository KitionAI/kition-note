/**
 * The host of tests/comments-by-hand.mjs: one note in one frame, the file and its KDM state kept in
 * this page's memory as a workspace keeps them (capability `kdm-state`: the note's own comment
 * threads live there and come back on reopen), and the person's role: `editor`, `commenter` (the
 * note read-only, comments allowed) or `viewer` (neither). The note keeps its threads itself: this
 * host serves no `comment.create` and shows no threads of its own. Never shipped: the package
 * builds `index.html` and `dev.html` only.
 */
import { mountKit, type KitConnection, type StoredKdmState } from '@kition/sdk/host'

type Role = 'editor' | 'commenter' | 'viewer'

type ByHandHost = {
  /** Writes `text` to `path` as another program would (a new version). */
  write: (path: string, text: string) => void
  text: (path: string) => string
  version: (path: string) => number
  /** Opens `path` as `role`, with the KDM state kept from its last save. */
  open: (path: string, role?: Role) => Promise<void>
  connection: () => KitConnection | null
  kdmStates: Map<string, StoredKdmState>
}

declare global {
  interface Window {
    byHandHost: ByHandHost
  }
}

const frame = document.getElementById('kit') as HTMLIFrameElement
const status = document.getElementById('status') as HTMLElement
const files = new Map<string, { bytes: ArrayBuffer; version: number }>()
const kdmStates = new Map<string, StoredKdmState>()
let connection: KitConnection | null = null

const host: ByHandHost = {
  kdmStates,
  connection: () => connection,
  write: (path, text) => {
    files.set(path, { bytes: new TextEncoder().encode(text).buffer as ArrayBuffer, version: (files.get(path)?.version ?? 0) + 1 })
  },
  text: (path) => new TextDecoder().decode(new Uint8Array(files.get(path)?.bytes ?? new ArrayBuffer(0))),
  version: (path) => files.get(path)?.version ?? 0,
  open: async (path, role = 'editor') => {
    connection?.close()
    connection = null
    const file = files.get(path)
    if (!file) throw new Error(`${path} is not in the workspace`)
    frame.src = `../index.html?${Date.now()}`
    status.textContent = `opening ${path}…`
    connection = await mountKit(frame, {
      origin: location.origin,
      host: { name: 'By-hand test host', version: '1' },
      document: {
        path,
        name: path.split('/').pop() ?? path,
        bytes: file.bytes.slice(0),
        version: String(file.version),
        ...(role === 'editor' ? {} : { readOnly: true }),
        comments: { me: 'person-1', name: 'Person One', canComment: role !== 'viewer', othersReadOnly: false },
      },
      theme: { colorScheme: 'light', tokens: { '--kit-primary': '#5645d4' } },
      locale: 'en-US',
      shortcuts: [],
      handlers: {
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
      },
    })
    status.textContent = `${path} open as ${role}`
  },
}
window.byHandHost = host
status.textContent = 'ready'
