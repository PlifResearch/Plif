import type { AgentStatus, WorkflowAgent, WorkflowState } from '../bridge/contract'

export const live: AgentStatus[] = ['queued', 'running', 'waiting']

export const tally = (agents: WorkflowAgent[], status: AgentStatus) =>
  agents.filter((agent) => agent.status === status).length

export const tokensOf = (agents: WorkflowAgent[]) =>
  agents.reduce((sum, agent) => sum + agent.input_tokens + agent.output_tokens, 0)

export function duration(ms: number): string {
  const seconds = Math.floor(ms / 1000)
  const minutes = Math.floor(seconds / 60)
  return minutes === 0 ? `${seconds} s` : `${minutes} min ${String(seconds % 60).padStart(2, '0')} s`
}

export function density(agents: number): 'solo' | 'few' | 'many' {
  return agents <= 1 ? 'solo' : agents <= 6 ? 'few' : 'many'
}

export function byPhase(workflow: WorkflowState) {
  return workflow.phases.map((phase, index) => ({
    ...phase,
    index,
    agents: workflow.agents.filter((agent) => agent.phase === index),
  }))
}
