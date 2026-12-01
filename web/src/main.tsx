import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, defineKitUi, type HostConnection } from '@kition/sdk/editor'
import '@kition/sdk/editor/styles.css'
import './app.css'
import { App } from './App'
import { LINE_ENDINGS, noteMenus } from './menus'
import { CATALOGS } from './strings'
import manifest from '../../kit.json'
import './commandIcons'

/**
 * Every element this editor draws besides engine commands: its menus (the File menu's own row
 * among them; the File menu is kit-editor's `fileTab`), panels, and controls (Kit UI protocol
 * section 9). `panel:comments` is the frame's comments panel (`CommentMarks.tsx` names it).
 */
const KIT_UI = defineKitUi({
  menus: [{ path: ['File'], label: LINE_ENDINGS.label, command: LINE_ENDINGS.command }, ...noteMenus(createKitStrings(CATALOGS, 'en-US'))],
  tools: [],
  panels: [
    { id: 'panel:outline', label: 'outline' },
    { id: 'panel:comments', label: 'comments' },
  ],
  tabs: [],
  groups: [],
  controls: [],
})

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

/** The types of the files the note exports (kit.json `exports`), by extension. */
const EXPORT_TYPES: Record<string, string> = Object.fromEntries(manifest.exports.map((entry) => [entry.extension, entry.mime]))

/**
 * An exported file beside the note (the export dialog's default destination, KitCommon CM-F11) is a
 * new file the host creates with its type (KitFiles `files/create`) when the host serves files, as
 * the note's exports always were; else the host's export write.
 */
function exportThroughKitFiles(host: HostConnection) {
  const write = host.exportFile
  host.exportFile = async (path, bytes) => {
    if (!host.kitFiles.served) return write(path, bytes)
    const name = path.split('/').pop() ?? path
    const mime = EXPORT_TYPES[name.slice(name.lastIndexOf('.') + 1).toLowerCase()]
    const created = await host.kitFiles.create(name, mime ? { mime } : {})
    await host.kitFiles.write(created.handle, bytes)
    return created.name
  }
}

// `replica`: the host keeps the note's replica with its file, so comments (which never go into the
// `.md`), version history, and co-editing follow the note (Kit UI protocol section 7); other
// people's changes come in through `replica/import` and show at once. `presence`: the person's
// caret and selection are shared, and the others' drawn (section 7e).
// `comment-anchors`: with a host that keeps comment threads itself (section 7k), a new thread on the
// selection is the host's (`comment.create`) and the note marks the threads the host shows.
// `exports`: the formats of the export dialog (KitCommon CM-F4), whose answers carry `data`.
// `brand` is Kition's purple (`ui.brand`); the editor opens in the Menus display mode (`ui.display`).
void connectHost({
  id: 'kit.note',
  version: manifest.version,
  capabilities: ['ai', 'replica', 'lease', 'presence', 'history-authors', 'comment-anchors'],
  ui: KIT_UI,
  brand: manifest.ui.brand,
  display: manifest.ui.display,
  exports: manifest.exports,
  exportData: manifest.agent.export.data,
}).then((host) => {
  window.clearTimeout(alone)
  exportThroughKitFiles(host)
  // No StrictMode: its doubled effects would open the note twice, in two engine workers.
  root.render(<App host={host} />)
})
