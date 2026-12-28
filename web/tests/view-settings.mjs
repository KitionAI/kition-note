// How a person looks at notes, kept for the next note and never written into one, through the
// development host: node tests/view-settings.mjs [chromium|webkit]. View > Outline is as it was left
// when another note opens (off at first; not in an editor too narrow for both), and as wide as its
// edge was dragged. View > Full width lets the text fill the editor, what is at the top of the view
// staying there. Needs the engine and fonts built into public/ (pnpm run engine).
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
  for (const shown of [first, other, next, narrow, last]) await shown.page.close()

  // The outline's right edge, dragged or moved with the keyboard; the width is kept.
  const wide = await open('Wide.md', PLAN)
  await wide.choose('outline')
  await until(async () => (await wide.outline.count()) === 1)
  const edge = (note) => note.kit.getByTestId('note-outline-edge')
  const widthOf = async (note) => Math.round((await note.outline.boundingBox()).width)
  const canvasWidth = async (note) => Math.round((await note.canvas.boundingBox()).width)
  const before = { outline: await widthOf(wide), canvas: await canvasWidth(wide) }
  const grip = await edge(wide).boundingBox()
  await wide.page.mouse.move(grip.x + grip.width / 2, grip.y + 200)
  await wide.page.mouse.down()
  await wide.page.mouse.move(grip.x + grip.width / 2 + 60, grip.y + 210, { steps: 4 })
  await wide.page.mouse.move(grip.x + grip.width / 2 + 120, grip.y + 210, { steps: 4 })
  await wide.page.mouse.up()
  step('dragging the outline\'s edge makes it wider', await until(async () => Math.abs((await widthOf(wide)) - before.outline - 120) <= 1), `${before.outline} -> ${await widthOf(wide)}`)
  step('and the note takes the rest', await until(async () => Math.abs(before.canvas - (await canvasWidth(wide)) - 120) <= 2), `${before.canvas} -> ${await canvasWidth(wide)}`)
  await wide.page.mouse.move(grip.x + 600, grip.y + 300)
  step('the edge stays where it was let go', Math.abs((await widthOf(wide)) - before.outline - 120) <= 1, String(await widthOf(wide)))
  await edge(wide).focus()
  await wide.page.keyboard.press('ArrowLeft')
  step('the arrow keys move it too', await until(async () => Math.abs((await widthOf(wide)) - before.outline - 104) <= 1), String(await widthOf(wide)))
  const again = await open('Again.md', PLAN)
  step('the next note\'s outline is as wide', await until(async () => Math.abs((await widthOf(again)) - before.outline - 104) <= 1), String(await widthOf(again)))
  await again.choose('outline')
  await wide.page.close()
  await again.page.close()

  // View > Full width: the text column fills the editor; readable lines at first.
  const paragraphs = Array.from({ length: 60 }, (_, index) => `Paragraph ${index}. ${'The quick brown fox jumps over the lazy dog while the five boxing wizards jump quickly. '.repeat(7).trim()}`)
  const LONG = `# Long\n\n\`\`\`mermaid\ngantt\n  title Plan\n  section A\n  Task :a1, 2024-01-01, 3d\n\`\`\`\n\n${paragraphs.join('\n\n')}\n`
  const long = await open('Long.md', LONG)
  const column = async (note) => (await note.run('diagram.view', { top: 0, bottom: 0 })).column
  const chart = async (note) => Number((await note.kit.locator('.note-diagram-svg > svg').first().getAttribute('viewBox'))?.split(' ')[2] ?? 0)
  step('the text keeps a readable width at first', (await column(long)) === 700 && !(await long.checked('full-width')), String(await column(long)))
  step('and its chart is as wide as it', await until(async () => Math.abs((await chart(long)) - 700) < 2, 120), String(await chart(long).catch(() => 0)))
  // Scrolled: the first paragraph that starts in view, and where it is in the view.
  const viewY = async () => Number((await long.kit.getByTestId('note-editor').getAttribute('data-view')).split(',')[1])
  const starts = paragraphs.map((_, index) => [...LONG.slice(0, LONG.indexOf(`Paragraph ${index}.`))].length)
  const area = await long.canvas.boundingBox()
  await long.page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
  await long.page.mouse.wheel(0, 5000)
  await until(async () => (await viewY()) > 4000)
  const inView = async (index) => (await long.run('select.where', { at: starts[index] })).y - (await viewY())
  let index = 0
  while (index < starts.length - 1 && (await inView(index)) < 0) index += 1
  const spot = await inView(index)
  await long.choose('full-width')
  step('View > Full width fills the editor', await until(async () => (await column(long)) === 1536), String(await column(long)))
  // Within a paragraph's height of it (its rows are fewer now); thousands of px away before.
  step('the paragraph at the top of the view stays there', await until(async () => Math.abs((await inView(index)) - spot) <= 170, 30), `paragraph ${index}: ${spot} -> ${await inView(index)}`)
  await long.page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
  await long.page.mouse.wheel(0, -20000)
  step('a chart is drawn as wide', await until(async () => Math.abs((await chart(long)) - 1536) < 2), String(await chart(long).catch(() => 0)))
  const longState = await long.page.evaluate(() => window.devHost.connection().state())
  step('the width is not written into the note', longState.dirty === false && (await long.run('text.read')).text === LONG, JSON.stringify(longState))
  const wider = await open('Wider.md', PLAN)
  step('the next note opens as wide', (await column(wider)) === 1536 && (await wider.checked('full-width')), String(await column(wider)))
  await wider.choose('full-width')
  step('turned off, the readable width is back', await until(async () => (await column(wider)) === 700), String(await column(wider)))
  step('in every note open', await until(async () => (await column(long)) === 700), String(await column(long)))
  step('no page errors', errors.length === 0, errors.join('; '))
} catch (error) {
  step('runs', false, error instanceof Error ? error.stack : String(error))
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
