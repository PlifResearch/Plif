import type { TaskKind } from '../bridge/contract'
import { t } from '../strings'

export type CommandName = keyof typeof t.commands

export const commandNames = Object.keys(t.commands) as CommandName[]

export function matchCommands(draft: string): CommandName[] {
  return /^\/[a-z]*$/i.test(draft) ? commandNames.filter((name) => name.startsWith(draft)) : []
}

export function bareCommand(text: string): string | null {
  const trimmed = text.trim()
  return /^\/[a-z]+$/i.test(trimmed) ? trimmed : null
}

export function isCommandName(name: string): name is CommandName {
  return (commandNames as string[]).includes(name)
}

export function taskKind(text: string): TaskKind {
  switch (text.trim().split(/\s+/)[0]) {
    case '/goal':
      return 'goal'
    case '/compact':
      return 'compact'
    case '/ultrareview':
      return 'ultra_review'
    default:
      return 'chat'
  }
}
