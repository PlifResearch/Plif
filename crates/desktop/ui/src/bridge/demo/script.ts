import type { PlifEvent, Reply, Usage } from '../contract'

export type Gate = { approval: Promise<boolean>; reply: Promise<Reply> }

export type Step =
  | PlifEvent
  | { wait: number }
  | { approve: { id: number; call_id: string; name: string; arguments: string } }
  | { ask: Extract<PlifEvent, { type: 'interaction' }> }
  | { hold: true }
  | { flow: number }

const usage = (input: number, output: number): Usage => ({
  input_tokens: input,
  cached_input_tokens: Math.round(input * 0.7),
  output_tokens: output,
  reasoning_tokens: Math.round(output * 0.3),
})

const before = `pub fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(1)
}
`

const after = `pub fn retry_delay(attempt: u32) -> Duration {
    let seconds = 1u64 << attempt.min(5);
    Duration::from_secs(seconds)
}
`

const picture =
  'iVBORw0KGgoAAAANSUhEUgAAAGAAAAAwCAIAAABhdOiYAAAAdElEQVR4nO3QQQ3AIADAwIF/MwmZi70IkuZOQbN2n/1/oAMdmAN0YA7QgTlAB+YAHZgDdGAO0IE5QAfmAB2YA3RgDtCBOUAH5gAdmAN0YA7QgTlAB+YAHZgDdGAO0IE5QAfmAB2YA3RgDtCBOUAH5gAdmHO2FALY7jHqzwAAAABJRU5ErkJggg=='

const call = (id: string, name: string, args: object): PlifEvent => ({
  type: 'tool_started',
  call_id: id,
  name,
  arguments: JSON.stringify(args),
})

const done = (id: string, name: string, text: string, extra: Partial<Extract<PlifEvent, { type: 'tool_finished' }>> = {}): PlifEvent => ({
  type: 'tool_finished',
  call_id: id,
  name,
  is_error: false,
  summary: text.split('\n')[0] ?? '',
  content: [{ type: 'text', text }],
  changes: [],
  ...extra,
})

function stream(text: string): Step[] {
  return (text.match(/[\s\S]{1,24}/g) ?? []).flatMap((piece) => [{ wait: 12 }, { type: 'text_delta', text: piece } as PlifEvent])
}

const answer = `O atraso entre tentativas agora **dobra** a cada falha e para em 32 segundos.

\`\`\`rust
let seconds = 1u64 << attempt.min(5);
Duration::from_secs(seconds)
\`\`\`

| Tentativa | Espera |
| --- | --- |
| 1 | 2 s |
| 3 | 8 s |
| 5 ou mais | 32 s |

O que mudou:

- \`src/client.rs\` calcula o atraso pelo número da tentativa.
- O teste \`delay_grows\` cobre o limite.
`

function main(turn: number): Step[] {
  const id = (name: string) => `${name}-${turn}`
  return [
    { type: 'turn_started' },
    { wait: 200 },
    ...stream('Vou olhar como o cliente espera entre as tentativas.\n'),
    call(id('grep'), 'grep', { pattern: 'retry_delay', path: 'src' }),
    call(id('read'), 'read', { path: 'src/client.rs' }),
    call(id('shot'), 'read', { path: 'docs/fluxo.png' }),
    { type: 'tool_running', call_id: id('grep') },
    { type: 'tool_running', call_id: id('read') },
    { type: 'tool_running', call_id: id('shot') },
    { wait: 300 },
    done(id('grep'), 'grep', 'src/client.rs:41: pub fn retry_delay(attempt: u32) -> Duration {'),
    done(id('read'), 'read', `41\t${before.trimEnd()}`),
    done(id('shot'), 'read', 'docs/fluxo.png, 96 x 48', {
      content: [{ type: 'image', media_type: 'image/png', data: picture }],
    }),
    { type: 'usage', usage: usage(8400, 220) },
    ...stream('O atraso é fixo em um segundo. Vou fazer crescer a cada tentativa.\n'),
    call(id('edit'), 'update', { path: 'src/client.rs', old_string: 'from_secs(1)', new_string: 'from_secs(seconds)' }),
    { type: 'tool_running', call_id: id('edit') },
    { wait: 200 },
    done(id('edit'), 'update', 'Editado src/client.rs', {
      changes: [{ path: 'src/client.rs', old: before, new: after }],
    }),
    call(id('test'), 'write', { path: 'tests/retry.rs' }),
    done(id('test'), 'write', 'Criado tests/retry.rs', {
      changes: [{ path: 'tests/retry.rs', old: null, new: '#[test]\nfn delay_grows() {\n    assert_eq!(retry_delay(3).as_secs(), 8);\n}\n' }],
    }),
    call(id('bash'), 'bash', { command: 'cargo test -p client retry' }),
    { approve: { id: turn, call_id: id('bash'), name: 'bash', arguments: JSON.stringify({ command: 'cargo test -p client retry' }) } },
    { type: 'tool_running', call_id: id('bash') },
    { wait: 500 },
    done(id('bash'), 'bash', 'running 1 test\ntest delay_grows ... ok\n\ntest result: ok. 1 passed; 0 failed'),
    { type: 'retrying', attempt: 1, max_attempts: 5, delay_ms: 1500, reason: 'O provedor respondeu 529 (sobrecarregado).' },
    { wait: 1500 },
    ...stream(answer),
    { type: 'usage', usage: usage(11200, 640) },
    { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: turn === 1 ? 1 : 0 },
  ]
}

const questions: Step[] = [
  { type: 'turn_started' },
  ...stream('Antes de mudar, preciso de duas decisões.\n'),
  {
    ask: {
      type: 'interaction',
      id: 900,
      request: {
        type: 'questions',
        questions: [
          {
            question: 'Onde o limite de espera deve ficar?',
            multi_select: false,
            options: [
              { label: 'No config.toml', description: 'Ajustável sem recompilar' },
              { label: 'Constante no código', description: 'Mais simples' },
            ],
          },
          {
            question: 'O que o teste deve cobrir?',
            multi_select: true,
            options: [
              { label: 'Crescimento', description: 'A espera dobra' },
              { label: 'Limite', description: 'Para em 32 segundos' },
            ],
          },
        ],
      },
    },
  },
  ...stream('Certo, sigo com essas escolhas.'),
  { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 },
]

const plan: Step[] = [
  { type: 'turn_started' },
  {
    ask: {
      type: 'interaction',
      id: 901,
      request: {
        type: 'plan',
        path: '.plif/plans/espera-crescente.md',
        markdown: '# Espera crescente\n\n1. Calcular o atraso em `src/client.rs`.\n2. Limitar a 32 segundos.\n3. Cobrir com um teste em `tests/retry.rs`.\n\n## Fora do plano\n\nMudar o número máximo de tentativas.\n',
      },
    },
  },
  ...stream('Plano respondido.'),
  { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 },
]

const failure: Step[] = [
  { type: 'turn_started' },
  call('fail-1', 'bash', { command: 'cargo build' }),
  { type: 'tool_running', call_id: 'fail-1' },
  done('fail-1', 'bash', 'error[E0425]: cannot find value `seconds` in this scope', { is_error: true }),
  call('fail-2', 'webfetch', { url: 'https://docs.rs/tokio' }),
  done('fail-2', 'webfetch', 'Domínio fora da lista permitida', { is_error: true }),
  { type: 'warning', text: 'As instruções pessoais passaram de 200 linhas.' },
  { type: 'retrying', attempt: 4, max_attempts: 5, delay_ms: 900, reason: 'Tempo de conexão esgotado.' },
  { wait: 900 },
  { type: 'turn_ended', outcome: { type: 'failed', message: 'O provedor não respondeu depois de 5 tentativas.' }, armed_monitors: 0 },
]

const slow: Step[] = [
  { type: 'turn_started' },
  ...stream('Rodando a suíte completa.\n'),
  call('slow-1', 'bash', { command: 'cargo test --workspace' }),
  { type: 'tool_running', call_id: 'slow-1' },
  call('slow-2', 'task_monitor', { task_id: 't1' }),
  { hold: true },
]

function orchestrated(size: number): Step[] {
  return [
    { type: 'turn_started' },
    ...stream('Vou dividir o trabalho entre agentes e acompanhar cada um.\n'),
    { flow: size },
    ...stream('Os agentes terminaram. A espera agora cresce a cada falha e para em 32 segundos.'),
    { type: 'usage', usage: usage(9200, 410) },
    { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 },
  ]
}

export function scriptFor(text: string, turn: number, plif = false): Step[] {
  if (/workflow solo/i.test(text)) return orchestrated(1)
  if (/workflow curto/i.test(text)) return orchestrated(4)
  if (/workflow grande/i.test(text)) return orchestrated(16)
  if (/workflow/i.test(text)) return orchestrated(6)
  if (/pergunta/i.test(text)) return questions
  if (/plano/i.test(text)) return plan
  if (/simule uma falha/i.test(text)) return failure
  if (/demorad/i.test(text)) return slow
  if (plif) return orchestrated(6)
  return main(turn)
}
