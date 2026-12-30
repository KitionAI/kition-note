import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/base/editor'
import { findPicture, pictureName, pictureRemoval, readPicture } from './pictures'

const HASH = 'ab'.repeat(32)
const ASSET = `kition-asset:${HASH}`

/** `text` with the picture `source` (its first occurrence) taken out as the menu's Delete does. */
function without(text: string, source: string) {
  const start = Array.from(text.slice(0, text.indexOf(source))).length
  const range = pictureRemoval(text, { start, end: start + Array.from(source).length })
  const characters = Array.from(text)
  return characters.slice(0, range.start).concat(characters.slice(range.end)).join('')
}

describe('pictureRemoval', () => {
  const PICTURE = '![A dot](pics/dot.png)'

  it('takes the picture with its line and one of the blank lines around it', () => {
    expect(without(`One\n\n${PICTURE}\n\nTwo\n`, PICTURE)).toBe('One\n\nTwo\n')
    expect(without(`One\n${PICTURE}\nTwo\n`, PICTURE)).toBe('One\nTwo\n')
    expect(without(`One\n${PICTURE}\n\nTwo\n`, PICTURE)).toBe('One\n\nTwo\n')
    expect(without(`One\n\n${PICTURE}\nTwo\n`, PICTURE)).toBe('One\n\nTwo\n')
  })

  it('leaves no blank line hanging at the start or the end of the note', () => {
    expect(without(`${PICTURE}\n\nTwo\n`, PICTURE)).toBe('Two\n')
    expect(without(`One\n\n${PICTURE}\n`, PICTURE)).toBe('One\n')
    expect(without(`One\n\n${PICTURE}`, PICTURE)).toBe('One\n')
    expect(without(`One\n${PICTURE}\n`, PICTURE)).toBe('One\n')
    expect(without(`One\n${PICTURE}`, PICTURE)).toBe('One')
    expect(without(PICTURE, PICTURE)).toBe('')
    expect(without(`${PICTURE}\n`, PICTURE)).toBe('')
  })

  it('leaves the bullet of a list item and the bar of a quote', () => {
    expect(without(`- ${PICTURE}\n  - below\n`, PICTURE)).toBe('- \n  - below\n')
    expect(without(`> ${PICTURE}\n> said\n`, PICTURE)).toBe('> \n> said\n')
  })

  it('counts characters, not code units', () => {
    expect(without(`😀 标题\n\n${PICTURE}\n\n😀\n`, PICTURE)).toBe('😀 标题\n\n😀\n')
  })
})

describe('findPicture', () => {
  const source = '![](a.png)'
  it('answers the place it was seen at, though the note has the same picture twice', () => {
    expect(findPicture(`${source}\n${source}\n`, { source, start: 11, end: 21 })).toEqual({ start: 11, end: 21 })
  })
  it('follows it to the only place that has it when the text moved', () => {
    expect(findPicture(`😀 above\n${source}\n`, { source, start: 0, end: 10 })).toEqual({ start: 8, end: 18 })
  })
  it('answers none when it is gone, or when another could be meant', () => {
    expect(findPicture('gone\n', { source, start: 0, end: 10 })).toBeNull()
    expect(findPicture(`x\n${source}\n${source}\n`, { source, start: 0, end: 10 })).toBeNull()
  })
})

describe('pictureName', () => {
  it("is the file's own name, a .jpeg as .jpg", () => {
    expect(pictureName({ file: '../pics/a dot.png', source: '![x](../pics/a%20dot.png)' }, 'image/png')).toBe('a dot.png')
    expect(pictureName({ file: 'IMG_1.JPEG', source: '![[IMG_1.JPEG]]' }, 'image/jpeg')).toBe('IMG_1.jpg')
  })
  it("is the link's text for a picture the host keeps by its hash, with its type's extension", () => {
    expect(pictureName({ file: ASSET, source: `![Q3: sales/units](${ASSET})` }, 'image/jpeg')).toBe('Q3 sales units.jpg')
    expect(pictureName({ file: ASSET, source: `![shot.png](${ASSET})` }, 'image/png')).toBe('shot.png')
    expect(pictureName({ file: ASSET, source: `![](${ASSET})` }, 'image/webp')).toBe('picture.webp')
    expect(pictureName({ file: ASSET, source: `![[${ASSET}|300]]` }, 'image/gif')).toBe('picture.gif')
  })
})

describe('readPicture', () => {
  const host = (files: Record<string, number[]>, assets: Record<string, number[]> = {}) =>
    ({
      init: { document: { path: 'Notes/Pictures.md' }, capabilities: [] },
      hasService: (id: string) => id === 'asset.get',
      service: async (_: string, { hash }: { hash: string }) => ({ asset: assets[hash] ? { bytes: Uint8Array.from(assets[hash]).buffer, mime: 'image/jpeg' } : null }),
      peer: {
        request: async (method: string, { path }: { path: string }) => {
          expect(method).toBe('host/read')
          if (!files[path]) throw new Error('not found')
          return { bytes: Uint8Array.from(files[path]).buffer }
        },
      },
    }) as unknown as HostConnection

  it('reads a workspace picture beside the note, and one from the asset store', async () => {
    const read = await readPicture(host({ 'Notes/pics/a dot.webp': [1, 2] }), { file: 'pics/a dot.webp', source: '![](pics/a%20dot.webp)' })
    expect(read).toEqual({ bytes: Uint8Array.from([1, 2]), mime: 'image/webp', name: 'a dot.webp' })
    const kept = await readPicture(host({}, { [HASH]: [3] }), { file: ASSET, source: `![Chart](${ASSET})` })
    expect(kept).toEqual({ bytes: Uint8Array.from([3]), mime: 'image/jpeg', name: 'Chart.jpg' })
  })

  it('says so when the picture is not there any more', async () => {
    await expect(readPicture(host({}), { file: ASSET, source: `![](${ASSET})` })).rejects.toThrow('not in the workspace any more')
  })
})
