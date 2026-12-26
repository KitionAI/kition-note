import { describe, expect, it } from 'vitest'
import { propertyNamed, type PropertyRow } from './Properties'

describe('adding a property', () => {
  const rows = [{ key: 'title', kind: 'text', values: ['Launch plan'], y: 0, height: 28, value: 11 }] satisfies PropertyRow[]

  it('finds the one of that name the note has, so its value is not written over', () => {
    expect(propertyNamed(rows, 'title')).toBe(rows[0])
    expect(propertyNamed(rows, 'Title')).toBeNull()
    expect(propertyNamed([], 'title')).toBeNull()
  })
})
