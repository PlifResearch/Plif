# Plif Desktop

Janela da Plif feita com Tauri 2 e React. É só a aparência: o loop do agente, as ferramentas, as permissões, o sandbox, o MCP, as skills, a compactação e o provedor vêm das mesmas crates que a TUI e o CLI usam. A configuração é a mesma, em `~/.plif`.

## Dependências

- Todos os sistemas: Rust 1.99 ou mais novo, Node.js com npm (testado com o 24).
- Void Linux: `sudo xbps-install -S base-devel pkg-config libwebkit2gtk41-devel gtk+3-devel libsoup3-devel librsvg-devel`.
- Outras distribuições, Windows e macOS: os [pré-requisitos do Tauri 2](https://v2.tauri.app/start/prerequisites/). Windows e macOS ainda não foram compilados.

Para guardar a chave de API no Linux é preciso um serviço Secret Service (GNOME Keyring, KWallet ou KeePassXC). Sem ele a chave vale até fechar o app. A variável de ambiente da chave também funciona.

## O que fica no disco

Tudo em `~/.plif`, legível só pela própria pessoa nos arquivos que o desktop cria.

| Caminho | O que tem |
| --- | --- |
| `desktop-chats/` | uma conversa por par `<id>.info` (projeto, título, data) e `<id>.json` (histórico do core e o que a tela mostra). Pasta 0700, arquivos 0600, escrita atômica |
| `desktop.json` | paleta, tamanho do texto, barra lateral, projetos abertos, último projeto e modo de permissão (bypass nunca é restaurado) |
| `config.toml` | provedor, modelo e esforço, compartilhados com a CLI |

A chave de API usada na sessão é trocada por `***` antes de a conversa ser gravada. O resto do que passou pela conversa, inclusive conteúdo de arquivos lidos e imagens, fica no arquivo. A conversa é gravada ao enviar, ao fim de cada turno e ao fechar. Ajustes mostra a pasta e apaga tudo pelos comandos `chat_storage` e `delete_all_chats`.

## Gerar e rodar

A interface é embutida no binário, então ela vem antes do Cargo.

```sh
cd crates/desktop/ui
npm ci
npm run build
cd ..
cargo run
```

`cargo build --release` gera o binário. Sem `ui/dist`, o app abre uma página que pede o `npm run build`. Instaladores exigem a CLI do Tauri, que ainda não foi usada aqui.

## Verificar

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ui && npm run typecheck && npm test && npm run build
```

`npm run dev` abre a interface no navegador com uma ponte de demonstração, sem modelo. Com ela rodando, `PLIF_CHROMIUM=<caminho do Chromium> npm run smoke` percorre os fluxos e `npm run shots` tira capturas.

## Como se divide

| Pasta | O que tem |
| --- | --- |
| `src/` | Comandos Tauri, sessões sobre `plif-core`, tradução de eventos |
| `ui/src/bridge/` | Contrato com o Rust e a ponte de demonstração |
| `ui/src/state/` | Estado das conversas |
| `ui/src/components/` | Telas |
| `ui/src/strings.ts` | Textos da interface |

O contrato está em `ui/src/bridge/contract.ts` e em `src/contract.rs`. Os dois mudam juntos. Os eventos saem em `plif-event`, na ordem em que o core os emite.
