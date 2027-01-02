import { describe, expect, it } from 'vitest'
import type { WorkflowAgent } from '../bridge/contract'
import { emptyConversation } from './conversation'
import { branchesKey, branchLabel, choose, closedPanel, offerDiff, showBranch, showFile, toggle, withBranches } from './panel'

describe('opening rule of the diff', () => {
  it('opens by itself on the first change and never again', () => {
    const first = offerDiff(closedPanel)
    expect(first).toMatchObject({ open: true, mode: 'diff' })
    const closed = toggle(first)
    expect(closed.open).toBe(false)
    expect(offerDiff(closed).open).toBe(false)
  })

  it('stays closed when the person closed the empty diff before the first change', () => {
    const closed = choose(choose(closedPanel, 'diff'), 'diff')
    expect(offerDiff(closed).open).toBe(false)
  })

  it('does not take the place of a function the person is using', () => {
    const browsing = offerDiff(choose(closedPanel, 'browser'))
    expect(browsing).toMatchObject({ open: true, mode: 'browser' })
    expect(offerDiff(toggle(browsing)).open).toBe(false)
  })

  it('still opens when only another function was closed before', () => {
    const closed = choose(choose(closedPanel, 'editor'), 'editor')
    expect(offerDiff(closed)).toMatchObject({ open: true, mode: 'diff' })
  })

  it('opens whenever the person asks', () => {
    const closed = toggle(offerDiff(closedPanel))
    expect(toggle(closed)).toMatchObject({ open: true, mode: 'diff' })
    expect(showFile(closed, 'a.ts')).toMatchObject({ open: true, mode: 'diff', file: 'a.ts' })
  })
})

describe('icons of the bar', () => {
  it('switches function, and closes on the active one', () => {
    const editor = choose(choose(closedPanel, 'diff'), 'editor')
    expect(editor).toMatchObject({ open: true, mode: 'editor' })
    expect(choose(editor, 'editor').open).toBe(false)
  })

  it('brings back the last function with the shortcut', () => {
    const closed = toggle(choose(closedPanel, 'editor'))
    expect(toggle(closed)).toMatchObject({ open: true, mode: 'editor' })
  })
})

describe('branches of the agents', () => {
  const open = { name: 'plif/fix/a1', label: 'Parser', worktree: true }
  const agent = { branch: 'plif/fix/a1', label: 'parser', status: 'running', tool_calls: 1 } as WorkflowAgent
  const working = (patch: Partial<WorkflowAgent> = {}) => ({
    ...emptyConversation,
    workflows: { w: { id: 'w', agents: [{ ...agent, ...patch }, { ...agent, branch: null }] } as never },
  })

  it('goes back to the session when the branch being read is gone', () => {
    const reading = showBranch(withBranches(closedPanel, [open]), open.name)
    expect(withBranches(reading, [open]).branch).toBe(open.name)
    expect(withBranches(reading, [])).toMatchObject({ branch: null, branches: [] })
  })

  it('a file of the conversation is shown in the session, not in the branch', () => {
    expect(showFile(showBranch(closedPanel, open.name), 'a.ts')).toMatchObject({ branch: null, file: 'a.ts' })
  })

  it('names an agent of this conversation, then the label of the copy', () => {
    expect(branchLabel(working(), open)).toBe('parser')
    expect(branchLabel(emptyConversation, open)).toBe('Parser')
    expect(branchLabel(emptyConversation, { ...open, label: null })).toBeNull()
  })

  it('asks for a new reading when the agent being read moves on', () => {
    const key = branchesKey(working(), open.name)
    expect(branchesKey(working({ tool_calls: 2 }), open.name)).not.toBe(key)
    expect(branchesKey(working({ tool_calls: 2 }), null)).toBe(branchesKey(working(), null))
    expect(branchesKey(working({ status: 'completed' }), null)).not.toBe(branchesKey(working(), null))
  })
})
