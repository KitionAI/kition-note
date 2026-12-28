import { describe, expect, it } from 'vitest'
import { documentScheme, documentThemeOf, markDocument, type DocumentTheme } from './documentTheme'

const marked = (theme: DocumentTheme, before: string[] = []) => {
  const names = new Set(before)
  const classList = { toggle: (name: string, on?: boolean) => (on ? names.add(name) : names.delete(name)) }
  markDocument(theme, { classList } as unknown as HTMLElement)
  return [...names]
}

describe('the document theme', () => {
  it('is the app\'s until the person chooses one', () => {
    expect(documentScheme('app', 'dark')).toBe('dark')
    expect(documentScheme('app', 'light')).toBe('light')
    expect(documentScheme('light', 'dark')).toBe('light')
    expect(documentScheme('dark', 'light')).toBe('dark')
  })

  it('marks the root element only with a choice of its own', () => {
    expect(marked('app', ['document-dark', 'other'])).toEqual(['other'])
    expect(marked('dark', ['document-light'])).toEqual(['document-dark'])
    expect(marked('light', ['document-dark'])).toEqual(['document-light'])
  })

  it('takes only a stored choice it knows', () => {
    expect(['app', 'light', 'dark'].map(documentThemeOf)).toEqual(['app', 'light', 'dark'])
    expect([null, undefined, '', 'sepia', 1].map(documentThemeOf)).toEqual([undefined, undefined, undefined, undefined, undefined])
  })
})
