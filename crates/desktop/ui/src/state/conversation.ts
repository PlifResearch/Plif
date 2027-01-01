import type {
  Content,
  FileChange,
  ImageInput,
  InteractionRequest,
  PlifEvent,
  TaskKind,
  Usage,
  WorkflowState,
} from '../bridge/contract'

export type ToolStatus = 'pending' | 'waiting' | 'running' | 'done' | 'error' | 'denied' | 'interrupted'

export type Tool = {
  callId: string
  name: string
  args: string
  status: ToolStatus
  summary: string
  content: Content[]
  changes: FileChange[]
}

export type NoteTone = 'info' | 'warning' | 'error'

export type Item =
  | { kind: 'user'; id: number; text: string; images: ImageInput[]; paths: string[]; skills: string[] }
  | { kind: 'assistant'; id: number; text: string; streaming: boolean }
  | { kind: 'tools'; id: number; tools: Tool[] }
  | { kind: 'note'; id: number; tone: NoteTone; note: Note }
  | { kind: 'workflow'; id: number; workflowId: string }

export type Note =
  | { type: 'text'; text: string }
  | { type: 'interrupted' }
  | { type: 'failed'; message: string }
  | { type: 'compacted'; tokens: number }
  | { type: 'context_cleared' }
  | { type: 'model_changed'; model: string }

export type Approval = { id: number; callId: string | null; name: string; args: string; agent: string | null; reason: string | null }

export type Interaction = { id: number; request: InteractionRequest }

export type Retry = { attempt: number; maxAttempts: number; delayMs: number; reason: string }

export type Outgoing = {
  text: string
  paths: string[]
  skills: string[]
  images: ImageInput[]
  kind: TaskKind
}

export type Conversation = {
  items: Item[]
  nextId: number
  running: boolean
  retry: Retry | null
  approvals: Approval[]
  interactions: Interaction[]
  denied: string[]
  total: Usage
  contextTokens: number
  monitors: number
  failed: boolean
  changes: Record<string, FileChange>
  workflows: Record<string, WorkflowState>
}

export const emptyUsage: Usage = {
  input_tokens: 0,
  cached_input_tokens: 0,
  output_tokens: 0,
  reasoning_tokens: 0,
}

export const emptyConversation: Conversation = {
  items: [],
  nextId: 1,
  running: false,
  retry: null,
  approvals: [],
  interactions: [],
  denied: [],
  total: emptyUsage,
  contextTokens: 0,
  monitors: 0,
  failed: false,
  changes: {},
  workflows: {},
}
