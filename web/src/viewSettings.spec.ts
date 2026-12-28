import { describe, expect, it } from 'vitest'
import { OUTLINE_MIN_EDITOR, OUTLINE_WIDTH, characterAt, outlineAtOpen, outlineWidthOf } from './viewSettings'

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

describe('the outline\'s width', () => {
  it('stays between the narrowest and the widest, in whole pixels', () => {
    expect(outlineWidthOf(320.4)).toBe(320)
    expect(outlineWidthOf(10)).toBe(OUTLINE_WIDTH.min)
    expect(outlineWidthOf(5000)).toBe(OUTLINE_WIDTH.max)
  })

  it('takes no other stored value', () => {
    expect([null, '300', Number.NaN, {}].map(outlineWidthOf)).toEqual([undefined, undefined, undefined, undefined])
  })
})

describe('the character at the top of the view', () => {
  // Rows of ten characters, 24 px apart.
  const top = async (at: number) => Math.floor(at / 10) * 24
  it('is the first one drawn there or below', async () => {
    expect(await characterAt(0, 500, top)).toBe(0)
    expect(await characterAt(240, 500, top)).toBe(100)
    expect(await characterAt(230, 500, top)).toBe(100)
    expect(await characterAt(241, 500, top)).toBe(110)
  })

  it('is the end of the note when nothing is that low', async () => {
    expect(await characterAt(1e9, 500, top)).toBe(500)
    expect(await characterAt(10, 0, top)).toBe(0)
  })
})
