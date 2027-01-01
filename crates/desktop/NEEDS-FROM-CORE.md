# O que o desktop precisou contornar nas outras crates

Nada bloqueia. São trechos pequenos que hoje existem em mais de um lugar e que poderiam virar API pública.

| Onde está hoje | O que o desktop repete | Sugestão |
|---|---|---|
| `tui/src/app.rs` `start_session`, `acp/src/settings.rs` `Engine::prepare` | montagem de `SessionConfig` a partir de `Config`, chave e modelo (`session.rs` `Blueprint`) | um construtor em `plif-core` ou `plif-config` |
| `tui/src/onboarding.rs` `Setup::config`, `normalize_url` | troca de provedor preservando permissões, MCP e compactação; limpeza da URL base (`setup.rs`) | mover para `plif-config` |
| `tui/src/mentions.rs` `index` | varredura do projeto para o `@` (`search.rs`) | função de busca em `plif-tools` |
| `plif-config` `ProviderKind` | o id (`deepseek`, `openai-compatible`) só existe via serde (`setup.rs` `provider_id`) | método `id()` |

Comportamentos do core que a interface sente:

- `Op::Permission`, `Op::Effort` e `Op::Sandbox` enviados durante um turno só valem quando o turno termina. A CLI é igual.
- `Op::Interrupt` é ignorado entre turnos com monitor em segundo plano armado. O desktop recria a sessão com o mesmo histórico, como o ACP.
- Os avisos, erros e textos de eventos do core vêm em inglês.
