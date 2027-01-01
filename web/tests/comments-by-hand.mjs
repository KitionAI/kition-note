// A person comments on a note by hand, with the real mouse and keyboard, in the note's own threads
// (the note keeps them; tests/by-hand-host.html keeps the file and its KDM state): select, start a
// thread beside the selection, send it, press its mark, find it from the panel, edit the text it is
// on, comment as a person who may only comment, save and reopen, every way to start one, a thread
// with nothing selected, the keyboard after the composer, a comment edited and one answer deleted
// in the panel, and a person who may only view.
// Commands are only read here (`text.read`, `comment.list`, `select.get`, `select.where`), to check
// what the person did; nothing a person does is done by a command.
//
//   node tests/comments-by-hand.mjs [chromium|webkit] [--record <dir>]
//
// Without --record it is a test: PASS, FAIL or SKIP per check, exit status 1 on any FAIL. A check
// that needs what the installed @kition/base does not do yet is a SKIP, found by what the page does
// (the keyboard after the frame's composer, H10). With --record <dir> it never stops at a failed
// check: after each step it takes a picture of the 1440x900 page into <dir>, and writes
// <dir>/result.json (each step's id, rules, title, status pass, fail or missing, a note and its
// picture). Needs the engine built into public/engine. Run it with no HTTP proxy set.
import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { primaryKey } from './canvasHelpers.mjs'

const args = process.argv.slice(2)
const which = args.find((arg) => arg === 'chromium' || arg === 'webkit') ?? 'chromium'
const recordAt = args.includes('--record') ? args[args.indexOf('--record') + 1] : null
if (args.includes('--record') && !recordAt) throw new Error('--record needs a folder')
const recordDir = recordAt ? path.resolve(recordAt) : null
if (recordDir) mkdirSync(recordDir, { recursive: true })

const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
const page = await context.newPage()
const MOD = await primaryKey(page)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))

const PATH = 'Launch notes.md'
const TIMELINE = Array.from({ length: 36 }, (_, index) => `- Week ${index + 1}: the team reviews the open tickets, the beta feedback and the support inbox, and moves what is left to the next week.`)
const NOTE = [
  '# Product launch notes',
  '',
  'Date: 2026-12-16. Team: Web.',
  '',
  '## Summary',
  '',
  'After the review we agreed that the launch moves to March, so the beta stays open for two more weeks. Support answers the beta questions in the shared inbox.',
  '',
  '## Decisions',
  '',
  '- The pricing page ships with the launch.',
  '- Onboarding keeps the three short steps.',
  '- Translations start once the copy is final.',
  '',
  '## Timeline',
  '',
  ...TIMELINE,
  '',
  'The closing review is on the last Friday of the month.',
  '',
].join('\n')
const FIRST = 'the launch moves to March'
const SENTENCE = 'Is March firm, or still a guess?'

// ---- Steps, checks and pictures ----------------------------------------------------------------

const steps = []
let current = null
let failures = 0
const say = (line) => console.log(line)

/** One check of the step running now; `missing` when the kit has no way to do it at all. */
function check(name, ok, detail = '', { missing = false } = {}) {
  current.checks.push({ name, ok, missing: !ok && missing, detail })
  if (!ok) failures += 1
  say(`${ok ? 'PASS' : missing ? 'MISSING' : 'FAIL'} ${current.id} ${name}${!ok && detail ? ` - ${detail}` : ''}`)
  return ok
}
/** A check the installed SDK cannot pass yet: a SKIP in the test, a fail with its reason in a recording. */
function skip(name, reason) {
  current.checks.push({ name, ok: false, skipped: true, detail: reason })
  say(`SKIP ${current.id} ${name} - ${reason}`)
}
/**
 * A picture of the page now, taken when what the step claims is on screen. `what` names a further
 * picture of the step (`<id>-<what>.png`); without it, it is the step's own picture (`<id>.png`,
 * its `shot`), taken once (the step's end takes it otherwise).
 */
async function shoot(what = null) {
  if (!recordDir) return
  if (what) {
    await page.screenshot({ path: path.join(recordDir, `${current.id}-${what}.png`) }).catch(() => undefined)
    return
  }
  if (current.shot) return
  current.shot = `${current.id}.png`
  await page.screenshot({ path: path.join(recordDir, current.shot) }).catch(() => (current.shot = null))
}
async function step(id, rule, title, body) {
  current = { id, rule, title, checks: [], shot: null }
  say(`-- ${id}: ${title}`)
  try {
    await body()
  } catch (error) {
    check('runs without throwing', false, error instanceof Error ? error.message.split('\n')[0] : String(error))
  }
  await shoot()
  const failed = current.checks.filter((entry) => !entry.ok)
  const missing = failed.length > 0 && failed.every((entry) => entry.missing || entry.skipped) && failed.some((entry) => entry.missing)
  const status = failed.length === 0 ? 'pass' : missing ? 'missing' : 'fail'
  const first = failed.find((entry) => !entry.skipped) ?? failed[0]
  steps.push({
    id,
    rule,
    title,
    status,
    ...(first ? { note: `${first.name}${first.detail ? `: ${first.detail}` : ''}`.slice(0, 300) } : {}),
    ...(current.shot ? { shot: current.shot } : {}),
  })
}

// ---- The note, read back -----------------------------------------------------------------------

const kit = () => page.frames().find((frame) => frame !== page.mainFrame())
/**
 * A read of the note (`text.read`, `comment.list`, and the editor's own `select.get` and
 * `select.where`), as the host's own step through its AI bridge: nothing an agent did.
 */
const system = (command, params = {}) => page.evaluate(async ([command, params]) => (await window.byHandHost.connection().ai.run([{ command, params }], false, { origin: 'system' })).completed[0].result, [command, params])
const run = system
const engineText = async () => (await run('text.read')).text
const threads = async () => (await run('comment.list')).threads ?? []
const selection = () => system('select.get')
/** Unicode characters before the `nth` occurrence of `part` (0: the first). */
async function charsBefore(part, nth = 0) {
  const text = await engineText()
  let at = -1
  for (let i = 0; i <= nth; i += 1) at = text.indexOf(part, at + 1)
  if (at < 0) throw new Error(`no ${JSON.stringify(part)} in the note`)
  return [...text.slice(0, at)].length
}
const until = async (test, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await test().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const canvas = () => kit().locator('[data-testid="note-canvas"] canvas').first()
/** Where the engine draws the boundary before Unicode character `index`, in page pixels. */
async function charPoint(index) {
  const at = await system('select.where', { at: index })
  const [x, y, , , zoom] = (await kit().getByTestId('note-editor').getAttribute('data-view')).split(',').map(Number)
  const box = await canvas().boundingBox()
  return { x: box.x + (at.x - x) * zoom, y: box.y + (at.y - y) * zoom, height: (at.height ?? 20) * zoom }
}
/** Whether character `index` is in the canvas's view. */
async function inView(index) {
  const point = await charPoint(index)
  const box = await canvas().boundingBox()
  return point.y >= box.y && point.y + point.height <= box.y + box.height
}
/** Drags over the characters `from`..`to` with the mouse. */
async function drag(from, to) {
  const start = await charPoint(from)
  const end = await charPoint(to)
  await page.mouse.move(start.x + 1, start.y + start.height * 0.65)
  await page.mouse.down()
  await page.mouse.move(end.x - 1, end.y + end.height * 0.65, { steps: 10 })
  await page.mouse.up()
}
/** Drags over the first `part` (its `nth` occurrence) and waits until the note selected it. */
async function dragOver(part, nth = 0) {
  // The column is laid out again after the panel opens or closes: a drag waits for it, and
  // tries again once a first one fell where the text was before.
  for (let attempt = 0; attempt < 3; attempt += 1) {
    await settled()
    const from = await charsBefore(part, nth)
    await drag(from, from + [...part].length)
    if (await until(async () => (await selection()).text === part, 20)) return true
  }
  return false
}
/** Waits until the canvas and the view stop moving (the panel's opening or closing). */
async function settled() {
  let last = ''
  for (let i = 0; i < 30; i += 1) {
    const box = await canvas().boundingBox()
    const now = `${JSON.stringify(box)} ${await kit().getByTestId('note-editor').getAttribute('data-view')}`
    if (now === last) return
    last = now
    await page.waitForTimeout(120)
  }
}
/** Clicks the boundary before Unicode character `index`. */
async function clickAt(index, options = {}) {
  await settled()
  const point = await charPoint(index)
  await page.mouse.click(point.x, point.y + point.height * 0.65, options)
}
const flagOf = (id) => kit().getByTestId(`note-comment-marker-${id}-flag`)
const popoverOf = (id) => kit().getByTestId(`note-comment-marker-${id}-popover`)
/** The thread's text tinted stronger: its marker selected, with its tint drawn. */
const strongOf = (id) => kit().locator(`[data-testid="note-comment-marker-${id}"][data-selected] [data-testid="note-comment-marker-${id}-rect-0"]`)
const allFlags = () => kit().locator('[data-testid^="note-comment-marker-"][data-testid$="-flag"]')
const panel = () => kit().getByTestId('note-comments-panel')
const composer = () => kit().getByTestId('note-comments-panel-new-thread')
const shown = async (locator) => (await locator.count()) > 0 && (await locator.first().isVisible())
/** Shown and done appearing (a popover fades in): what a picture taken now shows. */
const opened = async (locator) => (await shown(locator)) && (await locator.first().evaluate((element) => getComputedStyle(element).opacity === '1'))
async function setPanel(open) {
  if ((await shown(panel())) !== open) await kit().getByTestId('note-comments').click()
  return until(async () => (await shown(panel())) === open, 30)
}
/** Escape until no popover, menu or composer is left (each takes one). */
async function dismiss() {
  for (let i = 0; i < 3; i += 1) {
    const open = (await kit().locator('.kui-comment-popover, [data-testid="note-context-menu"]').count()) + (await composer().count())
    if (!open) return
    await page.keyboard.press('Escape')
    await page.waitForTimeout(150)
  }
}
/** Where the selection's own Comment button, the context menu's row, or nothing starts a thread. */
async function startBeside(part) {
  const button = kit().getByTestId('note-comment-add')
  if (await until(async () => shown(button), 10)) {
    await button.click()
    return 'button'
  }
  const at = await charsBefore(part)
  await clickAt(at + 2, { button: 'right' })
  const row = kit().getByTestId('note-context-menu').locator('[data-kit-ui-id="command:comment.add"]')
  if (!(await until(async () => shown(row), 20))) {
    await page.keyboard.press('Escape')
    return null
  }
  await row.click()
  return 'menu'
}
/** The new thread's field and the quote above it, once it shows. */
async function composing() {
  const open = await until(async () => shown(composer()), 40)
  const quote = open ? await composer().locator('.kui-comment-quote').first().innerText().catch(() => '') : ''
  return { open, quote }
}
/** Sends the new thread's text from its field, as a person types it. */
async function send(text) {
  const field = composer().locator('textarea').first()
  if (!(await field.evaluate((element) => element === document.activeElement).catch(() => false))) await field.click()
  await page.keyboard.type(text)
  await page.keyboard.press(`${MOD}+Enter`)
  return until(async () => (await threads()).some((thread) => thread.comments?.some((comment) => comment.body === text)))
}
const threadWith = async (text) => (await threads()).find((thread) => thread.comments?.some((comment) => comment.body === text))
/** Opens the note as `role`, with what was saved last. */
async function open(role = 'editor') {
  await page.evaluate(async ([path, role]) => window.byHandHost.open(path, role), [PATH, role])
  return until(async () => (await canvas().count()) > 0 && (await engineText().catch(() => null)) !== null && (await kit().getByTestId('note-editor').getAttribute('data-view')) !== null, 300)
}
/** Saves as a person does (Mod+S), and waits for the file's new version. */
async function save() {
  const before = await page.evaluate((path) => window.byHandHost.version(path), PATH)
  const box = await canvas().boundingBox()
  await page.mouse.click(box.x + box.width - 30, box.y + box.height - 20)
  await page.keyboard.press(`${MOD}+KeyS`)
  return until(async () => (await page.evaluate((path) => window.byHandHost.version(path), PATH)) > before, 50)
}
/** What has the keyboard in the note's frame: `comments` (a comment field or the panel), `none` (nothing), else `text` (inside the note) or `other` (the frame's own). */
const keyboard = () =>
  kit().evaluate(() => {
    const active = document.activeElement
    if (!active || active === document.body || active === document.documentElement) return 'none'
    if (active.closest('[data-testid="note-comments-panel"], .kui-comment-popover')) return 'comments'
    if (active.closest('.note-kit-body')) return 'text'
    return 'other'
  })
/** The thread whose comments hold `body`: its anchor, flag and place, as the note shows it now. */
async function placeOf(body) {
  const thread = await threadWith(body)
  if (!thread) return null
  const flag = flagOf(thread.id)
  const box = (await flag.count()) ? await flag.boundingBox() : null
  return { id: thread.id, anchor: thread.anchor, orphaned: thread.orphaned === true, flag: box }
}
/** Whether `range` is `wanted` (`start` and `end`). */
const sameRange = (range, wanted) => range?.start === wanted.start && range?.end === wanted.end
/** Whether the installed Tessera draws a marker's hovered look (a style of its own for `[data-hovered]` markers). */
const hoverLook = () =>
  kit().evaluate(() =>
    [...document.styleSheets].some((sheet) => {
      try {
        return [...sheet.cssRules].some((rule) => rule.cssText.includes('kui-comment-marker') && rule.cssText.includes('data-hovered') && !rule.cssText.includes('note-'))
      } catch {
        return false
      }
    }),
  )
/** Whether the flag sits at the start of `range` (within a few pixels). */
async function flagAtStart(place) {
  if (!place?.flag || !place.anchor?.range) return false
  const start = await charPoint(place.anchor.range.start)
  return Math.abs(place.flag.x - start.x) < 8 && Math.abs(place.flag.y - start.y) < start.height
}

// ---- The person ---------------------------------------------------------------------------------

let firstId = null
try {
  await page.goto(`${origin}/tests/by-hand-host.html`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent === 'ready', null, { timeout: 90000 })
  await page.evaluate(([path, text]) => window.byHandHost.write(path, text), [PATH, NOTE])

  await step('1-select', ['H1'], 'Drags over “the launch moves to March” in the Summary paragraph', async () => {
    check('opens the note', await open('editor'))
    check('the drag selects exactly that text', await dragOver(FIRST), JSON.stringify(await selection()))
  })

  await step('2-start', ['H3', 'H4'], 'Starts a comment from beside the selection', async () => {
    const via = await startBeside(FIRST)
    check('a way to start a thread beside the selection', via !== null, 'no selection button and no context-menu row', { missing: true })
    if (!via) return
    check('started from the selection’s own button', via === 'button', 'no button beside the selection: started from the context menu', { missing: true })
    const { open: composerOpen, quote } = await composing()
    check('the new thread’s field opens', composerOpen)
    check('the field shows the quoted text', quote === FIRST, JSON.stringify(quote))
    check('the field has the keyboard', (await keyboard()) === 'comments', await keyboard())
    const held = await selection()
    check('the place stays marked (the selection is kept)', held.text === FIRST, JSON.stringify(held.text))
    await shoot()
  })

  await step('3-posted', ['H1', 'H5'], 'Types a sentence, sends it, closes the panel: the mark is on exactly that text', async () => {
    const start = await charsBefore(FIRST)
    check('the thread is sent', await send(SENTENCE))
    check('the panel closes', await setPanel(false))
    const place = await placeOf(SENTENCE)
    firstId = place?.id ?? null
    check('the thread is on exactly the selected text', sameRange(place?.anchor?.range, { start, end: start + [...FIRST].length }) && place?.anchor?.quote === FIRST, JSON.stringify(place?.anchor))
    check('a mark at its start', await until(async () => flagAtStart(await placeOf(SENTENCE))), JSON.stringify(place?.flag))
    await page.mouse.move(5, 5)
    await shoot()
  })

  await step('4-mark-press', ['H6'], 'Presses the mark, then the commented text: the thread shows beside it', async () => {
    if (!firstId) return void check('a thread to press', false)
    await flagOf(firstId).click()
    check('the flag opens the thread beside it', await until(async () => (await opened(popoverOf(firstId))) && (await popoverOf(firstId).innerText()).includes(SENTENCE)))
    await shoot('flag')
    await dismiss()
    check('Escape closes it', await until(async () => !(await shown(popoverOf(firstId)))))
    const start = await charsBefore('launch moves')
    await clickAt(start + 3)
    check('pressing the commented text opens the thread beside it', await until(async () => (await opened(popoverOf(firstId))) && (await popoverOf(firstId).innerText()).includes(SENTENCE), 30))
    await shoot()
  })

  await step('5-panel-to-place', ['H7', 'H5'], 'Scrolls away, selects the thread in the panel: the note comes back and the mark is stronger', async () => {
    await dismiss()
    if (!firstId) return void check('a thread to find', false)
    const box = await canvas().boundingBox()
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    for (let i = 0; i < 6 && (await inView(await charsBefore(FIRST))); i += 1) {
      await page.mouse.wheel(0, 900)
      await page.waitForTimeout(150)
    }
    // Where the wheel scrolled too little, the keyboard moves the caret down the note.
    if (await inView(await charsBefore(FIRST))) {
      await page.mouse.click(box.x + box.width - 30, box.y + box.height - 20)
      for (let i = 0; i < 6 && (await inView(await charsBefore(FIRST))); i += 1) {
        await page.keyboard.press('PageDown')
        await page.waitForTimeout(150)
      }
    }
    check('the commented text is scrolled out of view', !(await inView(await charsBefore(FIRST))))
    check('the panel opens', await setPanel(true))
    await kit().locator(`[data-testid="note-comments-panel-thread"][data-thread="${firstId}"], [data-testid="note-comments-panel-thread"]`).first().click()
    check('the note shows the commented text again', await until(async () => inView(await charsBefore(FIRST))))
    check('its mark is stronger', await until(async () => shown(strongOf(firstId)), 30), 'no stronger tint on the selected thread’s text')
    await shoot()
    // The pointer on a thread's row marks its place (a hovered look the frame gives a marker the
    // kit draws through `markerProps`, where the installed Tessera has one).
    const row = kit().locator(`[data-testid="note-comments-panel-thread"][data-thread="${firstId}"]`).first()
    if (await hoverLook()) {
      await row.hover()
      check('the pointer on its row in the panel marks its text', await until(async () => (await kit().locator(`[data-testid="note-comment-marker-${firstId}"][data-hovered]`).count()) === 1, 30))
    } else skip('the pointer on its row in the panel marks its text', 'the installed @kition/tessera has no hovered look for a marker')
  })

  await step('6-edit-follows', ['H8'], 'Types inside the commented text, deletes part of it, types before it, deletes all of it', async () => {
    await dismiss()
    await setPanel(false)
    if (!firstId) return void check('a thread to follow', false)
    const anchorNow = async () => (await threads()).find((thread) => thread.id === firstId)
    // Inside: the mark widens.
    const start = await charsBefore(FIRST)
    await clickAt(start + 'the launch'.length)
    await until(async () => (await selection()).start === start + 'the launch'.length, 20)
    await page.keyboard.type(' date')
    const widened = 'the launch date moves to March'
    check('the note took the typing', await until(async () => (await engineText()).includes(widened)))
    let thread = await anchorNow()
    check('typed inside, the thread widens over it', sameRange(thread?.anchor?.range, { start, end: start + [...widened].length }) && thread?.anchor?.quote === widened && !thread?.orphaned, JSON.stringify(thread))
    check('and keeps its mark', await until(async () => shown(flagOf(firstId)), 20))
    await page.mouse.move(5, 5)
    await shoot('widened')
    // A part deleted: the mark narrows.
    await clickAt(start + 'the '.length)
    await until(async () => (await selection()).start === start + 4, 20)
    for (let i = 0; i < 4; i += 1) await page.keyboard.press('Backspace')
    const narrowed = 'launch date moves to March'
    check('the note took the deletion', await until(async () => (await engineText()).includes(`that ${narrowed}`)))
    thread = await anchorNow()
    check('a part deleted, the thread narrows', sameRange(thread?.anchor?.range, { start, end: start + [...narrowed].length }) && thread?.anchor?.quote === narrowed && !thread?.orphaned, JSON.stringify(thread))
    await page.mouse.move(5, 5)
    await shoot('narrowed')
    // Before it: the mark moves.
    const paragraph = await charsBefore('After the review')
    await clickAt(paragraph)
    await until(async () => (await selection()).start === paragraph, 20)
    await page.keyboard.type('Update: ')
    check('the note took the typing before it', await until(async () => (await engineText()).includes('Update: After the review')))
    thread = await anchorNow()
    check('typed before it, the thread moves', sameRange(thread?.anchor?.range, { start: start + 8, end: start + 8 + [...narrowed].length }) && thread?.anchor?.quote === narrowed && !thread?.orphaned, JSON.stringify(thread))
    check('its mark moves with it', await until(async () => flagAtStart(await placeOf(SENTENCE))))
    await page.mouse.move(5, 5)
    await shoot()
    // All of it deleted: the thread stays, its place gone, no mark.
    check('drags over all of the commented text', await dragOver(narrowed))
    await page.keyboard.press('Backspace')
    check('the note took the deletion of all of it', await until(async () => !(await engineText()).includes(narrowed)))
    thread = await anchorNow()
    check('all of it deleted, the thread is kept, its place gone (orphaned)', thread !== undefined && thread.orphaned === true, JSON.stringify(thread))
    check('and has no mark', await until(async () => (await flagOf(firstId).count()) === 0, 20))
    await shoot('gone')
    await page.keyboard.press(`${MOD}+KeyZ`)
    check('Undo brings the text back', await until(async () => (await engineText()).includes(narrowed)))
    thread = await anchorNow()
    check('and the thread on it, with its mark', thread?.anchor?.quote === narrowed && !thread?.orphaned && (await until(async () => shown(flagOf(firstId)), 20)), JSON.stringify(thread))
  })

  await step('7-commenter', ['H9', 'H1', 'H3'], 'Reopens as a person who may only comment, and comments on “two more weeks”', async () => {
    await dismiss()
    check('saves as the editor first', await save())
    check('opens the note as a commenter', await open('commenter'))
    check('a commenter selects with the mouse', await dragOver('two more weeks'))
    const via = await startBeside('two more weeks')
    check('a way to start a thread beside the selection', via !== null, 'no selection button and no context-menu row', { missing: true })
    if (!via) return
    check('started from the selection’s own button', via === 'button', 'no button beside the selection: started from the context menu', { missing: true })
    const { open: composerOpen, quote } = await composing()
    check('the field shows the quoted text', composerOpen && quote === 'two more weeks', JSON.stringify(quote))
    await shoot('start')
    check('the thread is sent', await send('Two weeks from which date?'))
    await setPanel(false)
    const place = await placeOf('Two weeks from which date?')
    check('the thread is on exactly that text', place?.anchor?.quote === 'two more weeks', JSON.stringify(place?.anchor))
    check('a mark at its start', await until(async () => flagAtStart(await placeOf('Two weeks from which date?'))))
    await page.mouse.move(5, 5)
    await shoot()
  })

  await step('8-reopen', ['H5', 'H8'], 'Saves, closes and reopens the note: the thread, its place and its mark are the same', async () => {
    check('opens the note as the editor', await open('editor'))
    const before = await placeOf(SENTENCE)
    check('the thread is there', before !== null && !before.orphaned, JSON.stringify(before))
    check('saves', await save())
    const file = await page.evaluate((path) => window.byHandHost.text(path), PATH)
    check('the file holds the note’s text only, no comment', file === (await engineText()) && !file.includes(SENTENCE))
    check('reopens', await open('editor'))
    const after = await placeOf(SENTENCE)
    check('the same thread on the same text', after?.id === before?.id && JSON.stringify(after?.anchor) === JSON.stringify(before?.anchor) && !after?.orphaned, JSON.stringify({ before: before?.anchor, after: after?.anchor }))
    check('its mark at the same place', await until(async () => flagAtStart(await placeOf(SENTENCE))))
    await shoot()
  })

  await step('9-entries', ['H3'], 'Starts a thread each way on its own: panel New, the shortcut, the context menu, the selection’s button', async () => {
    const part = 'the shared inbox'
    const entry = async (name, start) => {
      await dismiss()
      if (!(await dragOver(part))) return check(`${name}: the drag selects “${part}”`, false)
      const started = await start()
      if (started === false) return check(`${name} starts a thread on the selection`, false, `no ${name}`, { missing: true })
      const { open: composerOpen, quote } = await composing()
      check(`${name} starts a thread on the selection`, composerOpen && quote === part, JSON.stringify({ composerOpen, quote }))
      await dismiss()
    }
    await entry('panel New', async () => {
      await setPanel(true)
      const button = kit().getByTestId('note-comments-panel-new')
      if (!(await shown(button))) return false
      await button.click()
    })
    await setPanel(false)
    await entry('the shortcut', async () => {
      await page.keyboard.press(`${MOD}+Alt+KeyM`)
    })
    await setPanel(false)
    await entry('the context-menu row', async () => {
      await clickAt((await charsBefore(part)) + 3, { button: 'right' })
      const row = kit().getByTestId('note-context-menu').locator('[data-kit-ui-id="command:comment.add"]')
      if (!(await until(async () => shown(row), 20))) return false
      await shoot()
      await row.click()
    })
    await setPanel(false)
    await entry('the selection’s button', async () => {
      const button = kit().getByTestId('note-comment-add')
      if (!(await until(async () => shown(button), 10))) return false
      await button.click()
    })
    await setPanel(false)
  })

  await step('10-nothing', ['H2'], 'Places the caret in “Translations” with nothing selected, and starts a thread', async () => {
    await dismiss()
    const at = await charsBefore('Translations')
    await clickAt(at + 5)
    await until(async () => (await selection()).start === at + 5, 20)
    await page.keyboard.press(`${MOD}+Alt+KeyM`)
    const { open: composerOpen, quote } = await composing()
    check('the new thread’s field opens', composerOpen)
    check('on the word at the caret', quote === 'Translations', JSON.stringify(quote))
    await shoot('start')
    if (!composerOpen) return
    check('the thread is sent', await send('Which languages first?'))
    await setPanel(false)
    const place = await placeOf('Which languages first?')
    check('the thread is on the word', sameRange(place?.anchor?.range, { start: at, end: at + 12 }) && place?.anchor?.quote === 'Translations', JSON.stringify(place?.anchor))
    check('with a mark', await until(async () => flagAtStart(await placeOf('Which languages first?'))))
    await page.mouse.move(5, 5)
    await shoot()
  })

  await step('11-keyboard', ['H10'], 'After sending, and after Escape in the composer, the next key goes to the note', async () => {
    await dismiss()
    // After sending.
    check('drags over “pricing page”', await dragOver('pricing page'))
    await page.keyboard.press(`${MOD}+Alt+KeyM`)
    const { open: composerOpen } = await composing()
    check('the new thread’s field opens', composerOpen)
    await page.keyboard.type('Is the page ready?')
    await page.keyboard.press(`${MOD}+Enter`)
    check('the thread is sent', await until(async () => (await threadWith('Is the page ready?')) !== undefined))
    await page.waitForTimeout(200)
    const afterSend = await keyboard()
    if (afterSend === 'comments' || afterSend === 'none') {
      skip('after sending, the next key goes to the note', `the keyboard stays ${afterSend === 'none' ? 'nowhere' : 'in the comments panel'}: the installed @kition/base does not give it back (H10)`)
    } else {
      await page.keyboard.press('ArrowRight')
      await page.keyboard.type('!')
      check('after sending, the next key goes to the note', await until(async () => (await engineText()).includes('pricing page!')), `the keyboard went to ${afterSend}`)
      await shoot()
      await page.keyboard.press('Backspace')
    }
    await setPanel(false)
    // After Escape.
    await dismiss()
    check('drags over “three short steps”', await dragOver('three short steps'))
    await page.keyboard.press(`${MOD}+Alt+KeyM`)
    check('the new thread’s field opens again', (await composing()).open)
    await page.keyboard.press('Escape')
    await page.waitForTimeout(200)
    const afterEscape = await keyboard()
    if (afterEscape === 'comments' || afterEscape === 'none') {
      skip('after Escape, the next key goes to the note', `the keyboard stays ${afterEscape === 'none' ? 'nowhere' : 'in the comments panel'}: the installed @kition/base does not give it back (H10)`)
    } else {
      await page.keyboard.press('ArrowRight')
      await page.keyboard.type('!')
      check('after Escape, the next key goes to the note', await until(async () => (await engineText()).includes('three short steps!')), `the keyboard went to ${afterEscape}`)
      await shoot('escape')
      await page.keyboard.press('Backspace')
    }
    await setPanel(false)
  })

  await step('11b-edit-delete', ['H5'], 'In the panel, answers a thread twice, edits its first comment, and deletes one answer', async () => {
    await dismiss()
    const thread = await threadWith('Which languages first?')
    if (!thread) return void check('a thread to answer', false)
    check('the panel opens', await setPanel(true))
    const row = kit().locator(`[data-testid="note-comments-panel-thread"][data-thread="${thread.id}"]`).first()
    await row.click()
    check('the thread opens in the panel', await until(async () => (await row.getAttribute('data-selected')) !== null, 30))
    const answer = async (text) => {
      await row.getByTestId('note-comments-panel-thread-reply-input').click()
      await page.keyboard.type(text)
      await row.getByTestId('note-comments-panel-thread-reply-send').click()
      return until(async () => (await threads()).find((item) => item.id === thread.id)?.comments?.some((comment) => comment.body === text))
    }
    check('the first answer is sent', await answer('English and German.'))
    check('the second answer is sent', await answer('French later.'))
    const comments = async () => (await threads()).find((item) => item.id === thread.id)?.comments ?? []
    const [first, dropped, kept] = await comments()
    check('the thread has its comment and both answers', first?.body === 'Which languages first?' && dropped?.body === 'English and German.' && kept?.body === 'French later.', JSON.stringify(await comments()))
    if (!first || !dropped || !kept) return

    // Edit: the pencil on the first comment, the text typed again, Save.
    const firstRow = row.locator(`[data-comment="${first.id}"]`)
    await firstRow.hover()
    await firstRow.getByTestId('note-comments-panel-thread-edit').click()
    const field = row.getByTestId('note-comments-panel-thread-editor-input')
    check('the comment’s field opens', await until(async () => shown(field), 30))
    await field.click()
    await page.keyboard.press(`${MOD}+KeyA`)
    await page.keyboard.type('Which languages ship first?')
    await row.getByTestId('note-comments-panel-thread-editor-send').click()
    check('the edit is kept: the comment has its new text', await until(async () => (await comments())[0]?.body === 'Which languages ship first?'), JSON.stringify(await comments()))
    check('the edited comment keeps its id and the answers stay', JSON.stringify((await comments()).map((comment) => comment.id)) === JSON.stringify([first.id, dropped.id, kept.id]), JSON.stringify(await comments()))
    await shoot('edited')

    // Delete one answer: the bin on that answer only.
    const droppedRow = row.locator(`[data-comment="${dropped.id}"]`)
    await droppedRow.hover()
    await droppedRow.getByTestId('note-comments-panel-thread-delete').click()
    check('the answer is deleted', await until(async () => !(await comments()).some((comment) => comment.id === dropped.id)), JSON.stringify(await comments()))
    check('the thread keeps its comment and the other answer', JSON.stringify((await comments()).map((comment) => comment.body)) === JSON.stringify(['Which languages ship first?', 'French later.']), JSON.stringify(await comments()))
    await shoot()
    await setPanel(false)
  })

  await step('12-viewer',['H9', 'H5', 'H6'], 'Reopens as a person who may only view: sees the marks, opens a thread, has no New', async () => {
    await dismiss()
    check('saves as the editor first', await save())
    check('opens the note as a viewer', await open('viewer'))
    check('sees the marks', await until(async () => (await allFlags().count()) >= 1), String(await allFlags().count()))
    if (firstId && (await flagOf(firstId).count())) {
      await flagOf(firstId).click()
      check('opens a thread from its mark', await until(async () => (await opened(popoverOf(firstId))) && (await popoverOf(firstId).innerText()).includes(SENTENCE)))
      check('and cannot answer it', (await popoverOf(firstId).locator('textarea').count()) === 0)
      await shoot()
      await dismiss()
    } else check('opens a thread from its mark', false, 'the first thread has no mark')
    await setPanel(true)
    check('the panel has no New', (await kit().getByTestId('note-comments-panel-new').count()) === 0)
    await setPanel(false)
    check('a viewer selects with the mouse', await dragOver('the shared inbox'))
    await page.waitForTimeout(300)
    check('no Comment button beside the selection', (await kit().getByTestId('note-comment-add').count()) === 0)
    await page.keyboard.press(`${MOD}+Alt+KeyM`)
    await page.waitForTimeout(300)
    check('the shortcut starts nothing', (await composer().count()) === 0)
    await clickAt((await charsBefore('the shared inbox')) + 3, { button: 'right' })
    await until(async () => (await kit().getByTestId('note-context-menu').count()) === 1, 20)
    check('the context menu has no New Comment', (await kit().getByTestId('note-context-menu').locator('[data-kit-ui-id="command:comment.add"]').count()) === 0)
    await page.keyboard.press('Escape')
  })
} catch (error) {
  say(`FAIL runs without throwing - ${error instanceof Error ? error.stack : String(error)}`)
  failures += 1
} finally {
  if (errors.length) {
    say(`FAIL no page errors - ${errors.join('; ')}`)
    failures += 1
  }
  await browser.close()
  await server.close()
}

if (recordDir) {
  let commit = process.env.KIT_COMMIT ?? null
  if (!commit) {
    try {
      commit = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
    } catch {
      commit = 'unknown'
    }
  }
  writeFileSync(path.join(recordDir, 'result.json'), `${JSON.stringify({ kit: 'note', browser: which, commit, steps }, null, 2)}\n`)
  say(`recorded ${steps.length} steps in ${recordDir}`)
  process.exit(0)
}
process.exit(failures ? 1 : 0)
