# Plif settings

Settings live in `~/.plif/config.toml`, on Windows in `%USERPROFILE%\.plif\config.toml`. They count for every project: there is no settings file per project. They belong to the user, so change them only when the user asks. An edit counts from the next start of Plif, and in an editor or the Plif window from the next conversation.

## Which way to change what
| The user wants | Easiest way | Counts |
|---|---|---|
| another model | `/model` | now, in a new conversation |
| another provider or a new key | `/provider` | now, in a new conversation |
| more or less thinking | `/effort` | from the next message |
| the mode, until Plif closes | `/permissions`, or Shift+Tab | from the next turn |
| the mode at every start | the flag `--permission-mode`, for example in an alias of their shell. There is no setting for it | at the start |
| rules, hooks | `[permissions]` in the file, see the permissions guide | next start |
| the sandbox | `/sandbox` for now, `sandbox = true` in the file for good, see the sandbox guide | now, or next start |
| MCP servers | `[mcp_servers.NAME]` in the file, see the mcp guide | next start |
| preferences in words | `~/.plif/plif.md`, see the memory guide | next conversation |

`/model`, `/provider` and `/effort` save by themselves. They write the whole file from what Plif loaded when it started, so comments in it are lost, and so is every change made since then. Another provider also drops `api_key_env`, `vision`, `max_output_tokens`, `reasoning_effort` and `max_reasoning_effort`.

## Change the file
1. In Auto, read the file and edit the one line. Plif shows that edit to the user first, because the file is its own.
2. Tell them to start Plif again before the next `/model`, `/provider` or `/effort`, which would put the old values back. `/clear` does not read the file again.
3. In Read Only and Plan the file is out of reach. Give the exact lines and where they go. The user closes Plif, changes them and starts it again.
4. Never open `~/.plif/keys.toml`, not even in Bypass, where nothing stops you. No task needs it, and what you read goes to the provider.

## The keys
Keys without a table go before the first `[table]`.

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
| `[permissions]` | rules, hooks and the limits for commands | no rules, no sandbox |
| `[mcp_servers.NAME]` | MCP servers | none |
| `[workflows]` | `parallel_agents` and `max_agents`, how many agents work at the same time and how many a workflow may have. Read when a workflow opens, see the workflows guide | 3 and 16 |

Any other key stops Plif from starting, and so does a value of the wrong type.

## Plif does not start after a change
In the terminal the message begins with `error: invalid`, names the file and the line, and shows what was not accepted.
- **"unknown field":** a typing mistake, or a key in the wrong place. `deny` goes under `[permissions]`, and a key without a table above the first one.
- **"unknown variant":** `provider` takes only the two values above.
- **"invalid type":** a number or `true` in quotes, or a number where a text belongs.
- **"duplicate key":** the same key or table was written twice, often after pasting an example. Join both.
- **"did not match any variant":** a server has a field Plif does not know, or neither `command` nor `url`. See the mcp guide.
- **Anything else:** look in that line for a text without quotes or a bracket that is not closed.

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
- `/provider` saves the key in the keychain of the system or, when that fails, in `~/.plif/keys.toml`, which only the user's account can read. Opened again, its key step says where the saved key is.
- In the settings goes the name of the variable, never the key. Do not ask the user to paste a key into the conversation: they type it in the setup screen or in their own shell.
