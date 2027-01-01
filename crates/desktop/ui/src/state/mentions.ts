export type Mention = { kind: 'path' | 'skill'; value: string }

export type MentionQuery = { start: number; end: number; query: string }

export function mentionQuery(draft: string, caret: number): MentionQuery | null {
  const match = /(?:^|\s)@([^\s@]*)$/.exec(draft.slice(0, caret))
  if (!match) return null
  const query = match[1] ?? ''
  return { start: caret - query.length - 1, end: caret, query }
}

export function insertMention(draft: string, at: MentionQuery, value: string): { draft: string; caret: number } {
  const inserted = `@${value} `
  return {
    draft: draft.slice(0, at.start) + inserted + draft.slice(at.end).replace(/^ /, ''),
    caret: at.start + inserted.length,
  }
}

export function mentionsIn(draft: string, known: Mention[]): { paths: string[]; skills: string[] } {
  const tokens = new Set(draft.split(/\s+/))
  const present = known.filter((m) => tokens.has(`@${m.value}`))
  const unique = (kind: Mention['kind']) => [...new Set(present.filter((m) => m.kind === kind).map((m) => m.value))]
  return { paths: unique('path'), skills: unique('skill') }
}
