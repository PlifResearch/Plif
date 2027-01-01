import { structuredPatch } from 'diff'
import type { FileChange } from '../bridge/contract'

export type DiffLine = { kind: 'add' | 'remove' | 'same' | 'gap'; oldLine: number | null; newLine: number | null; text: string }

export type FileDiff = { lines: DiffLine[]; added: number; removed: number }

export function diffChange(change: FileChange): FileDiff {
  const patch = structuredPatch(change.path, change.path, change.old ?? '', change.new, '', '', { context: 3 })
  const lines: DiffLine[] = []
  let added = 0
  let removed = 0
  patch.hunks.forEach((hunk, index) => {
    if (index > 0 || hunk.oldStart > 1) lines.push({ kind: 'gap', oldLine: null, newLine: null, text: '' })
    let oldLine = hunk.oldStart
    let newLine = hunk.newStart
    for (const raw of hunk.lines) {
      const text = raw.slice(1)
      if (raw.startsWith('+')) {
        lines.push({ kind: 'add', oldLine: null, newLine: newLine++, text })
        added += 1
      } else if (raw.startsWith('-')) {
        lines.push({ kind: 'remove', oldLine: oldLine++, newLine: null, text })
        removed += 1
      } else if (raw.startsWith(' ')) {
        lines.push({ kind: 'same', oldLine: oldLine++, newLine: newLine++, text })
      }
    }
  })
  return { lines, added, removed }
}
