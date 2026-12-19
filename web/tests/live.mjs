// Two actual kit frames start from the same stored KDM state. The host controls submission order
// so both writers have pending text when the first submission is delivered.
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { host, primaryKey, selectChars } from './canvasHelpers.mjs'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await ({ chromium, webkit })[which].launch()
const page = await browser.newPage({ viewport: { width: 1600, height: 900 } })
await page.addInitScript(() => localStorage.setItem('kit.note.autosave', 'off'))
const frame = slot => page.frameLocator('#kit-' + slot)
const run = (slot, command, params = {}) => page.evaluate(async ([slot, command, params]) =>
  (await window.workspaceHost.connection(slot).ai.run([{ command, params }], false)).completed[0].result, [slot, command, params])
const text = async slot => (await run(slot, 'text.read')).text
const focus = async (slot, at) => {
  await frame(slot).getByTestId('kit-text-sink').focus()
  await selectChars(page, (name, params) => run(slot, name, params), at, at, slot)
}
let sequence = 0
async function submit(slot, inspect = false) {
  const touched = await page.evaluate(async ([slot, sequence, inspect]) => {
    const from = window.workspaceHost.connection(slot).live
    const to = window.workspaceHost.connection(slot === 'a' ? 'b' : 'a').live
    const { changes, blobs } = await from.export()
    if (!changes.byteLength) throw Error('expected a pending submission from ' + slot)
    const objects = inspect ? await window.workspaceHost.connection(slot === 'a' ? 'b' : 'a').kdmState.touchedObjects([changes]) : null
    await from.accept(sequence, changes)
    await to.receive(sequence, changes, blobs)
    return objects
  }, [slot, ++sequence, inspect])
  if (inspect) assert.ok(touched[0].includes('note'))
}
const peer = { principal: 'ada', name: 'Ada', color: '#2563eb', selection: [] }
const at = offset => ({ object: 'note', field: 'body', offset })
const marks = kind => frame('a').locator('[data-mark="' + kind + '"]').first()
const shots = 'test-results/live-' + which

// Compare screenshot pixels to the same area with the overlay hidden. Only pixels actually
// painted in the assigned colour (or its 32% selection tint) count.
async function picture(kind, scheme, locator, opacity = 1, label) {
  let bounds = await locator.boundingBox()
  if (label) {
    const flag = await label.boundingBox()
    const x = Math.min(bounds.x, flag.x), y = Math.min(bounds.y, flag.y)
    bounds = { x, y, width: Math.max(bounds.x + bounds.width, flag.x + flag.width) - x, height: Math.max(bounds.y + bounds.height, flag.y + flag.height) - y }
  }
  assert.ok(bounds?.height > 0 && bounds.width > 0)
  const clip = { x: Math.floor(bounds.x), y: Math.floor(bounds.y), width: Math.ceil(bounds.width), height: Math.ceil(bounds.height) }
  const before = await page.screenshot({ clip, style: '.kui-collaboration-overlay { visibility: hidden !important; }' })
  const after = await page.screenshot({ clip, path: shots + '/' + scheme + '-' + kind + '.png' })
  const count = await page.evaluate(async ([before, after, opacity]) => {
    async function pixels(encoded) {
      const img = new Image()
      img.src = 'data:image/png;base64,' + encoded
      await img.decode()
      const canvas = document.createElement('canvas')
      canvas.width = img.width
      canvas.height = img.height
      const ctx = canvas.getContext('2d')
      ctx.drawImage(img, 0, 0)
      return ctx.getImageData(0, 0, canvas.width, canvas.height).data
    }
    const [a,b] = await Promise.all([pixels(before), pixels(after)])
    let count = 0
    for (let i = 0; i < a.length; i += 4) {
      if ([37,99,235].every((c,j) => Math.abs(b[i+j] - (opacity*c + (1-opacity)*a[i+j])) < 4) &&
          [0,1,2].some(j => Math.abs(b[i+j]-a[i+j]) > 8)) count++
    }
    return count
  }, [before.toString('base64'), after.toString('base64'), opacity])
  assert.ok(count >= 8, scheme + ' ' + kind + ' has only ' + count + ' peer-coloured pixels')
  console.log('PASS', scheme, kind, count, 'pixels')
}
try {
  await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/tests/workspace-host.html?live')
  await page.waitForFunction(() => !!window.workspaceHost)
  const open = async (slot, readOnly = false) => {
    await page.evaluate(([slot, readOnly]) => window.workspaceHost.open('Shared.md', slot, readOnly), [slot, readOnly])
    await frame(slot).getByTestId('kit-text-sink').waitFor({ state: 'attached' })
  }
  await page.evaluate(() => window.workspaceHost.write('Shared.md', 'One paragraph.'))
  await open('a')
  const { id: thread } = await run('a', 'comment.add', { anchor: { range: { start: 11, end: 14 } }, body: 'Check this word' })
  await page.evaluate(() => window.workspaceHost.connection('a').save())
  await open('b')
  await page.evaluate(() => Promise.all(['a','b'].map(slot => window.workspaceHost.connection(slot).live.start(0))))
  for (const [a,b] of [[3,3],[1,7]]) {
    const base = await text('a')
    await focus('a', a)
    await page.keyboard.type('A')
    await focus('b', b)
    await page.keyboard.type('B')
    assert.equal(await text('b'), base.slice(0,b) + 'B' + base.slice(b))
    await submit('a')
    await submit('b', true)
    const merged = base.slice(0,a)+'A'+base.slice(a,b)+'B'+base.slice(b)
    for (const slot of ['a','b']) assert.equal(await text(slot), merged)
    await frame('a').getByTestId('kit-text-sink').focus()
    await page.keyboard.press((await primaryKey(page)) + '+z')
    await submit('a')
    for (const slot of ['a','b']) assert.equal(await text(slot), base.slice(0,b)+'B'+base.slice(b))
    console.log('PASS overlapping typing and personal undo at', a, b)
  }
  assert.deepEqual(await page.evaluate(() => window.workspaceHost.requests), [])
  async function output() {
    const [html, pdf, thumbnail] = await Promise.all([
      host(page, 'file.export', { format: 'html' }, 'a'),
      host(page, 'file.export', { format: 'pdf' }, 'a'),
      page.evaluate(() => window.workspaceHost.connection('a').ai.preview(256)),
    ])
    assert.ok(html.data && pdf.data && thumbnail.png)
    return [html.data, pdf.data, thumbnail.png]
  }
  // comment.add answers the thread's id as `thread:{objectId}`, the lease's scope (kit.json `collaboration.leases`).
  const scope = thread
  const lease = { scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }
  await page.evaluate(lease => { window.workspaceHost.leases = [lease]; window.workspaceHost.connection('a').leasesChanged([lease]) }, lease)
  await assert.rejects(run('a','comment.resolve',{ id: thread, resolved: true }), /held|editing|lease/i)
  assert.equal((await run('a','comment.list')).threads[0].resolved, false)
  await frame('a').getByTestId('note-comments').click()
  const panel = frame('a').locator('[data-kit-ui-id="panel:comments"]')
  const leaseMark = panel.locator('[data-mark="lease"]')
  await leaseMark.waitFor()
  const bounds = await leaseMark.boundingBox()
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2)
  await leaseMark.getByText('Ada is editing', { exact: true }).waitFor()
  console.log('PASS hovering the thread shows its lease holder in the comments panel')
  await frame('a').getByRole('button', { name: 'Resolve', exact: true }).first().click()
  await page.waitForFunction(() => window.workspaceHost.notices.some(message => message.includes('Ada')))
  assert.equal((await run('a','comment.list')).threads[0].resolved, false)
  await frame('a').getByTestId('note-comments').click()
  await mkdir(shots, { recursive: true })
  for (const scheme of ['light','dark']) {
    await page.evaluate(scheme => window.workspaceHost.connection('a').setTheme({ colorScheme: scheme, tokens: {} }), scheme)
    await frame('a').locator('html[data-color-scheme="' + scheme + '"]').waitFor()
    await page.evaluate(p => window.workspaceHost.connection('a').peersChanged([p]), { ...peer, caret: at(8) })
    const caret = marks('caret')
    await caret.waitFor()
    const box = await caret.boundingBox()
    await page.mouse.move(box.x + 1, box.y + box.height/2)
    const flag = caret.locator('.kui-collaborator-flag')
    assert.equal(await flag.innerText(), 'Ada')
    await picture('caret', scheme, caret, 1, flag)
    await picture('name', scheme, flag)
    await page.evaluate(p => window.workspaceHost.connection('a').peersChanged([p]), { ...peer, textRange: { anchor: at(9), focus: at(5) } })
    await marks('range').waitFor()
    await picture('selection', scheme, marks('range'), 0.32)
    await marks('lease').waitFor()
    await picture('lease', scheme, marks('lease'))
  }
  const saved = await text('a')
  await page.evaluate(() => window.workspaceHost.connection('a').save())
  assert.equal(await page.evaluate(() => window.workspaceHost.text('Shared.md')), saved)
  await page.emulateMedia({ media: 'print' })
  assert.equal(await marks('caret').isVisible(), false)
  await page.emulateMedia({ media: 'screen' })
  const markedOutput = await output()
  await page.evaluate(() => {
    const host = window.workspaceHost
    host.leases = []
    host.connection('a').leasesChanged([])
    host.connection('a').peersChanged([])
  })
  await frame('a').locator('.kui-collaboration-overlay').waitFor({ state: 'detached' })
  const cleanOutput = await output()
  for (const [index, format] of ['HTML','print PDF','thumbnail'].entries()) {
    assert.ok(cleanOutput[index] === markedOutput[index], format + ' changed with collaboration overlays')
  }
  console.log('PASS HTML, print PDF and preview bytes with remote marks')
  await page.evaluate(() => window.workspaceHost.close('a'))
  await open('a', true)
  await page.evaluate(author => window.workspaceHost.connection('a').historyAuthors.show([{ author, objects: ['note'] }]), { principal: peer.principal, name: peer.name, color: peer.color })
  await marks('history').waitFor()
  await page.evaluate(() => window.workspaceHost.connection('a').historyAuthors.clear())
  await marks('history').waitFor({ state: 'detached' })
  async function clickPosition(offset) {
    const at = await host(page, 'select.where', { at: offset }, 'a')
    const [x,y,,,zoom] = (await frame('a').getByTestId('note-editor').getAttribute('data-view')).split(',').map(Number)
    const surface = await frame('a').locator('[data-testid="note-canvas"] canvas').first().boundingBox()
    return [surface.x + (at.x-x)*zoom + 0.5, surface.y + (at.y+at.height/2-y)*zoom]
  }
  const start = await clickPosition(8)
  const end = await clickPosition(2)
  await page.mouse.move(...start)
  await page.mouse.down()
  await page.mouse.move(...end, { steps: 8 })
  await page.mouse.up()
  await page.waitForFunction(() => {
    const presence = window.workspaceHost.presences.a
    return presence?.textRange?.anchor.offset === 8 && presence.textRange.focus.offset === 2 &&
      presence.caret?.offset === 2 && presence.selection.includes('note')
  })
  assert.equal(await text('a'), saved)
  console.log('PASS read-only range, history outlines and print exclusion')

  // Start both editors at the saved checkpoint for the in-place editing scenarios.
  // Property deletion preserves the YAML delimiters, whose source is hidden in the reader.
  await page.evaluate(() => { window.workspaceHost.close('a'); window.workspaceHost.close('b') })
  await open('a')
  await open('b')
  sequence = 0
  await page.evaluate(() => Promise.all(['a','b'].map(slot => window.workspaceHost.connection(slot).live.start(0))))
  const sink = frame('a').getByTestId('kit-text-sink')
  await focus('a', 4)
  await selectChars(page, (name, params) => run('a', name, params), 4, 7, 'a')
  await sink.evaluate(el => {
    el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    el.value = '界'
    el.dispatchEvent(new CompositionEvent('compositionupdate', { bubbles: true, data: '界' }))
  })
  const preedit = frame('a').getByTestId('note-composition')
  await preedit.waitFor()
  const before = await text('a')
  const view = await frame('a').getByTestId('note-editor').getAttribute('data-view')
  await run('b', 'text.replace', { start: 0, end: 0, text: 'Z' })
  await submit('b')
  assert.equal(await preedit.textContent(), '界')
  assert.ok(await sink.evaluate(el => document.activeElement === el && el.value === '界'))
  assert.equal(await frame('a').getByTestId('note-editor').getAttribute('data-view'), view)
  await sink.evaluate(el => el.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '界' })))
  await submit('a')
  const composed = 'Z' + before.slice(0,4) + '界' + before.slice(7)
  for (const slot of ['a','b']) assert.equal(await text(slot), composed)
  console.log('PASS remote change preserves composition, selection, focus and viewport')

  await run('b', 'property.set', { key: 'status', value: 'draft' })
  await submit('b')
  const field = frame('a').locator('[data-key="status"] [contenteditable="true"]').first()
  await field.fill('local draft')
  const tail = [...await text('b')].length
  await run('b', 'text.replace', { start: tail, end: tail, text: '!' })
  await submit('b')
  assert.equal(await field.textContent(), 'local draft')
  assert.ok(await field.evaluate(el => el === document.activeElement))
  await run('b', 'property.delete', { key: 'status' })
  await submit('b')
  await field.waitFor({ state: 'detached' })
  await page.waitForFunction(() => window.workspaceHost.notices.some(title => title.includes('was removed')))
  assert.ok(!(await text('a')).includes('local draft'))
  console.log('PASS open property draft survives a remote edit and closes on deletion')
} finally {
  await browser.close()
  await server.close()
}
