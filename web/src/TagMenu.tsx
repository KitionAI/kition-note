/**
 * Tag autocomplete: typing `#` and a tag's first letters after a space (or at a line's start)
 * offers the note's tags (inline `#tags` and its front matter's `tags`) that start with them.
 * Arrow keys move, Enter or Tab completes, Escape closes. Completing replaces the typed letters
 * with the tag and a space. Like the slash menu, Tessera's SuggestionList: the caret keeps the
 * keyboard.
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { createKitStrings, toast } from '@kition/base/editor'
import { SuggestionList, type ListRow } from '@kition/tessera/ui'
import { message, type NoteRun } from './useNote'
import { CaretMark, SUGGESTIONS_MAX_HEIGHT, type Caret, type CaretPlace } from './SlashMenu'

type Strings = ReturnType<typeof createKitStrings>

const TAG = /(?:^|\s)#([\p{L}\p{N}_/-]+)$/u
const SHOWN = 8

export function TagMenu({ caret, place, run, tags, t, readOnly }: { caret: Caret | null; place: CaretPlace | null; run: NoteRun; tags: () => Promise<string[]>; t: Strings; readOnly: boolean }) {
  const [dismissed, setDismissed] = useState<number | null>(null)
  const [known, setKnown] = useState<string[]>([])
  const query = caret && !readOnly ? TAG.exec(caret.before)?.[1] : undefined
  const typing = query !== undefined
  useEffect(() => {
    if (!typing) return
    let live = true
    void tags()
      .then((names) => live && setKnown(names))
      .catch(() => live && setKnown([]))
    return () => {
      live = false
    }
  }, [tags, typing])
  const wanted = (query ?? '').toLowerCase()
  const items = [...new Set(known)].filter((name) => name.toLowerCase().startsWith(wanted) && name !== query).slice(0, SHOWN)
  const open = typing && caret !== null && dismissed !== caret.focus
  const latest = useRef(caret)
  latest.current = caret
  const mark = useRef<HTMLDivElement>(null)

  const choose = useCallback(
    async (name: string) => {
      try {
        // The caret now, not as last drawn: a key typed just before Enter may not have redrawn yet.
        const at = await run<Caret>('select.get', {})
        const typed = TAG.exec(at.before)?.[1]
        if (typed === undefined) return
        await run('select.set', { anchor: at.focus - [...typed].length, focus: at.focus })
        await run('select.replace', { text: `${name} ` })
      } catch (error) {
        toast('error', t('commandFailed'), message(error))
      }
    },
    [run, t],
  )

  if (!open || !items.length || !place) return null
  const rows: ListRow[] = items.map((name) => ({ key: name, label: `#${name}`, testId: 'note-tag-item' }))
  return (
    <>
      <CaretMark place={place} mark={mark} />
      <SuggestionList
        label={t('tags.suggestions')}
        rows={rows}
        anchor={mark}
        follow
        side="below"
        align="start"
        maxHeight={SUGGESTIONS_MAX_HEIGHT}
        keysFrom="window"
        wrap
        tabActivates
        resetKey={query}
        onActivate={(name) => void choose(name)}
        // As the slash menu: Escape closes it until the caret moves; a press elsewhere is the caret's.
        onClose={(why) => {
          if (why === 'escape') setDismissed(latest.current?.focus ?? null)
        }}
        id="note-tag-list"
        testId="note-tags"
      />
    </>
  )
}
