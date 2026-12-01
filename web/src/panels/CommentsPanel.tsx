/**
 * The note's comments (rule M23): threads beside the text in the replica, never in the `.md`. The
 * threads are the engine's (`comment.threads`), drawn by kit-editor's `CommentsPanel`; a new thread
 * anchors to the engine's selection (`select.get`), or to the whole note without one.
 */
import { useEffect, useMemo, useRef, useState } from 'react'
import { Button, CollaborationOverlay, CommentComposer, CommentThread, Panel, toast, createKitStrings, type CommentThreadData, type CommentsPanelProps, type HostConnection } from '@kition/sdk/editor'
import type { KitCommentAnchor as CommentAnchor } from '@kition/sdk/protocol'
import { locateComment } from '../commentPresence'
import { message, type NoteRun, type Session } from '../useNote'

type Strings = ReturnType<typeof createKitStrings>

/** kit-editor's comment panel labels, from the shell's strings. */
const COMMENT_LABELS: Partial<Record<keyof NonNullable<CommentsPanelProps['labels']>, string>> = {
  title: 'comments.title',
  empty: 'comments.empty',
  newComment: 'comments.new',
  placeholder: 'comments.placeholder',
  replyPlaceholder: 'comments.replyPlaceholder',
  send: 'comments.comment',
  reply: 'comments.reply',
  cancel: 'comments.cancel',
  resolve: 'comments.resolve',
  reopen: 'comments.reopen',
  delete: 'comments.delete',
  resolved: 'comments.resolved',
}

/** The note's root object and its text field, as comment anchors name them (`model/schema.json`). */
const NOTE_ROOT_ID = 'note'
const NOTE_BODY = 'body'

/** Who comments here and how (Kit UI protocol `document.comments`); absent: unknown, as `readOnly` allows. */
function commentAccess(host: HostConnection) {
  const comments = host.init.document.comments
  return {
    me: comments?.me ?? null,
    name: comments?.name,
    canComment: comments ? comments.canComment : host.readOnly !== true,
    othersReadOnly: comments?.othersReadOnly ?? false,
  }
}

type EngineThread = { id: string; resolved: boolean; quote?: string; from?: number; to?: number; comments: Array<{ id: string; author: string; name?: string; body: string; created: string }> }

export function NoteComments({ host, session, run, t }: { host: HostConnection; session: Session; run: NoteRun; t: Strings }) {
  const access = useMemo(() => commentAccess(host), [host])
  const [pending, setPending] = useState<CommentAnchor | null>(null)
  const panel = useRef<HTMLDivElement>(null)
  const [threads, setThreads] = useState<EngineThread[]>([])
  // A comment may change no text, so the panel asks again after its own commands too.
  const [asked, askAgain] = useState(0)
  const doc = session.doc
  const revision = session.change.revision
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    // Read straight from the engine: a read through the session would count as a change and ask again.
    void doc
      .execute('comment.threads', {})
      .then((answer) => {
        if (!current) return
        const next = (JSON.parse(answer) as { threads?: EngineThread[] }).threads ?? []
        const editing = panel.current?.contains(document.activeElement) && document.activeElement?.matches('textarea')
          ? document.activeElement.closest('[data-thread]')?.getAttribute('data-thread') : null
        if (editing && !next.some(thread => thread.id === editing)) {
          host.notify({ level: 'info', title: t('editedObjectRemoved') })
        }
        setThreads(next)
      })
      .catch(() => {
        if (current) setThreads([])
      })
    return () => {
      current = false
    }
  }, [doc, revision, asked, host, t])
  const shown = useMemo<CommentThreadData[]>(
    () =>
      threads.map((thread) => ({
        id: thread.id,
        resolved: thread.resolved,
        anchor: { ids: [NOTE_ROOT_ID], field: NOTE_BODY, ...(thread.quote !== undefined ? { quote: thread.quote } : {}), ...(thread.from !== undefined && thread.to !== undefined ? { range: { start: thread.from, end: thread.to } } : {}) },
        comments: thread.comments.map((comment) => ({ id: comment.id, author: comment.author, ...(comment.name ? { name: comment.name } : {}), body: comment.body, created: comment.created })),
      })),
    [threads],
  )
  const labels = useMemo(() => Object.fromEntries(Object.entries(COMMENT_LABELS).map(([key, id]) => [key, t(id)])), [t])
  const who = { ...(access.me ? { author: access.me } : {}), ...(access.name ? { name: access.name } : {}), created: new Date().toISOString() }
  const act = (command: string, params: Record<string, unknown>) => {
    void run(command, params)
      .then(() => askAgain((value) => value + 1))
      .catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
  }

  /** A new thread at the engine's selection (Unicode characters), or on the whole note. */
  const startThread = async () => {
    const anchor: CommentAnchor = { ids: [NOTE_ROOT_ID], field: NOTE_BODY }
    const selection = await run<{ from: number; to: number; text: string }>('select.get', {}).catch(() => null)
    if (selection && selection.to > selection.from) setPending({ ...anchor, range: { start: selection.from, end: selection.to }, quote: selection.text })
    else setPending(anchor)
  }

  return (
    <Panel side="right" width={320} testId="note-comments">
      <div ref={panel} className="note-comment-list" data-testid="note-comment-panel">
      {access.canComment ? (
        <div className="note-kit-comments-header">
          <Button variant="ghost" data-testid="note-comments-new" onMouseDown={(event) => event.preventDefault()} onClick={() => void startThread()}>
            {t('comments.new')}
          </Button>
        </div>
      ) : null}
      {pending && access.canComment && <CommentComposer autoFocus cancelButton labels={labels} onCancel={() => setPending(null)} onSubmit={body => {
        act('comment.add', { ...(pending.range && { from: pending.range.start, to: pending.range.end }), body, ...who })
        setPending(null)
      }} />}
      {!shown.length && !pending && <p>{t('comments.empty')}</p>}
      {shown.map(thread => {
        const writable = access.canComment && (!access.othersReadOnly || (access.me !== null && thread.comments[0]?.author === access.me))
        return <CommentThread key={thread.id} thread={thread} me={access.me} canComment={writable} showAnchor labels={labels}
          onReply={body => act('comment.reply', { thread: thread.id, body, ...who })}
          onResolve={resolved => act('comment.resolve', { thread: thread.id, resolved })}
          onDelete={comment => act('comment.delete', { thread: thread.id, comment })} />
      })}
      <CollaborationOverlay locate={target => locateComment(panel.current, target)} />
      </div>
    </Panel>
  )
}
