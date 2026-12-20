import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import kit from '../../kit.json'
import { engineManifest } from './engine'

describe('the note’s comment commands', () => {
  const held = globalThis.document
  beforeEach(() => {
    globalThis.document = { baseURI: 'http://127.0.0.1/' } as Document
  })
  afterEach(() => {
    globalThis.document = held
  })

  // The engine runs kition-sdk's shared comment commands (`kition_kit::comments`), which name a
  // comment or a thread by its own id alone: the comments panel sends `comment.edit {id, body}` and
  // `comment.delete {id}` with the comment's id only when the kit says so.
  it('are declared shared, in kit.json and to the editor', () => {
    expect(kit.collaboration.comments.shared).toBe(true)
    expect(engineManifest().sharedComments).toBe(true)
  })
})
