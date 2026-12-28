// How a person looks at notes, kept for the next note and never written into one, through the
// development host: node tests/view-settings.mjs [chromium|webkit]. View > Outline is as it was left
// when another note opens (off at first; not in an editor too narrow for both). Needs the engine and
// fonts built into public/ (pnpm run engine).
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1600, height: 900 } })
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
const errors = []
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
  return false
}

const PLAN = '# Plan\n\nThe first words.\n\n## Goals\n\nMore words.\n\n## Risks\n\nThe last words.\n'

/** Opens `text` in a page of its own; answers its kit's frame and what the tests ask of it. */
async function open(name, text, viewport) {
  const page = await context.newPage()
  if (viewport) await page.setViewportSize(viewport)
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?locale=en-US`)
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: 90000 })
  await page.evaluate(async ([name, text]) => window.devHost.open(name, new TextEncoder().encode(text).buffer), [name, text])
  const kit = page.frameLocator('#kit')
  const run = (command, params = {}) =>
    page.evaluate(async ([command, params]) => (await window.devHost.connection().ai.run([{ command, params }], false, { origin: 'system' })).completed[0].result, [command, params])
  const canvas = kit.locator('[data-testid="note-canvas"] canvas').first()
  await until(async () => (await canvas.count()) > 0 && (await run('text.read')).text === text, 300)
  const choose = async (row) => {
    await kit.getByTestId('note-menu-View').click()
    await kit.getByTestId(`note-control-${row}`).click()
  }
  const checked = async (row) => {
    await kit.getByTestId('note-menu-View').click()
    const value = await kit.getByTestId(`note-control-${row}`).getAttribute('aria-checked')
    await page.keyboard.press('Escape')
    await until(async () => (await kit.getByRole('menu').count()) === 0, 20)
    return value === 'true'
  }
  return { page, kit, run, canvas, choose, checked, outline: kit.getByTestId('note-outline') }
}

try {
  const first = await open('Plan.md', PLAN)
  step('a note opens without its outline at first', (await first.outline.count()) === 0 && !(await first.checked('outline')))
  const other = await open('Other.md', '# Other\n\nWords.\n')
  await first.choose('outline')
  step('View > Outline shows it', await until(async () => (await first.kit.getByTestId('note-outline-row').allTextContents()).join('|') === 'Plan|Goals|Risks'))
  const next = await open('Next.md', '# Next\n\n## Part\n')
  step('the next note opens with its outline', await until(async () => (await next.kit.getByTestId('note-outline-row').allTextContents()).join('|') === 'Next|Part'), String(await next.outline.count()))
  step('and View > Outline is checked', await next.checked('outline'))
  step('a note already open stays as it is', (await other.outline.count()) === 0)
  const state = await next.page.evaluate(() => window.devHost.connection().state())
  step('nothing is written into the note', state.dirty === false && (await next.run('text.read')).text === '# Next\n\n## Part\n', JSON.stringify(state))
  const narrow = await open('Narrow.md', PLAN, { width: 600, height: 900 })
  step('an editor too narrow for both opens without it', (await narrow.outline.count()) === 0)
  await next.choose('outline')
  await until(async () => (await next.outline.count()) === 0)
  const last = await open('Last.md', PLAN)
  step('turned off, the note after it opens without it', (await last.outline.count()) === 0)
  step('no page errors', errors.length === 0, errors.join('; '))
} catch (error) {
  step('runs', false, error instanceof Error ? error.stack : String(error))
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
