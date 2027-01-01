/**
 * The note's own clipboard for its menus: Cut, Copy, Paste and Paste as plain text. Reads and
 * writes go through the browser's clipboard (a host that withholds it leaves the keyboard's Cmd+C,
 * Cmd+X and Cmd+V).
 */
import { useMemo } from 'react'
import { createKitStrings, toast } from '@kition/base/editor'
import type { Insert } from './paste'
import { pastedMarkdown, type PastedNote } from './pasteHtml'
import { message, type NoteRun } from './useNote'

/** Copies `text` with the clipboard API, or the page's copy command where that is withheld. */
export async function writeClipboard(text: string) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    const field = document.createElement('textarea')
    field.value = text
    field.style.position = 'fixed'
    field.style.opacity = '0'
    document.body.append(field)
    field.select()
    document.execCommand('copy')
    field.remove()
  }
}

export type NoteClipboard = {
  cut: () => Promise<void>
  /** Copies `text`, the selected text when absent. */
  copy: (text?: string) => Promise<void>
  /** Pastes at the selection: a web page's HTML as Markdown (as a paste does), or its text alone (`plain`). */
  paste: (plain: boolean) => Promise<void>
}

export function useNoteClipboard({
  run,
  atPlace,
  pasteMarkdown,
  selectedText,
  t,
}: {
  run: NoteRun
  /** Runs `work` with the selection's place held: what it inserts goes there (`atHeldPlace`). */
  atPlace: (work: (insert: Insert) => Promise<void>) => Promise<void>
  /** Puts pasted Markdown in, its pictures kept first. */
  pasteMarkdown: (pasted: PastedNote, insert: Insert) => Promise<void>
  selectedText: () => Promise<string>
  t: ReturnType<typeof createKitStrings>
}): NoteClipboard {
  return useMemo(
    () => ({
      cut: async () => {
        const text = await selectedText()
        if (!text) return
        await writeClipboard(text)
        await run('edit.cut', {})
      },
      copy: async (text) => writeClipboard(text ?? (await selectedText())),
      paste: async (plain) => {
        // The clipboard is asked at the press itself (WebKit answers nothing later), and the place
        // is the selection's of that moment: the browser may ask the person before it answers.
        const read = plain || !navigator.clipboard.read ? null : navigator.clipboard.read().catch(() => [])
        const only = read ? null : navigator.clipboard.readText()
        try {
          await atPlace(async (insert) => {
            for (const item of (await read) ?? []) {
              if (!item.types.includes('text/html')) continue
              const html = await (await item.getType('text/html')).text()
              const data = new DataTransfer()
              data.setData('text/html', html)
              const pasted = pastedMarkdown(data)
              if (pasted) return pasteMarkdown(pasted, insert)
            }
            const text = await (only ?? navigator.clipboard.readText())
            if (text) await insert(text, { paste: true })
          })
        } catch (error) {
          toast('error', t('commandFailed'), message(error))
        }
      },
    }),
    [atPlace, pasteMarkdown, run, selectedText, t],
  )
}
