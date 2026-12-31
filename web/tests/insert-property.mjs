// A new property from the menus: Insert > Property has a row for each type, the slash menu has one
// row, and the properties block asks for the name with the types beside it, in a note with no front
// matter too: node tests/insert-property.mjs [chromium|webkit]. Real keys and clicks through the
// development host. Prints PASS or FAIL per step; exits 1 on any FAIL. With PROPERTY_SHOTS=<folder>
// it also saves a picture of the menu and of the block.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { canvasReady, focusCanvas, kitFrame, primaryKey, selectChars } from './canvasHelpers.mjs'

const which = process.argv[2] ?? 'chromium'
const shots = process.env.PROPERTY_SHOTS
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } })
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
const page = await context.newPage()
const mod = await primaryKey(page)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${ok || !detail ? '' : ` - ${detail}`}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(50)
  }
  return false
}
const run = (command, params = {}) => page.evaluate(async ([command, params]) => (await window.devHost.connection().ai.run([{ command, params }], false)).completed[0].result, [command, params])
const text = async () => (await run('text.read')).text
const kit = () => kitFrame(page)
const name = () => kit().getByTestId('note-property-new-key')
/** Whether the keyboard is in `selector`. */
const focused = (selector) => kit().evaluate((selector) => Boolean(document.activeElement?.matches(selector)), selector)

/** Opens a note of its own, with the keyboard in it. */
async function open(file, content) {
  await page.evaluate(async ([file, content]) => window.devHost.open(file, new TextEncoder().encode(content).buffer), [file, content])
  await until(async () => (await canvasReady(page)) && (await text()) === content, 600)
  await focusCanvas(page)
}

/** Insert > Property > the row of `kind`. */
async function insert(kind) {
  await kit().getByTestId('note-menu-Insert').click()
  await kit().locator('[data-kit-ui-id="menu:Insert/Property"]').hover()
  const row = kit().getByTestId(`note-control-property-${kind}`)
  await row.waitFor()
  if (shots && kind === 'date') await page.screenshot({ path: `${shots}/menu.png` })
  await row.click()
  return until(async () => (await name().count()) === 1 && (await focused('[data-testid="note-property-new-key"]')))
}

/** Whether the name field is where the person sees it, inside the canvas. */
const inView = async () => {
  const field = await name().boundingBox()
  const canvas = await kit().locator('[data-testid="note-canvas"] canvas').first().boundingBox()
  return field.y >= canvas.y && field.y + field.height <= canvas.y + canvas.height
}

try {
  await page.goto(`${origin}/dev.html?locale=en-US`)
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: Number(process.env.OPEN_TIMEOUT ?? 90000) })

  // A long note with no front matter, read at its end.
  const LONG = `# Plan\n\n${Array.from({ length: 120 }, (_, index) => `Line ${index + 1}.\n\n`).join('')}`
  await open('Long.md', LONG)
  await selectChars(page, run, LONG.length)
  await kit().getByTestId('note-menu-Insert').click()
  await kit().locator('[data-kit-ui-id="menu:Insert/Property"]').hover()
  await kit().getByTestId('note-control-property-text').waitFor()
  const rows = await kit().locator('[data-testid^="note-control-property-"] .kui-menu-label, [data-testid^="note-control-property-"]').evaluateAll((items) => items.filter((item) => item.matches('button')).map((item) => item.getAttribute('data-testid').slice('note-control-property-'.length)))
  step('Insert > Property has a row for each type', rows.join() === 'text,list,tags,number,checkbox,date,datetime', rows.join())
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  step('Insert > Property > Date asks for a name, with the keyboard in it', await insert('date'))
  step('at the top of the note, which scrolls there', await until(inView))
  await page.keyboard.type('due')
  await page.keyboard.press('Enter')
  const today = await page.evaluate(() => { const now = new Date(); return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((part) => String(part).padStart(2, '0')).join('-') })
  step("the front matter is written with today's date", await until(async () => (await text()) === `---\ndue: ${today}\n---\n${LONG}`), JSON.stringify((await text()).slice(0, 60)))
  step('it shows as a date, with the keyboard in it', await until(() => focused('[data-key="due"] input[type="date"]')))

  // Tags: the name is given, and the first tag is typed next.
  await open('Tags.md', '# Tags\n')
  await insert('tags')
  step('Tags gives the name', (await name().inputValue()) === 'tags')
  await page.keyboard.press('Enter')
  await until(() => focused('[data-key="tags"] [data-testid="note-property-new"]'))
  await page.keyboard.type('work')
  await page.keyboard.press('Enter')
  step('a tag is typed right after', await until(async () => (await text()) === '---\ntags: [work]\n---\n# Tags\n'), JSON.stringify(await text()))

  // The block's own Add property: the types beside the name.
  await kit().getByTestId('note-properties-add').click()
  await until(async () => (await name().count()) === 1)
  await page.keyboard.type('done')
  await kit().getByTestId('note-property-kind-checkbox').click()
  step('a press on a type chooses it and leaves the keyboard in the name', (await kit().getByTestId('note-property-kind-checkbox').getAttribute('aria-pressed')) === 'true' && (await focused('[data-testid="note-property-new-key"]')) && (await name().inputValue()) === 'done')
  if (shots) await page.screenshot({ path: `${shots}/block.png` })
  await page.keyboard.press('Enter')
  step('the property is a checkbox', await until(async () => (await text()) === '---\ntags: [work]\ndone: false\n---\n# Tags\n' && (await kit().locator('[data-key="done"] input[type="checkbox"]').count()) === 1), JSON.stringify(await text()))
  for (const [kind, key, line] of [['number', 'budget', 'budget: 0'], ['list', 'people', 'people: []'], ['text', 'status', 'status:']]) {
    await insert(kind)
    await page.keyboard.type(key)
    await page.keyboard.press('Enter')
    step(`Insert > Property > ${kind} writes ${JSON.stringify(line)}`, await until(async () => (await text()).includes(`\n${line}\n`)), JSON.stringify(await text()))
  }

  // Folded, the block opens to ask.
  await kit().getByTestId('note-properties-heading').click()
  await until(async () => (await kit().getByTestId('note-property').count()) === 0)
  step('a folded block opens to ask for the name', (await insert('text')) && (await kit().getByTestId('note-property').count()) > 0)
  await page.keyboard.press('Escape')

  // Escape adds nothing; the slash menu and Mod+; ask too.
  await open('None.md', '# None\n\n')
  await insert('list')
  await page.keyboard.type('people')
  await page.keyboard.press('Escape')
  step('Escape adds none, and the empty block goes', (await until(async () => (await kit().getByTestId('note-properties').count()) === 0)) && (await text()) === '# None\n\n', JSON.stringify(await text()))
  await selectChars(page, run, '# None\n\n'.length)
  await kit().getByTestId('kit-text-sink').focus()
  await page.keyboard.type('/prop')
  await until(async () => (await kit().getByTestId('note-slash-item').count()) === 1)
  await page.keyboard.press('Enter')
  const asked = await until(async () => (await name().count()) === 1 && (await focused('[data-testid="note-property-new-key"]')))
  step('the slash menu asks for a property, and its text is gone', asked && (await text()) === '# None\n\n', JSON.stringify(await text()))
  await page.keyboard.press('Escape')
  await kit().getByTestId('kit-text-sink').focus()
  await page.keyboard.press(`${mod}+Semicolon`)
  step('Mod+; asks for one', await until(async () => (await name().count()) === 1))
  await page.keyboard.type('status')
  await page.keyboard.press('Enter')
  step('which is an empty text', await until(async () => (await text()) === '---\nstatus:\n---\n# None\n\n'), JSON.stringify(await text()))
  step('one undo takes it out', (await kit().getByTestId('kit-text-sink').focus(), await page.keyboard.press(`${mod}+z`), await until(async () => (await text()) === '# None\n\n')), JSON.stringify(await text()))
} catch (error) {
  step('the run', false, String(error))
} finally {
  step('no page errors', errors.length === 0, errors.join('\n'))
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
