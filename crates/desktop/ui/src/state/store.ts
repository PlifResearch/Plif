import type { Bridge } from '../bridge/bridge'
import type {
  AppState,
  ImageInput,
  Permission,
  PlifEnvelope,
  PlifEvent,
  Preferences,
  ProjectInfo,
  Reply,
  SessionInfo,
  SetupInput,
} from '../bridge/contract'
import { t } from '../strings'
import type { World } from './effort'
import { bareCommand, isCommandName, taskKind, type CommandName } from './commands'
import { emptyConversation, type Conversation, type Outgoing } from './conversation'
import { baseName } from './format'
import { replay } from './history'
import { mentionsIn, type Mention } from './mentions'
import {
  choose,
  closedPanel,
  offerDiff,
  showBranch,
  showFile,
  toggle,
  withBranches,
  type BranchDiff,
  type Panel,
  type PanelMode,
} from './panel'
import type { Plugins } from './plugins'
import { applyLook, cachedPreferences, cachePreferences, cleanPreferences } from './preferences'
import { withProject, type OpenChat } from './projects'
import { addNote, addUserMessage, reduce, resolveApproval, resolveInteraction, sendFailed } from './reducer'

export type Draft = { text: string; mentions: Mention[]; images: ImageInput[] }

export type Session = {
  info: SessionInfo
  title: string
  conversation: Conversation
  queue: Outgoing[]
  draft: Draft
  panel: Panel
  updated_ms: number
}

export type Overlay = 'settings' | 'help' | 'setup' | null

export type ComposerMenu = 'permissions' | 'model' | 'effort' | 'project' | null

export type View = 'chat' | 'plugins'

export type HomeChoice = { model: string | null; effort?: string | null }

export type Point = { x: number; y: number }

export type State = {
  app: AppState | null
  loadError: string | null
  sessions: Session[]
  activeId: string | null
  homeDraft: Draft
  homeProject: string
  homeChoice: HomeChoice
  projects: ProjectInfo[]
  preferences: Preferences
  view: View
  plugins: Plugins
  opening: boolean
  toast: { id: number; text: string } | null
  overlay: Overlay
  menu: ComposerMenu
  guide: string | null
  world: World
  workflowView: string | null
}

export const emptyDraft: Draft = { text: '', mentions: [], images: [] }

const titleLength = 48

export class Store {
  private state: State = {
    app: null,
    loadError: null,
    sessions: [],
    activeId: null,
    homeDraft: emptyDraft,
    homeProject: '',
    homeChoice: { model: null },
    projects: [],
    preferences: cachedPreferences(),
    view: 'chat',
    plugins: { status: 'loading' },
    opening: false,
    toast: null,
    overlay: null,
    menu: null,
    guide: null,
    world: 'calm',
    workflowView: null,
  }
  private origin: (Point & { at: number }) | null = null
  private listeners = new Set<() => void>()
  private early: PlifEnvelope[] = []
  private closed = new Set<string>()
  private reading: { again: boolean } | null = null
  private frame = false
  private toasts = 0

  constructor(
    readonly bridge: Bridge,
    private readonly schedule: (run: () => void) => void = (run) => requestAnimationFrame(run),
  ) {}

  getState = () => this.state

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  get active(): Session | null {
    return this.state.sessions.find((s) => s.info.id === this.state.activeId) ?? null
  }

  private notify() {
    for (const listener of this.listeners) listener()
  }

  private set(patch: Partial<State>) {
    this.state = { ...this.state, ...patch }
    this.notify()
  }

  private update(id: string, change: (session: Session) => Session) {
    this.set({ sessions: this.state.sessions.map((s) => (s.info.id === id ? change(s) : s)) })
  }

  private converse(id: string, change: (conversation: Conversation) => Conversation) {
    this.update(id, (s) => ({ ...s, conversation: change(s.conversation) }))
  }

  fail = (error: unknown) => {
    this.toast(error instanceof Error ? error.message : String(error))
  }

  toast(text: string) {
    this.toasts += 1
    this.set({ toast: { id: this.toasts, text } })
  }

  dismissToast = () => this.set({ toast: null })

  async start(): Promise<() => void> {
    this.set({ loadError: null })
    const stop = await this.bridge.listen(this.receive)
    try {
      const app = await this.bridge.invoke('app_state', {})
      const preferences = await this.bridge
        .invoke('get_preferences', {})
        .then((saved) => (saved ? cleanPreferences(saved) : this.state.preferences))
        .catch(() => this.state.preferences)
      applyLook(preferences)
      cachePreferences(preferences)
      const pending = cachedEffort()
      const known = pending !== undefined && (pending === null || app.efforts.includes(pending))
      this.set({ app, preferences, homeChoice: known ? { model: null, effort: pending } : { model: null } })
      await this.refreshProjects()
      const project = preferences.last_project
      const listed = this.state.projects.some((p) => p.path === project)
      this.set({ homeProject: this.state.homeProject || (listed && project) || (this.state.projects[0]?.path ?? '') })
    } catch (error) {
      this.set({ loadError: error instanceof Error ? error.message : String(error) })
    }
    return stop
  }

  async refreshProjects() {
    const listed = await this.bridge.invoke('list_projects', {}).catch(() => null)
    if (listed) {
      this.set({ projects: listed })
      return
    }
    const recent = this.state.app?.recent_projects ?? []
    this.set({ projects: recent.map((path) => ({ path, name: baseName(path), chats: [] })) })
  }

  setPreferences(patch: Partial<Preferences>) {
    const preferences = { ...this.state.preferences, ...patch }
    applyLook(preferences)
    cachePreferences(preferences)
    this.set({ preferences })
    void this.bridge.invoke('set_preferences', { preferences }).catch(() => {})
  }

  toggleSidebar = () => this.setPreferences({ sidebar_open: !this.state.preferences.sidebar_open })

  private arrange(change: (panel: Panel) => Panel) {
    const session = this.active
    if (!session || this.state.view !== 'chat') return
    this.update(session.info.id, (s) => ({ ...s, panel: change(s.panel) }))
  }

  togglePanel = () => this.arrange(toggle)

  choosePanel(mode: PanelMode) {
    this.arrange((panel) => choose(panel, mode))
  }

  openDiff(file: string) {
    this.arrange((panel) => showFile(panel, file))
  }

  openInEditor(file: string) {
    this.arrange((panel) => ({ ...panel, open: true, mode: 'editor', file }))
  }

  selectFile(file: string) {
    this.arrange((panel) => ({ ...panel, file }))
  }

  async selectBranch(branch: string | null) {
    this.arrange((panel) => showBranch(panel, branch))
    await this.refreshBranches()
  }

  async refreshBranches() {
    if (this.reading) {
      this.reading.again = true
      return
    }
    const reading = { again: true }
    this.reading = reading
    while (reading.again) {
      reading.again = false
      await this.readBranches()
    }
    this.reading = null
  }

  private async readBranches() {
    const session = this.active
    if (!session) return
    const id = session.info.id
    const branches = await this.bridge.invoke('list_branches', { session: id }).catch(() => null)
    if (branches) this.update(id, (s) => ({ ...s, panel: withBranches(s.panel, branches) }))
    const branch = this.state.sessions.find((s) => s.info.id === id)?.panel.branch
    if (!branch) return
    const branchDiff = await this.bridge.invoke('branch_changes', { session: id, branch }).then(
      (changes): BranchDiff => ({ status: 'ready', changes }),
      (error: unknown): BranchDiff => ({ status: 'failed', message: error instanceof Error ? error.message : String(error) }),
    )
    this.update(id, (s) => (s.panel.branch === branch ? { ...s, panel: { ...s.panel, branchDiff } } : s))
  }

  toggleProject(path: string) {
    const open = this.state.preferences.expanded_projects
    this.setPreferences({
      expanded_projects: open.includes(path) ? open.filter((p) => p !== path) : [...open, path],
    })
  }

  private expand(path: string) {
    const open = this.state.preferences.expanded_projects
    this.setPreferences({
      last_project: path,
      expanded_projects: open.includes(path) ? open : [...open, path],
    })
  }

  setWorld(world: World) {
    this.set({ world })
  }

  giveOrigin(point: Point) {
    this.origin = { ...point, at: Date.now() }
  }

  takeOrigin(): Point | null {
    const origin = this.origin
    this.origin = null
    return origin && Date.now() - origin.at < 3000 ? origin : null
  }

  async chooseEffort(effort: string | null) {
    if (this.active) await this.setEffort(effort)
    else {
      cacheEffort(effort)
      this.set({ homeChoice: { ...this.state.homeChoice, effort } })
    }
  }

  openWorkflow(id: string | null) {
    this.set({ workflowView: id, view: 'chat', menu: null })
  }

  async stopWorkflow(workflow: string, agent: string | null) {
    const session = this.active
    if (session) {
      await this.bridge.invoke('stop_workflow', { session: session.info.id, workflow, agent }).catch(this.fail)
    }
  }

  newChat(project?: string) {
    const target = project ?? this.active?.info.project ?? this.state.homeProject
    this.set({ activeId: null, view: 'chat', menu: null, workflowView: null, homeProject: target })
  }

  chooseProject(path: string) {
    this.set({ homeProject: path, menu: null, projects: withProject(this.state.projects, path) })
    this.expand(path)
    if (this.state.view === 'plugins') void this.loadPlugins()
  }

  async pickProject() {
    this.set({ menu: null })
    try {
      const path = await this.bridge.pickFolder()
      if (!path) return
      this.newChat(path)
      this.chooseProject(path)
    } catch {
      this.toast(t.home.browseUnavailable)
    }
  }

  async removeProject(path: string) {
    try {
      await this.bridge.invoke('remove_project', { project: path })
    } catch (error) {
      this.fail(error)
      return
    }
    for (const session of this.state.sessions.filter((s) => s.info.project === path)) {
      await this.closeSession(session.info.id)
    }
    const projects = this.state.projects.filter((p) => p.path !== path)
    const app = this.state.app && {
      ...this.state.app,
      recent_projects: this.state.app.recent_projects.filter((p) => p !== path),
    }
    const homeProject = this.state.homeProject === path ? (projects[0]?.path ?? '') : this.state.homeProject
    this.set({ projects, app, homeProject })
  }

  async openChat(project: string, chat: string) {
    const open = this.state.sessions.find((s) => s.info.chat === chat && s.info.project === project)
    if (open) {
      this.select(open.info.id)
      return
    }
    try {
      const { session, history } = await this.bridge.invoke('open_chat', { project, chat })
      const title = this.listedChat(project, chat)?.title ?? ''
      this.adopt(session, { title, conversation: replay(history) })
    } catch (error) {
      this.fail(error)
    }
  }

  private listedChat(project: string, chat: string) {
    return this.state.projects.find((p) => p.path === project)?.chats.find((c) => c.id === chat)
  }

  private relist(project: string, change: (chats: ProjectInfo['chats']) => ProjectInfo['chats']) {
    this.set({
      projects: this.state.projects.map((p) => (p.path === project ? { ...p, chats: change(p.chats) } : p)),
    })
  }

  async renameChat(project: string, chat: string, title: string) {
    const name = title.trim()
    if (!name) return
    try {
      await this.bridge.invoke('rename_chat', { project, chat, title: name })
    } catch (error) {
      this.fail(error)
      return
    }
    this.relist(project, (chats) => chats.map((c) => (c.id === chat ? { ...c, title: name } : c)))
    this.set({
      sessions: this.state.sessions.map((s) => (s.info.chat === chat ? { ...s, title: name } : s)),
    })
  }

  async deleteChat(project: string, chat: string) {
    const open = this.state.sessions.find((s) => s.info.chat === chat)
    if (open) await this.closeSession(open.info.id)
    try {
      await this.bridge.invoke('delete_chat', { project, chat })
    } catch (error) {
      this.fail(error)
      return
    }
    this.relist(project, (chats) => chats.filter((c) => c.id !== chat))
  }

  showPlugins() {
    this.set({ view: 'plugins', menu: null })
    void this.loadPlugins()
  }

  async loadPlugins() {
    const project = this.active?.info.project ?? (this.state.homeProject || null)
    this.set({ plugins: { status: 'loading' } })
    try {
      const list = await this.bridge.invoke('list_plugins', { project })
      this.set({ plugins: { status: 'ready', list } })
    } catch (error) {
      this.set({ plugins: { status: 'failed', message: error instanceof Error ? error.message : String(error) } })
    }
  }

  setHomeChoice(patch: Partial<HomeChoice>) {
    this.set({ homeChoice: { ...this.state.homeChoice, ...patch }, menu: null })
  }

  receive = (envelope: PlifEnvelope) => {
    if (this.closed.has(envelope.session)) return
    const session = this.state.sessions.find((s) => s.info.id === envelope.session)
    if (!session) {
      this.early.push(envelope)
      return
    }
    this.apply(envelope.session, envelope.event)
  }

  private apply(id: string, event: PlifEvent) {
    const sessions = this.state.sessions.map((s) => {
      if (s.info.id !== id) return s
      const info = event.type === 'mode_changed' ? { ...s.info, permission: event.permission } : s.info
      const changed = event.type === 'tool_finished' && event.changes.length > 0
      return { ...s, info, conversation: reduce(s.conversation, event), panel: changed ? offerDiff(s.panel) : s.panel }
    })
    this.state = { ...this.state, sessions }
    if (event.type === 'text_delta') {
      if (this.frame) return
      this.frame = true
      this.schedule(() => {
        this.frame = false
        this.notify()
      })
      return
    }
    this.notify()
    if (event.type !== 'turn_ended') return
    void this.refreshProjects()
    this.drain(id, event.outcome.type === 'completed')
  }

  private drain(id: string, completed: boolean) {
    const session = this.state.sessions.find((s) => s.info.id === id)
    if (!session || session.queue.length === 0) return
    if (!completed) {
      this.update(id, (s) => ({ ...s, queue: [], draft: restore(s.draft, s.queue) }))
      return
    }
    const [next, ...rest] = session.queue
    this.update(id, (s) => ({ ...s, queue: rest }))
    if (next) void this.dispatch(id, next)
  }

  async open(project: string, effort?: string | null): Promise<string | null> {
    if (!project) {
      this.toast(t.home.needProject)
      return null
    }
    this.set({ opening: true })
    try {
      const info = await this.bridge.invoke('open_session', { project })
      this.adopt(effort === undefined ? info : { ...info, effort })
      return info.id
    } catch (error) {
      this.fail(error)
      return null
    } finally {
      this.set({ opening: false })
    }
  }

  private adopt(opened: SessionInfo, from: Partial<Session> = {}, replacing?: string) {
    const info = { ...opened, chat: opened.chat ?? opened.id }
    const session: Session = {
      info,
      title: '',
      conversation: emptyConversation,
      queue: [],
      draft: emptyDraft,
      panel: { ...closedPanel, offered: Object.keys(from.conversation?.changes ?? {}).length > 0 },
      updated_ms: Date.now(),
      ...from,
    }
    const sessions = replacing
      ? this.state.sessions.map((s) => (s.info.id === replacing ? session : s))
      : [...this.state.sessions, session]
    const app = this.state.app && {
      ...this.state.app,
      recent_projects: [info.project, ...this.state.app.recent_projects.filter((p) => p !== info.project)],
    }
    this.set({
      sessions,
      app,
      activeId: info.id,
      view: 'chat',
      menu: null,
      workflowView: null,
      homeProject: info.project,
      projects: withProject(this.state.projects, info.project),
    })
    this.expand(info.project)
    const buffered = this.early.filter((e) => e.session === info.id)
    this.early = this.early.filter((e) => e.session !== info.id)
    for (const envelope of buffered) this.apply(info.id, envelope.event)
  }

  select(id: string | null) {
    this.set({ activeId: id, view: 'chat', menu: null, workflowView: null })
  }

  async closeSession(id: string) {
    const index = this.state.sessions.findIndex((s) => s.info.id === id)
    const sessions = this.state.sessions.filter((s) => s.info.id !== id)
    const activeId =
      this.state.activeId === id ? (sessions[Math.max(0, index - 1)]?.info.id ?? null) : this.state.activeId
    this.closed.add(id)
    this.set({ sessions, activeId })
    await this.bridge.invoke('close_session', { session: id }).catch(this.fail)
  }

  setDraft(id: string | null, draft: Draft) {
    if (id === null) this.set({ homeDraft: draft })
    else this.update(id, (s) => ({ ...s, draft }))
  }

  setOverlay(overlay: Overlay) {
    this.set({ overlay, menu: null, guide: null })
  }

  setMenu(menu: ComposerMenu) {
    this.set({ menu })
  }

  async submit() {
    const session = this.active
    const draft = session?.draft ?? this.state.homeDraft
    const text = draft.text.trim()
    if (!text && draft.images.length === 0) return
    const topic = /^\/help\s+(\S+)$/.exec(text)?.[1]
    if (topic) {
      this.setDraft(session?.info.id ?? null, emptyDraft)
      await this.showGuide(topic)
      return
    }
    const command = bareCommand(text)
    if (command) {
      if (!isCommandName(command)) {
        this.toast(t.composer.unknownCommand(command))
        return
      }
      this.setDraft(session?.info.id ?? null, emptyDraft)
      await this.run(command)
      return
    }
    if (text.startsWith('/goal') && !text.slice(5).trim()) {
      this.toast(t.composer.needGoal)
      return
    }
    const outgoing: Outgoing = {
      text,
      images: draft.images,
      kind: taskKind(text),
      ...mentionsIn(text, draft.mentions),
    }
    let id = session?.info.id ?? null
    if (id === null) {
      id = await this.open(this.state.homeProject, this.state.homeChoice.effort)
      if (id === null) return
      await this.applyHomeChoice(id)
      cacheEffort(undefined)
      this.set({ homeDraft: emptyDraft, homeChoice: { model: null } })
    }
    this.setDraft(id, emptyDraft)
    await this.enqueue(id, outgoing)
  }

  private async applyHomeChoice(id: string) {
    const { model, effort } = this.state.homeChoice
    const { permission } = this.state.preferences
    const info = this.state.sessions.find((s) => s.info.id === id)?.info
    if (!info) return
    if (info.permission !== permission) await this.setPermission(permission)
    if (model) await this.setModel(model)
    if (effort !== undefined) await this.setEffort(effort)
  }

  async showGuide(topic: string) {
    try {
      const guide = await this.bridge.invoke('help_topic', { topic })
      this.set({ overlay: 'help', menu: null, guide })
    } catch (error) {
      this.fail(error)
    }
  }

  private async enqueue(id: string, outgoing: Outgoing) {
    const session = this.state.sessions.find((s) => s.info.id === id)
    if (!session) return
    if (session.conversation.running) {
      this.update(id, (s) => ({ ...s, queue: [...s.queue, outgoing] }))
      return
    }
    await this.dispatch(id, outgoing)
  }

  private async dispatch(id: string, outgoing: Outgoing) {
    this.update(id, (s) => ({
      ...s,
      title: s.title || titleOf(outgoing.text),
      updated_ms: Date.now(),
      conversation: addUserMessage(s.conversation, outgoing),
    }))
    try {
      await this.bridge.invoke('send', { session: id, ...outgoing })
      this.update(id, (s) => ({ ...s, updated_ms: Date.now() }))
      await this.refreshProjects()
    } catch (error) {
      this.converse(id, (c) => sendFailed(c, error instanceof Error ? error.message : String(error)))
    }
  }

  removeQueued(id: string, index: number) {
    this.update(id, (s) => ({ ...s, queue: s.queue.filter((_, i) => i !== index) }))
  }

  async interrupt() {
    const session = this.active
    if (session?.conversation.running) {
      await this.bridge.invoke('interrupt', { session: session.info.id }).catch(this.fail)
    }
  }

  async stopMonitors() {
    const session = this.active
    if (session) await this.bridge.invoke('interrupt', { session: session.info.id }).catch(this.fail)
  }

  async answerApproval(id: number, allow: boolean) {
    const session = this.active
    if (!session) return
    const sessionId = session.info.id
    try {
      this.converse(sessionId, (c) => resolveApproval(c, id, allow))
      await this.bridge.invoke('answer_approval', { session: sessionId, id, allow })
    } catch (error) {
      this.fail(error)
    }
  }

  async answerInteraction(id: number, reply: Reply) {
    const session = this.active
    if (!session) return
    const sessionId = session.info.id
    try {
      await this.bridge.invoke('answer_interaction', { session: sessionId, id, reply })
      this.converse(sessionId, (c) => {
        const next = resolveInteraction(c, id)
        return reply.type === 'approve' && reply.clear
          ? addNote(next, 'info', { type: 'context_cleared' })
          : next
      })
    } catch (error) {
      this.fail(error)
    }
  }

  private idle(): Session | null {
    const session = this.active
    if (session?.conversation.running) {
      this.toast(t.composer.busy)
      return null
    }
    return session
  }

  async setPermission(permission: Permission) {
    const session = this.idle()
    if (!session) {
      if (!this.active && permission !== 'bypass') this.setPreferences({ permission })
      return
    }
    try {
      await this.bridge.invoke('set_permission', { session: session.info.id, permission })
      this.update(session.info.id, (s) => ({ ...s, info: { ...s.info, permission } }))
      if (permission !== 'bypass') this.setPreferences({ permission })
    } catch (error) {
      this.fail(error)
    }
  }

  cyclePermission() {
    const order: Permission[] = ['auto', 'plan', 'read_only']
    const current = this.active ? this.active.info.permission : this.state.preferences.permission
    void this.setPermission(order[(order.indexOf(current) + 1) % order.length] ?? 'auto')
  }

  async setEffort(effort: string | null) {
    const session = this.idle()
    if (!session) return
    try {
      await this.bridge.invoke('set_effort', { session: session.info.id, effort })
      this.update(session.info.id, (s) => ({ ...s, info: { ...s.info, effort } }))
      if (this.state.app) this.set({ app: { ...this.state.app, effort } })
    } catch (error) {
      this.fail(error)
    }
  }

  async toggleSandbox() {
    const session = this.active
    if (!session) return
    if (session.conversation.running || session.info.permission !== 'auto') {
      this.toast(t.composer.sandboxNeedsAuto)
      return
    }
    const enabled = !session.info.sandbox
    try {
      await this.bridge.invoke('set_sandbox', { session: session.info.id, enabled })
      this.update(session.info.id, (s) => ({ ...s, info: { ...s.info, sandbox: enabled } }))
    } catch (error) {
      this.fail(error)
    }
  }

  async setModel(model: string) {
    const session = this.idle()
    if (!session || model === session.info.model) return
    try {
      const info = await this.bridge.invoke('set_model', { session: session.info.id, model })
      this.update(session.info.id, (s) => ({
        ...s,
        info,
        conversation: addNote(s.conversation, 'info', { type: 'model_changed', model: info.model }),
      }))
      if (this.state.app) this.set({ app: { ...this.state.app, model: info.model } })
    } catch (error) {
      this.fail(error)
    }
  }

  async clear() {
    const session = this.idle()
    if (!session) return
    try {
      const info = await this.bridge.invoke('open_session', { project: session.info.project })
      this.closed.add(session.info.id)
      this.adopt(info, {}, session.info.id)
      await this.bridge.invoke('close_session', { session: session.info.id })
    } catch (error) {
      this.fail(error)
    }
  }

  async setup(input: SetupInput): Promise<void> {
    const app = await this.bridge.invoke('setup', input)
    this.set({ app, overlay: null })
    await this.refreshProjects()
    this.set({ homeProject: this.state.homeProject || (this.state.projects[0]?.path ?? '') })
    if (!app.key_saved) this.toast(t.setup.keyNotSaved)
  }

  async run(command: CommandName) {
    const needsSession = !['/help', '/provider', '/exit', '/goal'].includes(command)
    if (needsSession && !this.active) {
      this.toast(t.home.needProject)
      return
    }
    const id = this.state.activeId
    switch (command) {
      case '/help':
        return this.setOverlay('help')
      case '/provider':
        return this.setOverlay('setup')
      case '/exit':
        return this.bridge.window.close()
      case '/clear':
        return this.clear()
      case '/model':
        return this.setMenu('model')
      case '/permissions':
        return this.setMenu('permissions')
      case '/effort':
        return this.setMenu('effort')
      case '/plan':
        return this.setPermission('plan')
      case '/sandbox':
        return this.toggleSandbox()
      case '/goal':
        return this.setDraft(id, { ...emptyDraft, text: '/goal ' })
      case '/compact':
      case '/ultrareview':
        if (id) {
          await this.enqueue(id, { text: command, paths: [], skills: [], images: [], kind: taskKind(command) })
        }
    }
  }
}

function titleOf(text: string): string {
  const line = text.split('\n')[0] ?? ''
  return line.length > titleLength ? `${line.slice(0, titleLength).trimEnd()}…` : line
}

function restore(draft: Draft, queue: Outgoing[]): Draft {
  return {
    text: [...queue.map((q) => q.text), draft.text].filter(Boolean).join('\n'),
    images: [...queue.flatMap((q) => q.images), ...draft.images],
    mentions: [
      ...draft.mentions,
      ...queue.flatMap((q) => [
        ...q.paths.map((value) => ({ kind: 'path' as const, value })),
        ...q.skills.map((value) => ({ kind: 'skill' as const, value })),
      ]),
    ],
  }
}

export const sessionName = (session: Session) => session.title || t.sidebar.untitled

export const projectName = (project: string) => baseName(project)

const effortKey = 'plif-desktop-effort'

function cacheEffort(effort: string | null | undefined) {
  if (effort === undefined) globalThis.localStorage?.removeItem(effortKey)
  else globalThis.localStorage?.setItem(effortKey, JSON.stringify(effort))
}

function cachedEffort(): string | null | undefined {
  const saved = globalThis.localStorage?.getItem(effortKey)
  if (!saved) return undefined
  try {
    const effort: unknown = JSON.parse(saved)
    return effort === null || typeof effort === 'string' ? effort : undefined
  } catch {
    return undefined
  }
}

export function effortOf(state: State): string | null {
  const session = state.sessions.find((s) => s.info.id === state.activeId)
  if (session) return session.info.effort
  return state.homeChoice.effort === undefined ? (state.app?.effort ?? null) : state.homeChoice.effort
}

export const openChats = (sessions: Session[]): OpenChat[] =>
  sessions.map((s) => ({
    session: s.info.id,
    chat: s.info.chat,
    project: s.info.project,
    title: s.title,
    updated_ms: s.updated_ms,
  }))

export type SessionMark = 'idle' | 'running' | 'needs' | 'failed'

export function sessionMark({ conversation }: Session): SessionMark {
  if (conversation.approvals.length > 0 || conversation.interactions.length > 0) return 'needs'
  if (conversation.running) return 'running'
  return conversation.failed ? 'failed' : 'idle'
}
