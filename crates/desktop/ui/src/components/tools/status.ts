import type { Tool, ToolStatus } from '../../state/conversation'
import type { IconName } from '../icons/Icon'

export type ToolKind = 'read' | 'search' | 'edit' | 'run' | 'other'

const kinds: Record<string, [ToolKind, IconName]> = {
  read: ['read', 'file'],
  ls: ['search', 'folder'],
  find: ['search', 'search'],
  grep: ['search', 'search'],
  write: ['edit', 'rename'],
  update: ['edit', 'rename'],
  apply_patch: ['edit', 'rename'],
  bash: ['run', 'code'],
  webfetch: ['other', 'web'],
  task_monitor: ['other', 'monitor'],
  AskUserQuestion: ['other', 'question'],
}

const marks: Partial<Record<ToolStatus, IconName>> = {
  pending: 'clock',
  waiting: 'lock',
  running: 'running',
  error: 'alert',
  denied: 'denied',
  interrupted: 'denied',
}

export const toolKind = (name: string): ToolKind => kinds[name]?.[0] ?? 'other'

export const toolIcon = ({ name, status }: Tool): IconName => marks[status] ?? kinds[name]?.[1] ?? 'widget'

export const statusIcon = (status: ToolStatus): IconName => marks[status] ?? 'check'
