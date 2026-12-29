import { describe, expect, it } from 'vitest'
import { drawingKey } from './Diagrams'

describe('a drawing being made', () => {
  const gantt = 'gantt\n  title Plan'

  it('is shared by what asks for the same one', () => {
    expect(drawingKey(gantt, 'mermaid', 700, 'light')).toBe(drawingKey(gantt, 'mermaid', 700, 'light'))
  })

  it('is not the one for another column width, scheme, kind or source', () => {
    const others = [
      drawingKey(gantt, 'mermaid', 1536, 'light'),
      drawingKey(gantt, 'mermaid', 700, 'dark'),
      drawingKey(gantt, 'html', 700, 'light'),
      drawingKey(`${gantt}s`, 'mermaid', 700, 'light'),
    ]
    expect(others).not.toContain(drawingKey(gantt, 'mermaid', 700, 'light'))
  })
})
