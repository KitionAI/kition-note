// An agent's draft and a restored version in the note's editor (Kit UI protocol sections 7d and
// 7m), through the development host with the KDM state and checkpoints kept, on the sample note:
// the person types, an agent's draft inserts a sentence and is compared (the preview lists it, the
// note does not change), the person comments in the panel meanwhile, and the draft is accepted:
// the editor shows the typing, the comment and the sentence. One Undo (the editor's own button)
// takes back the draft only, Redo brings it back. A draft that writes the text while the person
// types into it is refused with the reason (plain model, rule D5) and changes nothing. A labelled
// checkpoint, a later edit, the checkpoint restored through the host: the note shows the
// checkpoint's text, and one Undo brings the later edit back.
// node tests/drafts.mjs [chromium|webkit]
// Prints PASS or FAIL per step; exits 1 on any FAIL. Needs the engine built into public/engine.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { canvasReady, caretAfter, focusCanvas, kitFrame, selectText } from './canvasHelpers.mjs'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } })
// The test saves itself, so a save never lands between its steps.
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
// What the development host's status line said, and when (milliseconds from the page's start):
// the line is the last thing the host heard (the open, then each `document/changed`), so a wait
// for one of its texts is told apart from an open that never ended only by this list.
await context.addInitScript(() => {
  if (window !== window.top) return
  const said = []
  window.statusSaid = said
  const watch = () => {
    const status = document.getElementById('status')
    if (!status) return false
    const note = () => said.length < 40 && said.push(`${Math.round(performance.now())}ms ${JSON.stringify(status.textContent)}`)
    note()
    new MutationObserver(note).observe(status, { childList: true, characterData: true, subtree: true })
    return true
  }
  if (!watch()) document.addEventListener('DOMContentLoaded', watch, { once: true })
})
const page = await context.newPage()
const errors = []
const consoled = []
const failedRequests = []
const navigations = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
page.on('console', (message) => {
  if (consoled.length < 30 && (message.type() === 'error' || message.type() === 'warning')) consoled.push(`${message.type()}: ${message.text().slice(0, 300)}`)
})
page.on('requestfailed', (request) => failedRequests.length < 20 && failedRequests.push(`${request.url()} (${request.failure()?.errorText ?? 'failed'})`))
page.on('framenavigated', (frame) => navigations.length < 20 && navigations.push(`${frame === page.mainFrame() ? 'page' : 'frame'} ${frame.url()}`))
/** `promise`, or `fallback` after `ms` (a page that does not answer does not hold the report). */
const within = (promise, ms, fallback) => Promise.race([promise.catch((error) => `failed: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`), new Promise((resolve) => setTimeout(() => resolve(fallback), ms))])
/** What the page went through while the note opened: printed when the open wait fails, and once after it. */
async function reportOpen(failed) {
  const said = await within(page.evaluate(() => window.statusSaid ?? null), 5000, 'no answer')
  if (!failed) {
    console.log(`NOTE ${which}: the status line said ${JSON.stringify(Array.isArray(said) ? said.slice(0, 8) : said)}`)
    return
  }
  const state = await within(
    page.evaluate(
      () =>
        new Promise((resolve) => {
          // Frames drawn in a second: the wait checks its condition once per animation frame.
          let frames = 0
          const started = performance.now()
          const frame = () => {
            frames += 1
            requestAnimationFrame(frame)
          }
          requestAnimationFrame(frame)
          setTimeout(
            () =>
              resolve({
                status: document.getElementById('status')?.textContent ?? null,
                connected: Boolean(window.devHost?.connection()),
                visibility: document.visibilityState,
                focused: document.hasFocus(),
                framesInASecond: frames,
                elapsedMs: Math.round(performance.now() - started),
              }),
            1000,
          )
        }),
    ),
    5000,
    'no answer',
  )
  const frame = kitFrame(page)
  const kitState = frame
    ? await within(
        frame.evaluate(() => ({
          url: location.href,
          app: Boolean(document.querySelector('.kui-app')),
          alone: Boolean(document.querySelector('.kui-alone')),
          canvas: Boolean(document.querySelector('[data-testid="note-canvas"] canvas')),
          text: (document.querySelector('[data-testid="note-text"]')?.textContent ?? '').slice(0, 80),
        })),
        5000,
        'no answer',
      )
    : 'no kit frame'
  console.log(`FAIL ${which}: the open did not end: the page ${JSON.stringify(state)}; the kit frame ${JSON.stringify(kitState)}`)
  console.log(`FAIL ${which}: the status line said ${JSON.stringify(said)}`)
  console.log(`FAIL ${which}: console errors and warnings ${JSON.stringify(consoled)}; page errors ${JSON.stringify(errors.slice(0, 10))}`)
  console.log(`FAIL ${which}: failed requests ${JSON.stringify(failedRequests)}; navigations ${JSON.stringify(navigations)}`)
}
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${which}: ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 200) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}

const PATH = 'Sample.md'
const kit = () => kitFrame(page)
/** Runs an engine command through the host's AI bridge (`draft`: in the agent's draft). */
const run = (command, params = {}, options = {}) =>
  page.evaluate(async ([command, params, options]) => (await window.devHost.connection().ai.run([{ command, params }], false, options)).completed[0].result, [command, params, options])
const engineText = async (draft = false) => (await run('text.read', {}, draft ? { draft: true } : {})).text
/** The text the editor shows (its accessible mirror of the canvas). */
const shown = async () => (await kit().getByTestId('note-text').textContent()) ?? ''
/** Whether the editor shows every one of `present` and none of `absent`. */
const shows = (present, absent = []) =>
  until(async () => {
    const text = await shown()
    return present.every((part) => text.includes(part)) && absent.every((part) => !text.includes(part))
  })
/** The person types `text` right after `after`. */
async function typeAfter(after, text) {
  await focusCanvas(page)
  await caretAfter(page, run, engineText, after)
  await page.keyboard.type(text)
  await until(async () => (await engineText()).includes(`${after}${text}`))
}
/** Edit ▸ Undo or Redo (`edit.undo`, `edit.redo`): in Menus they are the Edit menu's rows. */
const press = async (command) => {
  await kit().getByTestId('note-menu-Edit').click()
  const row = kit().getByTestId(`note-cmd-${command}`)
  await until(() => row.isEnabled())
  await row.click()
}
/** Whether the comments panel shows the person's comment. */
const commented = () => until(async () => (await kit().getByTestId('note-comments-panel').innerText()).includes(COMMENT))
const version = () => page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, PATH)

const MINE = ' Mine first.'
const MEANWHILE = ' Typed meanwhile.'
const COMMENT = 'Is this callout needed?'
const CLASH = 'From a colliding draft.\n\n'
const DRAFTED = 'Drafted by the agent. '
const LATER = ' After the checkpoint.'

try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US&kdm-state=1&checkpoints=1`)
  // The note is open once the host holds its connection: the host keeps it from the kit's answer
  // to `ui/initialize` on, and writes " open in " to its status line in the same step. That line
  // then says the next `document/changed` (the editor's first layout moves the revision some 50 ms
  // later, in both browsers), and a wait polled once per animation frame missed the open when WebKit drew no frame
  // between the two.
  await page.waitForFunction(() => Boolean(window.devHost?.connection()), null, { timeout: 90000 }).catch(async (error) => {
    await reportOpen(true)
    throw error
  })
  await until(async () => (await canvasReady(page)) && (await engineText()).includes('# Sample note'), 300)
  await reportOpen(false)

  // a. The person types; the agent's draft inserts a sentence before "A note is"; the comparison
  // lists it and changes nothing; meanwhile the person comments in the panel; the draft is accepted.
  await typeAfter('They stay as you wrote them.', MINE)
  const draftText = await engineText(true)
  const drafted = [...draftText.slice(0, draftText.indexOf('A note is'))].length
  await run('text.replace', { start: drafted, end: drafted, text: DRAFTED }, { draft: true })
  step('the draft holds the agent\'s sentence', (await engineText(true)).includes(`${DRAFTED}A note is`))
  step('the note does not, yet', !(await engineText()).includes(DRAFTED) && (await shows([MINE], [DRAFTED])))
  const compared = await page.evaluate(() => window.devHost.connection().draft.compare())
  const listed = compared.summary.texts.some((change) => change.after.includes(DRAFTED) && !change.before.includes(DRAFTED))
  step('the comparison lists the draft\'s sentence', listed, JSON.stringify(compared.summary).slice(0, 400))
  step('and the comparison changes nothing in the note', !(await engineText()).includes(DRAFTED) && (await shows([MINE], [DRAFTED])))
  await focusCanvas(page)
  await selectText(page, run, engineText, 'Callouts')
  await kit().getByTestId('note-comments').click()
  await kit().getByTestId('note-comments-panel-new').click()
  const composer = kit().locator('[data-testid="note-comments-panel"] textarea').first()
  await composer.fill(COMMENT)
  await composer.press('ControlOrMeta+Enter')
  step('the person\'s comment shows in the panel', await commented())
  const merged = await page.evaluate(() => window.devHost.connection().draft.merge({ kind: 'agent', principal: 'agent:test' }))
  step('the draft merges', merged.merged === true, JSON.stringify(merged).slice(0, 300))
  step('the editor shows the person\'s edits and the draft\'s', (await shows([MINE, `${DRAFTED}A note is`])) && (await commented()), (await shown()).slice(0, 400))
  const withDraft = await engineText()

  // b. One Undo takes back the draft's sentence only; Redo brings it back.
  await press('edit.undo')
  step('one Undo takes back the draft only', (await shows([MINE], [DRAFTED])) && (await commented()), (await shown()).slice(0, 400))
  step('the note is the person\'s text', (await engineText()) === withDraft.replace(DRAFTED, ''))
  await press('edit.redo')
  step('Redo brings the draft back', (await shows([MINE, `${DRAFTED}A note is`])) && (await commented()))
  step('the note is as merged', (await engineText()) === withDraft)

  // c. A draft that writes the text the person also typed into meanwhile is refused, saying why
  // (rule D5), and changes nothing; the person discards it.
  const conflictText = await engineText(true)
  const clashAt = [...conflictText.slice(0, conflictText.indexOf('## Tasks'))].length
  await run('text.replace', { start: clashAt, end: clashAt, text: CLASH }, { draft: true })
  await typeAfter('Open the note', MEANWHILE)
  const typed = await engineText()
  const refused = await page.evaluate(() => window.devHost.connection().draft.merge({ kind: 'agent', principal: 'agent:test' }).then(() => 'merged', (error) => String(error?.message ?? error)))
  step('a draft colliding with the person\'s typing is refused, saying why', /collides/.test(refused) && /D5/.test(refused), refused)
  step('and the note is unchanged', (await engineText()) === typed && (await shows([MEANWHILE, MINE, DRAFTED], [CLASH])) && (await commented()))
  await page.evaluate(() => window.devHost.connection().draft.discard())

  // d. A labelled checkpoint of the saved note; a later edit; the checkpoint restored; Undo.
  const before = await version()
  await page.evaluate(() => window.devHost.connection().save())
  await until(async () => (await version()) > before)
  await until(() => page.evaluate((path) => window.devHost.history.kdmState(path) !== null, PATH))
  const saved = await engineText()
  const checkpoint = await page.evaluate(() => window.devHost.recordCheckpoint({ origin: 'kit', label: 'Before review' }))
  step('a labelled checkpoint is recorded', Boolean(checkpoint?.id), JSON.stringify(checkpoint))
  await typeAfter('Edit one cell of the table', LATER)
  const later = await engineText()
  await page.evaluate((id) => window.devHost.restoreCheckpoint(id), checkpoint.id)
  step('the restore shows the checkpoint\'s note', await shows([MINE, MEANWHILE, DRAFTED], [LATER]), (await shown()).slice(0, 400))
  step('the note is the checkpoint\'s text', (await engineText()) === saved)
  await press('edit.undo')
  step('one Undo brings the later edit back', await shows([LATER, DRAFTED]))
  step('the note is as before the restore', (await engineText()) === later)
  step('no page errors', errors.length === 0, errors.slice(0, 5).join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${which}: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
