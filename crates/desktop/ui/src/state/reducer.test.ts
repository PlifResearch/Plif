import { describe, expect, it } from 'vitest'
import type { PlifEvent } from '../bridge/contract'
import { emptyConversation, type Conversation, type Item } from './conversation'
import { reduce, resolveApproval } from './reducer'
import { worstStatus } from './tools'

const run = (events: PlifEvent[], from: Conversation = emptyConversation) => events.reduce(reduce, from)

const started = (id: string, name = 'read'): PlifEvent => ({
  type: 'tool_started',
  call_id: id,
  name,
  arguments: '{"path":"a"}',
})

const finished = (id: string, isError = false, changes: { path: string; old: string | null; new: string }[] = []): PlifEvent => ({
  type: 'tool_finished',
  call_id: id,
  name: 'read',
  is_error: isError,
  summary: isError ? 'boom' : 'ok',
  content: [],
  changes,
})

const toolsOf = (conversation: Conversation) =>
  conversation.items.flatMap((item: Item) => (item.kind === 'tools' ? item.tools : []))

const usage = { input_tokens: 10, cached_input_tokens: 4, output_tokens: 3, reasoning_tokens: 1 }

describe('text', () => {
  it('joins deltas and closes the message when a tool starts', () => {
    const state = run([
      { type: 'turn_started' },
      { type: 'text_delta', text: 'a' },
      { type: 'text_delta', text: 'b' },
      started('1'),
      { type: 'text_delta', text: 'c' },
    ])
    expect(state.items.map((item) => item.kind)).toEqual(['assistant', 'tools', 'assistant'])
    expect(state.items[0]).toMatchObject({ text: 'ab', streaming: false })
    expect(state.items[2]).toMatchObject({ text: 'c', streaming: true })
  })
})

describe('tools', () => {
  it('keeps parallel tools in start order when they finish out of order', () => {
    const state = run([started('1'), started('2'), finished('2'), { type: 'tool_running', call_id: '1' }])
    expect(state.items).toHaveLength(1)
    expect(toolsOf(state).map((tool) => [tool.callId, tool.status])).toEqual([
      ['1', 'running'],
      ['2', 'done'],
    ])
  })

  it('marks a tool waiting for permission and denied when refused', () => {
    const waiting = run([
      started('1', 'bash'),
      { type: 'approval_requested', id: 7, call_id: '1', name: 'bash', arguments: '{}' },
    ])
    expect(toolsOf(waiting)[0]?.status).toBe('waiting')
    expect(waiting.approvals).toHaveLength(1)
    const refused = run([finished('1', true)], resolveApproval(waiting, 7, false))
    expect(toolsOf(refused)[0]?.status).toBe('denied')
    expect(refused.approvals).toHaveLength(0)
  })

  it('reports an error after an allowed call as an error', () => {
    const waiting = run([started('1'), { type: 'approval_requested', id: 7, call_id: '1', name: 'bash', arguments: '{}' }])
    expect(toolsOf(run([finished('1', true)], resolveApproval(waiting, 7, true)))[0]?.status).toBe('error')
  })

  it('interrupts unfinished tools when the turn ends', () => {
    const state = run([
      { type: 'turn_started' },
      started('1'),
      finished('1'),
      started('2'),
      { type: 'turn_ended', outcome: { type: 'interrupted' }, armed_monitors: 2 },
    ])
    expect(toolsOf(state).map((tool) => tool.status)).toEqual(['done', 'interrupted'])
    expect(state.running).toBe(false)
    expect(state.monitors).toBe(2)
    expect(state.items.at(-1)).toMatchObject({ kind: 'note', note: { type: 'interrupted' } })
    expect(worstStatus(toolsOf(state))).toBe('interrupted')
  })

  it('keeps the first old content of a file changed twice', () => {
    const state = run([
      started('1'),
      finished('1', false, [{ path: 'a', old: 'one', new: 'two' }]),
      started('2'),
      finished('2', false, [{ path: 'a', old: 'two', new: 'three' }]),
    ])
    expect(state.changes['a']).toEqual({ path: 'a', old: 'one', new: 'three' })
  })
})

describe('turn', () => {
  it('holds the retry on the turn until something arrives', () => {
    const retrying = run([
      { type: 'turn_started' },
      { type: 'retrying', attempt: 2, max_attempts: 5, delay_ms: 100, reason: '529' },
    ])
    expect(retrying.retry?.attempt).toBe(2)
    expect(run([{ type: 'text_delta', text: 'x' }], retrying).retry).toBeNull()
  })

  it('adds usage from main, side and compaction requests', () => {
    const state = run([
      { type: 'usage', usage },
      { type: 'side_usage', usage },
      { type: 'compacted', usage, estimated_tokens: 99 },
    ])
    expect(state.total.input_tokens).toBe(30)
    expect(state.contextTokens).toBe(99)
  })

  it('records a failure and drops pending requests', () => {
    const state = run([
      { type: 'turn_started' },
      { type: 'interaction', id: 1, request: { type: 'plan', path: 'p', markdown: 'm' } },
      { type: 'turn_ended', outcome: { type: 'failed', message: 'no' }, armed_monitors: 0 },
    ])
    expect(state.failed).toBe(true)
    expect(state.interactions).toHaveLength(0)
    expect(state.items.at(-1)).toMatchObject({ kind: 'note', tone: 'error' })
  })
})
