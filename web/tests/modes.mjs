// The note editor in each display mode (kit-editor's EditorFrame: Menus and Classic), through the
// development host: node tests/modes.mjs [chromium|webkit]
// kition-sdk's mode smoke (`@kition/base/dev-host/mode-smoke`), then: the note opens in Menus;
// Classic opens on Format, a Markdown editor's toolbar: headings, bold, italic, strikethrough,
// inline code, lists, task list, quote, link, table, code block. In both modes the top bar names no
// file: File comes first in it.
// Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runModeSmoke } from '@kition/base/dev-host/mode-smoke'

// Playwright's WebKit reports a Mac (navigator.platform MacIntel, from its Safari user agent) on
// every operating system, so on Linux the editor (kit-editor's isMac) waits for Cmd shortcuts
// while ControlOrMeta presses Ctrl. Without the override the page reports the platform it runs on,
// which is what ControlOrMeta follows.
process.env.PLAYWRIGHT_NO_UA_PLATFORM = '1'

const browserType = process.argv[2] === 'webkit' ? webkit : chromium
const config = new URL('../vite.config.ts', import.meta.url).pathname
await runModeSmoke({ kit: 'kit.note', config, browser: browserType, createServer })

// The note opens in Menus (kit.json `ui.display`). Classic, chosen, opens on Format, whose ribbon
// is the Markdown toolbar (FormatRibbon).
const FORMAT_ROW = ['format.heading1', 'format.heading2', 'format.heading3', 'format.bold', 'format.italic', 'format.strike', 'format.code', 'list.bullet', 'list.numbered', 'list.task', 'format.quote', 'format.link', 'table.insert', 'codeBlock.insert']
const MIN_ENABLED = 12
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} kit.note ${name}${detail ? ` - ${detail}` : ''}`)
}
const server = await createServer({ configFile: config, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await browserType.launch()

/** Opens dev.html (`query` after `locale`) at 1440 px; returns the page, the kit's frame and the page's errors. */
async function open(query) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  const page = await context.newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?locale=en-US${query}`)
  // The note is open once the host holds its connection: the status line says " open in " in the same
  // step, and the first change of the revision replaces it before a frame may be drawn (canvas.mjs).
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: 90000 })
  const frame = page.frameLocator('#kit')
  await frame.locator('.kui-frame-top [role="tab"], .kui-frame-top .kui-menu-bar-item').first().waitFor({ state: 'attached', timeout: 10000 }).catch(() => undefined)
  return { context, frame, app: frame.locator('.kui-app'), errors }
}

/**
 * The host's own tab names the document: the top bar has no title, and its first control shown
 * (in the bar's first part) is File, `fileId` being its test id in the mode shown.
 */
async function checkBar(frame, name, fileId) {
  const bar = await frame.locator('.kui-frame-top').evaluate((top) => {
    const shown = [...top.querySelectorAll('button, [role="tab"], a, input')].filter((element) => element.getClientRects().length > 0 && !element.closest('[aria-hidden="true"]'))
    const first = shown[0]
    return {
      titles: top.ownerDocument.querySelectorAll('.kui-frame-title, [data-testid="note-title"]').length,
      first: first?.getAttribute('data-testid') ?? first?.outerHTML.slice(0, 80) ?? null,
      label: first?.textContent?.trim() ?? null,
      leading: Boolean(first && top.firstElementChild?.contains(first)),
    }
  })
  step(`${name}: the top bar shows no file name, and File comes first`, bar.titles === 0 && bar.first === fileId && bar.label === 'File' && bar.leading, JSON.stringify(bar))
}

try {
  {
    const { context, frame, app, errors } = await open('')
    step('menus 1440: the editor opens in Menus', (await app.getAttribute('data-mode')) === 'menus', String(await app.getAttribute('data-mode')))
    await checkBar(frame, 'menus 1440', 'note-menu-File')
    step('menus 1440: no page errors', errors.length === 0, errors.join('; '))
    await context.close()
  }
  {
    const { context, frame, app, errors } = await open('&modes=classic,menus')
    await frame.getByTestId('note-cmd-format.bold').waitFor({ state: 'visible', timeout: 10000 }).catch(() => undefined)
    step('classic 1440: the editor shows Classic', (await app.getAttribute('data-mode')) === 'classic', String(await app.getAttribute('data-mode')))
    await checkBar(frame, 'classic 1440', 'ribbon-tab-File')
    const missing = []
    let enabled = 0
    for (const command of FORMAT_ROW) {
      const button = frame.getByTestId(`note-cmd-${command}`)
      if ((await button.count()) !== 1 || !(await button.isVisible())) missing.push(command)
      else if (await button.isEnabled()) enabled += 1
    }
    step('classic 1440: the Format ribbon shows the Markdown toolbar', missing.length === 0, missing.join(', '))
    step(`classic 1440: at least ${MIN_ENABLED} of the toolbar's buttons are enabled`, enabled >= MIN_ENABLED, `${enabled} enabled`)
    step('classic 1440: no page errors', errors.length === 0, errors.join('; '))
    await context.close()
  }
} catch (error) {
  step('the top bar and Format toolbar checks ran to the end', false, error instanceof Error ? error.stack : String(error))
} finally {
  await browser.close()
  await server.close()
}
if (failures) process.exitCode = 1
