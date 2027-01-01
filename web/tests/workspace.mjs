// The note in a host with a workspace, through tests/workspace-host.html: node tests/workspace.mjs [chromium|webkit]
// The KDM state the host keeps with the file (capability `kdm-state`): comments survive save, close and
// reopen, and two editors of one note co-edit through their relayed KDM states.
// Prints PASS or FAIL per step; exits 1 on any FAIL. Needs the engine built into public/engine.
// Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { readFile } from 'node:fs/promises'
import { createServer } from 'vite'
import { host, primaryKey, reveal, selectChars } from './canvasHelpers.mjs'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1600, height: 900 } })
// These steps check unsaved edits: the note's autosave is off (src/autosave.tsx).
await context.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
const page = await context.newPage()
const mod = await primaryKey(page)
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

const frameOf = async (slot) => (await page.$(`#kit-${slot}`)).contentFrame()
const run = (steps, slot = 'a') => page.evaluate(async ([steps, slot]) => (await window.workspaceHost.connection(slot).ai.run(steps, false)).completed, [steps, slot])
const command = async (name, params = {}, slot = 'a') => (await run([{ command: name, params }], slot))[0].result
const engineText = async (slot = 'a') => (await command('text.read', {}, slot)).text
/** The engine holds and draws the note: what the editor shows is the engine's text. */
const editorText = engineText
const threads = async (slot = 'a') => command('comment.list', {}, slot)
const canvasOf = async (slot) => (await frameOf(slot)).locator('[data-testid="note-canvas"] canvas').first()
async function open(path, slot = 'a') {
  await page.evaluate(async ([path, slot]) => window.workspaceHost.open(path, slot), [path, slot])
  return until(async () => (await (await canvasOf(slot)).count()) > 0 && (await engineText(slot).catch(() => null)) !== null, 300)
}
/** A document point of `slot`'s canvas in page coordinates. */
async function pagePoint(slot, x, y) {
  const frame = await frameOf(slot)
  const [vx, vy, , , zoom] = (await frame.getByTestId('note-editor').getAttribute('data-view')).split(',').map(Number)
  const box = await (await canvasOf(slot)).boundingBox()
  return { x: box.x + (x - vx) * zoom, y: box.y + (y - vy) * zoom }
}
/** Unicode characters before the first `text` (at its `offset`) in the note. */
const charsBefore = async (text, offset = 0, slot = 'a') => {
  const all = await engineText(slot)
  return [...all.slice(0, all.indexOf(text) + offset)].length
}
/** Clicks the canvas on the character `index`, where it is drawn now (the caret stays where it is). */
async function clickChar(index, slot = 'a', modifiers = []) {
  const at = await host(page, 'select.where', { at: index }, slot)
  const point = await pagePoint(slot, at.x + 3, at.y + at.height / 2)
  for (const key of modifiers) await page.keyboard.down(key)
  await page.mouse.click(point.x, point.y)
  for (const key of modifiers) await page.keyboard.up(key)
}
/** The person's selection in `slot`, as the host shows a place (tests/canvasHelpers.mjs). */
const select = (anchor, focus = anchor, slot = 'a') => selectChars(page, (name, params) => command(name, params, slot), anchor, focus, slot)
/** Puts the caret on `line` (from 1; past the last, the last) at `column`, as the host shows a place. */
async function showLine(line, column = 1, slot = 'a') {
  const lines = (await engineText(slot)).split('\n').length
  await reveal(page, `body:${line}:${column}`, slot)
  await until(async () => (await host(page, 'select.get', {}, slot)).line === Math.min(line, lines))
}
/** Focuses the canvas, then puts the caret after `text` as the host shows a place. */
async function caretAfter(text, slot = 'a') {
  const box = await (await canvasOf(slot)).boundingBox()
  await page.mouse.click(box.x + box.width - 20, box.y + 20)
  await select(await charsBefore(text, text.length, slot), undefined, slot)
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('ArrowRight')
}
const save = (slot = 'a') => page.evaluate(async (slot) => window.workspaceHost.connection(slot).save(), slot)
const fileText = (path) => page.evaluate((path) => window.workspaceHost.text(path), path)

/** The note's KDM schema, which a host sends to merge a draft (Kition's `KitDraftReview` does). */
const SCHEMA = JSON.parse(await readFile(new URL('../../crates/kdm/kdm-model/model/schema.json', import.meta.url), 'utf8'))
const NOTE = '# Plan\n\nGoals for the quarter.\n\nClosing words.\n'

try {
  await page.goto(`${origin}/tests/workspace-host.html`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent === 'ready', null, { timeout: 90000 })
  await page.evaluate((text) => window.workspaceHost.write('Plan.md', text), NOTE)
  step('opens the note', await open('Plan.md'))
  step('the editor lists the KDM state capability', (await page.evaluate(() => window.workspaceHost.connection('a').capabilities)).includes('kdm-state'))

  // A comment is kept in the KDM state, never in the file, and comes back with the note.
  await run([{ command: 'comment.add', params: { anchor: { quote: 'Goals for the quarter' }, body: 'Which quarter?' } }])
  const saved = await save()
  step('saves the note', saved.saved === true, JSON.stringify(saved))
  step('the comment stays out of the file', (await fileText('Plan.md')) === NOTE, JSON.stringify(await fileText('Plan.md')))
  step('the host keeps the KDM state with the file', await page.evaluate(() => window.workspaceHost.kdmStates.has('Plan.md')))
  await page.evaluate(() => window.workspaceHost.close('a'))
  step('reopens the note', await open('Plan.md'))
  const kept = JSON.stringify(await threads())
  step('the comment survives save, close and reopen', kept.includes('Which quarter?'), kept)
  const count = (await frameOf('a')).locator('[data-testid="note-comments"] .kui-comments-count')
  step('the comments count shows it', await until(async () => (await count.count()) === 1 && (await count.innerText()) === '1'))

  // A change made outside while the note was closed merges into the stored KDM state: both stay.
  await page.evaluate(() => window.workspaceHost.close('a'))
  await page.evaluate((text) => window.workspaceHost.write('Plan.md', text), NOTE.replace('Closing words.', 'Closing words, edited outside.'))
  step('reopens the note changed outside', await open('Plan.md'))
  step('the note shows the change made outside', (await editorText()).includes('Closing words, edited outside.'), JSON.stringify(await editorText()))
  step('and keeps its comment', JSON.stringify(await threads()).includes('Which quarter?'))

  // Two editors of one note: typing in one reaches the other, and a comment in the other reaches the first.
  await save()
  step('opens the note in a second editor', await open('Plan.md', 'b'))
  step('the second editor has the comment', JSON.stringify(await threads('b')).includes('Which quarter?'))
  await page.evaluate(() => window.workspaceHost.coEdit())
  await caretAfter('Goals for the quarter.', 'a')
  await page.keyboard.type(' From A.')
  step('typing in one editor reaches the other', await until(async () => (await editorText('b')).includes('Goals for the quarter. From A.')), JSON.stringify(await editorText('b').catch(() => '')))
  await run([{ command: 'comment.add', params: { anchor: { quote: 'Closing words' }, body: 'From B.' } }], 'b')
  step('a comment in the other editor reaches the first', await until(async () => JSON.stringify(await threads('a')).includes('From B.')))
  {
    const box = await (await canvasOf('b')).boundingBox()
    await page.mouse.click(box.x + box.width - 20, box.y + 20)
  }
  await select(0, 0, 'b')
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.type('Draft: ')
  const converged = await until(async () => {
    const [a, b] = [await editorText('a'), await editorText('b')]
    return a === b && a.startsWith('Draft: # Plan') && a.includes('From A.')
  })
  step('both editors converge', converged, JSON.stringify([await editorText('a').catch(() => ''), await editorText('b').catch(() => '')]))

  // Live co-editing (managed co-editing L3): the other person's typing shows in this editor at
  // once, this person's caret stays on its word while text comes in before it, both typing in one
  // paragraph keep their runs whole, and each sees the other's caret with their name.
  {
    const shown = async (slot) => (await frameOf(slot)).getByTestId('note-text').textContent()
    await caretAfter('Closing words', 'b')
    await page.keyboard.type(' (B)')
    step('the other editor draws what this one types, live', await until(async () => (await shown('a')).includes('Closing words (B)')), JSON.stringify(await shown('a').catch(() => '')))
    // B's caret is after "(B)"; A types a line at the top.
    await caretAfter('Draft: ', 'a')
    await page.keyboard.type('Top line from A. ')
    step('the text reaches the second editor', await until(async () => (await editorText('b')).includes('Top line from A.')))
    const beforeCaret = async (slot) => {
      const got = await host(page, 'select.get', {}, slot)
      return [...(await engineText(slot))].slice(0, got.focus).join('')
    }
    step("the second editor's caret stays on its word", (await beforeCaret('b')).endsWith('Closing words (B)'), JSON.stringify((await beforeCaret('b')).slice(-30)))
    // The second editor types in the paragraph after the first editor's change has reached it
    // (changes are taken in order, one after the other: Kition Desktop merges no concurrent edits).
    await caretAfter('Goals for the quarter.', 'b')
    const sinkOf = async (slot) => (await frameOf(slot)).getByTestId('kit-text-sink')
    await (await sinkOf('b')).pressSequentially(' [beta]')
    const together = await until(async () => {
      const [a, b] = [await editorText('a'), await editorText('b')]
      return a === b && a.includes('Goals for the quarter. [beta]')
    })
    step('typing in the second editor reaches the first', together, JSON.stringify([await editorText('a').catch(() => ''), await editorText('b').catch(() => '')]))
    step('and the saved file is what both typed', (await save('a')).saved === true && (await fileText('Plan.md')) === (await editorText('b')), JSON.stringify(await fileText('Plan.md')))
    // Presence: A sees B's caret, with B's name, where B's caret is drawn in B.
    const peerCaret = (await frameOf('a')).locator('[data-mark="caret"]')
    step("one editor shows the other person's caret with their name", await until(async () => (await peerCaret.count()) === 1 && (await peerCaret.innerText()) === 'Person B'), String(await peerCaret.count()))
    const shared = await page.evaluate(() => window.workspaceHost.presences.b)
    step('the caret travels as a KDM state text position', shared?.caret?.object === 'note' && shared?.caret?.field === 'body' && Number.isInteger(shared?.caret?.offset), JSON.stringify(shared))
    // B selects a word: A shows B's selection.
    await (await sinkOf('b')).focus()
    await select(await charsBefore('[beta]', 0, 'b'), await charsBefore('[beta]', 6, 'b'), 'b')
    await (await sinkOf('b')).press('Shift+ArrowRight')
    await (await sinkOf('b')).press('Shift+ArrowLeft')
    const peerSelection = (await frameOf('a')).locator('[data-mark="range"]')
    step("one editor shows the other person's selection", await until(async () => (await peerSelection.count()) > 0), String(await peerSelection.count()))
    // SHOT=<dir> keeps a picture of the two editors there.
    if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/coedit-${which}.png` })
  }

  // The agent changes an existing note through a draft the person merges: the note is
  // untouched until the merge, which is one step of the person's Undo.
  {
    await page.evaluate(() => window.workspaceHost.close('b'))
    await page.evaluate((text) => window.workspaceHost.write('Draft.md', text), NOTE)
    await open('Draft.md')
    const capabilities = await page.evaluate(() => window.workspaceHost.connection('a').capabilities)
    step('the editor serves drafts', ['draft', 'draft-model', 'model'].every((name) => capabilities.includes(name)), JSON.stringify(capabilities))
    const drafted = await page.evaluate(async () => {
      const connection = window.workspaceHost.connection('a')
      const text = (await connection.ai.run([{ command: 'text.read', params: {} }], false, { draft: true })).completed[0].result.text
      const at = text.indexOf('Closing words.')
      return connection.ai.run([{ command: 'text.replace', params: { start: at, end: at, text: 'Agent paragraph.\n\n' } }], false, { draft: true })
    })
    step('the agent edits a draft', drafted.completed?.length === 1, JSON.stringify(drafted).slice(0, 200))
    step('the note is untouched while the draft is open', (await editorText()) === NOTE && (await engineText()) === NOTE)
    const draftText = await page.evaluate(async () => (await window.workspaceHost.connection('a').ai.run([{ command: 'text.read', params: {} }], false, { draft: true })).completed[0].result.text)
    step('the draft holds the agent\'s change', draftText.includes('Agent paragraph.'), JSON.stringify(draftText))
    const merged = await page.evaluate(async (schema) => window.workspaceHost.connection('a').draft.merge({ kind: 'agent', principal: 'test-agent' }, schema), SCHEMA)
    const withAgent = NOTE.replace('Closing words.', 'Agent paragraph.\n\nClosing words.')
    step('merging the draft brings its change into the note', merged.merged === true && (await until(async () => (await editorText()) === withAgent && (await engineText()) === withAgent)), JSON.stringify(await editorText()))
    {
      const box = await (await canvasOf('a')).boundingBox()
      await page.mouse.click(box.x + box.width - 20, box.y + 20)
    }
    await page.keyboard.press(`${mod}+z`)
    step('one Undo takes the merged draft back', await until(async () => (await editorText()) === NOTE && (await engineText()) === NOTE), JSON.stringify(await editorText()))
    await page.keyboard.press(`${mod}+Shift+z`)
    step('Redo puts it back', await until(async () => (await editorText()) === withAgent), JSON.stringify(await editorText()))
    // A discarded draft leaves the note as it is.
    await page.evaluate(async () => window.workspaceHost.connection('a').ai.run([{ command: 'text.replace', params: { start: 0, end: 0, text: 'Unwanted. ' } }], false, { draft: true }))
    await page.evaluate(async () => window.workspaceHost.connection('a').draft.discard())
    await page.waitForTimeout(300)
    step('discarding a draft leaves the note as it is', (await editorText()) === withAgent && (await engineText()) === withAgent, JSON.stringify(await editorText()))
  }

  // Links open in the host (KitLinks 1.0 section 5): a wikilink, in the text or in a table cell
  // (the mandatory gate's internal-link scenarios), a missing note offered to create, a Markdown
  // link to a file, a web address, and a heading of this note shown here.
  {
    const LINKS = [
      '# Links',
      '',
      'See [[Plan#Goals]] and [the guide](Guides/Guide%20one.md#Setup) and [the site](https://example.com/docs).',
      '',
      '| Included document | Pattern |',
      '|---|---|',
      '| [[Plan]] | Clickable internal link |',
      '| [[Missing note.md]] | Missing |',
      '',
      'Down to [[#Far away]].',
      '',
      ...Array.from({ length: 80 }, (_, i) => `Filler ${i + 1}.\n`),
      '## Far away',
      '',
      'Back to [the top](#links).',
      '',
    ].join('\n')
    await page.evaluate((text) => window.workspaceHost.write('Links.md', text), LINKS)
    await page.evaluate(() => window.workspaceHost.write('Guides/Guide one.md', '# Setup\n'))
    await open('Links.md')
    const kitFrame = await frameOf('a')
    const opens = () => page.evaluate(() => window.workspaceHost.opens)
    // The caret on the line after the link's (blank in this note), so the link is drawn as a link
    // (its syntax hidden) and stays in view.
    let target = ''
    const away = async () => {
      const all = await engineText()
      const line = all.slice(0, all.indexOf(target)).split('\n').length
      await showLine(line + 1)
      await page.waitForTimeout(150)
    }
    const clickLink = async (text, offset) => {
      target = text
      await away()
      await clickChar(await charsBefore(text, offset))
    }
    // A table cell's link: a click on it opens it (the gate's internal-link scenario).
    await clickLink('[[Plan]]', 3)
    const cellOpen = await until(async () => (await opens()).some((entry) => entry.method === 'host/open' && entry.params.link?.name === 'Plan'))
    step('a wikilink in a table cell asks the host to open its note', cellOpen, JSON.stringify(await opens()))
    // A missing note: the host answers not-found, the note offers to create it.
    await clickLink('[[Missing note.md]]', 3)
    const asked = kitFrame.getByTestId('note-link-missing-message')
    step('a missing note is offered to create', await until(async () => (await asked.count()) === 1 && (await asked.innerText()) === 'Missing note.md not found. Create a new note?'), await asked.innerText().catch(() => ''))
    await kitFrame.getByTestId('note-link-cancel').click()
    step('Cancel creates nothing', await until(async () => (await asked.count()) === 0) && !(await page.evaluate(() => window.workspaceHost.files.has('Missing note.md'))))
    await clickLink('[[Missing note.md]]', 3)
    await until(async () => (await asked.count()) === 1)
    await kitFrame.getByTestId('note-link-create').click()
    const created = await until(async () => (await opens()).some((entry) => entry.params.link?.path === 'Missing note.md' && entry.params.create?.kit === 'kit.note'))
    step('Create note asks the host to create and open it', created && (await page.evaluate(() => window.workspaceHost.files.has('Missing note.md'))), JSON.stringify((await opens()).at(-1)))
    // A wikilink in the text, with its heading as the opened note's view.
    await clickLink('[[Plan#Goals]]', 3)
    const withView = await until(async () => (await opens()).some((entry) => entry.params.link?.name === 'Plan' && JSON.stringify(entry.params.view) === JSON.stringify({ heading: ['Goals'] })))
    step('a wikilink opens its note at the heading it names', withView, JSON.stringify((await opens()).at(-1)))
    // Markdown links: a file (decoded, with its section), a web address.
    await clickLink('[the guide]', 2)
    step('a Markdown link to a file asks the host to open it', await until(async () => (await opens()).some((entry) => entry.params.link?.path === 'Guides/Guide one.md' && JSON.stringify(entry.params.view) === JSON.stringify({ heading: ['Setup'] }))), JSON.stringify((await opens()).at(-1)))
    await clickLink('[the site]', 2)
    step('a web address goes to the host', await until(async () => (await opens()).some((entry) => entry.method === 'host/openUrl' && entry.params.url === 'https://example.com/docs')), JSON.stringify((await opens()).at(-1)))
    // On the caret's own line a link shows its Markdown; Cmd/Ctrl+click opens it there too.
    await select(await charsBefore('See [[Plan'))
    const before = (await opens()).length
    await clickChar(await charsBefore('[[Plan#Goals]]', 4), 'a', [mod])
    step('Cmd/Ctrl+click opens a link shown as Markdown', await until(async () => (await opens()).length > before), JSON.stringify((await opens()).at(-1)))
    // A heading of this note shows here and sends nothing.
    const sent = (await opens()).length
    const line = async () => {
      const all = await engineText()
      const at = (await host(page, 'select.get')).line
      return all.split('\n')[at - 1]
    }
    await clickLink('[[#Far away]]', 4)
    step('[[#Heading]] shows the heading of this note', await until(async () => (await line()) === '## Far away'), await line())
    await clickLink('[the top]', 2)
    step('a #anchor link shows the heading of this note', await until(async () => (await line()) === '# Links'), await line())
    step('links to this note send nothing to the host', (await opens()).length === sent)
  }

  // File cards (note.embed.file-card): another kit's file embedded alone on its line draws as a
  // card; a click or Enter inside its embed opens the file in the host (beside with Cmd/Ctrl);
  // a file the workspace does not have draws muted, and so does one the host answers not-found.
  {
    await page.evaluate(() => window.workspaceHost.files.set('Notes/Title.kmotion', { bytes: new ArrayBuffer(1), version: 1 }))
    const CARDS = '# Cards\n\n![[Title.kmotion]]\n\n![[Gone.kfilm]]\n\nEnd\n'
    await page.evaluate((text) => window.workspaceHost.write('Notes/Cards.md', text), CARDS)
    await open('Notes/Cards.md')
    await showLine(7)
    const cards = () => host(page, 'card.wanted')
    step('a kit file embedded alone on its line draws as a card', await until(async () => JSON.stringify((await cards()).drawn) === JSON.stringify(['Gone.kfilm', 'Title.kmotion'])), JSON.stringify(await cards()))
    step('a card whose file the workspace does not have is muted', await until(async () => JSON.stringify((await cards()).missing) === JSON.stringify(['Gone.kfilm'])), JSON.stringify(await cards()))
    const opens = () => page.evaluate(() => window.workspaceHost.opens)
    const clickCard = async (text, modifiers = []) => {
      const at = await host(page, 'select.where', { at: await charsBefore(text) })
      const point = await pagePoint('a', at.x + 40, at.y + 5)
      for (const key of modifiers) await page.keyboard.down(key)
      await page.mouse.click(point.x, point.y)
      for (const key of modifiers) await page.keyboard.up(key)
    }
    const opened = (placement) => until(async () => (await opens()).some((entry) => entry.method === 'host/open' && entry.params.link?.path === 'Title.kmotion' && entry.params.placement === placement))
    await clickCard('![[Title')
    step('a click on the card asks the host to open its file', await opened('tab'), JSON.stringify((await opens()).at(-1)))
    await showLine(7)
    await clickCard('![[Title', [mod])
    step('Cmd/Ctrl+click opens it beside the note', await opened('beside'), JSON.stringify((await opens()).at(-1)))
    const before = (await opens()).length
    await select(await charsBefore('![[Title', 5))
    await page.keyboard.press('Enter')
    step('Enter with the caret in the card\'s embed opens its file', await until(async () => (await opens()).length > before && (await opens()).at(-1)?.params.link?.path === 'Title.kmotion'), JSON.stringify((await opens()).at(-1)))
    step('and types nothing', (await engineText()) === CARDS, JSON.stringify(await engineText()))
    // The file goes away: opening it is answered not-found, and the card turns muted.
    await page.evaluate(() => window.workspaceHost.files.delete('Notes/Title.kmotion'))
    await showLine(7)
    await clickCard('![[Title')
    step('a card the host answers not-found for turns muted', await until(async () => (await cards()).missing.includes('Title.kmotion')), JSON.stringify(await cards()))
    step('and no note is offered to create', (await (await frameOf('a')).getByTestId('note-link-missing-message').count()) === 0)
  }

  // Workspace images: an image the note links by path shows through the host's read, and a
  // pasted one goes to the host's asset store (asset.put) and is linked as kition-asset:<sha256>;
  // the workspace gets no file for it.
  {
    const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGMIc70CRAwQCgAmOgW99kNaOgAAAABJRU5ErkJggg=='
    await page.evaluate((base64) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      window.workspaceHost.files.set('Notes/pics/dot.png', { bytes: bytes.buffer, version: 1 })
    }, PNG)
    const IMAGES = '# Pictures\n\nA dot:\n\n![A dot](pics/dot.png)\n\nThe end.\n'
    await page.evaluate((text) => window.workspaceHost.write('Notes/Pictures.md', text), IMAGES)
    await open('Notes/Pictures.md')
    const kitFrame = await frameOf('a')
    const drawn = async () => (await host(page, 'image.wanted')).drawn
    step('an image the note links by path is drawn from the workspace', await until(async () => (await drawn()).includes('pics/dot.png'), 100), JSON.stringify(await host(page, 'image.wanted')))
    // Pasted at the end: kept in the asset store, linked by its hash, drawn from the store.
    const DOT = await page.evaluate(async (base64) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      return [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map((byte) => byte.toString(16).padStart(2, '0')).join('')
    }, PNG)
    const ASSET = `kition-asset:${DOT}`
    await showLine(10000)
    await kitFrame.evaluate((base64) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      const data = new DataTransfer()
      data.items.add(new File([bytes], 'dot.png', { type: 'image/png' }))
      document.querySelector('[data-testid="kit-text-sink"]').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    }, PNG)
    const puts = () => page.evaluate(() => window.workspaceHost.puts)
    const stored = () => page.evaluate((hash) => {
      const found = window.workspaceHost.assets.get(hash)
      return found ? { mime: found.mime, name: found.name, size: found.bytes.byteLength } : null
    }, DOT)
    const workspaceFiles = () => page.evaluate(() => [...window.workspaceHost.files.keys()].sort())
    const filesBefore = await workspaceFiles()
    step('a pasted image goes to the host\'s asset store', await until(async () => JSON.stringify(await puts()) === JSON.stringify([DOT])), JSON.stringify(await puts()))
    step('with its bytes, type and file name', JSON.stringify(await stored()) === JSON.stringify({ mime: 'image/png', name: 'dot.png', size: atob(PNG).length }), JSON.stringify(await stored()))
    const linked = await until(async () => (await editorText()).includes(`![dot](${ASSET})`))
    step('the note links it as kition-asset:<sha256>', linked, JSON.stringify(await editorText()))
    // Its line is drawn once the caret leaves it.
    await showLine(1)
    {
      const box = await (await canvasOf('a')).boundingBox()
      await page.mouse.click(box.x + box.width - 20, box.y + 20)
    }
    step('and draws it', await until(async () => (await drawn()).includes(ASSET), 100), JSON.stringify(await host(page, 'image.wanted')))
    // Dropped on the first line: kept the same way, linked where it was dropped.
    const first = await host(page, 'select.where', { at: 0 })
    const point = await pagePoint('a', first.x + 1, first.y + first.height / 2)
    await kitFrame.evaluate(([base64, x, y]) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      const data = new DataTransfer()
      data.items.add(new File([bytes], 'dropped.png', { type: 'image/png' }))
      const target = document.querySelector('[data-testid="note-editor"]')
      const drop = new DragEvent('drop', { clientX: x, clientY: y, bubbles: true, cancelable: true, dataTransfer: data })
      target.dispatchEvent(drop)
    }, [PNG, point.x - (await (await page.$('#kit-a')).boundingBox()).x, point.y - (await (await page.$('#kit-a')).boundingBox()).y])
    step('a dropped image is kept too', await until(async () => (await puts()).length === 2 && (await puts())[1] === DOT), JSON.stringify(await puts()))
    step('and linked where it was dropped', await until(async () => (await editorText()).split('\n')[0].includes(`![dropped](${ASSET})`)), JSON.stringify((await editorText()).slice(0, 80)))

    // HTML pasted from a document site: its pictures are web addresses, signed to expire within
    // minutes. Each is downloaded by the host (host/fetchImage), kept in the asset store,
    // and linked in place of its address; one the host cannot download stays linked by address.
    const SIGNED = 'https://docs.example/uploader/x/i/Ab3dPictureId42x.jpg?g=Fx7docFileGuid9z&accessToken=eyJhbGciOiJIUzI1NiJ9.e30.sig'
    const GONE = 'https://docs.example/uploader/gone.png'
    await page.evaluate(([base64, url]) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      window.workspaceHost.web.set(url, { bytes: bytes.buffer, mime: 'image/png' })
    }, [PNG, SIGNED])
    await showLine(10000)
    await kitFrame.evaluate(([signed, gone]) => {
      const data = new DataTransfer()
      data.setData('text/html', `<ul><li>Writer</li></ul><p><img src="${signed.replaceAll('&', '&amp;')}"></p><p><img src="${gone}" alt="gone"></p>`)
      data.setData('text/plain', 'Writer')
      document.querySelector('[data-testid="kit-text-sink"]').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    }, [SIGNED, GONE])
    step('pasted HTML asks the host for each picture by its address', await until(async () => (await page.evaluate(() => window.workspaceHost.fetched)).length === 2), JSON.stringify(await page.evaluate(() => window.workspaceHost.fetched)))
    step('a picture pasted by its web address goes to the asset store', await until(async () => (await puts()).length === 3 && (await puts())[2] === DOT), JSON.stringify(await puts()))
    step('the note links the kept asset, not the address', await until(async () => (await editorText()).includes(`![](${ASSET})`) && !(await editorText()).includes(SIGNED)), JSON.stringify((await editorText()).slice(-400)))
    step('a picture the host could not download stays linked by its address', (await editorText()).includes(`![gone](${GONE})`), JSON.stringify((await editorText()).slice(-200)))
    step('and the text around the pictures goes in', (await editorText()).includes('- Writer'), JSON.stringify((await editorText()).slice(-400)))
    const toast = (await kitFrame.locator('body').innerText()).includes('Pictures not kept: 1.')
    step('the person is told of the picture that was not kept', toast)
    step('no picture became a workspace file', JSON.stringify(await workspaceFiles()) === JSON.stringify(filesBefore), JSON.stringify(await workspaceFiles()))

    // A host without the asset store takes no new picture: the paste is refused and the person told.
    await page.evaluate(() => {
      window.workspaceHost.servesAssets = false
    })
    await open('Notes/Pictures.md')
    const noStore = await frameOf('a')
    const textBefore = await editorText()
    await showLine(10000)
    await noStore.evaluate((base64) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      const data = new DataTransfer()
      data.items.add(new File([bytes], 'dot.png', { type: 'image/png' }))
      document.querySelector('[data-testid="kit-text-sink"]').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    }, PNG)
    step('without an asset store a pasted image is refused with a notice', await until(async () => (await noStore.locator('body').innerText()).includes('Pictures cannot be added here')))
    step('and neither the note nor the workspace changes', (await editorText()) === textBefore && (await puts()).length === 3 && JSON.stringify(await workspaceFiles()) === JSON.stringify(filesBefore), JSON.stringify({ puts: await puts(), files: await workspaceFiles() }))
    await page.evaluate(() => {
      window.workspaceHost.servesAssets = true
    })

    // A picture takes its time to download, and the person goes on in the note meanwhile: it goes
    // in where it was pasted, over what was selected then, and leaves what is selected now.
    const SLOW = 'https://docs.example/slow.png'
    const SENTENCES = '# Slow\n\nReplace this here.\n\nKeep that there.\n'
    await page.evaluate(([base64, url, text]) => {
      const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0))
      window.workspaceHost.web.set(url, { bytes: bytes.buffer, mime: 'image/png', ready: new Promise((resolve) => { window.slowPicture = resolve }) })
      window.workspaceHost.write('Notes/Slow.md', text)
    }, [PNG, SLOW, SENTENCES])
    await open('Notes/Slow.md')
    const slow = await frameOf('a')
    /** Pastes `html` at `selector`; answers whether the field was left to take it itself. */
    const pasteHtml = (html, selector = '[data-testid="kit-text-sink"]') => slow.evaluate(([html, selector]) => {
      const data = new DataTransfer()
      data.setData('text/html', html)
      data.setData('text/plain', 'plain')
      return document.querySelector(selector).dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
    }, [html, selector])
    const selectText = async (text) => select(await charsBefore(text), await charsBefore(text, text.length))
    await selectText('this')
    await pasteHtml(`<p><img src="${SLOW}" alt="slow"></p>`)
    step('a slow picture is asked for', await until(async () => (await page.evaluate((url) => window.workspaceHost.fetched.includes(url), SLOW))))
    await selectText('that')
    await page.evaluate(() => window.slowPicture())
    const inPlace = SENTENCES.replace('this', `![slow](${ASSET})`)
    step('it goes in where it was pasted, not over what is selected when it came', await until(async () => (await editorText()) === inPlace), JSON.stringify(await editorText()))
    const now = await host(page, 'select.get')
    step('and what is selected stays selected', inPlace.slice(Math.min(now.anchor, now.focus), Math.max(now.anchor, now.focus)) === 'that', JSON.stringify(now))

    // A picture the pasted HTML holds in itself is kept in the asset store like any other.
    await selectText('there')
    await pasteHtml(`<p>held <img src="data:image/png;base64,${PNG}" alt="own"></p>`)
    step('a picture held in the pasted HTML is kept and linked', await until(async () => (await editorText()).includes(`held ![own](${ASSET})`)), JSON.stringify(await editorText()))

    // A paste in a field over the note (a comment, the find bar, a property) is that field's.
    const beforeField = await editorText()
    const left = await slow.evaluate(() => {
      const field = document.createElement('textarea')
      field.id = 'another-field'
      document.querySelector('.kui-app').append(field)
      field.focus()
    }).then(() => pasteHtml('<p><b>Not</b> for the note</p>', '#another-field'))
    await page.waitForTimeout(500)
    step('a paste in another field is left to that field', left === true)
    step('and the note keeps its text', (await editorText()) === beforeField, JSON.stringify(await editorText()))
    await slow.evaluate(() => document.getElementById('another-field').remove())
  }

  // A right click on a picture opens the picture's own menu: the picture stays a picture and the
  // caret where it was; its rows act on the picture, never on the text around it.
  {
    const TEXT = '# Menu\n\nBefore\n\n![A dot](pics/big.png)\n\nAfter\n'
    const HASH = await page.evaluate(async (text) => {
      const canvas = document.createElement('canvas')
      const picture = (width, height, color, type) => {
        canvas.width = width
        canvas.height = height
        const context = canvas.getContext('2d')
        context.fillStyle = color
        context.fillRect(0, 0, width, height)
        return new Promise((resolve) => canvas.toBlob((blob) => resolve(blob.arrayBuffer()), type))
      }
      const { workspaceHost } = window
      workspaceHost.files.set('Notes/pics/big.png', { bytes: await picture(400, 200, '#5645d4', 'image/png'), version: 1 })
      const other = await picture(300, 150, '#d44556', 'image/jpeg')
      workspaceHost.files.set('Elsewhere/new one.jpg', { bytes: other, version: 1 })
      workspaceHost.write('Notes/Menu.md', text)
      workspaceHost.picks = []
      return [...new Uint8Array(await crypto.subtle.digest('SHA-256', other))].map((byte) => byte.toString(16).padStart(2, '0')).join('')
    }, TEXT)
    const NEW = `![new one](kition-asset:${HASH})`
    const frame = async () => frameOf('a')
    const menu = async () => (await frame()).getByTestId('note-picture-menu')
    const drawn = async () => (await host(page, 'image.wanted')).drawn
    /** Right-clicks the picture on the line of `source`, in its right half. */
    const rightClick = async (source) => {
      const at = await host(page, 'select.where', { at: await charsBefore(source) })
      const point = await pagePoint('a', at.x + 250, at.y + at.height - 60)
      await page.mouse.click(point.x, point.y, { button: 'right' })
      return until(async () => (await menu()).isVisible())
    }
    const rows = async () => (await menu()).getByRole('menuitem').evaluateAll((items) => items.map((item) => item.getAttribute('data-testid')))
    const press = async (testId) => (await frame()).getByTestId(testId).click()
    /** What the note wrote to the clipboard, kept by the frame (a test's browser may refuse the real one). */
    const keepCopies = async () =>
      (await frame()).evaluate(() => {
        window.copies = []
        const keep = (name, take) => Object.defineProperty(navigator.clipboard, name, { configurable: true, value: async (given) => void window.copies.push(await take(given)) })
        keep('writeText', async (text) => text)
        keep('write', async ([item]) => {
          const bitmap = await createImageBitmap(await item.getType('image/png'))
          return `${item.types.join()} ${bitmap.width}x${bitmap.height}`
        })
      })
    const copied = async () => (await frame()).evaluate(() => window.copies.at(-1))

    await open('Notes/Menu.md')
    await until(async () => (await drawn()).includes('pics/big.png'))
    await keepCopies()
    await caretAfter('Before')
    const caret = JSON.stringify(await host(page, 'select.get'))
    step('a right click on a picture opens the picture menu', await rightClick('![A dot]'))
    step('and not the text menu', (await (await frame()).getByTestId('note-context-menu').count()) === 0)
    step(
      'with the rows of a workspace picture',
      JSON.stringify(await rows()) === JSON.stringify(['note-clipboard-copy', 'note-clipboard-delete', 'note-control-picture-change', 'note-control-picture-open', 'note-control-picture-save', 'note-control-picture-copy-link']),
      JSON.stringify(await rows()),
    )
    // The picture is not selected: a key shown there would act on the text at the caret.
    step('which name no keys', !/Cmd|Ctrl|⌘/.test(await (await menu()).innerText()) && (await (await menu()).innerText()).match(/Delete/g)?.length === 1, JSON.stringify(await (await menu()).innerText()))
    step('the picture stays drawn, the caret where it was', (await drawn()).includes('pics/big.png') && JSON.stringify(await host(page, 'select.get')) === caret, JSON.stringify(await host(page, 'select.get')))
    // SHOT=<dir> keeps a picture of the menu there.
    if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/picture-menu-${which}.png` })
    await press('note-clipboard-copy')
    step('Copy puts the picture on the clipboard', await until(async () => (await copied()) === 'image/png 400x200'), JSON.stringify(await copied()))
    await rightClick('![A dot]')
    await press('note-control-picture-copy-link')
    step('Copy link copies its Markdown', await until(async () => (await copied()) === '![A dot](pics/big.png)'), JSON.stringify(await copied()))
    await rightClick('![A dot]')
    await press('note-control-picture-open')
    step(
      'Open picture opens its file in the host',
      await until(async () => page.evaluate(() => window.workspaceHost.opens.at(-1)?.params.link?.path === '/Notes/pics/big.png')),
      JSON.stringify(await page.evaluate(() => window.workspaceHost.opens.at(-1))),
    )
    await rightClick('![A dot]')
    await press('note-control-picture-save')
    step(
      'Save picture as writes its bytes to a new file',
      await until(() =>
        page.evaluate(() => {
          const { files } = window.workspaceHost
          const saved = files.get('Notes/big.png')
          return saved?.bytes.byteLength === files.get('Notes/pics/big.png').bytes.byteLength
        }),
      ),
      JSON.stringify(await page.evaluate(() => [...window.workspaceHost.files.keys()])),
    )
    step('none of these changed the note', (await engineText()) === TEXT, JSON.stringify(await engineText()))

    // Change picture: the person's choice is kept as a pasted picture is; a cancel changes nothing.
    await rightClick('![A dot]')
    await press('note-control-picture-change')
    await page.waitForTimeout(300)
    step('Change picture cancelled changes nothing', (await engineText()) === TEXT, JSON.stringify(await engineText()))
    await page.evaluate(() => window.workspaceHost.picks.push('Elsewhere/new one.jpg'))
    await rightClick('![A dot]')
    await press('note-control-picture-change')
    step('Change picture links the chosen one in its place', await until(async () => (await engineText()) === TEXT.replace('![A dot](pics/big.png)', NEW)), JSON.stringify(await engineText()))
    step('and draws it', await until(async () => (await drawn()).includes(`kition-asset:${HASH}`)), JSON.stringify(await drawn()))
    step('a picture the host keeps by its hash has no file to open', (await rightClick('![new one]')) && !(await rows()).includes('note-control-picture-open'), JSON.stringify(await rows()))
    await press('note-clipboard-copy')
    step('and is copied as a PNG', await until(async () => (await copied()) === 'image/png 300x150'), JSON.stringify(await copied()))

    // Delete: the picture goes with its line, its file stays, and one undo brings it back.
    await rightClick('![new one]')
    await press('note-clipboard-delete')
    step('Delete takes the picture out with its line', await until(async () => (await engineText()) === '# Menu\n\nBefore\n\nAfter\n'), JSON.stringify(await engineText()))
    await page.keyboard.press(`${mod}+z`)
    step('one undo brings it back', await until(async () => (await engineText()) === TEXT.replace('![A dot](pics/big.png)', NEW)), JSON.stringify(await engineText()))

    // A read-only note: the rows that change nothing.
    await page.evaluate((text) => {
      window.workspaceHost.write('Notes/Menu.md', text)
      return window.workspaceHost.open('Notes/Menu.md', 'a', true)
    }, TEXT)
    await until(async () => (await drawn()).includes('pics/big.png'))
    step(
      'a read-only note keeps the rows that change nothing',
      (await rightClick('![A dot]')) && JSON.stringify(await rows()) === JSON.stringify(['note-clipboard-copy', 'note-control-picture-open', 'note-control-picture-save', 'note-control-picture-copy-link']),
      JSON.stringify(await rows()),
    )
    await page.keyboard.press('Escape')
    await page.evaluate(() => {
      window.workspaceHost.picks = null
    })
  }

  // Files dropped on the note are linked where they were dropped: a workspace file dragged from the
  // host's file list (its path as text/plain) as [[Name]] for a note and ![[path]] for any other
  // file; a file from outside that is not a picture, of any type, is added beside the note and
  // embedded, wherever over the note it is dropped; other dropped text goes in as text.
  {
    await page.evaluate(() => window.workspaceHost.write('Title.kmotion', '{}'))
    await page.evaluate((text) => window.workspaceHost.write('Notes/Dropping.md', text), '# Dropping\n\nThe end.\n')
    await open('Notes/Dropping.md')
    const kitFrame = await frameOf('a')
    /**
     * Drops `items` (`{ text }` or `{ file: [name, type, text] }`) on the first character of the
     * note; with `margin`, in the margin left of it; with `on`, on that element (over the note).
     */
    const dropFirst = async (items, { margin = false, on = '[data-testid="note-editor"]' } = {}) => {
      const first = await host(page, 'select.where', { at: 0 })
      const point = await pagePoint('a', first.x + 1, first.y + first.height / 2)
      const frameBox = await (await page.$('#kit-a')).boundingBox()
      await kitFrame.evaluate(([items, x, y, margin, on]) => {
        const data = new DataTransfer()
        for (const item of items) {
          if (item.text !== undefined) data.setData('text/plain', item.text)
          else data.items.add(new File([item.file[2]], item.file[0], { type: item.file[1] }))
        }
        const target = document.querySelector(on)
        if (margin) x = document.querySelector('[data-testid="note-editor"]').getBoundingClientRect().left + 2
        const over = new DragEvent('dragover', { clientX: x, clientY: y, bubbles: true, cancelable: true, dataTransfer: data })
        target.dispatchEvent(over)
        if (!over.defaultPrevented) throw new Error('the note refused the drag')
        target.dispatchEvent(new DragEvent('drop', { clientX: x, clientY: y, bubbles: true, cancelable: true, dataTransfer: data }))
      }, [items, point.x - frameBox.x, point.y - frameBox.y, margin, on])
    }
    const firstLine = async () => (await editorText()).split('\n')[0]
    await dropFirst([{ text: 'Plan.md' }])
    step('a note dragged from the file list is linked by its name', await until(async () => (await firstLine()).startsWith('[[Plan]]')), JSON.stringify(await firstLine()))
    await dropFirst([{ text: 'Notes/pics/dot.png' }])
    step('a picture beside the note is embedded by its relative path', await until(async () => (await firstLine()).startsWith('![[pics/dot.png]]')), JSON.stringify(await firstLine()))
    await dropFirst([{ text: 'Title.kmotion' }])
    step('another kit\'s file elsewhere is embedded from the workspace root', await until(async () => (await firstLine()).startsWith('![[/Title.kmotion]]')), JSON.stringify(await firstLine()))
    await dropFirst([{ file: ['report.pdf', 'application/pdf', '%PDF-1.4'] }])
    step('a file from outside is added beside the note', await until(async () => (await fileText('Notes/report.pdf')) === '%PDF-1.4'), JSON.stringify(await page.evaluate(() => [...window.workspaceHost.files.keys()])))
    step('and embedded where it was dropped', await until(async () => (await firstLine()).startsWith('![[report.pdf]]')), JSON.stringify(await firstLine()))
    await dropFirst([{ text: 'Some words ' }])
    step('dropped text that names no file goes in as text', await until(async () => (await firstLine()).startsWith('Some words ![[report.pdf]]')), JSON.stringify(await firstLine()))
    // Any file goes, of any type: WebKit lists a dragged file only as the type `Files` until the
    // drop, with no item (pictures and recordings excepted), so that alone is taken, as a copy.
    const listedOnly = await kitFrame.evaluate(() => {
      const over = new Event('dragover', { bubbles: true, cancelable: true })
      const data = { types: ['Files'], items: [], files: [], dropEffect: 'none', getData: () => '' }
      Object.defineProperty(over, 'dataTransfer', { value: data })
      document.querySelector('[data-testid="note-editor"]').dispatchEvent(over)
      return { taken: over.defaultPrevented, effect: data.dropEffect }
    })
    step('a drag that lists its file only as the type Files is taken as a copy', listedOnly.taken && listedOnly.effect === 'copy', JSON.stringify(listedOnly))
    await dropFirst([{ file: ['verification.json', '', '{"ok":true}'] }])
    step('a .json file with no MIME type is added beside the note', await until(async () => (await fileText('Notes/verification.json')) === '{"ok":true}'), JSON.stringify(await page.evaluate(() => [...window.workspaceHost.files.keys()])))
    step('and embedded where it was dropped', await until(async () => (await firstLine()).startsWith('![[verification.json]]')), JSON.stringify(await firstLine()))
    await dropFirst([{ file: ['LICENSE', '', 'MIT'] }], { margin: true })
    step('a file with no extension dropped in the margin is added beside the note', await until(async () => (await fileText('Notes/LICENSE')) === 'MIT'), JSON.stringify(await page.evaluate(() => [...window.workspaceHost.files.keys()])))
    step('and embedded at the nearest place', await until(async () => (await firstLine()).startsWith('![[LICENSE]]![[verification.json]]')), JSON.stringify(await firstLine()))
    await dropFirst([{ file: ['data.bin', 'application/octet-stream', 'b'] }], { on: '[data-testid="kit-text-sink"]' })
    step('a file dropped over the text field is added too', await until(async () => (await firstLine()).startsWith('![[data.bin]]')), JSON.stringify(await firstLine()))
    const unreadable = await kitFrame.evaluate(() => {
      const drop = new Event('drop', { bubbles: true, cancelable: true })
      Object.defineProperty(drop, 'dataTransfer', { value: { types: ['text/uri-list'], items: [], files: [], getData: (type) => (type === 'text/uri-list' ? 'file:///tmp/promised.json' : '') } })
      document.querySelector('[data-testid="note-editor"]').dispatchEvent(drop)
      return drop.defaultPrevented
    })
    step('a drop of a file only given by its file: address says it could not be read', unreadable && (await until(async () => (await kitFrame.locator('body').innerText()).includes('could not be read from that app'))))
  }

  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  step('workspace flow ran to the end', false, error instanceof Error ? error.stack : String(error))
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} step(s) failed in ${which}` : `all steps passed in ${which}`)
process.exit(failures ? 1 : 0)
