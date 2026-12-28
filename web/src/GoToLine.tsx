/**
 * Go to line (Mod+Alt+L, Edit ▸ Go to line…): a line number, and Enter puts the caret at the
 * start of that line (`select.set`); Escape closes. Find and replace are the editor frame's find bar
 * (KitCommon CM-S7), not this.
 */
import { useEffect, useRef, useState } from 'react'
import { Button, TextInput, createKitStrings } from '@kition/base/editor'
import type { NoteRun } from './useNote'

type Strings = ReturnType<typeof createKitStrings>

export function GoToLine({ run, t, onShown, onClose }: { run: NoteRun; t: Strings; onShown: () => void; onClose: () => void }) {
  const [line, setLine] = useState('')
  const input = useRef<HTMLInputElement>(null)
  useEffect(() => {
    input.current?.focus()
  }, [])
  const go = async () => {
    const number = Number.parseInt(line, 10)
    if (!Number.isInteger(number) || number < 1) return
    await run('select.set', { line: number, column: 1 })
    onShown()
    onClose()
  }
  return (
    <div className="note-find" role="search" data-testid="note-goto-line">
      <TextInput
        ref={input}
        size="xs"
        width={160}
        value={line}
        placeholder={t('goToLinePlaceholder')}
        inputMode="numeric"
        data-testid="note-goto-line-input"
        onChange={(event) => setLine(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === 'Enter') {
            event.preventDefault()
            void go()
          } else if (event.key === 'Escape') {
            event.preventDefault()
            onClose()
          }
        }}
      />
      <Button variant="ghost" data-testid="note-goto-line-close" onClick={onClose}>
        {t('close')}
      </Button>
    </div>
  )
}
