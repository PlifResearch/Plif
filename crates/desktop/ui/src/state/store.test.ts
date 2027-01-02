import { describe, expect, it } from 'vitest'
import type { Bridge } from '../bridge/bridge'
import type { PlifEnvelope, PlifEvent, SessionInfo } from '../bridge/contract'
import { emptyDraft, sessionMark, Store } from './store'

const edited = (path: string, old: string | null = 'a\n', text = 'b\n'): PlifEvent => ({
  type: 'tool_finished',
  call_id: path,
  name: 'update',
  is_error: false,
  summary: path,
  content: [],
  changes: [{ path, old, new: text }],
})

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

async function setup(answers: Record<string, (args: never) => unknown> = {}) {
  const calls: [string, unknown][] = []
  let emit: (envelope: PlifEnvelope) => void = () => {}
  const bridge: Bridge = {
    demo: false,
    invoke: ((name: string, args: unknown) => {
      calls.push([name, args])
      if (answers[name]) return Promise.resolve(answers[name](args as never))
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

describe('differences', () => {
  it('opens on the first change of the session and stays closed after the person closes it', async () => {
    const { store, event } = await setup()
    event({ type: 'text_delta', text: 'x' })
    expect(store.active?.panel.open).toBe(false)
    event(edited('a.ts'))
    expect(store.active?.panel).toMatchObject({ open: true, mode: 'diff' })
    store.choosePanel('diff')
    event(edited('b.ts'))
    event({ type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 })
    event(edited('c.ts'))
    expect(store.active?.panel.open).toBe(false)
    store.togglePanel()
    expect(store.active?.panel).toMatchObject({ open: true, mode: 'diff' })
  })

  it('keeps the rule for each conversation, and a saved one with changes comes back closed', async () => {
    const saved = { ...info, id: 's2', chat: 'old' }
    const { store, event } = await setup({ open_chat: () => ({ session: saved, history: [edited('a.ts')] }) })
    await store.openChat('/p', 'old')
    expect(store.active?.conversation.changes).toHaveProperty(['a.ts'])
    expect(store.active?.panel).toMatchObject({ open: false, offered: true })
    event(edited('b.ts'))
    expect(store.active?.panel.open).toBe(false)
    store.select('s1')
    expect(store.active?.panel.open).toBe(true)
  })

  it('opens at the file of the line that was clicked', async () => {
    const { store, event } = await setup()
    event(edited('a.ts'))
    event(edited('b.ts'))
    store.togglePanel()
    store.openDiff('b.ts')
    expect(store.active?.panel).toMatchObject({ open: true, mode: 'diff', file: 'b.ts' })
  })

  it('takes the file on the screen to the editor, even if nobody chose it', async () => {
    const { store, event } = await setup()
    event(edited('a.ts'))
    expect(store.active?.panel.file).toBeNull()
    store.openInEditor('a.ts')
    expect(store.active?.panel).toMatchObject({ open: true, mode: 'editor', file: 'a.ts' })
  })

  it('lists the branches of the agents and reads only the one that is chosen', async () => {
    const branch = { name: 'plif/fix/a1', label: 'Parser', worktree: true }
    let listed = [branch]
    const { store, calls } = await setup({
      list_branches: () => listed,
      branch_changes: () => [{ path: 'a.ts', old: null, new: 'x\n' }],
    })
    await store.refreshBranches()
    expect(store.active?.panel.branches).toEqual([branch])
    expect(calls.some(([name]) => name === 'branch_changes')).toBe(false)
    await store.selectBranch(branch.name)
    expect(calls).toContainEqual(['branch_changes', { session: 's1', branch: branch.name }])
    expect(store.active?.panel.branchDiff).toEqual({ status: 'ready', changes: [{ path: 'a.ts', old: null, new: 'x\n' }] })
    listed = []
    await store.refreshBranches()
    expect(store.active?.panel).toMatchObject({ branch: null, branches: [] })
  })

  it('says why a branch could not be read, and ignores an answer that came late', async () => {
    const branch = { name: 'plif/fix/a1', label: null, worktree: false }
    const { store } = await setup({
      list_branches: () => [branch],
      branch_changes: () => Promise.reject(new Error('no')),
    })
    await store.selectBranch(branch.name)
    expect(store.active?.panel.branchDiff).toEqual({ status: 'failed', message: 'no' })
    const late = store.selectBranch(branch.name)
    await store.selectBranch(null)
    await late
    expect(store.active?.panel).toMatchObject({ branch: null, branchDiff: { status: 'loading' } })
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
