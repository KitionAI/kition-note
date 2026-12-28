// The note follows the host's color scheme, through the development host: node tests/scheme.mjs
// [chromium|webkit]. Opens a note with every kind of block in the dark scheme, checks that the
// engine paints its paper dark and that the canvas around it is the same color (no white sheet,
// no frame), then switches the host to light and back without a reload and checks that the note
// repaints each time and nothing moves. Every frame the engine paints from the open is checked:
// none is light (no white flash before the scheme reaches the engine). Then View > Document theme:
// the note light in a dark app and dark in a light one, the app's own parts unchanged, nothing
// written, the choice kept for the next note opened. Needs the engine and fonts built into public/ (pnpm run
// engine). SHOT=<dir> writes screenshots of both schemes there.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const shots = process.env.SHOT ?? null
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } })
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
// Every frame the engine paints, from the kit's first: kit-editor puts each into a canvas
// (putImageData). Kept per frame: its size and its shares of light paper and of dark paper.
await context.addInitScript(() => {
  if (window === window.top) return
  const frames = []
  window.__noteFrames = frames
  const put = CanvasRenderingContext2D.prototype.putImageData
  CanvasRenderingContext2D.prototype.putImageData = function (image, ...rest) {
    const { data, width, height } = image
    let light = 0
    let dark = 0
    let seen = 0
    for (let at = 0; at < data.length; at += 4 * 7) {
      if (data[at + 3] === 0) continue
      seen += 1
      if (data[at] >= 250 && data[at + 1] >= 250 && data[at + 2] >= 250) light += 1
      else if (Math.abs(data[at] - 30) <= 3 && Math.abs(data[at + 1] - 30) <= 3 && Math.abs(data[at + 2] - 30) <= 3) dark += 1
    }
    frames.push({ width, height, light: seen ? light / seen : 0, dark: seen ? dark / seen : 0 })
    return put.call(this, image, ...rest)
  }
})
const page = await context.newPage()
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}

// The engine's papers (crates/view/view/src/theme.rs) and app.css's `--note-paper`.
const PAPER = { light: [255, 255, 255], dark: [30, 30, 30] }
const NOTE = [
  '---',
  'title: Launch',
  'tags: [plan, review]',
  'done: true',
  '---',
  '# Launch notes',
  '',
  'Some **bold**, *emphasis*, `inline code`, a [link](https://kition.ai), a #tag, ==highlighted== and ==🔵blue== text, and math $E = mc^2$.',
  '',
  '## Tasks',
  '',
  '- [ ] Write the brief',
  '- [x] Book the room',
  '- A list item',
  '  - nested under it',
  '1. First',
  '2. Second',
  '',
  '> A quote that is long enough to wrap onto a second row of the column so the bar runs along both rows.',
  '',
  '> [!note] A note',
  '> With a body.',
  '> > [!warning] Nested',
  '> > Inside the note.',
  '',
  '> [!tip] A tip',
  '> Good advice.',
  '',
  '```rust',
  'fn main() {',
  '    // A comment',
  '    let answer = 42;',
  '    println!("hi {answer}");',
  '}',
  '```',
  '',
  '| Name | Owner |',
  '| --- | --- |',
  '| Brief | Ana |',
  '',
  '$$',
  '\\int_0^1 x^2 \\, dx = \\frac{1}{3}',
  '$$',
  '',
  '```mermaid',
  'graph LR; A[Start] --> B[Done]',
  '```',
  '',
  '---',
  '',
  'The end.',
  '',
].join('\n')

const kit = () => page.frames().find((frame) => frame !== page.mainFrame())
const canvas = () => kit().locator('[data-testid="note-canvas"] canvas').first()

/** The colors at points of the page (CSS pixels), from a screenshot of it. */
async function colorsAt(points) {
  const png = (await page.screenshot()).toString('base64')
  return page.evaluate(
    async ([png, points]) => {
      const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob())
      const board = new OffscreenCanvas(bitmap.width, bitmap.height)
      const context = board.getContext('2d')
      context.drawImage(bitmap, 0, 0)
      const scale = bitmap.width / window.innerWidth
      return points.map(([x, y]) => [...context.getImageData(Math.round(x * scale), Math.round(y * scale), 1, 1).data.slice(0, 3)])
    },
    [png, points],
  )
}
const near = (a, b, by = 3) => a.every((value, index) => Math.abs(value - b[index]) <= by)

/** Points on the canvas: the margin beside the column (the note's paper) and the canvas's corner. */
async function paperPoints() {
  const box = await canvas().boundingBox()
  const frame = await kit().frameElement().then((element) => element.boundingBox())
  // The canvas's top left corner, and a point in the left margin a third of the way down.
  return [
    [box.x + 4, box.y + 4],
    [box.x + 12, box.y + box.height / 3],
    [box.x + box.width - 20, box.y + box.height - 8],
    [frame.x + 2, box.y + box.height / 2],
  ]
}

async function paints(scheme) {
  const points = await paperPoints()
  return until(async () => (await colorsAt(points.slice(0, 3))).every((color) => near(color, PAPER[scheme])), 60)
}

/** Screenshots of the note's top and of the rest below it, for a person to look at. */
async function shoot(name) {
  if (!shots) return
  await page.screenshot({ path: `${shots}/${name}-top-${which}.png` })
  const box = await canvas().boundingBox()
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.wheel(0, 780)
  await page.waitForTimeout(1200)
  await page.screenshot({ path: `${shots}/${name}-below-${which}.png` })
  await page.mouse.wheel(0, -780)
  await page.waitForTimeout(600)
}

const where = () => page.evaluate(async () => (await window.devHost.connection().ai.run([{ command: 'select.where', params: { at: 200 } }], false, { origin: 'system' })).completed[0].result)

try {
  await page.goto(`${origin}/dev.html?locale=en-US&scheme=dark`)
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: 90000 })
  // Once open, the status line names the note; it may already say the revision a view change moved.
  await page.evaluate(async (text) => window.devHost.open('Scheme.md', new TextEncoder().encode(text).buffer), NOTE)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.startsWith('Scheme.md'), null, { timeout: 90000 })
  step('opens the note on the engine canvas', await until(async () => (await canvas().count()) > 0, 300))
  // Opened in a dark host, the note's first painted frame is already dark: no light paper shows
  // for a frame before the scheme reaches the engine.
  await until(async () => (await kit().evaluate(() => window.__noteFrames.length)) > 0, 100)
  const frames = await kit().evaluate(() => window.__noteFrames)
  const lit = frames.filter((frame) => frame.light > 0.2)
  step('the first frame painted is dark', frames.length > 0 && frames[0].dark > 0.5, JSON.stringify(frames.slice(0, 3)))
  step('no frame painted from the open is light', frames.length > 0 && lit.length === 0, `${lit.length} of ${frames.length}: ${JSON.stringify(lit.slice(0, 3))}`)
  step('the host marks the editor dark', (await kit().evaluate(() => document.documentElement.dataset.colorScheme)) === 'dark')
  step('the note paints its paper dark', await paints('dark'), JSON.stringify(await colorsAt(await paperPoints())))
  const backdrop = await kit().evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--kit-canvas').trim())
  const paper = await kit().evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--note-paper').trim())
  step('the canvas backdrop is the dark paper', backdrop === paper && paper === '#1e1e1e', `${backdrop} / ${paper}`)
  // Diagrams and overlays settle.
  await page.waitForTimeout(1500)
  const placed = await where()
  await shoot('note-dark')

  await page.evaluate(() => window.devHost.setScheme('light'))
  step('switched live to light, the note repaints white', await paints('light'), JSON.stringify(await colorsAt(await paperPoints())))
  step('the canvas backdrop is the light paper', (await kit().evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--kit-canvas').trim())) === '#ffffff')
  step('nothing moves', JSON.stringify(await where()) === JSON.stringify(placed), `${JSON.stringify(await where())} vs ${JSON.stringify(placed)}`)
  await page.waitForTimeout(1500)
  await shoot('note-light')

  await page.evaluate(() => window.devHost.setScheme('dark'))
  step('and back to dark', await paints('dark'), JSON.stringify(await colorsAt(await paperPoints())) + (await kit().evaluate(() => document.documentElement.dataset.colorScheme)))

  // The document area alone (View > Document theme): the note light in the dark app. The app's own
  // parts stay dark, nothing moves, nothing is written into the note, and its diagrams follow.
  const choose = async (theme) => {
    await kit().getByTestId('note-menu-View').click()
    await kit().locator('[data-kit-ui-id="menu:View/Document theme"]').hover()
    await kit().getByTestId(`note-control-document-theme-${theme}`).click()
  }
  const chosen = async () => {
    await kit().getByTestId('note-menu-View').click()
    await kit().locator('[data-kit-ui-id="menu:View/Document theme"]').hover()
    const rows = {}
    for (const theme of ['app', 'light', 'dark']) rows[theme] = await kit().getByTestId(`note-control-document-theme-${theme}`).getAttribute('aria-checked')
    // Closed again (Escape closes one menu at a time).
    for (let i = 0; i < 4 && (await kit().getByRole('menu').count()) > 0; i += 1) {
      await page.keyboard.press('Escape')
      await page.waitForTimeout(50)
    }
    return Object.entries(rows).filter(([, on]) => on === 'true').map(([theme]) => theme).join()
  }
  const appScheme = () => kit().evaluate(() => document.documentElement.dataset.colorScheme)
  const appBar = () => kit().locator('.kui-frame-top').evaluate((top) => [getComputedStyle(top).backgroundColor, getComputedStyle(top).color].join(' '))
  const written = () => page.evaluate(async () => {
    const connection = window.devHost.connection()
    const answer = await connection.ai.run([{ command: 'text.read', params: {} }], false, { origin: 'system' })
    return { text: answer.completed[0].result.text, dirty: (await connection.state()).dirty }
  })
  step('the document theme is the app\'s at first', (await chosen()) === 'app', await chosen())
  const darkBar = await appBar()
  const before = await written()
  const spot = await where()
  await choose('light')
  step('Document theme > Light paints the note white in a dark app', await paints('light'), JSON.stringify(await colorsAt(await paperPoints())))
  step('the app around it stays dark', (await appScheme()) === 'dark' && (await appBar()) === darkBar, `${await appScheme()} ${await appBar()} vs ${darkBar}`)
  step('nothing moves for it', JSON.stringify(await where()) === JSON.stringify(spot), `${JSON.stringify(await where())} vs ${JSON.stringify(spot)}`)
  step('and nothing is written into the note', JSON.stringify(await written()) === JSON.stringify(before) && before.dirty === false, JSON.stringify(await written()).slice(-40))
  step('the menu checks the choice', (await chosen()) === 'light', await chosen())
  // The next note opened is light from its first frame, in the app that is still dark.
  await page.reload()
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: 90000 })
  await page.evaluate(async (text) => window.devHost.open('Scheme.md', new TextEncoder().encode(text).buffer), NOTE)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.startsWith('Scheme.md'), null, { timeout: 90000 })
  await until(async () => (await kit().evaluate(() => window.__noteFrames.length)) > 0, 300)
  step('the next note opened keeps it', (await appScheme()) === 'dark' && (await paints('light')), JSON.stringify(await colorsAt(await paperPoints())))
  const kept = await kit().evaluate(() => window.__noteFrames)
  step('from its first frame', kept.length > 0 && kept[0].light > 0.5 && kept.every((frame) => frame.dark <= 0.2), JSON.stringify(kept.slice(0, 3)))
  // The other way round: a dark note in a light app; and back to the app's.
  await page.evaluate(() => window.devHost.setScheme('light'))
  await until(async () => (await appScheme()) === 'light')
  await choose('dark')
  step('Document theme > Dark paints the note dark in a light app', (await paints('dark')) && (await appScheme()) === 'light' && (await appBar()) !== darkBar, JSON.stringify(await colorsAt(await paperPoints())))
  await choose('app')
  step('Same as the app follows the app again', await paints('light'), JSON.stringify(await colorsAt(await paperPoints())))
  await page.evaluate(() => window.devHost.setScheme('dark'))
  step('and its changes', await paints('dark'), JSON.stringify(await colorsAt(await paperPoints())))
  // A diagram is drawn for the note's paper: its lines light in the dark app, dark once the note is light.
  const FLOW = '# Flow\n\n```mermaid\ngraph LR; A[Start] --> B[Done]\n```\n\nThe end.\n'
  await page.evaluate(async (text) => window.devHost.open('Flow.md', new TextEncoder().encode(text).buffer), FLOW)
  const line = () => kit().locator('.note-diagram-svg svg g.edge path').first().evaluate((path) => {
    const [r, g, b] = getComputedStyle(path).stroke.match(/[\d.]+/g).map(Number)
    return Math.round((r + g + b) / 3)
  }, null, { timeout: 1000 })
  step('a diagram is drawn for the dark paper', await until(async () => (await line()) > 160, 300), String(await line().catch(() => 'none')))
  await choose('light')
  step('and for the light one in a light note', await until(async () => (await line()) < 100), String(await line().catch(() => 'none')))
  await choose('app')
  step('no page errors', errors.length === 0, errors.join('; '))
} catch (error) {
  step('runs', false, error instanceof Error ? error.stack : String(error))
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
