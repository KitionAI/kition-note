/**
 * The table controls over the engine's canvas (the GFM table widget's chrome; the engine draws the
 * grid and edits the cells): an append button at each table's bottom edge and right edge, shown
 * while its edge rail is hovered, and the column menu a right click on a header cell opens. They
 * are placed from the engine's `table.geometry` (document pixels) and the canvas's view, and run
 * the engine's `table.*` commands, each one undo step. A column's and a body row's drag handles
 * (above each column and left of each row, shown under the pointer) move it:
 * the dragged column or row is outlined, a bar marks where it goes, Escape cancels. The append
 * buttons are Tessera's IconButton and the menu (`TableMenu`, drawn beside the editor's menu)
 * kit-editor's KitPopup; the handles are part of the table's drawing (a grip on the engine's grid, dragged
 * with the pointer), not a control Tessera has.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent as ReactMouseEvent, type PointerEvent as ReactPointerEvent } from 'react'
import { GripHorizontalIcon, GripVerticalIcon, PlusIcon } from '@kition/tessera/icons/react'
import { IconButton, KitPopup, MenuItem, createKitStrings, toast, useKitActions, useKitEditor, useUi, type KitActions, type KitCanvasView, type MenuRow } from '@kition/base/editor'
import { greyedRows, hidesRow } from './rowCommands'
import { message, type NoteRun } from './useNote'

type Strings = ReturnType<typeof createKitStrings>

/** A table's grid as the engine reports it. */
export type TableGeometry = { table: number; columns: number[]; rows: Array<{ top: number; bottom: number; line: number }> }

/** Width of an edge rail, in screen pixels. */
const RAIL = 18

/** A drag handle's thickness (a 16px handle less the 2px selection border). */
const HANDLE = 14

/** A column or a body row being dragged: where the pointer went, and the line it would go to. */
type Drag = { kind: 'col' | 'row'; table: number; from: number; start: number; pointer: number; to: number }

/** The boundary (0 to `edges.length - 1`, in screen pixels) nearest `at`. */
function nearestBoundary(edges: number[], at: number) {
  let best = 0
  edges.forEach((edge, index) => {
    if (Math.abs(edge - at) < Math.abs((edges[best] ?? 0) - at)) best = index
  })
  return best
}

/** A cell menu's table, column and row (0 is the header), and where it opens (the pointer, in the frame's CSS pixels). */
export type MenuState = { table: number; column: number; row: number; x: number; y: number }

/** What each row of the menu runs on the cell it opened on (`popup:table`, its rows in `popups.ts`). */
const TABLE_ROWS: Record<string, { command: string; params: (at: MenuState) => Record<string, unknown> }> = {
  'kit:table-insert-above': { command: 'table.insertRow', params: ({ table, row }) => ({ table, at: row }) },
  'kit:table-insert-below': { command: 'table.insertRow', params: ({ table, row }) => ({ table, at: row + 1 }) },
  'kit:table-move-up': { command: 'table.moveRow', params: ({ table, row }) => ({ table, from: row, to: Math.max(1, row - 1) }) },
  'kit:table-move-down': { command: 'table.moveRow', params: ({ table, row }) => ({ table, from: row, to: row + 1 }) },
  'kit:table-delete-row': { command: 'table.deleteRow', params: ({ table, row }) => ({ table, row }) },
  'kit:table-insert-left': { command: 'table.insertColumn', params: ({ table, column }) => ({ table, at: column }) },
  'kit:table-insert-right': { command: 'table.insertColumn', params: ({ table, column }) => ({ table, at: column + 1 }) },
  'kit:table-move-left': { command: 'table.moveColumn', params: ({ table, column }) => ({ table, from: column, to: Math.max(0, column - 1) }) },
  'kit:table-move-right': { command: 'table.moveColumn', params: ({ table, column }) => ({ table, from: column, to: column + 1 }) },
  'kit:table-align-left': { command: 'table.align', params: ({ table, column }) => ({ table, column, align: 'left' }) },
  'kit:table-align-center': { command: 'table.align', params: ({ table, column }) => ({ table, column, align: 'center' }) },
  'kit:table-align-right': { command: 'table.align', params: ({ table, column }) => ({ table, column, align: 'right' }) },
  'kit:table-delete-column': { command: 'table.deleteColumn', params: ({ table, column }) => ({ table, column }) },
}

/** The rows on a body row, which the header (row 0) does not have. */
const ON_A_ROW = new Set(['kit:table-insert-above', 'kit:table-insert-below', 'kit:table-move-up', 'kit:table-move-down', 'kit:table-delete-row'])

/** The kit-editor field that takes the keyboard back after a press on the canvas: a menu keeps it while open. */
export const textSink = (element: Element) => element.classList.contains('kui-text-sink')

/**
 * Where a menu opened by a right click on the canvas gives the keyboard back as it closes: the text
 * field, so the caret shows again. What had the focus as it opened can be the editor's frame (the
 * press focused it before the text field took it back).
 */
export const backToText = () => document.querySelector<HTMLElement>('.kui-text-sink')

/** Document point → the canvas's CSS pixels. */
const screen = (view: KitCanvasView, x: number, y: number) => ({ left: (x - view.x) * view.zoom, top: (y - view.y) * view.zoom })

export function TableControls({ tables, view, run, readOnly, t }: { tables: TableGeometry[]; view: KitCanvasView | null; run: NoteRun; readOnly: boolean; t: Strings }) {
  const [drag, setDrag] = useState<Drag | null>(null)
  // The drag as the last pointer event left it, ahead of React's render: a release that follows the
  // last move before React draws it drops where that move went, not where the drawn drag was.
  const dragNow = useRef<Drag | null>(null)
  const track = useCallback((next: Drag | null) => {
    dragNow.current = next
    setDrag(next)
  }, [])
  const act = useCallback(
    (command: string, params: Record<string, unknown>) => {
      void run(command, params).catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
    },
    [run, t],
  )

  // Escape cancels a drag (the column or row stays where it was).
  const dragging = drag !== null
  useEffect(() => {
    if (!dragging) return undefined
    const keys = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      track(null)
    }
    window.addEventListener('keydown', keys, true)
    return () => window.removeEventListener('keydown', keys, true)
  }, [dragging, track])

  if (!view) return null
  return (
    <div className="note-tables" data-testid="note-tables">
      {readOnly
        ? null
        : tables.map((table) => {
            const left = table.columns[0] ?? 0
            const right = table.columns.at(-1) ?? left
            const top = table.rows[0]?.top ?? 0
            const bottom = table.rows.at(-1)?.bottom ?? top
            const a = screen(view, left, top)
            const b = screen(view, right, bottom)
            const columns = Math.max(1, table.columns.length - 1)
            const rows = table.rows.length
            return (
              <div
                key={table.table}
                className="note-table"
                data-testid="note-table"
                data-table={table.table}
                data-columns={columns}
                data-rows={rows}
                // The grid's lines in CSS pixels from the table's top-left corner (the header row first),
                // for tools that act on a cell (a host's tests).
                data-column-edges={table.columns.map((x) => Math.round((x - left) * view.zoom)).join(',')}
                data-row-edges={[top, ...table.rows.map((row) => row.bottom)].map((y) => Math.round((y - top) * view.zoom)).join(',')}
                style={{ left: a.left, top: a.top, width: b.left - a.left, height: b.top - a.top }}
              >
                <TableHandles
                  table={table}
                  view={view}
                  drag={drag?.table === table.table ? drag : null}
                  current={() => (dragNow.current?.table === table.table ? dragNow.current : null)}
                  start={track}
                  move={track}
                  drop={(done) => {
                    track(null)
                    // A column ends up at its boundary's place (less one when it moves right); a body row likewise.
                    const to = done.to > done.from ? done.to - 1 : done.to
                    if (done.kind === 'col' && to !== done.from) act('table.moveColumn', { table: done.table, from: done.from, to })
                    if (done.kind === 'row' && to !== done.from) act('table.moveRow', { table: done.table, from: done.from, to })
                  }}
                  t={t}
                />
                <div className="note-table-rail note-table-rail-bottom" data-testid="note-table-row-rail" style={{ top: b.top - a.top, height: RAIL }}>
                  <IconButton icon={PlusIcon} label={t('table.addRow')} size="3xs" className="note-table-add" data-testid="note-table-row-add" onMouseDown={(event: ReactMouseEvent) => event.preventDefault()} onClick={() => act('table.insertRow', { table: table.table, at: rows })} />
                </div>
                <div className="note-table-rail note-table-rail-right" data-testid="note-table-col-rail" style={{ left: b.left - a.left, width: RAIL }}>
                  <IconButton icon={PlusIcon} label={t('table.addColumn')} size="3xs" className="note-table-add" data-testid="note-table-col-add" onMouseDown={(event: ReactMouseEvent) => event.preventDefault()} onClick={() => act('table.insertColumn', { table: table.table, at: columns })} />
                </div>
              </div>
            )
          })}
    </div>
  )
}

/**
 * A table cell's menu (a right click on a cell, found by the editor; `at` holds the pointer in the
 * frame's CSS pixels): a body row's items first, then its column's. It keeps the keyboard while
 * open (kit-editor's text field takes it back after the right click on the canvas), its keys stay
 * out of the note, and it closes on a press elsewhere, Escape, a choice, or the frame losing the focus;
 * Escape and a choice give the keyboard back to the text field.
 */
export function TableMenu({ at, run, t, onClose }: { at: MenuState | null; run: NoteRun; t: Strings; onClose: () => void }) {
  const editor = useKitEditor()
  const { state } = useUi()
  const point = useMemo(() => (at ? { x: at.x, y: at.y } : null), [at])
  // The cell the menu last opened on: a row drawn by its action (`render`) may hold what an earlier
  // drawing gave it, and a press closes the menu before it runs.
  const cell = useRef(at)
  if (at) cell.current = at
  const choose = (command: string) => {
    const row = TABLE_ROWS[command]
    if (cell.current && row) void run(row.command, row.params(cell.current)).catch((error: unknown) => toast('error', t('commandFailed'), message(error)))
  }
  /** A row that deletes, in the danger tone, which a declared row does not have; there is none while no cell's menu is open. */
  const danger = (name: string, label: string): KitActions => {
    const [id, row] = [`control:${name}`, `kit:${name}`]
    const disabled = ['popup:table', id, `command:${TABLE_ROWS[row].command}`].some((element) => state(element).disabled)
    const press = () => choose(row)
    return { [id]: { hidden: at === null, enabled: !disabled, run: press, render: () => <MenuItem label={editor.phrase(label)} tone="danger" disabled={disabled} onSelect={press} testId={`${editor.testId}-control-${name}`} uiId={id} /> } }
  }
  useKitActions(editor, { ...greyedRows(TABLE_ROWS, state), ...danger('table-delete-row', 'Delete row'), ...danger('table-delete-column', 'Delete column') })
  /** A row of the cell's own row in the header, or one whose command the host or the person hid. */
  const hidden = ({ command }: MenuRow) => (at?.row === 0 && ON_A_ROW.has(command)) || hidesRow(TABLE_ROWS, state, command)
  return <KitPopup id="popup:table" at={point} onClose={onClose} testId="note-table-menu" closeOnViewChange ownKeys hidden={hidden} onKitCommand={choose} />
}

/**
 * A table's drag handles: one above each column, one left of each body row (the header row stays
 * the header), each drawn under the pointer. A press outlines its column or row; dragging moves
 * the handle along and a bar marks the boundary it goes to; release drops it there.
 */
function TableHandles({ table, view, drag, current, start, move, drop, t }: { table: TableGeometry; view: KitCanvasView; drag: Drag | null; current: () => Drag | null; start: (drag: Drag) => void; move: (drag: Drag) => void; drop: (drag: Drag) => void; t: Strings }) {
  const left = table.columns[0] ?? 0
  const top = table.rows[0]?.top ?? 0
  // Boundaries in screen pixels from the table's top-left: between columns, and between body rows.
  const columnEdges = table.columns.map((x) => (x - left) * view.zoom)
  const rowEdges = table.rows.slice(1).map((row) => (row.top - top) * view.zoom)
  rowEdges.push(((table.rows.at(-1)?.bottom ?? top) - top) * view.zoom)
  const width = (columnEdges.at(-1) ?? 0) - (columnEdges[0] ?? 0)
  const press = (kind: 'col' | 'row', index: number) => (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return
    event.preventDefault()
    event.stopPropagation()
    event.currentTarget.setPointerCapture(event.pointerId)
    const at = kind === 'col' ? event.clientX : event.clientY
    // Body rows count from 1 (row 0 is the header); their boundaries from 0 are rows 1 and on.
    start({ kind, table: table.table, from: kind === 'col' ? index : index + 1, start: at, pointer: at, to: kind === 'col' ? index : index + 1 })
  }
  // Moves and the release read the drag as the last event left it (`current`), not as last drawn.
  const motion = (event: ReactPointerEvent<HTMLDivElement>) => {
    const now = current()
    if (!now) return
    event.stopPropagation()
    const at = now.kind === 'col' ? event.clientX : event.clientY
    const box = event.currentTarget.parentElement?.getBoundingClientRect()
    if (!box) return
    const offset = at - (now.kind === 'col' ? box.left : box.top)
    const boundary = now.kind === 'col' ? nearestBoundary(columnEdges, offset) : nearestBoundary(rowEdges, offset) + 1
    move({ ...now, pointer: at, to: boundary })
  }
  const release = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.stopPropagation()
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId)
    const now = current()
    if (now) drop(now)
  }
  const cancel = () => {
    const now = current()
    if (now) move({ ...now, to: now.from })
  }
  const shift = drag ? drag.pointer - drag.start : 0
  return (
    <>
      {columnEdges.slice(0, -1).map((edge, index) => {
        const active = drag?.kind === 'col' && drag.from === index
        const span = (columnEdges[index + 1] ?? edge) - edge
        return (
          <div key={`col-${index}`}>
            {active ? <div className="note-table-selection" data-testid="note-table-selection" style={{ left: edge, top: 0, width: span, height: (rowEdges.at(-1) ?? 0) }} /> : null}
            <div
              className={`note-table-handle note-table-handle-col${active ? ' is-active' : ''}`}
              data-testid="note-table-col-handle"
              role="button"
              aria-label={t('table.moveColumn')}
              style={{ left: edge + (active ? shift : 0), top: -HANDLE, width: span, height: HANDLE }}
              onPointerDown={press('col', index)}
              onPointerMove={motion}
              onPointerUp={release}
              onPointerCancel={cancel}
              onMouseDown={(event: ReactMouseEvent) => event.preventDefault()}
            >
              <GripHorizontalIcon size={16} aria-hidden="true" />
            </div>
          </div>
        )
      })}
      {rowEdges.slice(0, -1).map((edge, index) => {
        const active = drag?.kind === 'row' && drag.from === index + 1
        const span = (rowEdges[index + 1] ?? edge) - edge
        return (
          <div key={`row-${index}`}>
            {active ? <div className="note-table-selection" data-testid="note-table-selection" style={{ left: 0, top: edge, width, height: span }} /> : null}
            <div
              className={`note-table-handle note-table-handle-row${active ? ' is-active' : ''}`}
              data-testid="note-table-row-handle"
              role="button"
              aria-label={t('table.moveRow')}
              style={{ left: -HANDLE, top: edge + (active ? shift : 0), width: HANDLE, height: span }}
              onPointerDown={press('row', index)}
              onPointerMove={motion}
              onPointerUp={release}
              onPointerCancel={cancel}
              onMouseDown={(event: ReactMouseEvent) => event.preventDefault()}
            >
              <GripVerticalIcon size={16} aria-hidden="true" />
            </div>
          </div>
        )
      })}
      {drag && drag.to !== drag.from && drag.to !== drag.from + 1 ? (
        drag.kind === 'col' ? (
          <div className="note-table-drop note-table-drop-col" data-testid="note-table-drop" style={{ left: (columnEdges[drag.to] ?? 0) - 2, top: 0, height: rowEdges.at(-1) ?? 0 }} />
        ) : (
          <div className="note-table-drop note-table-drop-row" data-testid="note-table-drop" style={{ left: 0, top: (rowEdges[drag.to - 1] ?? 0) - 2, width }} />
        )
      ) : null}
    </>
  )
}
