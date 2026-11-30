/**
 * The note's outline (Kition's `DocumentOutlinePanel`): the engine's `outline.read`, one row
 * per heading, indented by level, in Tessera's Panel and ListBox; a row (a click, or the arrow
 * keys moving to it) puts the caret at its heading's end and shows it.
 */
import { useEffect, useState } from 'react'
import { Panel } from '@kition/sdk/editor'
import { ListBox, type ListRow } from '@kition/tessera/ui'
import type { NoteRun, Session } from '../useNote'

type Heading = { path: string[]; level: number; line: number; words: number }

export function OutlinePanel({ session, run, onShown, title, empty }: { session: Session; run: NoteRun; onShown: () => void; title: string; empty: string }) {
  const [headings, setHeadings] = useState<Heading[]>([])
  const doc = session.doc
  const revision = session.change.revision
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    void doc
      .execute('outline.read', { limit: 1000 })
      .then((answer) => {
        if (current) setHeadings((JSON.parse(answer) as { headings: Heading[] }).headings)
      })
      .catch(() => {
        if (current) setHeadings([])
      })
    return () => {
      current = false
    }
  }, [doc, revision])

  const reveal = async (heading: Heading) => {
    // A column past the line's end puts the caret at its end.
    await run('select.set', { line: Math.max(1, heading.line), column: Number.MAX_SAFE_INTEGER })
    onShown()
  }

  /** Shows the heading of the row `key`. */
  const show = (key: string | null) => {
    const heading = headings.find((one, index) => `${one.line}:${index}` === key)
    if (heading) void reveal(heading)
  }

  const top = headings.reduce((least, heading) => Math.min(least, heading.level), 6)
  const rows: ListRow[] = headings.map((heading, index) => ({
    key: `${heading.line}:${index}`,
    label: heading.path.at(-1) || '—',
    title: heading.path.join(' › '),
    style: { paddingLeft: 8 + (heading.level - top) * 14 },
    data: { level: heading.level },
    testId: 'note-outline-row',
  }))
  return (
    <Panel side="right" width={280} title={title} testId="note-outline">
      <ListBox
        label={title}
        rows={rows}
        // Nothing stays selected: a row shows its heading, as the outline's buttons did.
        selected={[]}
        onSelect={(_keys, { key }) => show(key)}
        // Enter, as on the outline's buttons before.
        onActivate={show}
        empty={empty}
        className="note-kit-outline"
      />
    </Panel>
  )
}
