// The note's menus as a host and a person arrange them (Kit UI protocol section 9a): a row of the
// right-click menu put in the quick access bar and pressed there; a host's button and another
// menu's command in the slash menu, each one undo step with the typed text, which comes back when
// the command's dialog is cancelled; what the host hides, gone from every menu; a host's button in a
// group of the Format ribbon: node tests/arranged-menus.mjs [chromium|webkit]. Real keys and clicks
// through the development host. Prints PASS or FAIL per step; exits 1 on any FAIL. With
// MENU_SHOTS=<folder> it also saves pictures of the menus.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { canvasReady, focusCanvas, host, kitFrame, primaryKey, selectChars } from './canvasHelpers.mjs'

const which = process.argv[2] ?? 'chromium'
const shots = process.env.MENU_SHOTS
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } })
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
// What the clipboard holds (a test's browser may refuse the real one).
await context.addInitScript(() => navigator.clipboard && Object.defineProperty(navigator.clipboard, 'readText', { configurable: true, value: async () => '**as typed**' }))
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
const shot = async (name) => shots && page.screenshot({ path: `${shots}/${which}-${name}.png` })
const run = (command, params = {}) => page.evaluate(async ([command, params]) => (await window.devHost.connection().ai.run([{ command, params }], false)).completed[0].result, [command, params])
const text = async () => (await run('text.read')).text
const kit = () => kitFrame(page)
const bar = () => kit().getByTestId('note-quick')
const ids = (locator) => locator.evaluateAll((items) => items.map((item) => item.getAttribute('data-kit-ui-id')))
const slash = () => ids(kit().getByTestId('note-slash-item'))
const menu = () => kit().getByTestId('note-context-menu')
const inMenu = (id) => kit().locator(`.kui-popover [data-kit-ui-id="${id}"]`)
/** Gives the editor the host's configuration, and waits until the editor has it. */
async function configure(ui) {
  await page.evaluate((ui) => window.devHost.configure(ui), ui)
  await page.evaluate(() => window.devHost.connection().places())
}

/** Opens a note of its own, with the keyboard in it. */
async function open(file, content) {
  await page.evaluate(async ([file, content]) => window.devHost.open(file, new TextEncoder().encode(content).buffer), [file, content])
  await until(async () => (await canvasReady(page)) && (await text()) === content, 600)
  await focusCanvas(page)
}

/** Right-clicks the character `at` of the note. */
async function rightClick(at) {
  const where = await host(page, 'select.where', { at })
  const [vx, vy, , , zoom] = (await kit().getByTestId('note-editor').getAttribute('data-view')).split(',').map(Number)
  const canvas = await kit().locator('[data-testid="note-canvas"] canvas').first().boundingBox()
  await page.mouse.click(canvas.x + (where.x - vx) * zoom + 2, canvas.y + (where.y + where.height / 2 - vy) * zoom, { button: 'right' })
}

/** Types `query` at the note's end, and answers once the slash menu shows `first` first. */
async function ask(query, first) {
  await selectChars(page, run, [...(await text())].length)
  await kit().getByTestId('kit-text-sink').focus()
  await page.keyboard.type(query)
  return until(async () => (await slash())[0] === first)
}

try {
  await page.goto(`${origin}/dev.html?locale=en-US&modes=menus,classic`)
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: Number(process.env.OPEN_TIMEOUT ?? 90000) })

  // The person puts two rows of the right-click menu in the quick access bar, with the mouse alone.
  const WORDS = 'some plain words here\n'
  await open('Quick.md', WORDS)
  await rightClick(2)
  step('a right click opens the menu', await until(async () => (await menu().count()) === 1))
  await shot('context')
  await inMenu('control:paste-plain').click({ button: 'right' })
  await kit().getByTestId('note-quick-add').click()
  step('Paste as plain text goes to the quick access bar', await until(async () => (await ids(bar().locator('[data-kit-ui-id]'))).join() === 'control:paste-plain'))
  await page.keyboard.press('Escape')
  await until(async () => (await menu().count()) === 0)
  await rightClick(2)
  await inMenu('popup:context/Format').hover()
  await inMenu('popup:context/Format/Highlight').hover()
  await inMenu('control:highlight-red').click({ button: 'right' })
  await kit().getByTestId('note-quick-add').click()
  step('so does a colour of Highlight', await until(async () => (await ids(bar().locator('[data-kit-ui-id]'))).join() === 'control:paste-plain,control:highlight-red'))
  step('under a name that says what it is', (await bar().locator('[data-kit-ui-id="control:highlight-red"]').getAttribute('aria-label')) === 'Highlight in red', await bar().innerHTML())
  for (let i = 0; i < 3; i += 1) await page.keyboard.press('Escape')
  await until(async () => (await menu().count()) === 0)
  await focusCanvas(page)
  await selectChars(page, run, 5, 10)
  await bar().locator('[data-kit-ui-id="control:highlight-red"]').click()
  step('pressed in the bar, it highlights the selection', await until(async () => (await text()) === 'some ==🔴plain== words here\n'), JSON.stringify(await text()))
  await open('Paste.md', WORDS)
  await selectChars(page, run, 5, 10)
  await bar().locator('[data-kit-ui-id="control:paste-plain"]').click()
  step('and the other pastes the text as it is', await until(async () => (await text()) === 'some **as typed** words here\n'), JSON.stringify(await text()))
  await shot('quick')

  // The host's own button, and a command of another menu, in the slash menu.
  await configure({
    add: [{ id: 'warning', place: 'popup:slash', label: { 'en-US': 'Warning box' }, command: 'callout.insert', params: { kind: 'warning' } }],
    layout: { 'popup:slash': ['host:warning', 'control:callout-tip', 'command:section.insert', '*', '-command:table.insert'] },
  })
  await open('Slash.md', 'Above\n\n')
  step('the slash menu is in the order of the list', await ask('/', 'host:warning'), JSON.stringify(await slash()))
  const offered = await slash()
  await shot('slash')
  step('with the elements it brings, then the rest', offered.slice(0, 4).join() === 'host:warning,control:callout-tip,command:section.insert,command:format.heading1', offered.join())
  step('without the one it takes away', !offered.includes('command:table.insert'), offered.join())
  await page.keyboard.type('warn')
  step('the host’s button is found by its name', await until(async () => (await slash()).join() === 'host:warning'), JSON.stringify(await slash()))
  await page.keyboard.press('Enter')
  step('it runs its command in place of the typed text', await until(async () => /\[!warning\]/i.test(await text()) && !(await text()).includes('/warn')), JSON.stringify(await text()))
  await page.keyboard.press(`${mod}+z`)
  step('one undo takes both back', await until(async () => (await text()) === 'Above\n\n/warn'), JSON.stringify(await text()))
  await open('Tip.md', 'Above\n\n')
  await ask('/tip', 'control:callout-tip')
  await page.keyboard.press('Enter')
  step('a row of the Insert menu runs there as in its menu', await until(async () => /\[!tip\]/i.test(await text()) && !(await text()).includes('/tip')), JSON.stringify(await text()))

  // A row's own undo step, without a list.
  await configure({})
  await open('Table.md', 'Above\n\n')
  await ask('/tab', 'command:table.insert')
  await page.keyboard.press('Enter')
  step('/table makes a table', await until(async () => (await text()).includes('| --- |') && !(await text()).includes('/tab')), JSON.stringify(await text()))
  await page.keyboard.press(`${mod}+z`)
  step('which one undo takes back, with the typed text again', await until(async () => (await text()) === 'Above\n\n/tab'), JSON.stringify(await text()))

  // Cancelled, the command did nothing: the typed text is there again, and the menu stays closed.
  await configure({ layout: { 'popup:slash': ['command:section.insert', '-*'] } })
  await open('Cancel.md', 'Above\n\n')
  await ask('/sec', 'command:section.insert')
  await page.keyboard.press('Enter')
  const dialog = kit().getByRole('dialog')
  step('a command that needs values asks for them', await until(async () => (await dialog.count()) === 1 && (await text()) === 'Above\n\n'), JSON.stringify(await text()))
  await shot('dialog')
  await page.keyboard.press('Escape')
  step('cancelled, the typed text is back', await until(async () => (await dialog.count()) === 0 && (await text()) === 'Above\n\n/sec'), JSON.stringify(await text()))
  await page.waitForTimeout(300)
  step('and the menu does not open by itself', (await slash()).length === 0, JSON.stringify(await slash()))

  // What the host hides is in no menu, whatever draws it.
  await configure({ hide: ['command:callout.insert', 'command:table.deleteRow', 'command:property.set'] })
  await open('Hidden.md', '| A | B |\n|---|---|\n| 1 | 2 |\n\nwords\n')
  await rightClick('| A | B |\n|---|---|\n| 1 | 2 |\n\nwo'.length)
  await until(async () => (await menu().count()) === 1)
  await inMenu('popup:context/Insert').hover()
  await inMenu('command:footnote.insert').waitFor()
  step('a hidden command is not in the right-click menu', (await inMenu('command:callout.insert').count()) === 0)
  for (let i = 0; i < 2; i += 1) await page.keyboard.press('Escape')
  await until(async () => (await menu().count()) === 0)
  await kit().getByTestId('note-menu-Insert').click()
  await inMenu('command:footnote.insert').waitFor()
  step('nor the menus made of it in Insert', (await inMenu('menu:Insert/Callout').count()) === 0 && (await inMenu('menu:Insert/Property').count()) === 0)
  await page.keyboard.press('Escape')
  const cell = await host(page, 'table.geometry')
  const grid = (Array.isArray(cell) ? cell : cell.tables)[0]
  const [vx, vy, , , zoom] = (await kit().getByTestId('note-editor').getAttribute('data-view')).split(',').map(Number)
  const canvas = await kit().locator('[data-testid="note-canvas"] canvas').first().boundingBox()
  await page.mouse.click(canvas.x + (grid.columns[0] - vx) * zoom + 6, canvas.y + (grid.rows[1].top - vy) * zoom + 8, { button: 'right' })
  await until(async () => (await kit().getByTestId('note-table-menu').count()) === 1)
  const cells = await ids(kit().getByTestId('note-table-menu').getByRole('menuitem'))
  step('nor its row in a table cell’s menu', cells.includes('control:table-insert-above') && cells.includes('control:table-delete-column') && !cells.includes('control:table-delete-row'), cells.join())
  await shot('table')
  await page.keyboard.press('Escape')

  // A host's button in a group of the Format ribbon.
  await configure({ modes: { default: 'classic' }, add: [{ id: 'ticket', place: 'group:Format/blocks', label: { 'en-US': 'Link a ticket…' }, icon: 'link' }] })
  await open('Ribbon.md', WORDS)
  const button = kit().locator('.kui-ribbon-group[data-kit-ui-id="group:Format/blocks"] [data-kit-ui-id="host:ticket"], [data-kit-ui-id="group:Format/blocks"] [data-kit-ui-id="host:ticket"]').first()
  step('a host’s button stands in the Blocks group', await until(async () => button.isVisible()))
  await shot('ribbon')
} catch (error) {
  step('the run', false, String(error))
  await shot('error')
} finally {
  step('no page errors', errors.length === 0, errors.join('\n'))
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
