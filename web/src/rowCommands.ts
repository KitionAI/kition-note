/**
 * The rows of a pop-up menu that end in a command on the thing the menu opened on (a table's cell,
 * a property), which the menu alone knows: the host's word on the command holds for its rows
 * (UI-C10), as it does for a declared control's.
 */
import type { KitActions } from '@kition/base/editor'

/** A menu's `kit:` rows, and the command each ends in. */
export type RowCommands = Readonly<Record<string, { command: string }>>
type StateOf<State> = (id: string) => State

/** Whether the host or the person hid the command `row` ends in. */
export const hidesRow = (rows: RowCommands, state: StateOf<{ hidden: boolean }>, row: string) => Object.hasOwn(rows, row) && state(`command:${rows[row].command}`).hidden

/** The rows whose command the host disables, as actions that draw them greyed (`useKitActions`). */
export function greyedRows(rows: RowCommands, state: StateOf<{ disabled: boolean }>): KitActions {
  const greyed = Object.entries(rows).filter(([, { command }]) => state(`command:${command}`).disabled)
  return Object.fromEntries(greyed.map(([row]) => [`control:${row.slice('kit:'.length)}`, { enabled: false, run: () => undefined }]))
}
