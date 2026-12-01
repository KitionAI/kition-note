// Two actual kit frames start from the same stored replica. The host controls submission order
// so both writers have pending text when the first submission is delivered.
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { selectChars, primaryKey } from './canvasHelpers.mjs'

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
async function submit(slot) {
  await page.evaluate(async ([slot, sequence]) => {
    const from = window.workspaceHost.connection(slot).live
    const to = window.workspaceHost.connection(slot === 'a' ? 'b' : 'a').live
    const { changes, blobs } = await from.export()
    if (!changes.byteLength) throw Error('expected a pending submission from ' + slot)
    await from.accept(sequence, changes)
    await to.receive(sequence, changes, blobs)
  }, [slot, ++sequence])
}
const peer = { principal: 'ada', name: 'Ada', color: '#2563eb', selection: [] }
const at = offset => ({ object: 'note', field: 'body', offset })
const marks = kind => frame('a').locator('[data-mark="' + kind + '"]').first()
const shots = 'test-results/live-' + which

// Compare screenshot pixels to the same area with the overlay hidden. Only pixels actually
// painted in the assigned colour (or its 32% selection tint) count.
async function picture(kind, scheme, locator, opacity = 1) {
  const bounds = await locator.boundingBox()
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
  const { thread } = await run('a', 'comment.add', { from: 11, to: 14, body: 'Check this word' })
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
    await submit('b')
    const merged = base.slice(0,a)+'A'+base.slice(a,b)+'B'+base.slice(b)
    for (const slot of ['a','b']) assert.equal(await text(slot), merged)
    await frame('a').getByTestId('kit-text-sink').focus()
    await page.keyboard.press((await primaryKey(page)) + '+z')
    await submit('a')
    for (const slot of ['a','b']) assert.equal(await text(slot), base.slice(0,b)+'B'+base.slice(b))
    console.log('PASS overlapping typing and personal undo at', a, b)
  }
  assert.deepEqual(await page.evaluate(() => window.workspaceHost.requests), [])
  const scope = 'thread:' + thread
  const lease = { scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }
  await page.evaluate(lease => { window.workspaceHost.leases = [lease]; window.workspaceHost.connection('a').leasesChanged([lease]) }, lease)
  await assert.rejects(run('a','comment.resolve',{ thread, resolved: true }), /held|editing|lease/i)
  assert.equal((await run('a','comment.threads')).threads[0].resolved, false)
  await mkdir(shots, { recursive: true })
  for (const scheme of ['light','dark']) {
    await page.evaluate(scheme => window.workspaceHost.connection('a').setTheme({ colorScheme: scheme, tokens: {} }), scheme)
    await page.evaluate(p => window.workspaceHost.connection('a').peersChanged([p]), { ...peer, caret: at(8) })
    const caret = marks('caret')
    await caret.waitFor()
    const box = await caret.boundingBox()
    await page.mouse.move(box.x + 1, box.y + box.height/2)
    const flag = caret.locator('.kui-collaborator-flag')
    assert.equal(await flag.innerText(), 'Ada')
    await picture('caret', scheme, caret)
    await picture('name', scheme, flag)
    await page.evaluate(p => window.workspaceHost.connection('a').peersChanged([p]), { ...peer, textRange: { anchor: at(9), focus: at(5) } })
    await marks('range').waitFor()
    await picture('selection', scheme, marks('range'), 0.32)
    await marks('lease').waitFor()
    await picture('lease', scheme, marks('lease'))
  }
  await page.emulateMedia({ media: 'print' })
  assert.equal(await marks('caret').isVisible(), false)
} finally {
  await browser.close()
  await server.close()
}
