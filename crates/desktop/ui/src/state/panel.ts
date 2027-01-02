import type { BranchInfo, FileChange } from '../bridge/contract'
import type { Conversation } from './conversation'

export type PanelMode = 'diff' | 'browser' | 'editor'

export type BranchDiff =
  | { status: 'loading' }
  | { status: 'failed'; message: string }
  | { status: 'ready'; changes: FileChange[] }

export type Panel = {
  open: boolean
  mode: PanelMode
  offered: boolean
  file: string | null
  branch: string | null
  branches: BranchInfo[]
  branchDiff: BranchDiff
}

export const closedPanel: Panel = {
  open: false,
  mode: 'diff',
  offered: false,
  file: null,
  branch: null,
  branches: [],
  branchDiff: { status: 'loading' },
}

export function offerDiff(panel: Panel): Panel {
  if (panel.offered) return panel
  return panel.open ? { ...panel, offered: true } : { ...panel, offered: true, open: true, mode: 'diff' }
}

function close(panel: Panel): Panel {
  return { ...panel, open: false, offered: panel.offered || panel.mode === 'diff' }
}

export function toggle(panel: Panel): Panel {
  return panel.open ? close(panel) : { ...panel, open: true }
}

export function choose(panel: Panel, mode: PanelMode): Panel {
  return panel.open && panel.mode === mode ? close(panel) : { ...panel, open: true, mode }
}

export function showFile(panel: Panel, file: string): Panel {
  return { ...panel, open: true, mode: 'diff', branch: null, file }
}

export function showBranch(panel: Panel, branch: string | null): Panel {
  return { ...panel, branch, file: null, branchDiff: { status: 'loading' } }
}

export function withBranches(panel: Panel, branches: BranchInfo[]): Panel {
  const gone = panel.branch !== null && !branches.some(({ name }) => name === panel.branch)
  return { ...(gone ? showBranch(panel, null) : panel), branches }
}

const agentsWithBranch = (conversation: Conversation) =>
  Object.values(conversation.workflows).flatMap((workflow) => workflow.agents.filter((agent) => agent.branch !== null))

export function branchLabel(conversation: Conversation, { name, label }: BranchInfo): string | null {
  return agentsWithBranch(conversation).find((agent) => agent.branch === name)?.label ?? label
}

export function branchesKey(conversation: Conversation, selected: string | null): string {
  const agents = agentsWithBranch(conversation).map(
    ({ branch, status, tool_calls }) => `${branch} ${status} ${branch === selected ? tool_calls : ''}`,
  )
  return [conversation.running, ...agents].join('\n')
}
