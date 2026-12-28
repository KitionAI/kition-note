// KitCommon 1.0 in the Note editor, on its sample through the development host:
// node tests/common.mjs [chromium|webkit]. First kition-base's shared editor test
// (`checkCommonEditor`, `@kition/base/dev-host/common-smoke`): the status bar, File ▸ Export and
// the export dialog with the two formats of `exports` (Cancel before Export), the File menu's rows in
// their order, the comments button and Mod+Alt+M's new thread, the command palette, and the find bar
// on Mod+F. Then the note's own: the File menu holds Export ▸ (one row per format), Line endings…
// and Properties…; File ▸ Properties… shows the note's facts; the Edit menu has Find… and Replace…,
// and Insert New Comment; the context menu starts with Cut, Copy and Paste.
// Prints PASS or FAIL per step. Needs the engine and fonts built into public/ (pnpm run engine).
// Run it with no HTTP proxy set: the dev server is on loopback.
import { readFileSync } from 'node:fs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { host } from './canvasHelpers.mjs'
import { checkCommonEditor } from '@kition/base/dev-host/common-smoke'

// Playwright's WebKit reports a Mac on every operating system unless told not to (see modes.mjs).
process.env.PLAYWRIGHT_NO_UA_PLATFORM = '1'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
const which = process.argv[2] === 'webkit' ? 'webkit' : 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${manifest.id} ${name}${detail ? ` - ${detail}` : ''}`)
}
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } })
  await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
  const page = await context.newPage()
  page.setDefaultTimeout(10000)
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?modes=menus&locale=en-US`)
  // The note is open once the host holds its connection: the status line says " open in " in the same
  // step, and the first change of the revision replaces it before a frame may be drawn (canvas.mjs).
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: 90000 })
  const kit = await (await page.waitForSelector('#kit')).contentFrame()
  await kit.locator('[data-testid="note-canvas"] canvas').first().waitFor({ state: 'attached', timeout: 30000 })
  const results = await checkCommonEditor(kit, { exports: manifest.exports.length, comments: true, find: true })
  for (const result of results) step(result.step, result.ok, result.detail)
  await kit.locator('.kui-app').first().press('Escape')

  const menuRows = async () => (await kit.locator('.kui-popover [role="menuitem"]').allTextContents()).map((text) => text.replace(/(Cmd|Ctrl|⌘|⇧|⌥).*$/, '').trim())
  const openMenu = async (name) => {
    await kit.locator(`.kui-frame-top [data-kit-ui-id="menu:${name}"]`).first().click()
    await kit.locator('.kui-popover [role="menuitem"]').first().waitFor()
    return menuRows()
  }

  // The File menu: Export ▸ (the note has two formats), the note's Line endings…, Properties….
  const file = await openMenu('File')
  const at = (label) => file.findIndex((row) => row.startsWith(label))
  const exportAt = file.indexOf('Export')
  step('file-menu-rows', exportAt >= 0 && exportAt < at('Line endings…') && at('Line endings…') < at('Properties…'), file.join(', '))
  await kit.locator('.kui-popover [role="menuitem"]', { hasText: 'Properties…' }).first().click()
  const fact = kit.getByTestId('note-properties-fact-0')
  // (The note's own properties block, its front matter, is `note-properties` too: the dialog's facts are read by their ids.)
  const facts = await fact.waitFor({ state: 'visible' }).then(async () => (await kit.locator('[data-testid^="note-properties-fact-"]').allTextContents()).join(' '), () => '')
  step('properties', /Words/.test(facts ?? '') && /Characters/.test(facts ?? ''), `the facts: ${facts}`)
  await kit.locator('.kui-app').first().press('Escape')
  await fact.waitFor({ state: 'detached', timeout: 3000 }).catch(() => undefined)

  // Edit: Find… and Replace… under their shared labels; Insert: New Comment.
  const edit = await openMenu('Edit')
  step('edit-menu', ['Find…', 'Replace…'].every((label) => edit.some((row) => row.startsWith(label))), edit.join(', '))
  await kit.locator('.kui-app').first().press('Escape')
  const insert = await openMenu('Insert')
  step('insert-menu', insert.some((row) => row.startsWith('New Comment')), insert.join(', '))
  await kit.locator('.kui-app').first().press('Escape')

  // The context menu starts with Cut, Copy and Paste (CM-S4).
  // A right click on the sample's first paragraph ("A note is …").
  const run = (command, params = {}) => page.evaluate(async ([command, params]) => (await window.devHost.connection().ai.run([{ command, params }], false)).completed[0].result, [command, params])
  const text = (await run('text.read')).text
  const where = await host(page, 'select.where', { at: [...text.slice(0, text.indexOf('A note is'))].length + 2 })
  const [vx, vy, , , zoom] = (await kit.getByTestId('note-editor').getAttribute('data-view')).split(',').map(Number)
  const canvas = await kit.locator('[data-testid="note-canvas"] canvas').first().boundingBox()
  await page.mouse.click(canvas.x + (where.x - vx) * zoom + 2, canvas.y + (where.y + where.height / 2 - vy) * zoom, { button: 'right' })
  const menu = kit.getByTestId('note-context-menu')
  await menu.waitFor({ state: 'visible' }).catch(() => undefined)
  const first = (await menu.locator('[role="menuitem"]').allTextContents()).slice(0, 3).map((text) => text.replace(/(Cmd|Ctrl|⌘|⇧|⌥).*$/, '').trim())
  step('context-menu', first.join(',') === 'Cut,Copy,Paste', first.join(', '))
  await page.keyboard.press('Escape')

  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  step('ran to the end', false, error instanceof Error ? error.stack : String(error))
} finally {
  await browser.close()
  await server.close()
}
console.log(`${which}: ${failures ? `${failures} failed` : 'all passed'}`)
process.exit(failures ? 1 : 0)
