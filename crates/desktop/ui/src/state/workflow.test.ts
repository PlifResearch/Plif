import { describe, expect, it } from 'vitest'
import type { PlifEvent, WorkflowState } from '../bridge/contract'
import { emptyConversation } from './conversation'
import { reduce } from './reducer'
import { byPhase, density, duration } from './workflow'

const workflow: WorkflowState = {
  id: 'w',
  name: 'n',
  goal: 'g',
  status: 'running',
  phases: [{ title: 'a', status: 'running' }],
  agents: [],
  note: null,
  elapsed_ms: 0,
}
const event: PlifEvent = { type: 'workflow', workflow }

describe('workflow', () => {
  it('is placed in the conversation once and then updated', () => {
    const once = reduce(emptyConversation, event)
    const twice = reduce(once, { type: 'workflow', workflow: { ...workflow, note: 'ok' } })
    expect(twice.items.filter((item) => item.kind === 'workflow')).toHaveLength(1)
    expect(twice.workflows['w']?.note).toBe('ok')
  })

  it('groups and sizes agents', () => {
    expect(byPhase(workflow)[0]?.agents).toEqual([])
    expect([density(1), density(4), density(16)]).toEqual(['solo', 'few', 'many'])
    expect(duration(65_000)).toBe('1 min 05 s')
  })
})
