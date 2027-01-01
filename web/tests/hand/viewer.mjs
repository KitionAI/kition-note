// node tests/hand/viewer.mjs [chromium|webkit] [case]
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { host, primaryKey } from '../canvasHelpers.mjs'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await ({ chromium, webkit })[which].launch()
const page = await browser.newPage({ viewport: { width: 1600, height: 1050 } })
const kit = page.frameLocator('#kit-a')
const body = kit.getByTestId('note-editor')
const errors = []
page.on('pageerror', (error) => errors.push(error.message))

const note = [
  '---', 'title: Minutes', 'tags: [work, weekly]', 'done: true', 'date: 2026-10-01', 'empty:', '---',
  '# Agenda', '', 'Read this passage.', '', '- [ ] Follow up', '',
  '| Day | Topic |', '| --- | --- |', '| Tue | Budget |', '',
  'See [[Plan]] and [the site](https://example.com/docs).', '', 'Also [[Missing]].', '',
  '> [!note]', '> A callout', '', '![Sample](dot.png)', '',
].join('\n')
async function open(readOnly, text = note) {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/tests/workspace-host.html`)
  await page.waitForFunction(() => Boolean(window.workspaceHost))
  await page.evaluate(async ([text, view]) => {
    const host = window.workspaceHost
    const png = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGMIc70CRAwQCgAmOgW99kNaOgAAAABJRU5ErkJggg=='
    host.files.set('dot.png', { bytes: Uint8Array.from(atob(png), c => c.charCodeAt(0)).buffer, version: 1 })
    host.write('Plan.md', '# Plan')
    host.write('Agenda.md', text)
    await host.open('Agenda.md', 'a', view)
  }, [text, readOnly])
  await kit.getByTestId('note-properties-heading').waitFor()
  await kit.getByTestId('kit-canvas-surface').waitFor()
  assert.equal(await body.getAttribute('data-read-only'), readOnly ? 'true' : null)
}

async function properties() {
  await open(true)
  const block = kit.getByTestId('note-properties')
  const controls = block.locator('input, button, textarea, select, [contenteditable], [data-placeholder], [role="checkbox"]')
  assert.equal(await controls.count(), 0)
  const value = key => block.locator(`[data-key="${key}"] .note-property-value`)
  assert.equal(await value('title').innerText(), 'Minutes')
  assert.match(await value('tags').innerText(), /work[\s,]+weekly/)
  assert.equal(await value('done').innerText(), 'true')
  assert.match(await value('date').innerText(), /2026/)
  assert.equal(await value('empty').innerText(), '')
  for (const field of [block.locator('[data-key="title"] .note-property-key'), value('title')]) {
    await field.dblclick({ position: { x: 18, y: 10 } })
    const selected = await field.evaluate(() => getSelection().toString().trim())
    assert.equal(selected, await field.innerText())
  }
  await block.getByTestId('note-properties-heading').click()
  await value('title').waitFor({ state: 'detached' })
  await block.getByTestId('note-properties-heading').click()
  await value('title').waitFor()

  await open(false)
  await block.getByTestId('note-property-key').first().waitFor()
  await block.getByTestId('note-property-icon').first().click()
  await kit.getByTestId('note-control-property-remove').waitFor()
  await page.keyboard.press('Escape')
  await block.getByTestId('note-properties-add').click()
  await block.getByTestId('note-property-new-key').waitFor()
}

const run = (command, params = {}) => page.evaluate(async ([command, params]) =>
  (await window.workspaceHost.connection().ai.run([{ command, params }], false)).completed[0].result, [command, params])

async function pagePoint(x, y) {
  const surface = await kit.getByTestId('kit-canvas-surface').boundingBox()
  const [vx, vy, , , zoom] = (await body.getAttribute('data-view')).split(',').map(Number)
  return { x: surface.x + (x - vx) * zoom, y: surface.y + (y - vy) * zoom }
}

async function charPoint(text, offset = 0) {
  assert.ok(note.includes(text))
  const at = await host(page, 'select.where', { at: note.indexOf(text) + offset })
  return pagePoint(at.x + 1, at.y + at.height / 2)
}

async function cellPoint() {
  const { tables: [table] } = await host(page, 'table.geometry')
  return pagePoint((table.columns[0] + table.columns[1]) / 2, (table.rows[1].top + table.rows[1].bottom) / 2)
}

const waitForSelection = text => page.waitForFunction(async expected => {
  const { completed } = await window.workspaceHost.connection().ai.run([{ command: 'select.get', params: {} }], false, { origin: 'system' })
  return completed[0].result.text === expected
}, text)

async function clipboard() {
  await open(true)
  const sink = kit.getByTestId('kit-text-sink')
  const menu = kit.getByTestId('note-context-menu')
  const copy = menu.getByTestId('note-clipboard-copy')
  const selectAll = menu.locator('[data-kit-ui-id="command:edit.selectAll"]')
  const rightClick = ({ x, y }) => page.mouse.click(x, y, { button: 'right' })
  const checkMenu = async (withSelection) => {
    await selectAll.waitFor()
    assert.equal(await copy.count(), Number(withSelection))
    assert.equal(await menu.getByRole('menuitem').count(), withSelection ? 2 : 1)
    assert.equal(await kit.getByTestId('note-table-menu').count(), 0)
  }
  for (const point of [await cellPoint(), await charPoint('Read this'), await charPoint('A callout', 2)]) {
    await rightClick(point)
    await checkMenu(false)
    await page.keyboard.press('Escape')
  }
  const start = await charPoint('Read this')
  const end = await charPoint('Read this', 4)
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(end.x, end.y, { steps: 6 })
  await page.mouse.up()
  await waitForSelection('Read')
  await kit.getByTestId('note-readonly-selection').waitFor()
  await rightClick(await cellPoint())
  await checkMenu(true)
  await body.evaluate(() => Object.defineProperty(navigator, 'clipboard', { configurable: true, value: {
    writeText: async text => { window.copiedText = text },
  } }))
  await copy.click()
  assert.equal(await body.evaluate(() => window.copiedText), 'Read')

  // Exercise the platform shortcut and the clipboard event a native Cut menu sends.
  const mod = await primaryKey(page)
  await body.evaluate(() => window.addEventListener('keydown', event => {
    if (event.code === 'KeyX') window.cutKeyPrevented = event.defaultPrevented
  }))
  await sink.focus()
  await body.evaluate(() => { window.copiedText = 'previous clipboard' })
  await page.keyboard.press(`${mod}+x`)
  assert.equal(await body.evaluate(() => window.cutKeyPrevented), true)
  assert.equal(await body.evaluate(() => window.copiedText), 'previous clipboard')
  await page.keyboard.press(`${mod}+c`)
  assert.equal(await body.evaluate(() => window.copiedText), 'Read')
  const transfer = type => body.evaluate((element, type) => {
    const data = new DataTransfer()
    data.setData('text/plain', 'previous clipboard')
    const event = new Event(type, { bubbles: true, cancelable: true })
    Object.defineProperty(event, 'clipboardData', { value: data })
    element.dispatchEvent(event)
    return { prevented: event.defaultPrevented, text: data.getData('text/plain') }
  }, type)
  assert.deepEqual(await transfer('cut'), { prevented: true, text: 'previous clipboard' })
  assert.deepEqual(await transfer('copy'), { prevented: true, text: 'Read' })
  assert.equal((await host(page, 'select.get')).text, 'Read')

  await rightClick(await cellPoint())
  await selectAll.click()
  await waitForSelection(note)
  await rightClick(await cellPoint())
  await copy.click()
  assert.equal(await body.evaluate(() => window.copiedText), note)
  const value = kit.locator('[data-key="title"] .note-property-value')
  await value.dblclick({ position: { x: 18, y: 10 } })
  await value.click({ button: 'right', position: { x: 18, y: 10 } })
  await copy.click()
  assert.equal(await body.evaluate(() => window.copiedText), 'Minutes')
  assert.equal((await run('text.read')).text, note)

  await open(false)
  await rightClick(await cellPoint())
  await kit.getByTestId('note-table-menu').getByRole('menuitem').first().waitFor()
}

async function interactions() {
  await open(true)
  const mod = await primaryKey(page)
  const sink = kit.getByTestId('kit-text-sink')
  const popups = kit.locator('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"], .kui-toast')
  // Wait through the note's autosave interval, including asynchronous layout and image loading.
  await kit.locator('[data-testid="note-text"][data-pictures~="dot.png"]').waitFor({ state: 'attached' })
  await page.waitForTimeout(1200)
  assert.equal(await popups.count(), 0)
  assert.deepEqual(await page.evaluate(() => window.workspaceHost.notices), [])
  assert.equal(await body.locator('[data-placeholder], [placeholder], [contenteditable="true"]').count(), 0)
  assert.equal(await kit.getByTestId('note-table').count(), 0)
  assert.equal(await body.locator('[draggable="true"], [data-testid*="handle"], [data-testid*="resize"]').count(), 0)
  const clickText = async (text, offset = 0) => {
    const point = await charPoint(text, offset)
    await page.mouse.click(point.x, point.y)
  }
  // A click on the painted box neither toggles it nor puts the line into source editing.
  const task = await host(page, 'select.where', { at: note.indexOf('[ ]') })
  const box = await pagePoint(task.x + 10, task.y + task.height / 2)
  const selection = await host(page, 'select.get')
  await page.mouse.click(box.x, box.y)
  assert.deepEqual(await host(page, 'select.get'), selection)
  assert.equal((await run('text.read')).text, note)
  assert.equal(await popups.count(), 0)

  await clickText('Read this', 2)
  await sink.focus()
  await page.keyboard.press(`${mod}+a`)
  await waitForSelection(note)
  await kit.getByTestId('note-readonly-selection').waitFor()
  assert.equal(await sink.evaluate(field => field.readOnly), true)
  for (const keys of ['/tab', '#work', '[[Plan', '![[Plan']) {
    await page.keyboard.type(keys)
    assert.equal(await popups.count(), 0, keys)
  }
  for (const key of [`${mod}+k`, `${mod}+Semicolon`, `${mod}+Alt+f`, `${mod}+b`, 'Backspace', 'Enter']) {
    await page.keyboard.press(key)
    assert.equal(await popups.count(), 0, key)
    assert.equal(await kit.getByTestId('note-find-bar').count(), 0)
    assert.equal(await kit.getByTestId('note-property-new-key').count(), 0)
  }
  for (const type of ['compositionstart', 'compositionupdate', 'compositionend']) {
    await sink.evaluate((field, type) => field.dispatchEvent(new CompositionEvent(type, { data: '語', bubbles: true })), type)
    assert.equal(await kit.getByTestId('note-composition').count(), 0)
    assert.equal(await kit.getByTestId('note-caret').count(), 0)
  }
  for (const [type, format] of [['paste', 'text/plain'], ['paste', 'text/html'], ['paste', 'image/png'], ['drop', 'text/uri-list'], ['drop', 'image/png']]) {
    const target = type === 'paste' ? sink : kit.getByTestId('kit-canvas-surface')
    const prevented = await target.evaluate((element, [type, format]) => {
      const data = new DataTransfer()
      if (format === 'image/png') data.items.add(new File(['image'], 'pasted.png', { type: format }))
      else data.setData(format, format === 'text/html' ? '<img src="https://example.com/pasted.png">' : 'https://example.com/paste')
      const event = new Event(type, { bubbles: true, cancelable: true })
      Object.defineProperty(event, type === 'paste' ? 'clipboardData' : 'dataTransfer', { value: data })
      element.dispatchEvent(event)
      return event.defaultPrevented
    }, [type, format])
    assert.ok(prevented, `${type} ${format}`)
  }
  assert.equal((await host(page, 'select.get')).text, note)
  assert.ok((await host(page, 'image.wanted')).drawn.includes('dot.png'))
  await kit.getByTestId('note-properties-heading').waitFor()
  assert.equal((await run('text.read')).text, note)
  assert.deepEqual(await page.evaluate(() => ({
    files: [...window.workspaceHost.files.keys()].sort(), version: window.workspaceHost.files.get('Agenda.md').version,
    fetched: window.workspaceHost.fetched, notices: window.workspaceHost.notices,
  })), { files: ['Agenda.md', 'Plan.md', 'dot.png'], version: 1, fetched: [], notices: [] })
  assert.equal(await popups.count(), 0)

  await page.keyboard.press(`${mod}+Shift+p`)
  const field = kit.getByTestId('note-palette-field')
  await field.fill('format.bold')
  await kit.getByTestId('note-palette-empty').waitFor()
  await field.fill('edit.selectAll')
  await kit.locator('[data-testid="note-palette-item"][data-command="edit.selectAll"]').waitFor()
  await page.keyboard.press('Escape')

  const from = await charPoint('the site', 1)
  const to = await charPoint('the site', 6)
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(to.x, to.y, { steps: 5 })
  await page.mouse.up()
  await waitForSelection('he si')
  assert.deepEqual(await page.evaluate(() => window.workspaceHost.opens), [])
  await clickText('[[Plan]]', 3)
  await page.waitForFunction(() => window.workspaceHost.opens.some(r => r.method === 'host/open' && r.params.link?.name === 'Plan'))
  await clickText('the site', 2)
  await page.waitForFunction(() => window.workspaceHost.opens.some(r => r.method === 'host/openUrl' && r.params.url === 'https://example.com/docs'))
  await clickText('[[Missing]]', 3)
  await page.waitForFunction(() => window.workspaceHost.opens.some(r => r.method === 'host/open' && r.params.link?.name === 'Missing'))
  await kit.locator('.kui-toast').filter({ hasText: 'The link could not be opened' }).waitFor()
  assert.equal(await kit.getByTestId('note-link-create').count(), 0)
  assert.equal(await page.evaluate(() => window.workspaceHost.files.has('Missing.md')), false)
}

async function frameInput() {
  await open(true)
  const sink = kit.getByTestId('kit-text-sink')
  await sink.focus()
  const mod = await primaryKey(page)
  await page.keyboard.press(`${mod}+a`)
  await kit.getByTestId('note-readonly-selection').waitFor()
  assert.equal((await host(page, 'select.get')).text, note)
  const nativeInput = await sink.evaluate(field => {
    let compositions = 0
    field.addEventListener('compositionupdate', () => { compositions++ }, { once: true })
    field.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, cancelable: true }))
    field.dispatchEvent(new CompositionEvent('compositionupdate', { bubbles: true, data: '語' }))
    field.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '語' }))
    const input = new InputEvent('beforeinput', { bubbles: true, cancelable: true, inputType: 'insertText', data: 'x' })
    field.dispatchEvent(input)
    return { intercepted: input.defaultPrevented, compositions }
  })
  assert.deepEqual(nativeInput, { intercepted: true, compositions: 0 })
  await page.keyboard.type('/table [[New]]')
  for (const target of [kit.locator('.kui-app'), kit.getByTestId('kit-canvas-surface')]) {
    for (const type of ['paste', 'dragover', 'drop']) {
      const cancelled = await target.evaluate((element, type) => {
        const data = new DataTransfer()
        data.setData('text/uri-list', 'https://example.com/drop')
        const event = new Event(type, { bubbles: true, cancelable: true })
        Object.defineProperty(event, type === 'paste' ? 'clipboardData' : 'dataTransfer', { value: data })
        return !element.dispatchEvent(event)
      }, type)
      assert.ok(cancelled, type)
    }
  }
  assert.equal(await kit.locator('[role="dialog"], [role="listbox"], .kui-toast').count(), 0)
  assert.equal(await kit.getByTestId('note-composition').count(), 0)
  assert.equal(await kit.getByTestId('note-caret').count(), 0)
  assert.equal((await host(page, 'select.get')).text, note)
  assert.equal((await run('text.read')).text, note)
  // Find's real text field still accepts ordinary input in the same viewer.
  await page.keyboard.press(`${mod}+f`)
  const search = kit.getByTestId('note-find-bar-input')
  await search.fill('')
  await search.pressSequentially('Budget')
  assert.equal(await search.inputValue(), 'Budget')
  await search.press('Escape')
  const frame = await (await body.elementHandle()).ownerFrame()
  await frame.waitForFunction(() => document.activeElement?.classList.contains('kui-app'))
  // Shortcuts from the reader surface must not open an editing dialog or property field.
  for (const key of [`${mod}+k`, `${mod}+Alt+f`, `${mod}+Semicolon`]) {
    await page.keyboard.press(key)
    assert.equal(await kit.locator('[role="dialog"], [data-testid="note-find-bar"], [data-testid="note-property-new-key"]').count(), 0, key)
  }
  const cell = await cellPoint()
  await page.mouse.move(cell.x, cell.y)
  assert.equal(await body.locator('.note-table-handle, .note-table-rail, [draggable="true"]').count(), 0)
  assert.equal((await run('text.read')).text, note)
}

async function navigation() {
  const text = [
    '---', 'title: Minutes', '---',
    'Read [the decision](#decision).', '', ...Array(70).fill('A paragraph.\n'),
    '## Decision', '', 'The meeting is on Wednesday.', '',
  ].join('\n')
  await open(true, text)
  const at = phrase => host(page, 'select.where', { at: text.indexOf(phrase) + 2 })
  const link = await at('the decision')
  const point = await pagePoint(link.x, link.y + link.height / 2)
  const heading = await at('Decision')
  const frame = await (await body.elementHandle()).ownerFrame()
  const visible = y => {
    const [, top, , height] = document.querySelector('[data-testid="note-editor"]').dataset.view.split(',').map(Number)
    return y >= top && y < top + height
  }
  assert.equal(await frame.evaluate(visible, heading.y), false)
  await page.mouse.click(point.x, point.y)
  await frame.waitForFunction(visible, heading.y)
  assert.deepEqual(await page.evaluate(() => window.workspaceHost.opens), [])
  assert.equal(await kit.getByTestId('note-caret').count(), 0)
  assert.equal((await run('text.read')).text, text)
}

async function quietOpen() {
  // Observe the frame from its first script. A toast could disappear before the canvas is ready.
  // A page of its own context: `browser.newPage()` gave `page` a context that opens no second page.
  const reader = await browser.newPage({ viewport: { width: 1600, height: 1050 } })
  try {
    await reader.addInitScript(() => {
      const popups = '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"], .kui-toast'
      window.openedPopups = []
      new MutationObserver(records => {
        for (const record of records) {
          for (const node of record.addedNodes) {
            if (node instanceof Element && (node.matches(popups) || node.querySelector(popups))) {
              window.openedPopups.push(node.textContent)
            }
          }
        }
      }).observe(document, { childList: true, subtree: true })
    })
    await reader.goto(`http://127.0.0.1:${server.httpServer.address().port}/tests/ai-host.html`)
    await reader.waitForFunction(() => Boolean(window.aiHost))
    await reader.evaluate(() => window.aiHost.open('Empty.md', '', true))
    const frame = reader.frameLocator('#kit')
    const editor = frame.getByTestId('note-editor')
    await frame.getByTestId('kit-canvas-surface').waitFor()
    await frame.getByTestId('note-ask-agent').waitFor()
    assert.equal(await editor.getAttribute('data-read-only'), 'true')
    assert.deepEqual(await editor.evaluate(() => window.openedPopups), [])
    assert.equal(await editor.locator('[placeholder], [data-placeholder], [contenteditable="true"]').count(), 0)
    assert.equal(await frame.getByTestId('note-caret').count(), 0)
    assert.equal(await frame.getByTestId('note-comment-add').count(), 0)
    assert.equal(await frame.getByTestId('note-ai-selection').count(), 0)
    assert.deepEqual(await reader.evaluate(() => window.aiHost.agent), [])
    await frame.getByTestId('note-ask-agent').click()
    await reader.waitForFunction(() => window.aiHost.agent.length === 1)
    assert.deepEqual(await reader.evaluate(() => window.aiHost.generated), [])
    assert.equal(await reader.evaluate(() => window.aiHost.file()), '')
  } finally {
    await reader.close()
  }
}

async function recording() {
  const source = '---\ntitle: Local sound\n---\nListen to ![Interview](voice.wav) here.\n'
  await open(true, source)
  await page.evaluate(() => {
    const buffer = new ArrayBuffer(44 + 16000)
    const view = new DataView(buffer)
    const label = (at, name) => new Uint8Array(buffer, at, name.length).set(new TextEncoder().encode(name))
    label(0, 'RIFF')
    label(8, 'WAVEfmt ')
    label(36, 'data')
    for (const [at, value] of [[4, 16036], [16, 16], [24, 8000], [28, 16000], [40, 16000]]) view.setUint32(at, value, true)
    for (const [at, value] of [[20, 1], [22, 1], [32, 2], [34, 16]]) view.setUint16(at, value, true)
    for (let i = 0; i < 8000; i++) view.setInt16(44 + i * 2, Math.sin(i * 0.3) * 8000, true)
    window.workspaceHost.files.set('voice.wav', { bytes: buffer, version: 1 })
  })
  const at = await host(page, 'select.where', { at: source.indexOf('Interview') + 2 })
  const click = await pagePoint(at.x + 1, at.y + at.height / 2)
  await page.mouse.click(click.x, click.y)
  const dialog = kit.getByTestId('note-recording')
  const play = dialog.getByTestId('note-recording-play')
  await play.click()
  const seek = dialog.getByRole('slider')
  await seek.evaluate(input => new Promise((resolve, reject) => {
    const end = performance.now() + 5000
    const check = () => {
      if (Number(input.value) > 0) resolve()
      else if (performance.now() > end) reject(new Error('the sound clock did not advance'))
      else requestAnimationFrame(check)
    }
    check()
  }))
  await page.keyboard.press('Escape')
  await dialog.waitFor({ state: 'detached' })
  assert.equal(await page.evaluate(() => window.workspaceHost.files.get('Agenda.md').version), 1)
}

const cases = { properties, clipboard, interactions, navigation, quietOpen, frameInput, recording }
try {
  for (const name of process.argv[3] ? [process.argv[3]] : Object.keys(cases)) {
    await cases[name]()
    console.log(`PASS ${which} viewer ${name}`)
  }
  assert.deepEqual(errors, [])
} finally {
  await browser.close()
  await server.close()
}
