import type { AgentStatus, WorkflowAgent, WorkflowState } from '../contract'

type Plan = {
  label: string
  phase: number
  task: string
  start: number
  end: number
  branch?: boolean
  wait?: [number, number]
  fails?: boolean
  doing: string[]
  result: string
}

const phases = ['Entender', 'Mudar', 'Conferir']

const base: Plan[] = [
  { label: 'mapa', phase: 0, task: 'Encontrar onde a espera entre tentativas é calculada e quem chama', start: 600, end: 5200, doing: ['Buscando retry_delay', 'Lendo src/client.rs'], result: 'Só src/client.rs calcula a espera; dois chamadores' },
  { label: 'documentação', phase: 0, task: 'Ler o que o provedor diz sobre o cabeçalho Retry-After', start: 900, end: 7600, wait: [2400, 6200], doing: ['Abrindo a referência da API', 'Anotando os limites'], result: 'Retry-After vem em segundos; o limite é por minuto' },
  { label: 'cálculo', phase: 1, task: 'Fazer a espera dobrar a cada falha, até 32 s', start: 5600, end: 13000, branch: true, doing: ['Editando src/client.rs', 'Rodando cargo check'], result: 'Espera dobra e para em 32 s' },
  { label: 'testes', phase: 1, task: 'Cobrir o crescimento e o limite da espera', start: 6200, end: 12200, branch: true, fails: true, doing: ['Escrevendo tests/retry.rs', 'Rodando cargo test'], result: 'O teste do limite falhou: esperava 32 s, veio 64 s' },
  { label: 'config', phase: 1, task: 'Ler o limite de espera do config.toml', start: 7000, end: 14400, branch: true, doing: ['Editando src/config.rs', 'Ajustando o padrão'], result: 'Novo campo retry_max_seconds' },
  { label: 'revisão', phase: 2, task: 'Ler o diff das três branches e apontar conflitos', start: 14800, end: 19000, doing: ['Comparando as branches', 'Conferindo o limite'], result: 'Sem conflito; limite corrigido no cálculo' },
]

const extra = ['cliente', 'sandbox', 'erros', 'logs', 'cli', 'docs', 'exemplos', 'tipos', 'bench', 'ci']

function plans(size: number): Plan[] {
  if (size <= 1) return [{ ...base[0]!, start: 600, end: 9000 }]
  if (size <= base.length) return base.slice(0, size)
  const more = extra.slice(0, size - base.length).map<Plan>((label, i) => ({
    label,
    phase: 1,
    task: `Ajustar ${label} à nova política de espera`,
    start: 6400 + i * 450,
    end: 13000 + i * 350,
    branch: true,
    wait: i % 4 === 3 ? [8000 + i * 200, 12500] : undefined,
    doing: [`Editando ${label}`, 'Rodando os testes'],
    result: `${label} ajustado`,
  }))
  return [...base, ...more]
}

const notes: [number, string][] = [
  [0, 'Dividi o pedido em três fases. Os primeiros dois agentes só leem.'],
  [5400, 'A leitura confirmou um único ponto de cálculo. Cada mudança ganhou a própria branch.'],
  [12400, 'O teste do limite falhou. Vou pedir à revisão que corrija o cálculo.'],
  [15000, 'As mudanças chegaram. Falta conferir o conjunto.'],
  [19200, 'Terminado: a espera cresce, respeita o Retry-After e para em 32 s.'],
]

export function demoWorkflow(id: string, size: number) {
  const list = plans(size)
  const used = [...new Set(list.map((p) => p.phase))]
  const finish = Math.max(...list.map((p) => p.end)) + 400
  const stoppedAt = new Map<string, number>()

  const agent = (plan: Plan, index: number, now: number): WorkflowAgent => {
    const key = `${id}-a${index}`
    const stop = stoppedAt.get(key)
    const time = Math.min(now, stop ?? now)
    const span = Math.max(0, Math.min(time, plan.end) - plan.start)
    const waiting = plan.wait !== undefined && time >= plan.wait[0] && time < plan.wait[1]
    const status: AgentStatus =
      stop !== undefined && stop < plan.end
        ? 'stopped'
        : time < plan.start
          ? 'queued'
          : time >= plan.end
            ? plan.fails
              ? 'failed'
              : 'completed'
            : waiting
              ? 'waiting'
              : 'running'
    return {
      id: key,
      label: plan.label,
      phase: used.indexOf(plan.phase),
      task: plan.task,
      status,
      branch: plan.branch ? `plif/${plan.label}` : null,
      activity:
        status === 'waiting'
          ? 'Esperando o limite do provedor'
          : status === 'running'
            ? (plan.doing[Math.floor(span / 2400) % plan.doing.length] ?? null)
            : status === 'queued'
              ? 'Aguardando a fase anterior'
              : null,
      tool_calls: Math.floor(span / 850),
      input_tokens: Math.round(span * 2.1),
      output_tokens: Math.round(span * 0.24),
      changed_files: plan.branch && span > 2500 ? 1 + (index % 2) : 0,
      elapsed_ms: span,
      summary: status === 'completed' || status === 'failed' ? plan.result : null,
    }
  }

  const snapshot = (now: number): WorkflowState => {
    const stop = stoppedAt.get(id)
    const time = Math.min(now, stop ?? now)
    const agents = list.map((plan, index) => agent(plan, index, time))
    const done = time >= finish
    return {
      id,
      name: 'Espera crescente entre tentativas',
      goal: 'Fazer o cliente HTTP esperar cada vez mais depois de uma falha',
      status: stop !== undefined ? 'stopped' : done ? 'completed' : 'running',
      phases: used.map((phase, i) => {
        const own = agents.filter((a) => a.phase === i)
        const open = own.some((a) => a.status === 'running' || a.status === 'waiting')
        const over = own.every((a) => ['completed', 'failed', 'stopped'].includes(a.status))
        return {
          title: phases[phase] ?? phases[0]!,
          status: over ? (own.some((a) => a.status === 'failed') ? 'failed' : 'completed') : open ? 'running' : 'pending',
        }
      }),
      agents,
      note:
        size <= 1
          ? 'Um agente basta para este pedido.'
          : ([...notes].reverse().find(([at]) => at <= time)?.[1] ?? null),
      elapsed_ms: Math.min(time, finish),
    }
  }

  return {
    snapshot,
    finish,
    stop: (agentId: string | null, now: number) => void stoppedAt.set(agentId ?? id, now),
  }
}
