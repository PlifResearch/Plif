import type { BranchInfo, FileChange, PluginList, ProjectInfo, SavedMessage } from '../contract'

const minute = 60_000
const hour = 60 * minute
const day = 24 * hour

export function demoProjects(now: number): ProjectInfo[] {
  return [
    {
      path: '/home/pessoa/projetos/cliente-http',
      name: 'cliente-http',
      chats: [
        { id: 'c-erros', title: 'Revisar o tratamento de erros', updated_ms: now - 26 * minute },
        { id: 'c-readme', title: 'Atualizar o README com exemplos', updated_ms: now - 5 * hour },
        { id: 'c-timeout', title: 'Tempo limite por requisição', updated_ms: now - 2 * day },
      ],
    },
    {
      path: '/home/pessoa/projetos/site-da-feira',
      name: 'site-da-feira',
      chats: [
        { id: 'c-mapa', title: 'Mapa das barracas no celular', updated_ms: now - day },
        { id: 'c-horario', title: 'Horários de domingo errados', updated_ms: now - 9 * day },
      ],
    },
    { path: '/home/pessoa/projetos/notas', name: 'notas', chats: [] },
  ]
}

export function demoHistory(title: string): SavedMessage[] {
  return [
    { type: 'user_message', text: title, paths: [], skills: [], images: [] },
    { type: 'turn_started' },
    { type: 'text_delta', text: 'Vou procurar onde os erros são tratados hoje.\n' },
    { type: 'tool_started', call_id: 'h1', name: 'grep', arguments: '{"pattern":"unwrap","path":"src"}' },
    {
      type: 'tool_finished',
      call_id: 'h1',
      name: 'grep',
      is_error: false,
      summary: 'src/client.rs:58',
      content: [{ type: 'text', text: 'src/client.rs:58: let body = response.text().unwrap();' }],
      changes: [],
    },
    { type: 'tool_started', call_id: 'h2', name: 'read', arguments: '{"path":"src/client.rs"}' },
    {
      type: 'tool_finished',
      call_id: 'h2',
      name: 'read',
      is_error: false,
      summary: 'src/client.rs',
      content: [{ type: 'text', text: '58\tlet body = response.text().unwrap();' }],
      changes: [],
    },
    {
      type: 'text_delta',
      text: 'Há um `unwrap` na leitura do corpo da resposta, em `src/client.rs`. Se a conexão cair no meio, o programa encerra.\n\nSugiro devolver o erro para quem chamou e deixar a decisão de tentar de novo com a política que já existe:\n\n```rust\nlet body = response.text().map_err(Error::Body)?;\n```\n\nQuer que eu faça a mudança?',
    },
    { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 },
  ]
}

const fixedDelay = `pub fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(1)
}
`

const growingDelay = `pub fn retry_delay(attempt: u32, limit: Duration) -> Duration {
    let seconds = 1u64 << attempt.min(5);
    Duration::from_secs(seconds).min(limit)
}
`

export const demoBranches: (BranchInfo & { changes: FileChange[] })[] = [
  {
    name: 'plif/espera-crescente/a3-calculo',
    label: 'cálculo',
    worktree: true,
    changes: [
      { path: 'src/client.rs', old: fixedDelay, new: growingDelay },
      { path: 'src/config.rs', old: 'pub retries: u32,\n', new: 'pub retries: u32,\npub retry_max_seconds: u64,\n' },
      { path: 'src/legado/espera_fixa.rs', old: 'pub const ESPERA: u64 = 1;\n', new: '' },
      { path: 'docs/fluxo.png', old: null, new: '' },
    ],
  },
  { name: 'plif/espera-crescente/a4-testes', label: null, worktree: false, changes: [] },
]

export const demoPlugins: PluginList = {
  skills: [
    { id: 'revisao', name: 'Revisão', description: 'Convenções de revisão deste projeto' },
    { id: 'notas-de-versao', name: 'Notas de versão', description: 'Escreve o resumo de uma entrega a partir dos commits' },
  ],
  servers: [
    { name: 'documentacao', enabled: true, detail: '4 ferramentas' },
    { name: 'banco-local', enabled: false, detail: 'Desativado na configuração' },
  ],
}
