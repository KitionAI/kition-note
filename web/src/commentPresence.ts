import type { CollaborationLocate, KitPresence, KitPresenceCaret } from '@kition/base/editor'

const BODY = '.kui-comment-body'

function point(node: Node | null, offset: number): KitPresenceCaret | null {
  const element = node instanceof Element ? node : node?.parentElement
  const body = element?.closest(BODY)
  const object = body?.closest<HTMLElement>('[data-comment]')?.dataset.comment
  if (!body || !object) return null
  const prefix = document.createRange()
  prefix.selectNodeContents(body)
  prefix.setEnd(node, offset)
  return { object, field: 'body', offset: [...prefix.toString()].length }
}

/** A comment body is rendered as selectable text in the side panel. */
export function commentPresence(): KitPresence | null {
  const selection = document.getSelection()
  if (!selection?.rangeCount) return null
  const anchor = point(selection.anchorNode, selection.anchorOffset)
  const focus = point(selection.focusNode, selection.focusOffset)
  if (!anchor || !focus) return null
  return { selection: [...new Set([anchor.object, focus.object])], caret: focus, textRange: { anchor, focus } }
}

function boundary(root: HTMLElement, at: KitPresenceCaret) {
  if (at.field !== 'body') return null
  const body = root.querySelector(`[data-comment="${CSS.escape(at.object)}"] ${BODY}`)
  if (!body) return null
  const nodes = document.createTreeWalker(body, NodeFilter.SHOW_TEXT)
  let left = at.offset
  for (let node = nodes.nextNode(); node; node = nodes.nextNode()) {
    const chars = [...node.textContent]
    if (left <= chars.length) return { node, offset: chars.slice(0, left).join('').length }
    left -= chars.length
  }
  return null
}

/** DOM ranges give the wrapped fragments in the visible comment panel, including reverse selections. */
export function locateComment(root: HTMLElement, target: Parameters<CollaborationLocate>[0]) {
  if (!root) return null
  const panel = root.getBoundingClientRect()
  let boxes: DOMRect[]
  if (typeof target === 'string') {
    // A thread's lease scope is its id (`thread:{objectId}`, kit.json `collaboration.leases`), as
    // the panel marks it (`data-thread`); a comment's id is `comment:…`.
    const id = CSS.escape(target)
    const element = root.querySelector(`[data-thread="${id}"],[data-comment="${id}"]`)
    boxes = element ? [element.getBoundingClientRect()] : []
  } else {
    const anchor = boundary(root, 'anchor' in target ? target.anchor : target)
    const focus = boundary(root, 'focus' in target ? target.focus : target)
    if (!anchor || !focus) return null
    const range = document.createRange()
    range.setStart(anchor.node, anchor.offset)
    if (range.comparePoint(focus.node, focus.offset) < 0) {
      range.setStart(focus.node, focus.offset)
      range.setEnd(anchor.node, anchor.offset)
    } else {
      range.setEnd(focus.node, focus.offset)
    }
    boxes = [...range.getClientRects()]
  }
  return boxes.filter(r => r.bottom > panel.top && r.top < panel.bottom && r.height > 0)
    .map(r => ({ x: r.left - panel.left, y: r.top - panel.top, width: r.width, height: r.height }))
}
