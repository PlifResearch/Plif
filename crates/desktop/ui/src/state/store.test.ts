import { describe, expect, it } from 'vitest'
import type { Bridge } from '../bridge/bridge'
import type { PlifEnvelope, PlifEvent, SessionInfo } from '../bridge/contract'
import { emptyDraft, sessionMark, Store } from './store'

const info: SessionInfo = {
  id: 's1',
  chat: 'c1',
  project: '/p',
  branch: null,
  model: 'm',
  effort: null,
  permission: 'auto',
  sandbox: false,
  skills: [],
}

async function setup() {
  const calls: [string, unknown][] = []
  let emit: (envelope: PlifEnvelope) => void = () => {}
  const bridge: Bridge = {
    demo: false,
    invoke: ((name: string, args: unknown) => {
      calls.push([name, args])
      if (name === 'list_projects') return Promise.resolve([{ path: '/p', name: 'p', chats: [] }])
      if (name === 'open_chat') {
        return Promise.resolve({
          session: { ...info, id: 's2', chat: 'old' },
          history: [
            { type: 'user_message', text: 'hi', paths: [], skills: [], images: [] },
            { type: 'text_delta', text: 'ok' },
          ],
        })
      }
      return Promise.resolve(name === 'open_session' ? info : undefined)
    }) as Bridge['invoke'],
    listen: (handler) => {
      emit = handler
      return Promise.resolve(() => {})
    },
    pickFolder: () => Promise.resolve(null),
    openExternal: () => Promise.resolve(),
    window: { minimize() {}, toggleMaximize() {}, close() {}, startDragging() {} },
  }
  const store = new Store(bridge, (run) => run())
  await store.start()
  await store.open('/p')
  const event = (value: PlifEvent) => emit({ session: 's1', event: value })
  const write = async (text: string) => {
    store.setDraft('s1', { ...emptyDraft, text })
    await store.submit()
  }
  const sent = () => calls.filter(([name]) => name === 'send').map(([, args]) => args)
  return { store, event, write, sent, calls }
}

describe('queue', () => {
  it('sends queued messages one at a time after each completed turn', async () => {
    const { store, event, write, sent } = await setup()
    await write('one')
    await write('two')
    await write('three')
    expect(sent()).toHaveLength(1)
    event({ type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 })
    expect(sent()).toHaveLength(2)
    expect(store.active?.queue.map((m) => m.text)).toEqual(['three'])
  })

  it('returns queued messages to the composer when the turn is interrupted', async () => {
    const { store, event, write, sent } = await setup()
    await write('one')
    await write('two')
    event({ type: 'turn_ended', outcome: { type: 'interrupted' }, armed_monitors: 0 })
    expect(sent()).toHaveLength(1)
    expect(store.active?.draft.text).toBe('two')
    expect(store.active?.queue).toEqual([])
  })
})

describe('commands', () => {
  it('shows a core guide for /help with a topic without sending it', async () => {
    const { store, write, sent, calls } = await setup()
    await write('/help permissions')
    expect(calls).toContainEqual(['help_topic', { topic: 'permissions' }])
    expect(store.getState().overlay).toBe('help')
    expect(sent()).toHaveLength(0)
  })

  it('sends goal with its kind, text and mentions', async () => {
    const { store, sent } = await setup()
    store.setDraft('s1', { text: '/goal fix @a.rs', mentions: [{ kind: 'path', value: 'a.rs' }], images: [] })
    await store.submit()
    expect(sent()[0]).toMatchObject({ kind: 'goal', text: '/goal fix @a.rs', paths: ['a.rs'], skills: [] })
  })

  it('does not send an unknown command', async () => {
    const { store, write, sent } = await setup()
    await write('/nope')
    expect(sent()).toHaveLength(0)
    expect(store.getState().toast?.text).toContain('/nope')
  })

  it('refuses to change permission during a turn and follows mode changes', async () => {
    const { store, event, write, calls } = await setup()
    await write('one')
    await store.setPermission('bypass')
    expect(calls.some(([name]) => name === 'set_permission')).toBe(false)
    event({ type: 'mode_changed', permission: 'plan' })
    expect(store.active?.info.permission).toBe('plan')
  })

  it('marks a session that needs the person', async () => {
    const { store, event } = await setup()
    event({ type: 'turn_started' })
    expect(sessionMark(store.active!)).toBe('running')
    event({ type: 'approval_requested', id: 1, call_id: null, name: 'x', arguments: '{}' })
    expect(sessionMark(store.active!)).toBe('needs')
  })
})

describe('projects', () => {
  it('replays a saved chat as a settled conversation and opens it once', async () => {
    const { store, calls } = await setup()
    await store.openChat('/p', 'old')
    await store.openChat('/p', 'old')
    expect(calls.filter(([name]) => name === 'open_chat')).toHaveLength(1)
    expect(store.active?.conversation.running).toBe(false)
    expect(store.active?.conversation.items.map((item) => item.kind)).toEqual(['user', 'assistant'])
    expect(store.getState().preferences.expanded_projects).toContain('/p')
  })

  it('keeps the sidebar closed until the person opens it', async () => {
    const { store, calls } = await setup()
    expect(store.getState().preferences.sidebar_open).toBeNull()
    store.toggleSidebar()
    expect(calls.at(-1)).toEqual(['set_preferences', { preferences: store.getState().preferences }])
    expect(store.getState().preferences.sidebar_open).toBe(true)
  })

  it('applies the permission chosen on the home screen to the new session', async () => {
    const { store, calls, sent } = await setup()
    store.newChat('/p')
    await store.setPermission('plan')
    store.setDraft(null, { ...emptyDraft, text: 'go' })
    await store.submit()
    expect(calls).toContainEqual(['set_permission', { session: 's1', permission: 'plan' }])
    expect(sent()).toHaveLength(1)
  })
})
