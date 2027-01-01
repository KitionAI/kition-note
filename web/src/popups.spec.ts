import { describe, expect, it } from 'vitest'
import { createKitStrings } from '@kition/base/editor'
import { RIBBON_GROUPS } from './FormatRibbon'
import { isEditRow, noteMenus } from './menus'
import { CONTROLS, HEADING_LEVELS, POPUPS } from './popups'
import { greyedRows, hidesRow } from './rowCommands'
import { runSlashRow, slashMatches } from './SlashMenu'
import { CATALOGS, phrasesFor } from './strings'
import type { TypedText } from './useNote'

const rowsOf = (id: string) => POPUPS.find((popup) => popup.id === id)!.rows
const idOf = (command: string) => (command.startsWith('kit:') ? `control:${command.slice(4)}` : `command:${command}`)
const drawn = (id: string) => rowsOf(id).filter((row) => row.command !== '---')

describe('the declared menus', () => {
  it('has the text, the slash menu, a picture, a table cell and a property', () => {
    expect(POPUPS.map((popup) => popup.id)).toEqual(['popup:context', 'popup:slash', 'popup:picture', 'popup:table', 'popup:property'])
  })

  it('names each row of a menu once, in an id without a `/` in its path', () => {
    for (const { id, rows } of POPUPS) {
      const ids = drawn(id).map((row) => [...row.path, idOf(row.command)].join('/'))
      expect(new Set(ids).size, id).toBe(ids.length)
      expect(rows.every((row) => row.path.every((name) => /^[\x20-\x7e]+$/.test(name) && !name.includes('/')))).toBe(true)
    }
  })

  it('has a Chinese name for every row, menu, control and group', () => {
    const [phrase, t] = [phrasesFor('zh-CN'), createKitStrings(CATALOGS, 'zh-CN')]
    const chinese = (text: string) => /[\u4e00-\u9fff]/.test(text)
    const rows = [...noteMenus(createKitStrings(CATALOGS, 'en-US')), ...POPUPS.flatMap((popup) => popup.rows)].filter((row) => row.command !== '---')
    const untranslated = rows.flatMap((row) => [row.label, ...row.path]).filter((name) => name !== 'AI' && !chinese(phrase(name)))
    expect([...new Set(untranslated)]).toEqual([])
    expect([...POPUPS, ...CONTROLS, ...RIBBON_GROUPS].filter((item) => !chinese(t(item.label))).map((item) => item.label)).toEqual([])
  })

  it('has a control for every colour, kind and type a row gives its command', () => {
    const controls = new Set(CONTROLS.map((control) => control.id))
    const rows = [...noteMenus((key) => key), ...POPUPS.flatMap((popup) => popup.rows)].map((row) => idOf(row.command))
    const own = rows.filter((id) => /^control:(highlight|callout)-|^control:property-(?!remove)/.test(id))
    expect(own.length).toBeGreaterThan(20)
    expect(own.filter((id) => !controls.has(id))).toEqual([])
    expect([...controls].filter((id) => !rows.includes(id))).toEqual([])
    expect(CONTROLS.find((control) => control.id === 'control:callout-tip')).toMatchObject({ command: 'callout.insert', params: { kind: 'tip' } })
  })

  it('checks the heading levels the Paragraph rows have', () => {
    const paragraph = drawn('popup:context').filter((row) => row.path[0] === 'Paragraph' && /heading|paragraph/.test(row.command))
    expect(paragraph.map((row) => row.command).sort()).toEqual(Object.keys(HEADING_LEVELS).sort())
  })
})

describe('the slash menu', () => {
  const rows = [
    { label: '表格', keywords: 'table grid' },
    { label: '标注块', keywords: 'callout note tip' },
    { label: 'Link a ticket…' },
  ]

  it('finds a row by its name in any case and by its other words', () => {
    expect(slashMatches(rows, '')).toEqual(rows)
    expect(slashMatches(rows, 'GRID')).toEqual([rows[0]])
    expect(slashMatches(rows, '标注')).toEqual([rows[1]])
    expect(slashMatches(rows, 'ticket')).toEqual([rows[2]])
    expect(slashMatches(rows, 'zzz')).toEqual([])
  })

  /** What the menu asks of the note, whose caret is after a `/query` when `there`, and of the row, which answers `answer`. */
  const at = (answer: () => unknown, { there = true, disabled = false } = {}) => {
    const asked: string[] = []
    const step = { step: 7 }
    const typed: TypedText = {
      takeTyped: async (mark) => (asked.push(`take ${mark}`), there ? step : null),
      putTypedBack: async (given) => (asked.push(`put back ${given.step}`), true),
    }
    return { asked, run: () => runSlashRow({ disabled, run: async () => (asked.push('row'), answer()) }, typed) }
  }

  it('takes the typed text out, then runs the row', async () => {
    const note = at(() => '{}')
    expect(await note.run()).toBe('done')
    expect(note.asked).toEqual(['take /', 'row'])
  })

  it('counts an answer of nothing as done', async () => {
    const note = at(() => undefined)
    expect(await note.run()).toBe('done')
    expect(note.asked).toEqual(['take /', 'row'])
  })

  it('puts the text back when the row was refused, failed or was cancelled', async () => {
    const note = at(() => null)
    expect(await note.run()).toBe('refused')
    expect(note.asked).toEqual(['take /', 'row', 'put back 7'])
    const failed = at(() => {
      throw new Error('no such place')
    })
    await expect(failed.run()).rejects.toThrow('no such place')
    expect(failed.asked).toEqual(['take /', 'row', 'put back 7'])
  })

  it('leaves the text alone for a disabled row, and runs nothing when it is no longer there', async () => {
    const off = at(() => '{}', { disabled: true })
    expect(await off.run()).toBe('refused')
    expect(off.asked).toEqual([])
    const gone = at(() => '{}', { there: false })
    expect(await gone.run()).toBe('gone')
    expect(gone.asked).toEqual(['take /'])
  })
})

describe('the rows that end in a command', () => {
  const rows = { 'kit:table-delete-row': { command: 'table.deleteRow' }, 'kit:table-insert-above': { command: 'table.insertRow' } }

  it('are hidden and greyed with it', () => {
    const state = (id: string) => ({ hidden: id === 'command:table.insertRow', disabled: id === 'command:table.deleteRow' })
    expect(Object.keys(rows).filter((row) => hidesRow(rows, state, row))).toEqual(['kit:table-insert-above'])
    expect(hidesRow(rows, state, 'table.insertRow')).toBe(false)
    expect(greyedRows(rows, state)).toMatchObject({ 'control:table-delete-row': { enabled: false } })
    expect(Object.keys(greyedRows(rows, state))).toEqual(['control:table-delete-row'])
  })
})

describe('a read-only note', () => {
  it('keeps New Comment and Select all in the right-click menu, and no edit', () => {
    expect(drawn('popup:context').map((row) => row.command).filter((command) => !isEditRow(command))).toEqual(['comment.add', 'edit.selectAll'])
  })
})
