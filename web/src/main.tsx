import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, defineKitUi } from '@kition/base/editor'
import '@kition/base/editor/styles.css'
import './app.css'
import { App } from './App'
import { RIBBON_GROUPS } from './FormatRibbon'
import { LINE_ENDINGS, noteMenus } from './menus'
import { CONTROLS, POPUPS } from './popups'
import { CATALOGS } from './strings'
import manifest from '../../kit.json'
import './commandIcons'

/**
 * Every element this editor draws besides engine commands: its menus (the File menu's own row
 * among them; the File menu is kit-editor's `fileTab`), its pop-up menus, the Format ribbon's
 * groups, panels, and controls (Kit UI protocol section 9). `panel:comments` is the frame's
 * comments panel.
 */
const KIT_UI = defineKitUi({
  menus: [{ path: ['File'], label: LINE_ENDINGS.label, command: LINE_ENDINGS.command }, ...noteMenus(createKitStrings(CATALOGS, 'en-US'))],
  popups: POPUPS,
  tools: [],
  panels: [
    { id: 'panel:outline', label: 'outline' },
    { id: 'panel:comments', label: 'comments' },
  ],
  tabs: [],
  groups: RIBBON_GROUPS,
  controls: CONTROLS,
})

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

// `kdm-state`: the host keeps the note's KDM state with its file, so comments (which never go into the
// `.md`), version history, and co-editing follow the note (Kit UI protocol section 7); other
// people's changes come in through `kdmState/import` and show at once. `presence`: the person's
// caret and selection are shared, and the others' drawn (section 7e).
// `comment-anchors`: with a host that keeps comment threads itself (section 7k), a new thread on the
// selection is the host's (`comment.create`) and the note marks the threads the host shows.
// `exports`: the formats of the export dialog (KitCommon CM-F4), whose answers carry `data`.
// `brand` is Kition's purple (`ui.brand`); the editor opens in the Menus display mode (`ui.display`).
// `ui-layout`: the menus, the pop-up menus and the quick access bar hold what the host's lists and
// the person's say (section 9a).
// `agent`: kit.json's `agent.editorOnly`, so an agent's `ai/run` through the editor is refused the
// commands and parameters kept for a person, as the headless kit refuses them.
void connectHost({
  id: 'kit.note',
  version: manifest.version,
  capabilities: ['ai', 'kdm-state', 'lease', 'presence', 'history-authors', 'comment-anchors', 'ui-layout'],
  ui: KIT_UI,
  brand: manifest.ui.brand,
  display: manifest.ui.display,
  exports: manifest.exports,
  exportData: manifest.agent.export.data,
  agent: manifest.agent,
}).then((host) => {
  window.clearTimeout(alone)
  // No StrictMode: its doubled effects would open the note twice, in two engine workers.
  root.render(<App host={host} />)
})
