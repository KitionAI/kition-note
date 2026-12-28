/**
 * Beside the export dialog's options (its preview place, KitCommon CM-F8): for a PDF, how many
 * pages the note prints on at the chosen page size and what the pages cannot draw yet
 * (`page.layout`'s `unsupported`), before the person exports; for HTML, what the file holds.
 */
import { useEffect, useState } from 'react'
import type { createKitStrings } from '@kition/base/editor'

type Strings = ReturnType<typeof createKitStrings>

export type PageSize = 'letter' | 'a4'

type Unsupported = { missingGlyphs: number; missingSample: string; images: number; embeds: number; math: number; mermaid: number; html: number }
type LayoutAnswer = { pages: number; unsupported: Unsupported }

/** What the pages leave out, as sentences. */
function gaps(t: Strings, unsupported: Unsupported): string[] {
  const out: string[] = []
  if (unsupported.missingGlyphs) out.push(t('exportMissingGlyphs', { count: unsupported.missingGlyphs, sample: unsupported.missingSample }))
  if (unsupported.images + unsupported.embeds) out.push(t('exportImages', { count: unsupported.images + unsupported.embeds }))
  if (unsupported.math) out.push(t('exportMath', { count: unsupported.math }))
  if (unsupported.mermaid) out.push(t('exportMermaid', { count: unsupported.mermaid }))
  if (unsupported.html) out.push(t('exportHtmlBlocks', { count: unsupported.html }))
  return out
}

export function ExportPages({ format, pageSize, layout, t }: { format: string; pageSize: PageSize; layout: (pageSize: PageSize) => Promise<LayoutAnswer | null>; t: Strings }) {
  const [laid, setLaid] = useState<LayoutAnswer | null>(null)
  useEffect(() => {
    if (format !== 'pdf') return undefined
    let current = true
    setLaid(null)
    void layout(pageSize)
      .then((answer) => {
        if (current) setLaid(answer)
      })
      .catch(() => {
        if (current) setLaid(null)
      })
    return () => {
      current = false
    }
  }, [format, layout, pageSize])
  if (format !== 'pdf') return <p className="note-export-text">{t('exportHtmlBody')}</p>
  const notes = laid ? gaps(t, laid.unsupported) : []
  return (
    <div className="note-export-pages">
      {laid ? (
        <p className="note-export-text" data-testid="note-export-pages">
          {t('exportPages', { count: laid.pages })}
        </p>
      ) : null}
      {notes.length ? (
        <ul className="note-export-gaps" data-testid="note-export-gaps">
          {notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}
