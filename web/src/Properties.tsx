/**
 * The front matter as a properties block, drawn over the canvas where the engine keeps
 * its room (`property.view`, document pixels): a Properties heading, a row a key with its
 * type's icon, its name, and its value (tags and lists as pills, a checkbox, a date), and an
 * Add property row. Everything is edited in the block (the caret never enters the
 * front matter): a key renames its property (emptied, deletes it), a value is set where it is
 * shown (`property.set`), a list takes a new item typed after its pills, and Add property asks
 * for the new key and its type in its place. The icon (or a right click on the row) opens the
 * property's menu: Remove (a property's type is not written in the note but read from its value, so
 * there is none to pick once it has one; a new one starts with a value of the type chosen).
 *
 * The block is part of the note's page (document pixels, scaled with the view, the interface faces):
 * its buttons and check box are Tessera's; its keys and values stay plain fields edited where they
 * are shown, with no frame of their own.
 */
import { useCallback, useEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from 'react'
import type { KitCanvasView } from '@kition/base/editor'
import { Button, Checkbox, IconButton, KitPopup, createKitStrings, toast, useKitActions, useKitEditor, useUi, type ContextMenuPoint } from '@kition/base/editor'
import { CalendarIcon, ChevronDownIcon, ClockIcon, CornerUpRightIcon, ExternalLinkIcon, HashIcon, LinkIcon, PencilIcon, ListIcon, PlusIcon, SquareCheckIcon, TagIcon, TextAlignStartIcon, XIcon, type IconComponent } from '@kition/tessera/icons/react'
import { greyedRows, hidesRow } from './rowCommands'
import { message, type NoteRun } from './useNote'
import { useWheelToCanvas } from './wheel'

type Strings = ReturnType<typeof createKitStrings>

export type PropertyRow = { key: string; kind: string; values: string[]; y: number; height: number; value: number }
export type PropertiesBlock = { top: number; bottom: number; left: number; width: number; end: number; rows: PropertyRow[]; collapsed?: boolean }

/** Tessera icons for the property types, a mark per kind. */
const ICONS: Record<string, IconComponent> = {
  text: TextAlignStartIcon,
  tags: TagIcon,
  aliases: CornerUpRightIcon,
  list: ListIcon,
  number: HashIcon,
  checkbox: SquareCheckIcon,
  date: CalendarIcon,
  datetime: ClockIcon,
  add: PlusIcon,
}

/** The types a new property can have, in the order Insert > Property and the block offer them. */
export const PROPERTY_KINDS = ['text', 'list', 'tags', 'number', 'checkbox', 'date', 'datetime'] as const
export type PropertyKind = (typeof PROPERTY_KINDS)[number]

/** The name that makes a list the note's tags. */
const TAGS_KEY = 'tags'

/**
 * What a new property of `kind` holds: a note keeps no types, so its type is what its value reads
 * as. A text is empty, a list has no items, a number is 0, a box is not checked, and a date is
 * today's (with the time now), in the person's time zone.
 */
export function startValue(kind: PropertyKind, now = new Date()): unknown {
  const two = (value: number) => String(value).padStart(2, '0')
  const date = `${String(now.getFullYear()).padStart(4, '0')}-${two(now.getMonth() + 1)}-${two(now.getDate())}`
  if (kind === 'list' || kind === 'tags') return []
  if (kind === 'number') return 0
  if (kind === 'checkbox') return false
  if (kind === 'date') return date
  if (kind === 'datetime') return `${date}T${two(now.getHours())}:${two(now.getMinutes())}`
  return null
}

function Icon({ name }: { name: string }) {
  const Glyph = ICONS[name] ?? ICONS.text
  return <Glyph className="note-property-icon" size={16} aria-hidden="true" />
}

/** A date as the date field shows it (the locale's short date). */
function shownDate(value: string, time: boolean) {
  const date = new Date(time ? value : `${value}T00:00:00`)
  if (Number.isNaN(date.getTime())) return value
  return time ? date.toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' }) : date.toLocaleDateString(undefined, { year: 'numeric', month: '2-digit', day: '2-digit' })
}

/** A value as drawn: a wikilink as its text in the link color. */
function Text({ value }: { value: string }) {
  const link = /^\[\[([^\]|]+)(?:\|([^\]]+))?\]\]$/.exec(value.trim())
  if (link) return <span className="note-property-link">{link[2] ?? link[1]}</span>
  // A web address is an external link, underlined with its icon after it.
  if (/^https?:\/\/\S+$/.test(value.trim()))
    return (
      <span className="note-property-url">
        {value}
        <ExternalLinkIcon className="note-property-url-icon" size={12} aria-hidden="true" />
      </span>
    )
  return <span>{value}</span>
}

/** Enter commits a field (by leaving it), Escape puts its text back; the editor's keys stay out. */
function fieldKeys(event: KeyboardEvent<HTMLElement>, original: string) {
  event.stopPropagation()
  if (event.nativeEvent.isComposing) return
  if (event.key === 'Enter') {
    event.preventDefault()
    event.currentTarget.blur()
  } else if (event.key === 'Escape') {
    event.preventDefault()
    if (event.currentTarget instanceof HTMLInputElement) event.currentTarget.value = original
    else event.currentTarget.textContent = original
    event.currentTarget.blur()
  }
}

/** A value as it is typed: a number for a number property, else its text. */
function typed(kind: string, text: string): string | number {
  return kind === 'number' && /^-?\d+(\.\d+)?$/.test(text.trim()) ? Number(text.trim()) : text
}

/**
 * Adds the property `key` of `kind`, and answers whether it did: one the note has keeps its value.
 * The note finds that out as it writes: the rows shown, and an answer asked for before, may be
 * behind what another person wrote.
 */
export async function addProperty(run: NoteRun, key: string, kind: PropertyKind = 'text') {
  const { changed } = await run<{ changed: boolean }>('property.set', { key, value: startValue(kind), new: true })
  return changed
}

/** What a paste types in a property's text: the clipboard's plain text on one line, nothing for a picture. */
export const pastedValue = (clipboard: Pick<DataTransfer, 'getData'>) => clipboard.getData('text/plain').replace(/\s*[\r\n]+\s*/g, ' ')

/** A paste in a property's text; the browser's own would put a picture or formatted text over the value. */
function pasteValue(event: ClipboardEvent<HTMLElement>) {
  event.preventDefault()
  const text = pastedValue(event.clipboardData)
  if (text) document.execCommand('insertText', false, text)
}

/** A text value edited where it is shown (a long text field), its placeholder when empty. */
function TextField({ value, kind, empty, commit }: { value: string; kind: string; empty: string; commit: (value: string | number) => void }) {
  const [editing, setEditing] = useState(false)
  const original = useRef(value)
  return (
    <span
      className="note-property-text"
      data-testid="note-property-text"
      contentEditable
      suppressContentEditableWarning
      spellCheck
      data-placeholder={empty}
      onFocus={() => { original.current = value; setEditing(true) }}
      onKeyDown={(event) => fieldKeys(event, original.current)}
      onPaste={pasteValue}
      onBlur={(event) => {
        setEditing(false)
        const next = event.currentTarget.textContent ?? ''
        if (next !== original.current) commit(typed(kind, next))
      }}
    >
      {/* A wikilink or a web address shows as a link until it is edited; anything else is its
          own text throughout. */}
      {editing ? original.current : !value || !/^(\[\[|https?:\/\/)/.test(value.trim()) ? value : <Text value={value} />}
    </span>
  )
}

/** A list's new item, typed after its pills: Enter adds it, Escape drops it. */
function NewItem({ add }: { add: (item: string) => void }) {
  return (
    <span
      className="note-property-new"
      data-testid="note-property-new"
      contentEditable
      suppressContentEditableWarning
      onPaste={pasteValue}
      onKeyDown={(event) => {
        event.stopPropagation()
        if (event.key === 'Enter') {
          event.preventDefault()
          const item = (event.currentTarget.textContent ?? '').trim()
          event.currentTarget.textContent = ''
          if (item) add(item)
        } else if (event.key === 'Escape') {
          event.currentTarget.textContent = ''
          event.currentTarget.blur()
        }
      }}
    />
  )
}

/**
 * A new property, in Add property's place: its name, and its type among icons (the kind asked for
 * is chosen). Enter adds it, as leaving the row does; Escape, or no name, adds none. A press on a
 * type leaves the keyboard in the name.
 */
function NewProperty({ asked, top, t, onAdd, onCancel }: { asked: PropertyKind; top: number; t: Strings; onAdd: (key: string, kind: PropertyKind, entered: boolean) => void; onCancel: () => void }) {
  const [kind, setKind] = useState(asked)
  const name = useRef<HTMLInputElement>(null)
  const entered = useRef(false)
  const done = useRef(false)
  const finish = () => {
    if (done.current) return
    done.current = true
    const key = name.current?.value.trim() ?? ''
    if (key) onAdd(key, kind, entered.current)
    else onCancel()
  }
  const choose = (next: PropertyKind) => {
    setKind(next)
    const field = name.current
    if (!field) return
    // The note's tags are the list of that name.
    if (next === 'tags' && !field.value.trim()) field.value = TAGS_KEY
    else if (next !== 'tags' && field.value === TAGS_KEY) field.value = ''
    field.focus()
  }
  return (
    <div
      className="note-property note-property-adding"
      style={{ top }}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) finish()
      }}
    >
      <Icon name={kind} />
      <input
        ref={name}
        className="note-property-key"
        data-testid="note-property-new-key"
        aria-label={t('properties.name')}
        placeholder={t('properties.name')}
        defaultValue={asked === 'tags' ? TAGS_KEY : ''}
        autoFocus
        spellCheck={false}
        onKeyDown={(event) => {
          entered.current = event.key === 'Enter' && !event.nativeEvent.isComposing
          fieldKeys(event, '')
        }}
      />
      <span className="note-property-value note-property-kinds" role="group" aria-label={t('properties.type')}>
        {PROPERTY_KINDS.map((item) => (
          <IconButton
            key={item}
            icon={ICONS[item]}
            label={t(`properties.kind.${item}`)}
            pressed={item === kind}
            size="3xs"
            iconSize={16}
            data-testid={`note-property-kind-${item}`}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => choose(item)}
          />
        ))}
      </span>
    </div>
  )
}

/** The field of the property `key` that takes the keyboard: a list's new item, else its value. */
function valueField(properties: Element | null, key: string) {
  const row = [...(properties?.querySelectorAll<HTMLElement>('.note-property') ?? [])].find((element) => element.dataset.key === key)
  return row?.querySelector<HTMLElement>('.note-property-new') ?? row?.querySelector<HTMLElement>('.note-property-value :is(input, [contenteditable], button)') ?? null
}

/** Asks the block for a new property of `kind`; each request has the next `count`. */
export type PropertyRequest = { count: number; kind: PropertyKind }

export function Properties({ block, view, run, readOnly, t, addRequest, onCancel }: { block: PropertiesBlock | null; view: KitCanvasView | null; run: NoteRun; readOnly: boolean; t: Strings; addRequest?: PropertyRequest; onCancel?: () => void }) {
  const wheeled = useWheelToCanvas()
  const own = useRef<HTMLDivElement | null>(null)
  const root = useCallback((element: HTMLDivElement | null) => {
    own.current = element
    wheeled(element)
  }, [wheeled])
  const [adding, setAdding] = useState<PropertyKind | null>(null)
  // Insert > Property and Mod+; ask for a new property as Add property does.
  useEffect(() => {
    if (addRequest && addRequest.count > 0 && !readOnly) setAdding(addRequest.kind)
  }, [addRequest, readOnly])
  /** The property just added with Enter: the keyboard goes to its value once the block shows it. */
  const landing = useRef<string | null>(null)
  useEffect(() => {
    const field = landing.current === null ? null : valueField(own.current, landing.current)
    if (!field) return
    landing.current = null
    field.focus({ preventScroll: true })
  }, [block])
  const [menu, setMenu] = useState<(ContextMenuPoint & { key: string }) | null>(null)
  if (!block || !view) return null
  const fail = (error: unknown) => toast('error', t('commandFailed'), message(error))
  const set = (key: string, value: unknown) => void run('property.set', { key, value }).catch(fail)
  const rename = (key: string, to: string) => {
    const name = to.trim()
    if (name === key) return
    void (name ? run('property.rename', { key, to: name }) : run('property.delete', { key })).catch(fail)
  }
  /** Adds a property; a name the note has keeps its value, and the keyboard goes to it. */
  const add = async (key: string, kind: PropertyKind, entered: boolean) => {
    if (entered) landing.current = key
    try {
      if (await addProperty(run, key, kind)) return
    } catch (error) {
      landing.current = null
      onCancel?.()
      throw error
    }
    landing.current = null
    toast('error', t('properties.exists', { name: key }))
    valueField(own.current, key)?.focus({ preventScroll: true })
  }
  const style = { transform: `translate(${(block.left - 4 - view.x) * view.zoom}px, ${(block.top - view.y) * view.zoom}px) scale(${view.zoom})`, width: block.width + 4 }
  const addTop = block.bottom - block.top - 8 - 32 - 29
  return (
    <div ref={root} className="note-properties" data-testid="note-properties" style={style} onMouseDown={(event) => event.stopPropagation()}>
      {/* The heading folds the block to it (Toggle fold properties; nothing is written):
          its chevron shows while the block is folded, and under the pointer. */}
      <div
        className={`note-properties-heading${block.collapsed ? ' is-collapsed' : ''}`}
        data-testid="note-properties-heading"
        onClick={() => void run('view.foldProperties', {}).catch(fail)}
      >
        <span className="note-properties-fold" aria-hidden="true">
          <ChevronDownIcon size={10} />
        </span>
        {t('properties.heading')}
      </div>
      {block.collapsed ? null : readOnly ? block.rows.map((row) => (
        <div key={row.key} className="note-property" data-testid="note-property" data-key={row.key} style={{ top: row.y - block.top, height: row.height }}>
          <Icon name={row.kind} />
          <span className="note-property-key">{row.key}</span>
          <span className="note-property-value" data-kind={row.kind}>
            {row.values.map((value, index) => (
              <span key={index}>
                {index > 0 ? ', ' : ''}{row.kind === 'date' || row.kind === 'datetime' ? shownDate(value, row.kind === 'datetime') : <Text value={value} />}
              </span>
            ))}
          </span>
        </div>
      )) : block.rows.map((row) => (
        <div
          key={row.key}
          className="note-property"
          data-testid="note-property"
          data-key={row.key}
          // A row as tall as the engine keeps it (28 px for a field: a number, a checkbox, a date).
          style={{ top: row.y - block.top, height: row.height }}
          onContextMenu={(event) => {
            event.preventDefault()
            setMenu({ x: event.clientX, y: event.clientY, key: row.key })
          }}
        >
          <IconButton
            icon={ICONS[row.kind] ?? ICONS.text}
            label={row.key}
            size="4xs"
            iconSize={16}
            tooltip="none"
            className="note-property-icon-button"
            data-testid="note-property-icon"
            onClick={(event) => setMenu({ x: event.clientX, y: event.clientY, key: row.key })}
          />
          {/* The key is edited where it is shown, a plain field with no frame. */}
          <input
            className="note-property-key"
            data-testid="note-property-key"
            defaultValue={row.key}
            aria-label={row.key}
            spellCheck={false}
            onKeyDown={(event) => fieldKeys(event, row.key)}
            onBlur={(event) => rename(row.key, event.currentTarget.value)}
          />
          <span className="note-property-value" data-kind={row.kind}>
            {row.kind === 'checkbox' ? (
              <Checkbox className="note-property-checkbox" aria-label={row.key} checked={row.values[0] === 'true'} onChange={(checked) => set(row.key, checked)} />
            ) : row.kind === 'tags' || row.kind === 'aliases' || row.kind === 'list' ? (
              <>
                {row.values.map((value) => (
                  <span key={value} className={`note-property-pill${row.kind === 'tags' ? ' is-tag' : ''}`}>
                    <Text value={value} />
                    <IconButton
                      icon={XIcon}
                      label={t('properties.remove')}
                      size="5xs"
                      tooltip="none"
                      className="note-property-remove"
                      onClick={() => set(row.key, row.values.filter((other) => other !== value))}
                    />
                  </span>
                ))}
                <NewItem add={(item) => !row.values.includes(item) && set(row.key, [...row.values, item])} />
              </>
            ) : row.kind === 'date' || row.kind === 'datetime' ? (
              <span
                className="note-property-date"
                // The calendar icon opens the field's picker (the browser's own button is hidden).
                onClick={(event) => {
                  const field = event.currentTarget.querySelector('input')
                  if (field && event.target !== field) field.showPicker?.()
                }}
              >
                <Icon name="date" />
                <input
                  className="note-property-date-input"
                  type={row.kind === 'datetime' ? 'datetime-local' : 'date'}
                  defaultValue={row.values[0] ?? ''}
                  onKeyDown={(event) => event.stopPropagation()}
                  onChange={(event) => event.currentTarget.value && set(row.key, event.currentTarget.value)}
                />
                {/* An Open daily note button after a date (Kition has no daily notes: its look only). */}
                {row.kind === 'date' ? (
                  <span className="note-property-date-link" aria-hidden="true">
                    <LinkIcon size={14} />
                  </span>
                ) : null}
              </span>
            ) : (
              <>
                <TextField value={row.values[0] ?? ''} kind={row.kind} empty={t('properties.empty')} commit={(value) => set(row.key, value)} />
                {/* A link value's edit button at the cell's end, under the pointer (a flair). */}
                {/^(\[\[|https?:\/\/)/.test((row.values[0] ?? '').trim()) ? (
                  <IconButton
                    icon={PencilIcon}
                    label={t('properties.edit')}
                    size="3xs"
                    iconSize={14}
                    tooltip="none"
                    className="note-property-flair"
                    data-testid="note-property-flair"
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={(event) => (event.currentTarget.previousElementSibling as HTMLElement | null)?.focus()}
                  />
                ) : null}
              </>
            )}
          </span>
        </div>
      ))}
      <PropertyMenu
        at={menu}
        onClose={() => setMenu(null)}
        onRemove={() => {
          if (menu) void run('property.delete', { key: menu.key }).catch(fail)
        }}
      />
      {readOnly || block.collapsed ? null : adding ? (
        <NewProperty
          key={adding}
          asked={adding}
          top={addTop}
          t={t}
          onAdd={(key, kind, entered) => {
            setAdding(null)
            void add(key, kind, entered).catch(fail)
          }}
          onCancel={() => {
            setAdding(null)
            onCancel?.()
          }}
        />
      ) : (
        <Button variant="ghost" className="note-properties-add" data-testid="note-properties-add" style={{ top: addTop }} onClick={() => setAdding('text')}>
          <Icon name="add" />
          {t('properties.add')}
        </Button>
      )}
    </div>
  )
}

const PROPERTY_ROWS = { 'kit:property-remove': { command: 'property.delete' } }

/**
 * A property's menu (`popup:property`). As the note's other menus, it keeps the keyboard while open
 * (in Chromium kit-editor's text field took it back after the press on the icon) and gives it back
 * to the text field: the editor's MenuFocusDefaults (App.tsx).
 */
function PropertyMenu({ at, onClose, onRemove }: { at: ContextMenuPoint | null; onClose: () => void; onRemove: () => void }) {
  const { state } = useUi()
  useKitActions(useKitEditor(), greyedRows(PROPERTY_ROWS, state))
  return <KitPopup id="popup:property" at={at} onClose={onClose} testId="note-property-menu" hidden={({ command }) => hidesRow(PROPERTY_ROWS, state, command)} onKitCommand={onRemove} />
}
