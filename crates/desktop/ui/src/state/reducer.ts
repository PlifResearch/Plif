import type { FileChange, PlifEvent, Usage } from '../bridge/contract'
import type { Conversation, Item, Note, NoteTone, Outgoing, Tool, ToolStatus } from './conversation'

type NewItem = Item extends infer I ? (I extends Item ? Omit<I, 'id'> : never) : never

function push(state: Conversation, item: NewItem): Conversation {
  const items = [...state.items, { ...item, id: state.nextId } as Item]
  return { ...state, items, nextId: state.nextId + 1 }
}

export function addNote(state: Conversation, tone: NoteTone, note: Note): Conversation {
  return push(closeStreaming(state), { kind: 'note', tone, note })
}

export function addUserMessage(state: Conversation, message: Outgoing): Conversation {
  const next = push(closeStreaming(state), {
    kind: 'user',
    text: message.text,
    images: message.images,
    paths: message.paths,
    skills: message.skills,
  })
  return { ...next, running: true, failed: false }
}

export function sendFailed(state: Conversation, message: string): Conversation {
  return addNote({ ...state, running: false, failed: true }, 'error', { type: 'failed', message })
}

export function resolveApproval(state: Conversation, id: number, allow: boolean): Conversation {
  const approval = state.approvals.find((a) => a.id === id)
  const approvals = state.approvals.filter((a) => a.id !== id)
  if (!approval?.callId) return { ...state, approvals }
  const callId = approval.callId
  return {
    ...updateTool({ ...state, approvals }, callId, (tool) =>
      tool.status === 'waiting' ? { ...tool, status: 'pending' } : tool,
    ),
    denied: allow ? state.denied : [...state.denied, callId],
  }
}

export function resolveInteraction(state: Conversation, id: number): Conversation {
  return { ...state, interactions: state.interactions.filter((i) => i.id !== id) }
}

function closeStreaming(state: Conversation): Conversation {
  const last = state.items.at(-1)
  if (last?.kind !== 'assistant' || !last.streaming) return state
  return { ...state, items: [...state.items.slice(0, -1), { ...last, streaming: false }] }
}

function updateTool(state: Conversation, callId: string, change: (tool: Tool) => Tool): Conversation {
  for (let index = state.items.length - 1; index >= 0; index -= 1) {
    const item = state.items[index]
    if (item?.kind !== 'tools' || !item.tools.some((tool) => tool.callId === callId)) continue
    const items = state.items.slice()
    items[index] = { ...item, tools: item.tools.map((tool) => (tool.callId === callId ? change(tool) : tool)) }
    return { ...state, items }
  }
  return state
}

function addTool(state: Conversation, tool: Tool): Conversation {
  const closed = closeStreaming(state)
  const last = closed.items.at(-1)
  if (last?.kind !== 'tools') return push(closed, { kind: 'tools', tools: [tool] })
  return { ...closed, items: [...closed.items.slice(0, -1), { ...last, tools: [...last.tools, tool] }] }
}

function appendText(state: Conversation, text: string): Conversation {
  const last = state.items.at(-1)
  if (last?.kind === 'assistant' && last.streaming) {
    return { ...state, items: [...state.items.slice(0, -1), { ...last, text: last.text + text }] }
  }
  return push(state, { kind: 'assistant', text, streaming: true })
}

function addUsage(total: Usage, usage: Usage): Usage {
  return {
    input_tokens: total.input_tokens + usage.input_tokens,
    cached_input_tokens: total.cached_input_tokens + usage.cached_input_tokens,
    output_tokens: total.output_tokens + usage.output_tokens,
    reasoning_tokens: total.reasoning_tokens + usage.reasoning_tokens,
  }
}

function mergeChanges(current: Record<string, FileChange>, changes: FileChange[]): Record<string, FileChange> {
  if (changes.length === 0) return current
  const next = { ...current }
  for (const change of changes) {
    const earlier = next[change.path]
    next[change.path] = earlier ? { ...change, old: earlier.old } : change
  }
  return next
}

const unfinished: ToolStatus[] = ['pending', 'waiting', 'running']

function interruptTools(items: Item[]): Item[] {
  return items.map((item) => {
    if (item.kind !== 'tools' || !item.tools.some((tool) => unfinished.includes(tool.status))) return item
    return {
      ...item,
      tools: item.tools.map((tool) =>
        unfinished.includes(tool.status) ? { ...tool, status: 'interrupted' as const } : tool,
      ),
    }
  })
}

export function reduce(state: Conversation, event: PlifEvent): Conversation {
  switch (event.type) {
    case 'turn_started':
      return { ...state, running: true, failed: false, retry: null }
    case 'text_delta':
      return appendText({ ...state, retry: null }, event.text)
    case 'tool_started':
      return addTool(
        { ...state, retry: null },
        {
          callId: event.call_id,
          name: event.name,
          args: event.arguments,
          status: 'pending',
          summary: '',
          content: [],
          changes: [],
        },
      )
    case 'approval_requested': {
      const next = {
        ...state,
        approvals: [
          ...state.approvals,
          {
            id: event.id,
            callId: event.call_id,
            name: event.name,
            args: event.arguments,
            agent: event.agent ?? null,
            reason: event.reason ?? null,
          },
        ],
      }
      return event.call_id
        ? updateTool(next, event.call_id, (tool) => ({ ...tool, status: 'waiting' }))
        : next
    }
    case 'tool_running':
      return updateTool(state, event.call_id, (tool) => ({ ...tool, status: 'running' }))
    case 'tool_finished': {
      const denied = state.denied.includes(event.call_id)
      const status: ToolStatus = event.is_error ? (denied ? 'denied' : 'error') : 'done'
      const next = updateTool(state, event.call_id, (tool) => ({
        ...tool,
        status,
        summary: event.summary,
        content: event.content,
        changes: event.changes,
      }))
      return {
        ...next,
        approvals: next.approvals.filter((a) => a.callId !== event.call_id),
        changes: mergeChanges(next.changes, event.changes),
      }
    }
    case 'interaction':
      return { ...state, interactions: [...state.interactions, { id: event.id, request: event.request }] }
    case 'retrying':
      return {
        ...state,
        retry: {
          attempt: event.attempt,
          maxAttempts: event.max_attempts,
          delayMs: event.delay_ms,
          reason: event.reason,
        },
      }
    case 'usage':
      return {
        ...state,
        retry: null,
        total: addUsage(state.total, event.usage),
        contextTokens: event.usage.input_tokens + event.usage.output_tokens,
      }
    case 'side_usage':
      return { ...state, total: addUsage(state.total, event.usage) }
    case 'compacted':
      return addNote(
        { ...state, total: addUsage(state.total, event.usage), contextTokens: event.estimated_tokens },
        'info',
        { type: 'compacted', tokens: event.estimated_tokens },
      )
    case 'notice':
      return addNote(state, 'info', { type: 'text', text: event.text })
    case 'warning':
      return addNote(state, 'warning', { type: 'text', text: event.text })
    case 'mode_changed':
      return state
    case 'workflow': {
      const { id } = event.workflow
      const placed = id in state.workflows ? state : push(closeStreaming(state), { kind: 'workflow', workflowId: id })
      return { ...placed, workflows: { ...placed.workflows, [id]: event.workflow } }
    }
    case 'turn_ended': {
      const ended = closeStreaming({
        ...state,
        running: false,
        retry: null,
        approvals: [],
        interactions: [],
        denied: [],
        monitors: event.armed_monitors,
        items: interruptTools(state.items),
      })
      if (event.outcome.type === 'failed') {
        return addNote({ ...ended, failed: true }, 'error', { type: 'failed', message: event.outcome.message })
      }
      return event.outcome.type === 'interrupted' ? addNote(ended, 'info', { type: 'interrupted' }) : ended
    }
  }
}
