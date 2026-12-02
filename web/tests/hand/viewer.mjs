// node tests/hand/viewer.mjs [chromium|webkit] [case]
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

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
].join('\n')
async function open(readOnly) {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/tests/workspace-host.html`)
  await page.waitForFunction(() => Boolean(window.workspaceHost))
  await page.evaluate(async ([text, view]) => {
    const host = window.workspaceHost
    host.write('Plan.md', '# Plan')
    host.write('Agenda.md', text)
    await host.open('Agenda.md', 'a', view)
  }, [note, readOnly])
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
  await kit.getByTestId('note-property-remove').waitFor()
  await page.keyboard.press('Escape')
  await block.getByTestId('note-properties-add').click()
  await block.getByTestId('note-property-new-key').waitFor()
}

const cases = { properties }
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
