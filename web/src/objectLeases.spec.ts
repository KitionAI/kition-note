import { describe, expect, it } from 'vitest'
import manifest from '../../kit.json'

describe('Note collaboration scopes', () => {
  it('declares the root file attributes and the durable comment thread as object edits', () => {
    expect(manifest.collaboration.leases).toEqual(['note', 'thread:{objectId}'])
    expect(manifest.collaboration).not.toHaveProperty('merge')
    expect(manifest.collaboration.comments.commands).toContain('comment.reply')
  })
})
