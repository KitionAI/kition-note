import { describe, expect, it } from 'vitest'
import { PROPERTY_KINDS, addProperty, pastedValue, startValue } from './Properties'
import { noteMenus } from './menus'
import type { NoteRun } from './useNote'

/**
 * A note with the properties `keys` when it is written, as its engine answers: one it has stays when
 * the property is to be `new`. Asked before that, it does not have them yet.
 */
function note(...keys: string[]) {
  const written: unknown[] = []
  const run = async (command: string, params: Record<string, unknown> = {}) => {
    if (command === 'property.list') return { properties: [] }
    if (params.new === true && keys.includes(String(params.key))) return { changed: false }
    written.push([command, params])
    return { changed: true }
  }
  return { run: run as NoteRun, written }
}

describe('adding a property', () => {
  it('leaves the one of that name the note has by now', async () => {
    const { run, written } = note('title', 'status')
    expect(await addProperty(run, 'status')).toBe(false)
    expect(written).toEqual([])
  })

  it('writes an empty one under a name that is free by now', async () => {
    const { run, written } = note('title')
    expect(await addProperty(run, 'Title')).toBe(true)
    expect(written).toEqual([['property.set', { key: 'Title', value: null, new: true }]])
  })
})

describe('the type of a new property', () => {
  const now = new Date(2026, 2, 5, 7, 4)

  it('is what its first value reads as', () => {
    expect(PROPERTY_KINDS.map((kind) => [kind, startValue(kind, now)])).toEqual([
      ['text', null],
      ['list', []],
      ['tags', []],
      ['number', 0],
      ['checkbox', false],
      ['date', '2026-03-05'],
      ['datetime', '2026-03-05T07:04'],
    ])
  })

  it('goes with the name, and leaves a property the note has', async () => {
    const { run, written } = note('done')
    expect(await addProperty(run, 'done', 'checkbox')).toBe(false)
    expect(await addProperty(run, 'topics', 'list')).toBe(true)
    expect(written).toEqual([['property.set', { key: 'topics', value: [], new: true }]])
  })

  it('has a row each in Insert > Property, the first with the key', () => {
    const rows = noteMenus((key) => key).filter((row) => row.path.join('/') === 'Insert/Property')
    expect(rows.map((row) => row.command)).toEqual(PROPERTY_KINDS.map((kind) => `kit:property-${kind}`))
    expect(rows.map((row) => row.shortcut)).toEqual(['Cmd+;', null, null, null, null, null, null])
  })
})

describe('a paste in a property', () => {
  const clipboard = (types: Record<string, string>) => ({ getData: (type: string) => types[type] ?? '' })

  it('is the plain text, on one line', () => {
    expect(pastedValue(clipboard({ 'text/html': '<b>Launch</b> plan', 'text/plain': 'Launch plan' }))).toBe('Launch plan')
    expect(pastedValue(clipboard({ 'text/plain': 'Launch\r\n  plan\n\nnow' }))).toBe('Launch plan now')
  })

  it('is nothing for a picture alone', () => {
    expect(pastedValue(clipboard({ 'text/html': '<img src="data:image/png;base64,AAAA">' }))).toBe('')
  })
})
