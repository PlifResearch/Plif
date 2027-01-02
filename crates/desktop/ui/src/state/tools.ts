import type { Tool, ToolStatus } from './conversation'

const severity: ToolStatus[] = ['done', 'pending', 'running', 'waiting', 'interrupted', 'denied', 'error']

export function worstStatus(tools: Tool[]): ToolStatus {
  return tools.reduce<ToolStatus>(
    (worst, tool) => (severity.indexOf(tool.status) > severity.indexOf(worst) ? tool.status : worst),
    'done',
  )
}

export function isSettled(tools: Tool[]): boolean {
  return tools.every((tool) => !['pending', 'waiting', 'running'].includes(tool.status))
}

export type ToolPart = { edits: boolean; tools: Tool[] }

export function partsOf(tools: Tool[]): ToolPart[] {
  const parts: ToolPart[] = []
  for (const tool of tools) {
    const edits = tool.status === 'done' && tool.changes.length > 0
    const last = parts.at(-1)
    if (last?.edits === edits) last.tools.push(tool)
    else parts.push({ edits, tools: [tool] })
  }
  return parts
}

export const editedPaths = (tools: Tool[]): string[] => [
  ...new Set(tools.flatMap((tool) => tool.changes.map((change) => change.path))),
]

export function parseArguments(args: string): Record<string, unknown> {
  try {
    const value: unknown = JSON.parse(args)
    return typeof value === 'object' && value !== null && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : {}
  } catch {
    return {}
  }
}

const targetKeys = ['command', 'path', 'file_path', 'pattern', 'name', 'symbol', 'url', 'task_id', 'topic', 'text', 'query']

export function toolTarget(args: string): string {
  const parsed = parseArguments(args)
  for (const key of targetKeys) {
    const value = parsed[key]
    if (typeof value === 'string' && value.trim()) return value.trim().split('\n')[0] ?? ''
  }
  const patch = parsed['patch'] ?? parsed['input']
  if (typeof patch === 'string') {
    return [...patch.matchAll(/^\*\*\* (?:Add|Update|Delete) File: (.+)$/gm)].map((m) => m[1]).join(', ')
  }
  return ''
}

export function formatArguments(args: string): string {
  const parsed = parseArguments(args)
  return Object.keys(parsed).length > 0 ? JSON.stringify(parsed, null, 2) : args
}
