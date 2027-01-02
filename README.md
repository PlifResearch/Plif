# Plif

[![Rust](https://img.shields.io/badge/Rust-1.99%2B-orange?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![TypeScript](https://img.shields.io/badge/TypeScript-interface-3178C6?logo=typescript&logoColor=white)](crates/desktop/ui)
[![Build](https://github.com/PlifResearch/Plif/actions/workflows/build.yml/badge.svg)](https://github.com/PlifResearch/Plif/actions/workflows/build.yml)
[![Licença](https://img.shields.io/badge/licen%C3%A7a-Apache--2.0-blue)](LICENSE)
![Plataformas](https://img.shields.io/badge/plataformas-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey)

A Plif é um agente de programação para o terminal. Ela lê o seu projeto, edita arquivos, roda comandos e testes, e usa o modelo do provedor que você escolher. Ela roda na sua máquina. O que sai dela para o provedor é o que você escreve, os trechos de arquivo que ela lê e a saída dos comandos que ela roda.

## Instalação

O instalador identifica o sistema e a arquitetura, baixa a release [v0.1.0](https://github.com/PlifResearch/Plif/releases/tag/v0.1.0), instala o `plif` e o coloca no PATH. Para outra versão, defina `PLIF_VERSION`, por exemplo `PLIF_VERSION=v0.2.0`, ou `latest` para a mais recente. Não precisa de Rust nem de permissão de administrador.

macOS com Apple Silicon e Linux x86_64:

```sh
curl -fsSL https://raw.githubusercontent.com/PlifResearch/Plif/main/install/install.sh | sh
```

Windows, no PowerShell:

```powershell
irm https://raw.githubusercontent.com/PlifResearch/Plif/main/install/install.ps1 | iex
```

Para remover, use `curl -fsSL https://raw.githubusercontent.com/PlifResearch/Plif/main/install/install.sh | sh -s -- --uninstall` no macOS e no Linux, ou `$env:PLIF_UNINSTALL='1'; irm https://raw.githubusercontent.com/PlifResearch/Plif/main/install/install.ps1 | iex` no Windows.

Os instaladores usam só a sua pasta de usuário: `~/.local` e o seu perfil de shell no macOS e no Linux, e o PATH do usuário no Windows. Antes de rodar um script baixado da internet, você pode lê-lo em [install/install.sh](install/install.sh) e [install/install.ps1](install/install.ps1).

Os binários também estão na página de [releases](https://github.com/PlifResearch/Plif/releases). Ainda não há build para macOS Intel, Linux ARM64 nem Linux com musl. Nesses casos, compile pelo código:

```sh
cargo install --git https://github.com/PlifResearch/Plif plif-cli
```

A compilação exige Rust 1.99 ou mais novo, instalado pelo [rustup](https://rustup.rs). Você também precisa de Git e de uma chave de API do DeepSeek, ou de um provedor com API compatível com `/chat/completions`.

## Primeira execução

Entre na pasta do projeto e abra a Plif:

```sh
cd seu-projeto
plif
```

Na primeira vez, a Plif pede o provedor e o modelo, e depois a chave. A chave vai para o cofre de credenciais do sistema. Se o sistema não tiver um, ela vai para `~/.plif/keys.toml`, que só a sua conta lê. Uma variável de ambiente tem prioridade sobre os dois: para o DeepSeek, use `DEEPSEEK_API_KEY`.

Para abrir um projeto sem sair da pasta atual, use `plif -C caminho/do/projeto`. Para escolher o modo ou o modelo logo na abertura, use `--permission-mode` ou `--model`.

## Uso diário

Escreva o pedido em linguagem natural, por exemplo: "Mude o limite de 2 para 3 em `src/main.rs` e rode os testes". A Plif escolhe os arquivos para ler, mostra cada ação e pede autorização quando o modo exige.

| Ação | Como |
| --- | --- |
| Trocar o modo | `Shift+Tab` alterna entre Auto, Plan e Read Only |
| Anexar um arquivo ou uma pasta | Digite `@` seguido do nome ou caminho e confirme com `Tab`. `Esc` fecha a busca |
| Interromper uma tarefa `/goal` | `Esc` |
| Ajuda | `/help` lista os guias. `/help <tema>` abre um deles, como `/help cli` |
| Entender um erro | `/help <CÓDIGO>` mostra a causa e o que fazer |
| Sair | `/exit` |

### Comandos

| Comando | Para que serve |
| --- | --- |
| `/permissions` | Escolhe o modo da sessão |
| `/plan` | Planeja sem editar. `/plan <pedido>` já envia o pedido |
| `/goal <meta>` | Trabalha até a meta estar cumprida, com a evidência. Para sozinha se ficar quatro respostas sem ação |
| `/ultrareview` | Revisa o projeto sem alterar o código. O relatório vai para `ultrareview/ultrareview.md` |
| `/compact` | Resume a conversa para liberar espaço de contexto |
| `/clear` | Começa uma conversa nova. Os planos salvos continuam |
| `/model`, `/provider`, `/effort` | Troca o modelo, o provedor e o esforço de raciocínio |
| `/sandbox` | Exige ou dispensa o Sandbox Runtime nos comandos do Auto |
| `/help` | Guias locais e códigos de erro |
| `/exit` | Fecha a Plif |

## Modos

| Modo | O que faz | Quando usar |
| --- | --- | --- |
| **Auto** (padrão) | Roda o trabalho comum sem perguntar: edições, comandos, Git, build, testes, dependências do projeto, páginas e servidores MCP. Pergunta só o que é sério | O dia a dia |
| **Plan** | Lê e planeja. Salva a proposta em `~/.plif/plans/` e não edita arquivos | Antes de uma mudança grande |
| **Read Only** | Só lê o projeto | Entender um código desconhecido |
| **Bypass** | Não faz nenhuma verificação | Só em projetos em que você confia. Use `--permission-mode bypass` |

No Auto, a Plif pergunta antes de apagar algo que já existia, de perder trabalho do Git, de usar privilégio de administrador, de mudar pacotes, serviços ou discos do sistema, de escrever em pastas do sistema, em credenciais ou em `~/.plif`, de ler uma chave privada, e de publicar ou apagar algo fora do computador. A pergunta mostra o motivo. A lista completa está em `/help permissions`.

## Sem interface: `plif exec`

`plif exec` executa uma tarefa, imprime a resposta e termina. É útil em scripts:

```sh
plif exec "explique a estrutura deste projeto"
plif exec --permission-mode read-only "liste os riscos de segurança de src/auth.rs"
```

Sem interface, não há como confirmar ações. Por isso, a ação que exigiria confirmação é recusada. Uma meta `/goal` bloqueada termina com código de saída 1.

## Configuração

Estes são os arquivos que a Plif usa. No Windows, a pasta `~/.plif` fica em `%USERPROFILE%\.plif`.

| Arquivo | O que guarda |
| --- | --- |
| `~/.plif/config.toml` | Provedor, modelo, permissões e servidores MCP |
| `~/.plif/plif.md` | Preferências que valem para todos os projetos. O texto é enviado ao modelo |
| `~/.plif/keys.toml` | Chaves, só quando o sistema não tem cofre de credenciais |
| `~/.plif/skills/` | Skills pessoais |
| `~/.plif/plans/` | Propostas salvas pelo modo Plan |

Um `config.toml` de exemplo:

```toml
provider = "deepseek"
model = "deepseek-flash"
auto_compact_tokens = 600000   # 0 desliga a compactação automática

[permissions]
deny = ["Bash(git push --force*)"]
ask = ["Bash(git push *)"]
allow = ["Bash(cargo check)"]
allowed_domains = ["docs.rs"]
sandbox = false
```

As regras de `deny`, `ask` e `allow` aceitam o nome da ferramenta ou `Ferramenta(alvo)`, e o alvo pode terminar em `*` para indicar prefixo. A ordem de prioridade é `deny`, depois `ask`, depois `allow`.

Para um provedor com API compatível com `/chat/completions`:

```toml
provider = "openai-compatible"
model = "nome-do-modelo"
base_url = "https://seu-provedor.exemplo/v1"
api_key_env = "MINHA_CHAVE"
```

A Plif acrescenta `/chat/completions` ao `base_url`. Defina a variável `MINHA_CHAVE` com a sua chave.

### Servidores MCP

Cada servidor vai em `[mcp_servers.<nome>]`. Um servidor local usa `command`, e um remoto usa `url`:

```toml
[mcp_servers.arquivos]
command = "meu-servidor-mcp"
args = ["--stdio"]

[mcp_servers.docs]
url = "https://exemplo.org/mcp"
bearer_token_env = "DOCS_TOKEN"
```

Os servidores iniciam na primeira tarefa em Auto ou Bypass. Se um deles não iniciar, o aviso diz o programa, o endereço e a causa. Use `/clear` para reconectar. Guarde tokens em variáveis de ambiente, nunca no arquivo.

### Skills pessoais

Uma skill é um conjunto de instruções que você chama quando precisa. Crie a pasta `~/.plif/skills/revisao/` com dois arquivos:

```toml
# skill.toml
[skill]
name = "Revisão"
version = "0.0.0"
description = "Convenções do meu projeto"
startup = "inicio.md"
```

O `inicio.md` traz as instruções em Markdown. Para usar, digite `@revisao` e confirme com `Tab`. A skill vale só para a mensagem em que foi anexada.

## Sandbox e segurança

- **Linux:** com `bwrap` instalado, o modo Auto deixa `~/.ssh`, `~/.aws`, `~/.plif` e os arquivos de perfil do shell somente leitura para os comandos que você não aprovou.
- **Sandbox Runtime:** opcional. `/sandbox` exige o runtime nos comandos do Auto. `sandbox_runtime` aponta para o executável, se ele não estiver no PATH.
- **macOS e Windows:** o Auto não tem isolamento do sistema operacional. Quem protege você são a análise dos comandos e as regras de permissão.
- **Fora da sandbox:** servidores MCP, hooks e scripts Python não passam pela proteção de shell. Instale só os que são de fontes confiáveis.
- **Revise antes de commitar.** O modelo pode errar. Use `git diff` para conferir o que a Plif mudou.

## Editores

`plif acp` inicia a Plif como servidor do [Agent Client Protocol](https://agentclientprotocol.com) pela entrada e saída padrão. Para usar no Zed, adicione a Plif em `agent_servers` das configurações do editor, com `"type": "custom"`, `"command": "plif"` e `"args": ["acp"]`. Para começar com acesso limitado, use `"args": ["acp", "--permission-mode", "read-only"]`.

## Solução de problemas

- **A Plif pede a chave de novo:** rode `/provider` para configurar a chave. Uma variável de ambiente, se estiver definida, tem prioridade sobre o que está salvo.
- **Um erro com código:** `/help <CÓDIGO>` explica a causa e a ação possível.
- **Dúvida sobre uma opção:** `/help config`, `/help permissions`, `/help sandbox` e `/help mcp` cobrem os temas de configuração.

## Para quem desenvolve

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --workspace
```

O aplicativo desktop, em `crates/desktop`, está em desenvolvimento e ainda não tem versão para instalar.

## Licença

Apache License 2.0. Veja [LICENSE](LICENSE).
