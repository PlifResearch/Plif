export type Permission = 'read_only' | 'plan' | 'auto' | 'bypass'
export type TaskKind = 'chat' | 'goal' | 'ultra_review' | 'compact'

export type Usage = {
  input_tokens: number
  cached_input_tokens: number
  output_tokens: number
  reasoning_tokens: number
}

export type ProviderChoice = {
  id: string
  label: string
  needs_base_url: boolean
  models: string[]
}

export type AppState = {
  version: string
  platform: 'linux' | 'macos' | 'windows'
  needs_setup: boolean
  provider: string
  model: string
  models: string[]
  effort: string | null
  efforts: string[]
  sandbox: boolean
  providers: ProviderChoice[]
  recent_projects: string[]
  key_saved: boolean
  key_location: string
}

export type SkillInfo = { id: string; name: string; description: string }

export type SessionInfo = {
  id: string
  chat: string
  project: string
  branch: string | null
  model: string
  effort: string | null
  permission: Permission
  sandbox: boolean
  skills: SkillInfo[]
}

export type FileChange = { path: string; old: string | null; new: string }

export type BranchInfo = { name: string; label: string | null; worktree: boolean }

export type Content =
  | { type: 'text'; text: string }
  | { type: 'image'; media_type: string; data: string }

export type ImageInput = { media_type: string; data: string }

export type Reply =
  | { type: 'cancel' }
  | { type: 'answers'; answers: string[][] }
  | { type: 'approve'; markdown: string; clear: boolean }
  | { type: 'revise'; text: string }

export type QuestionSpec = {
  question: string
  options: { label: string; description: string }[]
  multi_select: boolean
}

export type InteractionRequest =
  | { type: 'questions'; questions: QuestionSpec[] }
  | { type: 'plan'; path: string; markdown: string }

export type TurnOutcome =
  | { type: 'completed' }
  | { type: 'interrupted' }
  | { type: 'failed'; message: string }

export type ChatInfo = { id: string; title: string; updated_ms: number }

export type ProjectInfo = { path: string; name: string; chats: ChatInfo[] }

export type Preferences = {
  palette: string
  text_size: string
  sidebar_open: boolean | null
  expanded_projects: string[]
  permission: Exclude<Permission, 'bypass'>
  last_project: string | null
}

export type ChatStorage = { location: string; count: number }

export type PluginList = {
  skills: SkillInfo[]
  servers: { name: string; enabled: boolean; detail: string | null }[]
}

export type AgentStatus = 'queued' | 'running' | 'waiting' | 'completed' | 'failed' | 'stopped'

export type WorkflowAgent = {
  id: string
  label: string
  phase: number
  task: string
  status: AgentStatus
  branch: string | null
  activity: string | null
  tool_calls: number
  input_tokens: number
  output_tokens: number
  changed_files: number
  elapsed_ms: number
  summary: string | null
}

export type WorkflowState = {
  id: string
  name: string
  goal: string
  status: 'running' | 'completed' | 'failed' | 'stopped'
  phases: { title: string; status: 'pending' | 'running' | 'completed' | 'failed' }[]
  agents: WorkflowAgent[]
  note: string | null
  elapsed_ms: number
}

export type PlifEvent =
  | { type: 'workflow'; workflow: WorkflowState }
  | { type: 'turn_started' }
  | { type: 'interaction'; id: number; request: InteractionRequest }
  | { type: 'mode_changed'; permission: Permission }
  | { type: 'side_usage'; usage: Usage }
  | {
      type: 'approval_requested'
      id: number
      call_id: string | null
      name: string
      arguments: string
      agent?: string | null
      reason?: string | null
    }
  | { type: 'text_delta'; text: string }
  | { type: 'notice'; text: string }
  | { type: 'retrying'; attempt: number; max_attempts: number; delay_ms: number; reason: string }
  | { type: 'tool_started'; call_id: string; name: string; arguments: string }
  | { type: 'tool_running'; call_id: string }
  | {
      type: 'tool_finished'
      call_id: string
      name: string
      is_error: boolean
      summary: string
      content: Content[]
      changes: FileChange[]
    }
  | { type: 'usage'; usage: Usage }
  | { type: 'compacted'; usage: Usage; estimated_tokens: number }
  | { type: 'warning'; text: string }
  | { type: 'turn_ended'; outcome: TurnOutcome; armed_monitors: number }

export type SavedMessage =
  | PlifEvent
  | { type: 'user_message'; text: string; paths: string[]; skills: string[]; images: ImageInput[] }

export type PlifEnvelope = { session: string; event: PlifEvent }

export const EVENT_NAME = 'plif-event'

export type SetupInput = {
  provider: string
  model: string
  baseUrl: string | null
  apiKey: string
}

export type SendInput = {
  session: string
  text: string
  paths: string[]
  skills: string[]
  images: ImageInput[]
  kind: TaskKind
}

export type Commands = {
  app_state: { args: Record<string, never>; result: AppState }
  setup: { args: SetupInput; result: AppState }
  open_session: { args: { project: string }; result: SessionInfo }
  close_session: { args: { session: string }; result: void }
  send: { args: SendInput; result: void }
  interrupt: { args: { session: string }; result: void }
  set_permission: { args: { session: string; permission: Permission }; result: void }
  set_effort: { args: { session: string; effort: string | null }; result: void }
  set_sandbox: { args: { session: string; enabled: boolean }; result: void }
  set_model: { args: { session: string; model: string }; result: SessionInfo }
  answer_approval: { args: { session: string; id: number; allow: boolean }; result: void }
  answer_interaction: { args: { session: string; id: number; reply: Reply }; result: void }
  search_files: { args: { session: string; query: string }; result: string[] }
  list_branches: { args: { session: string }; result: BranchInfo[] }
  branch_changes: { args: { session: string; branch: string }; result: FileChange[] }
  help_topic: { args: { topic: string }; result: string }
  list_projects: { args: Record<string, never>; result: ProjectInfo[] }
  remove_project: { args: { project: string }; result: void }
  open_chat: {
    args: { project: string; chat: string }
    result: { session: SessionInfo; history: SavedMessage[] }
  }
  rename_chat: { args: { project: string; chat: string; title: string }; result: void }
  delete_chat: { args: { project: string; chat: string }; result: void }
  get_preferences: { args: Record<string, never>; result: Preferences }
  set_preferences: { args: { preferences: Preferences }; result: void }
  set_defaults: { args: { model: string | null; effort: string | null }; result: void }
  chat_storage: { args: Record<string, never>; result: ChatStorage }
  delete_all_chats: { args: Record<string, never>; result: void }
  list_plugins: { args: { project: string | null }; result: PluginList }
  stop_workflow: { args: { session: string; workflow: string; agent: string | null }; result: void }
}
