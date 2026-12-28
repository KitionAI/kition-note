import { describe, expect, it } from 'vitest'
import type { HostConnection } from '@kition/base/editor'
import { NoteSessionBridge } from './useNote'

/** A host whose writes take the buffer they are given, as a message to the page around the kit does; it refuses to write `refused`. */
function fakeHost(refused = '') {
  const files = {
    read: async () => ({ bytes: new ArrayBuffer(0), stamp: '1' }),
    stamp: async () => '1',
    write: async (path: string, bytes: Uint8Array) => {
      if (path === refused) throw new Error('no space left')
      structuredClone(bytes, { transfer: [bytes.buffer as ArrayBuffer] })
      return '2'
    },
  }
  return { init: { document: { path: 'Notes/Plan.md' } }, files } as unknown as HostConnection
}
const encode = (text: string) => new TextEncoder().encode(text)

describe('what a save wrote', () => {
  it('is told to the note that was saved, once the host wrote it', async () => {
    const host = fakeHost()
    const bridge = new NoteSessionBridge(host)
    const heard: string[] = []
    bridge.written = (bytes) => void heard.push(new TextDecoder().decode(bytes))
    const saving = host.files.write('Notes/Plan.md', encode('AB'), '1')
    expect(heard).toEqual([])
    // Another note opened meanwhile hears nothing of it.
    bridge.written = () => void heard.push('the other note')
    expect(await saving).toBe('2')
    expect(heard).toEqual(['AB'])
  })

  it('is not told for a file that is not the note, or a save that failed', async () => {
    const heard: string[] = []
    for (const [host, path] of [[fakeHost(), 'Notes/Other.md'], [fakeHost('Notes/Plan.md'), 'Notes/Plan.md']] as const) {
      const bridge = new NoteSessionBridge(host)
      bridge.written = () => void heard.push(path)
      await host.files.write(path, encode('x')).catch(() => undefined)
    }
    expect(heard).toEqual([])
    expect((await fakeHost().files.read('Notes/Plan.md')).stamp).toBe('1')
  })
})
