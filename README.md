# Plif

Agente de terminal em Rust para projetos locais. Use `cargo run -p plif-cli` para abrir a interface ou `cargo run -p plif-cli -- exec "explique o projeto"` para uma tarefa não interativa. Na primeira abertura, escolha o provedor e o modelo. A chave vai para o cofre de credenciais do sistema ou, quando ele não aceita, para `~/.plif/keys.toml`, que só a sua conta lê. Uma chave configurada por variável de ambiente tem prioridade.

## ACP em editores

Configure o provedor no terminal com `plif` ou defina a variável de ambiente da chave. O comando `plif acp` inicia o agente [ACP v1](https://agentclientprotocol.com/protocol/v1/overview) por stdio. O editor abre o processo, envia o diretório absoluto do projeto em `session/new` e recebe JSON-RPC no stdout. Mensagens de diagnóstico vão para o stderr. A interface de terminal e o comando `exec` continuam disponíveis.

Para testar no [Zed](https://zed.dev/docs/ai/external-agents), compile com `cargo build -p plif-cli` e adicione uma entrada a `agent_servers` nas configurações do editor. Ajuste o caminho para o executável da sua máquina. Se já instalou a Plif no PATH, use `"command": "plif"`.

```json
{
  "agent_servers": {
    "Plif": {
      "type": "custom",
      "command": "C:/caminho/Plif/target/debug/plif.exe",
      "args": ["acp"]
    }
  }
}
```

Selecione Plif ao abrir uma conversa. Para começar com acesso limitado, use `"args": ["acp", "--permission-mode", "read-only"]`. Nesse caso o editor não pode mudar a sessão para um modo com escrita. Por padrão o modo é Auto. O editor só pode selecionar Bypass se o processo tiver sido iniciado com `--permission-mode bypass`. A opção `--model` escolhe o modelo inicial.

O editor exibe texto em fluxo, chamadas de ferramentas com argumentos, caminhos, estado, resultados, erros e diffs de texto de até 512 KiB por arquivo. A Plif executa os comandos e acessa os arquivos salvos localmente com as mesmas políticas do core. Salve as edições pendentes antes da tarefa. Quando o Auto pede confirmação, o editor mostra o motivo, e a autorização vale para aquela chamada exata. Cancelar interrompe o turno, mas não desfaz alterações já executadas.

O agente aceita sessões simultâneas em projetos independentes, um turno por sessão, configurações de modo, modelo e esforço, instruções adicionais em texto, links, recursos incorporados, imagens em modelos com visão e MCP por stdio ou HTTP. Use servidores MCP de confiança, pois o editor pode fornecer comandos para iniciar esses processos. Os comandos disponíveis incluem `/compact`, `/goal`, `/plan` e `/ultrareview`, conforme o modo. Clientes com suporte a formulários podem responder às perguntas da Plif. Nos demais, o modelo escreve a pergunta na resposta.

Por padrão, listar, fechar, retomar, renomear, carregar e excluir conversas funciona durante a vida do processo. Para recuperar sessões após reiniciar, use `"args": ["acp", "--persist-sessions"]`. A Plif salva localmente metadados e histórico **em texto claro** em `~/.plif/acp/`. Isso pode incluir conteúdo dos arquivos, imagens e saídas de ferramentas. A configuração da chave e os cabeçalhos dos servidores MCP ficam fora do registro. O cliente deve reenviar os servidores ao retomar. Após reiniciar, valem as permissões e o modelo da nova execução. `session/close` libera os processos da sessão. `session/delete` remove também o histórico salvo.

O agente anuncia apenas as capacidades implementadas. A versão v2 em prévia, áudio, raízes adicionais, substituição completa das instruções, MCP por SSE e execução delegada ao terminal ou aos buffers do editor não são oferecidos. Os testes em `cargo test -p plif-cli --test acp` iniciam o agente por stdio com um provedor HTTP local simulado.

## Conversa

Digite `@` no começo de uma palavra, busque pelo nome ou caminho, use ↑ e ↓ e confirme com Tab. Esc fecha a busca. A menção é um item único na edição e no histórico. A busca respeita `.gitignore` e omite links e diretórios gerados comuns. A Plif anexa uma prévia por caminho, com até 200 linhas e 16 KiB de texto. Uma pasta envia a listagem, sem copiar recursivamente o projeto. O modelo pode continuar a leitura usando `read`.

| Comando | Efeito |
| --- | --- |
| `/help` | Mostra comandos e atalhos. |
| `/help <tema>` | Abre um dos [guias locais](crates/core/src/help), em inglês, os mesmos que o modelo consulta. Por exemplo, `/help cli`, `/help permissions` ou `/help config`. `/help` lista todos. Um código de erro também serve: `/help TEXT_NOT_FOUND` mostra a causa e o que fazer. |
| `/permissions` | Escolhe o modo da sessão. Shift+Tab alterna entre Auto, Plan e Read Only. Entrar em Plan ou Read Only encerra as tarefas em segundo plano e desconecta os servidores MCP. |
| `/plan` | Entra no modo de planejamento. `/plan <pedido>` entra e já envia o pedido. |
| `/sandbox` | Ativa ou desativa a exigência do Sandbox Runtime para comandos de shell do Auto. |
| `/goal <meta>` | Mantém o agente trabalhando até ele chamar `finish_goal` com o resultado e a evidência, ou com o motivo que impede a meta. Quatro respostas seguidas sem nenhuma ação encerram a tarefa. Esc interrompe. Em `plif exec`, uma meta bloqueada termina com o código 1. |
| `/ultrareview` | Inicia uma revisão defensiva do projeto. A instrução em `crates/core/src/ultrareview.md` só se aplica à revisão. Ao concluir, o agente usa `finish_review` para gravar `ultrareview/ultrareview.md`. |
| `/compact` | Resume a conversa com uma requisição separada, sem ferramentas. A primeira mensagem que você escreveu e as mais recentes continuam como estavam. |
| `/clear` | Abre uma conversa vazia e mantém os planos gravados. |
| `/effort` | Escolhe o esforço de raciocínio e salva a preferência. O provedor precisa aceitar o nível. |
| `/model` | Escolhe o modelo do provedor atual e inicia outra conversa. |
| `/provider` | Configura o provedor, o modelo e a chave. |
| `/exit` | Encerra a Plif. |

O idioma vem da primeira mensagem em linguagem natural. A compactação pede ao modelo que preserve o idioma, as decisões, arquivos, testes, pendências e próximos passos. O histórico só é substituído após um resumo válido. A estimativa usa o consumo da última resposta e aproxima o custo dos novos dados. DeepSeek Flash e V4 usam 600 mil tokens como gatilho padrão. Outros modelos usam 96 mil. Ajuste `auto_compact_tokens` no início de `~/.plif/config.toml` para a janela do seu modelo. Use zero para desativar.

## Como a Plif escolhe as ferramentas

Você pode pedir em linguagem natural, por exemplo, “Mude o limite de 2 para 3 em `src/main.rs` e rode os testes”. A Plif escolhe entre as ferramentas disponíveis no modo atual. Os exemplos abaixo mostram os argumentos que o modelo envia internamente.

| Quando usar | Exemplo de chamada | O que conferir |
| --- | --- | --- |
| Ver a pasta e os arquivos ocultos | `ls {"path":"src"}` | Tipo, permissões ou atributos nativos, tamanho e data em UTC. |
| Localizar um arquivo | `find {"name":"main.rs"}` | Caminhos encontrados no índice da sessão. |
| Checar um diagnóstico | `find {"path":"src/main.rs:22:5"}` | A linha marcada com `>` e até dez linhas de cada lado. |
| Entender uma função | `find {"symbol":"parse_args","text":"args.next"}` | Início e fim da definição e o trecho que contém o texto. |
| Buscar um padrão | `grep {"pattern":"let n =","path":"src","glob":"*.rs"}` | Caminho, linha e texto de cada correspondência. |
| Entender o trecho antes da edição | `read {"path":"src/main.rs","offset":20,"limit":40}` | Verificar se o trecho controla o limite pedido. A numeração e a tabulação inicial servem só de referência. |
| Trocar um trecho único | `update {"path":"src/main.rs","old_string":"let n = 2;","new_string":"let n = 3;"}` | Confirmar a substituição. Se houver várias ocorrências, ampliar o contexto. Se o arquivo mudou, ler de novo. |
| Rodar uma suíte demorada | `bash {"command":"cargo test","run_in_background":true}` | Guardar o identificador da tarefa e o caminho do log. O resultado dos testes ainda está pendente. |
| Acompanhar a execução | `task_monitor {"task_id":"t1","timeout_ms":60000}` | Usar o identificador recebido. Conferir o aviso de término, o código de saída e as falhas. Se a espera expirar, monitorar de novo. |

Para criar ou reescrever um arquivo inteiro, a Plif usa `write`. Para editar várias regiões, mover ou excluir arquivos, usa `apply_patch`. Para consultar uma página pública conhecida, usa `webfetch`. O [kernel](crates/core/src/kernel.md) traz exemplos dessas chamadas e orienta a Plif a pedir autorização antes de ações destrutivas.

### Busca de código

As ferramentas `find`, `grep` e `ls` rodam dentro da Plif, inclusive em Read Only e Plan. Elas dispensam a instalação de utilitários Unix no Windows. Use `read` para ler um arquivo, inclusive antes de editar um trecho localizado por uma busca.

- **Diagnóstico.** Para um erro em `src/main.rs:42:7`, use `find {"path":"src/main.rs","line":42}` ou passe a localização completa em `path`. A contagem começa em 1. Essa consulta abre diretamente o arquivo, sem construir o índice do projeto.
- **Função.** Use `find {"path":"src","symbol":"parse_args"}` para localizar uma definição. Refine com `text` literal ou, em um arquivo específico, com `line`. Funções de até 24 linhas aparecem por inteiro. Nas maiores, a Plif mostra as dez primeiras e as dez últimas linhas, a ocorrência e até três linhas antes e depois dela. Os intervalos sobrepostos são unidos. Uma reticência separa trechos omitidos.
- **Linguagens.** As gramáticas do Tree-sitter reconhecem funções e métodos em Rust, Python, JavaScript, TypeScript, Go, Java, C, C++ e C#. Também há suporte a JSX e TSX. Em outros formatos de texto UTF-8, use uma linha ou um texto literal com o caminho do arquivo.
- **Índice.** A primeira consulta por nome percorre a pasta em paralelo e guarda caminhos em memória. Não lê o conteúdo dos arquivos para localizar nomes. A primeira busca por símbolo verifica os arquivos de código candidatos e analisa os que contêm o nome. Consultas completas por símbolo podem reutilizar os caminhos encontrados. A Plif relê o trecho antes de mostrá-lo. O índice da última pasta expira em dois minutos. Edições pela Plif o invalidam. Para mudanças externas, use `refresh: true`. Arquivos ocultos, links, pastas geradas comuns e itens ignorados ficam fora do índice.
- **Limites.** Para pesquisar um símbolo em uma pasta, a Plif examina até 20 mil candidatos ou 256 MiB por chamada. O limite por arquivo é de 8 MiB nas buscas de conteúdo. Quando a saída for parcial, restrinja `path` ou `name`. Uma busca por símbolo retorna a primeira definição correspondente por arquivo.
- **Texto.** `grep` aceita expressões regulares Rust. Use `literal: true` para procurar caracteres como `[` e `.` literalmente, `ignore_case: true` para ignorar maiúsculas e `hidden: true` para incluir itens ocultos. Use `glob` para filtrar arquivos. A busca respeita as regras de exclusão do repositório inteiro, também em uma subpasta. Uma pasta ignorada é pesquisada quando `path` a nomeia.
- **Diretórios.** `ls` lista as entradas reais de uma pasta no formato longo, inclusive as ocultas. No Unix, mostra o modo e os identificadores de usuário e grupo. No Windows, mostra atributos nativos. Para a página seguinte, passe o nome indicado em `after`.

## O que a Plif lembra

Use `/help memory` para consultar o guia local sem enviar uma mensagem ao modelo. Os guias descrevem o funcionamento da Plif e não leem os dados da sua conta.

| O que quero guardar | Onde guardar | Como recuperar |
| --- | --- | --- |
| Uma decisão da conversa atual | Na própria conversa | Continue na sessão. Depois de `/compact`, confira detalhes importantes nos arquivos originais. |
| Uma preferência para todos os projetos | `~/.plif/plif.md` | Abra outra sessão ou use `/clear` na TUI. |
| Uma decisão de um projeto | Na documentação do projeto | Anexe o arquivo com `@` quando precisar dele. |
| Um procedimento reutilizável | Em uma [skill pessoal](#skills-pessoais) | Selecione a skill com `@` no turno em que quiser usá-la. |
| Uma proposta do modo Plan | `~/.plif/plans/` | Consulte o Markdown salvo. O plano sobrevive a `/clear`. |
| Uma conversa ACP após reiniciar | `~/.plif/acp/` com `--persist-sessions` | Retome a sessão pelo editor. O histórico fica em texto claro. |

Por exemplo, para receber respostas em português com os testes executados, acrescente a linha abaixo ao seu `~/.plif/plif.md`.

```md
Responda em português. Ao concluir uma alteração, diga quais testes executou.
```

Para corrigir ou esquecer essa preferência, edite ou remova a linha e abra uma nova conversa. Isso preserva os históricos anteriores. A Plif envia essas instruções ao modelo, então evite segredos. Ela não mantém um banco automático de fatos sobre você.

O [kernel](crates/core/src/kernel.md) define a persona, a escolha das ferramentas e como verificar resultados. Quando precisa de detalhes, o modelo consulta os [guias locais](crates/core/src/help) com `plif_help`, por exemplo `{"topic":"config"}`. A ferramenta também funciona em Read Only e Plan. A revisão com `/ultrareview` usa um conjunto próprio de ferramentas.

O que pode mudar durante a sessão, como o modo, a sandbox, a data, a branch, os servidores MCP e as skills instaladas, vai em mensagens da própria conversa. Assim, trocar de modo não altera o começo dela, que o provedor mantém em cache. Cada falha de ferramenta chega ao modelo com um código, a causa e o próximo passo possível naquele modo. O guia `errors` explica todos os códigos, e o modelo pode abrir só a entrada do código que recebeu.

## Modos

Também disponíveis com `plif --permission-mode plan` e `plif exec --permission-mode read-only "tarefa"`.

- **Read Only** limita as ferramentas de arquivo à leitura do projeto.
- **Plan** mantém a mesma restrição e salva a proposta em `~/.plif/plans/`. A ferramenta `AskUserQuestion` traz até quatro perguntas com duas a quatro alternativas cada. Espaço marca opções múltiplas e Other aceita texto livre. No plano, PgUp/PgDn rolam o texto e Ctrl+G abre o editor integrado. Ctrl+G de novo mantém o rascunho. Escolha executar em Auto, executar com contexto limpo ou continuar o planejamento com um comentário. Esc mantém o plano sem executar. Em `exec`, a Plif salva o plano e encerra.
- **Auto** roda o trabalho comum sem perguntar, dentro e fora da pasta do projeto: edições, comandos, Git, build, testes, dependências do projeto, páginas e MCP. Antes de cada chamada, uma análise local, sem requisição ao modelo, aplica nesta ordem as regras `deny`, a proteção contra envio de segredos, os hooks, as regras `ask` e as regras `allow`. Depois disso, a Plif só pergunta o que é sério: apagar o que já existia, perder trabalho do Git, usar privilégio de administrador, mudar pacotes, serviços e discos do sistema, escrever em pastas do sistema, em credenciais ou em `~/.plif`, ler uma chave privada e publicar ou apagar algo fora do computador. A pergunta mostra o motivo. Arquivos criados na própria conversa e pastas como `node_modules` e `target` são apagados sem pergunta. A análise lê o texto do comando, não o que um script faz por dentro. Em `exec`, a ação que exigiria confirmação é recusada. Três recusas seguidas ou vinte acumuladas encerram o turno. A tabela completa está em `/help permissions`.
- **Bypass** libera as ferramentas sem nenhuma dessas verificações. Escolha apenas em projetos confiáveis.

O modelo pode errar ao resumir ou verificar a própria conclusão. No Linux com `bwrap`, uma guarda deixa `~/.ssh`, `~/.aws`, `~/.plif` e os perfis de shell somente leitura para os comandos do Auto que você não aprovou. Fora isso, o Auto sem sandbox não oferece isolamento do sistema operacional. As permissões de arquivo são verificadas pelo core. A sandbox de shell é opcional e não cobre servidores MCP, hooks e inicializadores Python. Instale esses componentes apenas de fontes confiáveis. A execução de processos já iniciados pode ter efeitos externos.

## Configuração pessoal

No Windows, `~/.plif` corresponde a `%USERPROFILE%\.plif`. Para alterar um ajuste manualmente, abra `~/.plif/config.toml`, atualize a chave existente ou acrescente-a na seção correta e reinicie a Plif. Por exemplo, para mudar o limite de compactação, edite `auto_compact_tokens` antes da primeira seção. Preserve as demais chaves. O exemplo abaixo inclui integrações opcionais.

```toml
provider = "deepseek"
model = "deepseek-flash"
auto_compact_tokens = 600000

[permissions]
deny = ["Bash(git push --force*)"]
ask = ["Bash(git push *)"]
allow = ["Bash(cargo check)"]
allowed_domains = ["docs.rs"]
sandbox = false
# sandbox_runtime = "/caminho/absoluto/para/srt"
# guard = false
# pre_tool_use = [["/caminho/absoluto/hook", "--check"]]

# [mcp_servers.local]
# command = "meu-servidor"
# args = ["--stdio"]
# cwd = "."
# [mcp_servers.docs]
# url = "https://exemplo.org/mcp"
# bearer_token_env = "DOCS_TOKEN"
```

As regras aceitam o nome da ferramenta ou `Ferramenta(alvo)`. O alvo é o comando, caminho ou URL. Um asterisco final indica prefixo. Uma regra de arquivo vale para o arquivo real, por qualquer caminho ou link que leve a ele. `deny` e `ask` também conferem cada comando de uma linha com vários. Regras de permissão amplas como `Bash(*)` são descartadas. A precedência é deny, ask, allow. Cada hook roda na pasta do projeto e recebe JSON por stdin com `hook_event_name`, `tool_name` e `tool_input`. Pode devolver `allow`, `ask`, `deny`, `continue` ou o campo JSON `hookSpecificOutput.permissionDecision`. Erro ou timeout bloqueia a ação.

Para habilitar a sandbox, configure o [Sandbox Runtime](https://github.com/anthropic-experimental/sandbox-runtime) conforme o sistema operacional. A Plif usa `srt` ou o caminho explícito em `sandbox_runtime`, que também aceita o arquivo `dist/cli.js` se o Node estiver instalado. Quando exigida, a sandbox aplica a lista de domínios ao proxy do shell e limita as escritas ao projeto. Uma falha ao iniciar o runtime impede o comando. A Plif não instala contas de sistema nem regras de firewall.

Os servidores [MCP](https://modelcontextprotocol.io/specification/latest/basic/transports) configurados iniciam na primeira tarefa em Auto ou Bypass. A Plif usa stdio ou Streamable HTTP, identifica ferramentas por servidor e expõe recursos e prompts quando anunciados. Se um servidor não inicia, o aviso diz o motivo. Reabra a conversa com `/clear` para reconectar. Mantenha tokens HTTP em variáveis de ambiente.

## Skills pessoais

Crie `~/.plif/skills/revisao/skill.toml` e um arquivo `inicio.md` na mesma pasta. Digite `@revisao` e pressione Tab.

```toml
[skill]
name = "Revisão"
version = "0.0.0"
description = "Convenções do projeto"
startup = "inicio.md"
```

A versão é uma string SemVer. O arquivo de entrada deve ficar dentro da pasta da skill. Um Markdown fornece as instruções. Um arquivo `.py` roda apenas quando mencionado e usa a saída UTF-8 como instruções. Elas valem para a mensagem em que a skill foi anexada, embora o texto permaneça na conversa. Requer `python` no Windows ou `python3` nos demais sistemas. O limite é de 30 segundos e 64 KiB. A busca não executa scripts.

## Verificação

Use `cargo fmt --all --check`, `cargo clippy --workspace --all-targets` e `cargo test --workspace`. Os testes usam servidores locais. O teste de transporte stdio precisa do Node.js.

Para medir o `find` na sua máquina, execute os dois testes de desempenho separadamente da suíte normal.

```sh
cargo test --release -p plif-tools --lib find::index::tests::benchmark_ -- --ignored --nocapture --test-threads=1
```

O primeiro mede a varredura e ordenação de uma pasta real e, depois, uma consulta no índice. Por padrão usa o projeto. Defina `PLIF_BENCH_ROOT` para medir outra pasta. O segundo gera dois milhões de caminhos em memória, ordena o índice e procura um arquivo no fim da lista. Os tempos de geração, ordenação e consulta aparecem separados. Esse teste sintético cria apenas um arquivo de destino e não mede a leitura de dois milhões de arquivos em disco.
