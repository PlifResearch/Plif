import { cleanPreferences } from '../../state/preferences'
import type { Bridge } from '../bridge'
import type { AppState, Commands, PlifEnvelope, PlifEvent, Reply, SessionInfo } from '../contract'
import { demoBranches, demoHistory, demoPlugins, demoProjects } from './library'
import { scriptFor, type Step } from './script'
import { demoWorkflow } from './workflow'

type Running = {
  stopped: boolean
  approval?: (allow: boolean) => void
  reply?: (reply: Reply) => void
  stop?: () => void
}

export function createDemoBridge(): Bridge {
  const query = new URLSearchParams(location.search)
  const listeners = new Set<(envelope: PlifEnvelope) => void>()
  const running = new Map<string, Running>()
  const sessions = new Map<string, SessionInfo>()
  let count = 0
  let turns = 0
  const flows = new Map<string, { flow: ReturnType<typeof demoWorkflow>; now: () => number }>()
  const chosen = 'plif-demo-effort'
  let projects = query.has('fresh') ? [] : demoProjects(Date.now())
  const stored = 'plif-desktop-preferences'

  const app: AppState = {
    version: '0.1.0',
    platform: query.get('os') === 'macos' ? 'macos' : 'linux',
    needs_setup: query.has('setup'),
    provider: 'deepseek',
    model: 'deepseek-flash',
    models: ['deepseek-flash', 'deepseek-v4-pro'],
    effort: query.get('effort') ?? localStorage.getItem(chosen),
    efforts: ['none', 'low', 'high', 'max', 'plif'],
    sandbox: false,
    providers: [
      { id: 'deepseek', label: 'DeepSeek', needs_base_url: false, models: ['deepseek-flash', 'deepseek-v4-pro'] },
      { id: 'openai-compatible', label: 'Compatível com OpenAI', needs_base_url: true, models: [] },
    ],
    recent_projects: query.has('fresh') ? [] : ['/home/pessoa/projetos/cliente-http', '/home/pessoa/projetos/site-da-feira'],
    key_saved: true,
    key_location: 'the system keyring (Secret Service)',
  }

  const emit = (session: string, event: PlifEvent) => {
    for (const listener of listeners) listener({ session, event })
  }

  const open = (project: string, model = app.model, chat?: string): SessionInfo => {
    count += 1
    if (!projects.some((p) => p.path === project)) {
      projects = [{ path: project, name: project.split('/').at(-1) ?? project, chats: [] }, ...projects]
    }
    const info: SessionInfo = {
      id: `demo-${count}`,
      chat: chat ?? `chat-${count}`,
      project,
      branch: 'main',
      model,
      effort: app.effort,
      permission: 'auto',
      sandbox: false,
      skills: [{ id: 'revisao', name: 'Revisão', description: 'Convenções do projeto' }],
    }
    sessions.set(info.id, info)
    return info
  }

  const play = async (session: string, steps: Step[]) => {
    const state: Running = { stopped: false }
    running.set(session, state)
    for (const step of steps) {
      if (state.stopped) return
      if ('wait' in step) {
        await new Promise((resolve) => setTimeout(resolve, step.wait))
      } else if ('approve' in step) {
        const allowed = new Promise<boolean>((resolve) => (state.approval = resolve))
        emit(session, { type: 'approval_requested', ...step.approve })
        if (!(await allowed)) {
          emit(session, {
            type: 'tool_finished',
            call_id: step.approve.call_id,
            name: step.approve.name,
            is_error: true,
            summary: 'A pessoa recusou o comando.',
            content: [],
            changes: [],
          })
          emit(session, { type: 'text_delta', text: 'Tudo bem, não rodei os testes.' })
          emit(session, { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 })
          return
        }
      } else if ('ask' in step) {
        const reply = new Promise<Reply>((resolve) => (state.reply = resolve))
        emit(session, step.ask)
        await reply
      } else if ('flow' in step) {
        const id = `flow-${session}-${(turns += 1)}`
        const started = Date.now()
        const now = () => Date.now() - started
        const flow = demoWorkflow(id, step.flow)
        flows.set(id, { flow, now })
        while (!state.stopped) {
          const snapshot = flow.snapshot(now())
          emit(session, { type: 'workflow', workflow: snapshot })
          if (snapshot.status !== 'running') break
          await new Promise((resolve) => setTimeout(resolve, 300))
        }
      } else if ('hold' in step) {
        await new Promise<void>((resolve) => (state.stop = resolve))
      } else {
        emit(session, step)
      }
    }
  }

  const handlers: { [K in keyof Commands]: (args: Commands[K]['args']) => Commands[K]['result'] } = {
    app_state: () => app,
    help_topic: ({ topic }) => `# ${topic}\n\nGuia de demonstração.`,
    setup: ({ provider, model }) => Object.assign(app, { provider, model, needs_setup: false }),
    open_session: ({ project }) => open(project),
    close_session: ({ session }) => void sessions.delete(session),
    send: ({ session, text }) => {
      turns += 1
      const info = sessions.get(session)
      projects = projects.map((p) => {
        if (p.path !== info?.project) return p
        const title = p.chats.find((c) => c.id === info.chat)?.title ?? (text.split('\n')[0] ?? '').slice(0, 48)
        const rest = p.chats.filter((c) => c.id !== info.chat)
        return { ...p, chats: [{ id: info.chat, title, updated_ms: Date.now() }, ...rest] }
      })
      void play(session, scriptFor(text, turns, info?.effort === 'plif'))
    },
    interrupt: ({ session }) => {
      const state = running.get(session)
      if (!state) return
      state.stopped = true
      state.stop?.()
      emit(session, { type: 'turn_ended', outcome: { type: 'interrupted' }, armed_monitors: 0 })
    },
    set_permission: () => undefined,
    set_effort: ({ session, effort }) => {
      const info = sessions.get(session)
      if (info) info.effort = effort
      app.effort = effort
      if (effort === null) localStorage.removeItem(chosen)
      else localStorage.setItem(chosen, effort)
    },
    set_sandbox: () => undefined,
    set_model: ({ session, model }) => {
      const info = { ...(sessions.get(session) ?? open('', model)), model }
      sessions.set(info.id, info)
      return info
    },
    answer_approval: ({ session, allow }) => running.get(session)?.approval?.(allow),
    answer_interaction: ({ session, reply }) => running.get(session)?.reply?.(reply),
    list_projects: () => projects,
    remove_project: ({ project }) => void (projects = projects.filter((p) => p.path !== project)),
    open_chat: ({ project, chat }) => {
      const title = projects.find((p) => p.path === project)?.chats.find((c) => c.id === chat)?.title ?? ''
      return { session: open(project, app.model, chat), history: demoHistory(title) }
    },
    rename_chat: ({ project, chat, title }) =>
      void (projects = projects.map((p) =>
        p.path === project ? { ...p, chats: p.chats.map((c) => (c.id === chat ? { ...c, title } : c)) } : p,
      )),
    delete_chat: ({ project, chat }) =>
      void (projects = projects.map((p) =>
        p.path === project ? { ...p, chats: p.chats.filter((c) => c.id !== chat) } : p,
      )),
    get_preferences: () => cleanPreferences(JSON.parse(localStorage.getItem(stored) ?? '{}') as object),
    set_preferences: ({ preferences }) => localStorage.setItem(stored, JSON.stringify(preferences)),
    list_plugins: () => (query.has('fresh') ? { skills: [], servers: [] } : demoPlugins),
    stop_workflow: ({ session, workflow, agent }) => {
      const found = flows.get(workflow)
      if (!found) return
      found.flow.stop(agent, found.now())
      emit(session, { type: 'workflow', workflow: found.flow.snapshot(found.now()) })
    },
    set_defaults: () => undefined,
    chat_storage: () => ({
      location: '~/.plif/desktop-chats',
      count: projects.reduce((total, p) => total + p.chats.length, 0),
    }),
    delete_all_chats: () => void (projects = projects.map((p) => ({ ...p, chats: [] }))),
    list_branches: () => (query.has('branches') ? demoBranches.map(({ changes: _, ...branch }) => branch) : []),
    branch_changes: ({ branch }) => demoBranches.find(({ name }) => name === branch)?.changes ?? [],
    search_files: ({ query: needle }) =>
      ['src/client.rs', 'src/lib.rs', 'src/config.rs', 'tests/retry.rs', 'README.md', 'Cargo.toml'].filter((path) =>
        path.toLowerCase().includes(needle.toLowerCase()),
      ),
  }

  return {
    demo: true,
    invoke: (name, args) => Promise.resolve((handlers[name] as (a: typeof args) => Commands[typeof name]['result'])(args)),
    listen: (handler) => {
      const listener = (envelope: PlifEnvelope) => handler(envelope)
      listeners.add(listener)
      return Promise.resolve(() => void listeners.delete(listener))
    },
    pickFolder: () => Promise.resolve('/home/pessoa/projetos/cliente-http'),
    openExternal: () => Promise.resolve(),
    window: { minimize: () => {}, toggleMaximize: () => {}, close: () => {}, startDragging: () => {} },
  }
}
