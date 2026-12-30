/**
 * The menu of a picture drawn in the note (a right click on it, which leaves the caret where it is,
 * so the picture stays a picture). It starts with the shared Copy and Delete (KitCommon CM-S4),
 * here of the picture itself: Copy puts it on the clipboard as a picture, Delete takes it out of
 * the note and leaves its file alone. Then Change picture…, Open picture (one that is a file of the
 * workspace), Save picture as…, and Copy link, its Markdown. A row the host cannot serve is absent,
 * and a read-only note keeps the rows that change nothing.
 */
import { ContextMenu, MenuItem, MenuSeparator, clipboardItems, createKitStrings, hostKeepsAssets, toast, useHostPick, useKitEditor, type ContextMenuPoint, type HostConnection } from '@kition/base/editor'
import { writeClipboard } from './EditorMenu'
import { canOpenFiles, openFirst } from './links'
import { CHOSEN_PICTURES, copyPicture, findPicture, pictureRemoval, pictureType, readPicture, type Picture } from './pictures'
import { message, type NoteRun } from './useNote'
import { imageMarkdown, keepImage, workspaceImagePath } from './workspaceImages'

export type PictureMenuState = ContextMenuPoint & { picture: Picture }

export function PictureMenu({ at, onClose, host, run, readOnly, t }: { at: PictureMenuState | null; onClose: () => void; host: HostConnection; run: NoteRun; readOnly: boolean; t: ReturnType<typeof createKitStrings> }) {
  const editor = useKitEditor()
  const chooser = useHostPick()
  if (!at) return null
  const { picture } = at
  const path = workspaceImagePath(picture.file, host.init.document.path)
  const copies = host.permissions.copy !== false
  /** Runs `work`, and tells the person `failed` with its reason when it does not end well. */
  const tell = (failed: string, work: () => Promise<unknown>) => () => void work().catch((error: unknown) => toast('error', t(failed), message(error)))

  /** Puts `markdown` in the picture's place, or takes the picture out with its line; one undo step, the caret left where it is. */
  const replace = async (markdown: string | null) => {
    const { text } = await run<{ text: string }>('text.read')
    const place = findPicture(text, picture)
    if (!place) throw new Error(t('pictureGone'))
    const range = markdown === null ? pictureRemoval(text, place) : place
    await run('text.replace', { ...range, text: markdown ?? '', expected: Array.from(text).slice(range.start, range.end).join('') })
  }
  const change = async () => {
    const chosen = await chooser.pick('picture', CHOSEN_PICTURES)
    if (!chosen) return
    const file = new File([chosen.bytes], chosen.name, { type: pictureType(chosen.name) })
    await replace(imageMarkdown(await keepImage(host, file, 1), file))
  }
  const save = async () => {
    const { bytes, mime, name } = await readPicture(host, picture)
    const saved = await host.kitFiles.saveBytes({ purpose: 'Save the picture', suggestedName: name, mime, bytes })
    if (!saved) return
    const shown = host.kitFiles.canReveal ? { action: { label: editor.t('exportShow'), onClick: () => void host.kitFiles.reveal({ handle: saved.handle }).catch(() => undefined) } } : {}
    toast.success(editor.t('exported', { name: saved.name }), shown)
  }

  return (
    <ContextMenu at={at} onClose={onClose} label={t('pictureMenu')} testId="note-picture-menu">
      {/* No shortcuts: the picture is not selected, so the keys act on the text at the caret. */}
      {clipboardItems({
        cut: false,
        copy: copies && { shortcut: '', onSelect: tell('pictureCopyFailed', () => copyPicture(() => readPicture(host, picture))) },
        paste: false,
        delete: !readOnly && { shortcut: '', onSelect: tell('commandFailed', () => replace(null)) },
      })}
      {!readOnly && chooser.can && hostKeepsAssets(host) ? <MenuItem label={t('pictureChange')} onSelect={tell('imageFailed', change)} testId="note-picture-change" /> : null}
      {path && canOpenFiles(host) ? <MenuItem label={t('pictureOpen')} onSelect={tell('linkFailed', () => openFirst(host, [{ path: `/${path}` }]))} testId="note-picture-open" /> : null}
      {host.kitFiles.served && host.permissions.export ? <MenuItem label={t('pictureSaveAs')} onSelect={tell('pictureSaveFailed', save)} testId="note-picture-save" /> : null}
      {copies ? (
        <>
          <MenuSeparator />
          <MenuItem label={t('pictureCopyLink')} onSelect={() => void writeClipboard(picture.source)} testId="note-picture-copy-link" />
        </>
      ) : null}
    </ContextMenu>
  )
}
