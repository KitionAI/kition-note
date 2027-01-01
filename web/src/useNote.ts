/**
 * The open note's session: kit-editor's `useKitSession` over the engine, which holds the note and
 * draws it. What the note adds is how a change of its file on disk comes in:
 *
 * - The host hands over the stored KDM state whatever the file's stamp (Kit UI protocol UI-R1): the
 *   engine takes in what the file holds that the KDM state does not as one import change
 *   (`openWithKdmState`, design 2.5), so a note changed on disk while it was closed keeps its
 *   comments and history.
 * - A change on disk while the note has no unsaved edits merges into the open note
 *   (`followFile`), keeping its undo history and the caret; with unsaved edits kit-editor raises
 *   `conflict` and the person chooses (`mergeFromDisk`, `keepMine`).
 */
import { useCallback, useEffect, useMemo, useRef } from 'react'
import { KitRpcError, colourOf, parseLease } from '@kition/base/protocol'
import { withObjectLease, toast, useKitSession, createKitStrings, type HostConnection, type KitEngine, type KitLiveStep, type KitSessionOptions } from '@kition/base/editor'
import type { describe } from './engine'

export type Session = ReturnType<typeof useKitSession<ReturnType<typeof describe>>>
type Strings = ReturnType<typeof createKitStrings>

export const message = (error: unknown) => (error instanceof Error ? error.message : String(error))

/**
 * A new thread creates fresh IDs. Table and property commands splice Markdown in the body. A
 * command on a thread names it `thread:…`, as comment.list reads it, which is the lease's scope
 * (kit.json `collaboration.leases`).
 */
export function noteLeaseScope(command: string, params: Record<string, unknown>) {
  if (command === 'file.setLineEndings') return 'note'
  const thread = typeof params.id === 'string' && params.id.startsWith('thread:') ? params.id : null
  if (['comment.reply', 'comment.edit', 'comment.move', 'comment.resolve', 'comment.delete'].includes(command) && thread) return thread
  return null
}

/** The find bar's last `edit.find` or `edit.replace` (the frame's, through the session): the keyboard goes back to the note once it is done. */
let finding: Promise<unknown> = Promise.resolve()

/** Settles once the find bar's last step has selected its match. */
export const findSettled = () => finding

/** Guard the common command entry point used by both the frame and the note's controls. */
export function usePersonSession(session: Session, host: HostConnection): Session {
  const execute = session.run
  const readOnly = host.readOnly === true || session.state?.readOnly === true
  const run = useCallback<Session['run']>(async (command, params = {}, ...options) => {
    if (command === 'edit.find' || command === 'edit.replace') {
      const step = execute(command, params, ...options)
      finding = step.catch(() => undefined)
      return step
    }
    // A reader's selection in the properties block is the page's own, beside the note's.
    if (command === 'edit.selectAll' && readOnly) window.getSelection()?.removeAllRanges()
    const scope = noteLeaseScope(command, params)
    const edit = () => execute(command, params, ...options)
    if (!scope || !host.init.capabilities.includes('lease')) return edit()
    // The SDK helper treats a read-only file as read-only for comments too. A commenter
    // can acquire the thread through the protocol; the host decides, and the session still
    // checks the command against the document's comment permissions.
    if (host.readOnly && host.init.document.comments?.canComment && command.startsWith('comment.')) {
      const acquired = await host.peer.request('host/leaseAcquire', { scope }).catch((error: unknown) => {
        const holder = error instanceof KitRpcError ? parseLease((error.data as { lease?: unknown })?.lease)?.holder : null
        if (holder) host.notify({ level: 'info', title: `${holder.name} is editing this object`, color: colourOf(holder.principalId, holder.color) })
        throw error
      })
      try {
        return await edit()
      } finally {
        if (acquired.lease) await host.peer.request('host/leaseRelease', { scope })
      }
    }
    let answer: string | null = null
    const outcome = await withObjectLease(host, scope, async () => { answer = await edit() })
    if (outcome.granted === false) throw new Error(outcome.holder?.name ?? outcome.reason)
    return answer
  }, [execute, host, readOnly])
  return { ...session, run }
}

/**
 * The session options, wired to the open note once it is open, and what the host wrote: a change on
 * disk is merged against the file's last known text, which a save moves on also when the note was
 * edited while it was written (it stays unsaved then, and `markSaved` never reaches the engine).
 */
export class NoteSessionBridge {
  followFile: ((engine: KitEngine) => Promise<boolean>) | null = null
  /** Hears the bytes of each save of the note's file once the host wrote them. */
  written: ((bytes: Uint8Array) => void) | null = null
  constructor(host: HostConnection) {
    const { files } = host
    host.files = {
      ...files,
      write: async (path, bytes, expected) => {
        // The note that is saved, and its bytes: the host may take the buffer with it.
        const written = path === host.init.document.path ? this.written : null
        const saved = written && bytes.slice()
        const stamp = await files.write(path, bytes, expected)
        if (saved) written?.(saved)
        return stamp
      },
    }
  }
  readonly options: KitSessionOptions = {
    agentLeaseScope: noteLeaseScope,
    followFile: (engine) => (this.followFile ? this.followFile(engine) : false),
  }
}

export function useNote(session: Session, host: HostConnection, bridge: NoteSessionBridge, t: Strings) {
  const latest = useRef(session)
  latest.current = session
  const doc = session.doc

  /** Runs an engine command and answers its parsed result. */
  const run = useCallback(async <R = unknown>(command: string, params: Record<string, unknown> = {}): Promise<R> => {
    const answer = await latest.current.run(command, params)
    try {
      return JSON.parse(String(answer)) as R
    } catch {
      return answer as R
    }
  }, [])

  /** Holds the selection's place in the note, followed through every change until it is released (`paste.ts`). */
  const hold = useCallback(async () => {
    const engine = latest.current.doc
    if (!engine) throw new Error('the note is not open')
    return engine.invoke<number>('holdSelection')
  }, [])
  const release = useCallback(async (held: number) => latest.current.doc?.invoke<void>('releaseSelection', held), [])

  /**
   * Takes out `mark` and what is typed after it, up to the caret (`/tab`): an undo step that the
   * person's next command goes in. Answers the step, or `null` when that does not stand there.
   */
  const takeTyped = useCallback(async (mark: string) => {
    const step: KitLiveStep = { step: null }
    const answer = await latest.current.run('select.replace', { text: '', mark }, null, { replaces: step })
    return (JSON.parse(String(answer)) as { replaced?: boolean } | null)?.replaced ? step : null
  }, [])
  /** Puts back what `takeTyped` took out, while that is still the person's last step; nothing of it is left to Redo. */
  const putTypedBack = useCallback((step: KitLiveStep) => latest.current.takeBack(step), [])
  /** Where the caret is in the note now, which the page may not have drawn yet. */
  const caretNow = useCallback(async () => (await run<{ focus: number }>('select.get')).focus, [run])
  /** Leaves out what `takeTyped` took out, for a command never given (a property not named): placing the caret where it is ends that step, and the next command is one of its own. */
  const leaveTypedOut = useCallback(async () => {
    const { anchor, focus } = await run<{ anchor: number; focus: number }>('select.get')
    await run('select.set', { anchor, focus })
  }, [run])

  /**
   * Merges the file on disk into the note, keeping every edit made here (`mergeFile`, design 2.5).
   * A note that held no unsaved edits holds the file afterwards, and is saved.
   */
  const mergeFile = useCallback(
    async (engine: KitEngine) => {
      const { bytes } = await host.files.read(host.init.document.path)
      await engine.invoke<string>('mergeFile', new Uint8Array(bytes))
      // An engine call is no change to kit-editor: a command through the session refreshes the editor
      // (the canvas repaints the merged note).
      if (latest.current.doc === engine) await latest.current.run('select.get', {}).catch(() => undefined)
    },
    [host],
  )

  // The file changed on disk (Kit UI protocol `document/fileChanged`, standard H6). Without
  // unsaved edits the note takes the change in where it is; before the note is open, kit-editor
  // reopens it instead.
  useEffect(() => {
    if (!doc) return undefined
    const follow = async (engine: KitEngine) => {
      if (engine !== doc) return false
      await mergeFile(engine)
      return true
    }
    const written = (bytes: Uint8Array) => void doc.invoke<void>('fileWritten', bytes).catch((error: unknown) => console.warn('[note] a save was not recorded', error))
    bridge.followFile = follow
    bridge.written = written
    return () => {
      if (bridge.followFile === follow) bridge.followFile = null
      if (bridge.written === written) bridge.written = null
    }
  }, [bridge, doc, mergeFile])

  // With unsaved edits kit-editor raises `conflict`, and the person chooses: merge the file's changes
  // into the note, keeping every unsaved edit, or keep the note as it is, which the next save
  // writes over the file.
  const mergeFromDisk = useCallback(async () => {
    if (!doc) return
    try {
      await mergeFile(doc)
      latest.current.keepMine()
    } catch (error) {
      toast('error', t('diskMergeFailed'), message(error))
    }
  }, [doc, mergeFile, t])
  const keepMine = useCallback(() => latest.current.keepMine(), [])

  return useMemo(() => ({ run, hold, release, takeTyped, putTypedBack, caretNow, leaveTypedOut, diskChanged: session.conflict && doc !== null, mergeFromDisk, keepMine }), [caretNow, doc, hold, keepMine, leaveTypedOut, mergeFromDisk, putTypedBack, release, run, session.conflict, takeTyped])
}

export type NoteRun = ReturnType<typeof useNote>['run']
/** How a menu asked for by typing (`/`) takes its text out of the note, and puts it back. */
export type TypedText = Pick<ReturnType<typeof useNote>, 'takeTyped' | 'putTypedBack'>
