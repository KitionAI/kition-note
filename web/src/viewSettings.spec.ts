import { describe, expect, it } from 'vitest'
import { OUTLINE_MIN_EDITOR, outlineAtOpen } from './viewSettings'

describe('the outline when a note opens', () => {
  it('is as the person left it last, off at first', () => {
    expect(outlineAtOpen(undefined, 1280)).toBe(false)
    expect(outlineAtOpen(false, 1280)).toBe(false)
    expect(outlineAtOpen(true, 1280)).toBe(true)
  })

  it('leaves the room to the note in a narrow editor', () => {
    expect(outlineAtOpen(true, OUTLINE_MIN_EDITOR)).toBe(true)
    expect(outlineAtOpen(true, OUTLINE_MIN_EDITOR - 1)).toBe(false)
    expect(outlineAtOpen(true, 0)).toBe(true)
  })
})
