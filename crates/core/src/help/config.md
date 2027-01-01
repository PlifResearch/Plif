# Plif settings

Settings live in `~/.plif/config.toml`, and on Windows in `%USERPROFILE%\.plif\config.toml`. They belong to the user and count for every project. There is no settings file per project. Changes made by hand count from the next start of Plif.

## Which way to change what
| The user wants | Easiest way | Counts |
|---|---|---|
| another model | `/model` | now, in a new conversation |
| another provider or a new key | `/provider` | now, in a new conversation |
| more or less thinking | `/effort` | from the next message |
| the mode for this session | `/permissions`, or Shift+Tab | from the next turn |
| the mode at every start | the flag `--permission-mode`, for example in an alias of their shell. There is no setting for it | at the start |
| rules, hooks | `[permissions]` in the file, see `/help permissions` | next start |
| the sandbox | `/sandbox` for now, `sandbox = true` in the file for good, see `/help sandbox` | now, or next start |
| MCP servers | `[mcp_servers.NAME]` in the file, see `/help mcp` | next start |
| preferences in words | `~/.plif/plif.md`, see `/help memory` | next conversation |

`/provider`, `/model` and `/effort` save by themselves. They write the whole file from what Plif loaded when it started. So comments written by hand are lost, and so is every change made to the file since then.

## By hand
Close Plif, change the lines, start it again. `/clear` does not read this file again. When Plif has to stay open, start it again before the next `/model`, `/provider` or `/effort`, which would put the old values back. Keys without a table go before the first `[table]`.

```toml
provider = "deepseek"
model = "deepseek-flash"
auto_compact_tokens = 600000
```

| Key | Meaning | Without it |
|---|---|---|
| `provider` | `deepseek` or `openai-compatible` | `deepseek` |
| `model` | the model name the provider knows | `deepseek-flash` |
| `base_url` | address of the API, needed for `openai-compatible` | DeepSeek's address |
| `api_key_env` | name of the variable that holds the key | `DEEPSEEK_API_KEY` for DeepSeek |
| `reasoning_effort` | sent to the provider as it is, except `plif`: that sends the strongest effort and turns on workflows | the provider decides |
| `max_reasoning_effort` | the word this provider has for its strongest effort, sent when the effort is `plif` | `max`, and a lower one when the provider refuses it |
| `max_output_tokens` | limit of one answer | the provider decides |
| `vision` | `true` when the model accepts images | known for DeepSeek models, else `false` |
| `auto_compact_tokens` | size at which the conversation is summarized, `0` for never | 600000 for DeepSeek models, else 96000 |
| `[permissions]` | rules and hooks, see `/help permissions`, and the limits of `/help sandbox` | no rules, no sandbox |
| `[mcp_servers.NAME]` | MCP servers, see `/help mcp` | none |
| `[workflows]` | `parallel_agents` and `max_agents`, how many agents work at the same time and how many a workflow may have. Read when a workflow opens, see `/help workflows` | 3 and 16 |

A key that is not in this list stops Plif from starting, and so does a value of the wrong type.

## Plif does not start after a change
The message begins with `invalid`, names the file and the line, and shows what it did not accept.
- **"unknown field":** a typing mistake, or a key that belongs into a table. `deny` alone is wrong: it goes under `[permissions]`.
- **"invalid type":** a number or `true` in quotes, or a text without them.
- **"duplicate key":** the same table was written twice, often after pasting an example. Join both.
- **A key that "does nothing":** it stands below a `[table]` and belongs to it now. Move it above the first table.

Correct that one line. Do not start again with an empty file: the rest of the settings would be lost.

## Providers and models
- DeepSeek offers `deepseek-flash`, fast and able to see images, and `deepseek-v4-pro`, stronger in reasoning and text only.
- Any service with an OpenAI-style `/chat/completions` works with `openai-compatible`. It needs an address, a model and usually a key:

```toml
provider = "openai-compatible"
base_url = "http://localhost:1234/v1"
model = "qwen3-coder"
api_key_env = "MY_MODEL_KEY"
vision = false
auto_compact_tokens = 60000
```

- `base_url` ends before `/chat/completions`, which Plif adds.
- Set `auto_compact_tokens` well below what the model can take, because the answer and the tools need room too. When it is too high, the provider refuses long conversations.
- Plif always asks for a key. For a local server that needs none, type any word.
- The model has to be able to call tools. One that cannot will talk about the work and not do it.

## The API key
- A key in an environment variable wins over a saved one. An old variable in the shell profile is a common reason for a new key that seems to have no effect.
- `/provider` saves the key in the keychain of the system or, when there is none, in `~/.plif/keys.toml`, which only the user's account can read. The setup screen says which.
- In the settings goes the name of the variable, never the key. Do not ask the user to paste a key into the conversation: they type it in the setup screen or in their own shell.

## What you may do here
Change these files only when the user asks for that change.
1. In Auto: read the file, edit the one line, and tell them to start Plif again before anything else is saved with `/model`, `/provider` or `/effort`. Plif shows that edit to the user first, because the file is its own.
2. In Read Only and Plan these files are out of reach. Give the exact lines and where they go.
3. Do not open `~/.plif/keys.toml` in any mode. No task needs it, and what you read goes to the provider. In Auto the user is asked, and in Bypass nothing stops you.
