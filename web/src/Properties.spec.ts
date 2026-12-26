import { describe, expect, it } from 'vitest'
import { addProperty, pastedValue } from './Properties'
import type { NoteRun } from './useNote'

/** A note with the properties `keys` when it is asked. */
function note(...keys: string[]) {
  const written: unknown[] = []
  const run = async (command: string, params: Record<string, unknown> = {}) => {
    if (command === 'property.list') return { properties: keys.map((key) => ({ key })) }
    written.push([command, params])
    return {}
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
    expect(written).toEqual([['property.set', { key: 'Title', value: null }]])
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
