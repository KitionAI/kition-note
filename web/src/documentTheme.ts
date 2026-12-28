/**
 * The document area's own light or dark (View > Document theme): as the app, or one of its own while
 * the menus, panels and dialogs stay as the app. It is the person's choice for every document this
 * editor opens, kept in the browser's storage (`useKitStore`), never in the document; export and
 * print do not see it. A choice of its own is a class of the root element, which app.css's
 * document colors and kit-editor's canvas follow; `app` marks nothing.
 */
import { useLayoutEffect } from 'react'
import { useKitStore } from '@kition/base/editor'
import { useColorScheme, type ColorScheme } from './colorScheme'

export const DOCUMENT_THEMES = ['app', 'light', 'dark'] as const
export type DocumentTheme = (typeof DOCUMENT_THEMES)[number]

/** A stored choice, or undefined when it is none. */
export function documentThemeOf(raw: unknown): DocumentTheme | undefined {
  return DOCUMENT_THEMES.find((theme) => theme === raw)
}

/** The scheme the document is drawn in: the choice, or the app's. */
export function documentScheme(theme: DocumentTheme, app: ColorScheme): ColorScheme {
  return theme === 'app' ? app : theme
}

/** Marks the root element with the choice (`document-light`, `document-dark`), or with neither. */
export function markDocument(theme: DocumentTheme, root: Pick<HTMLElement, 'classList'>) {
  root.classList.toggle('document-light', theme === 'light')
  root.classList.toggle('document-dark', theme === 'dark')
}

/** The choice, its setter, and the scheme the document is drawn in now. */
export function useDocumentTheme(kit: string) {
  const app = useColorScheme()
  const [theme, setTheme] = useKitStore<DocumentTheme>(kit, 'documentTheme', { initial: 'app', validate: documentThemeOf })
  useLayoutEffect(() => markDocument(theme, document.documentElement), [theme])
  return { theme, setTheme, scheme: documentScheme(theme, app) }
}
