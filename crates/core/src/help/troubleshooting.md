# When Plif itself misbehaves

You see the errors of tools. Errors of the provider, of the settings and of the screen reach the user and not you, so ask for the exact message when it is not clear. Never ask for a key.

## Answer in this order
1. The exact message, and what the user did right before it.
2. The cause from the tables below. Say it, and say how sure you are.
3. The one step to try first, with the exact command or line.
4. What to do when that does not help.

## The provider
| Message | Cause | What helps |
|---|---|---|
| `the API key was rejected` (401) | the key is wrong, expired or from another provider | enter it again with `/provider`. If the message returns, a variable such as `DEEPSEEK_API_KEY` in the shell is winning over the saved key |
| `insufficient balance` (402) | the account has no credit | top up at the provider |
| `HTTP 429`, with "retrying in …" | too many requests or tokens per minute for this account | wait: Plif tries up to 6 times, with growing pauses, and respects the pause the provider asks for. See below when it keeps happening |
| `HTTP 5xx`, `stream interrupted`, `network error` | the provider or the connection | the same retries. After `gave up after 6 attempts` the work so far is kept, so the user can send a message to go on |
| `the provider rejected the request (400)` | the model name, an effort the model does not know, `max_output_tokens` above its limit, or a conversation larger than the model takes | correct the setting, or `/compact` |
| `The response hit the output token limit` | one answer was too long and was cut | go on in smaller steps, or raise `max_output_tokens` |
| `The provider's content filter stopped the response` | a filter of the provider | rephrase the request |

**429 again and again.** The limit belongs to the account, so every program with the same key counts, and so does a second Plif. Long conversations use up tokens per minute: `/compact` or `/clear`. A higher tier at the provider is the last resort.

**Is it the key or the network?** In a terminal, without showing the key: `curl -sS -o /dev/null -w '%{http_code}' -H "Authorization: Bearer $DEEPSEEK_API_KEY" https://api.deepseek.com/models`. 200 means that both work. 401 is the key. No number is the network. The variable is hidden from your own commands, so the user has to run this.

## It is slow
Look at what the time goes into:
- the model thinks: `/effort` is high, or the conversation is long;
- "retrying in …": see above;
- the first task of a conversation: MCP servers that do not answer hold it for up to 20 seconds;
- the commands: builds and tests take what they take, and a machine short of memory makes them take much longer.

## A setting has no effect
| Setting | Counts from |
|---|---|
| `config.toml` | the next start of Plif. `/clear` is not enough |
| `plif.md` | the next conversation |
| `/permissions`, `/sandbox` | now, for this session |
| rules and hooks | the next start, and only in Auto |

- An environment variable wins over a saved key, and `-m` over the saved model.
- A key written below a `[table]` belongs to that table. Move it to the top.
- A rule needs the right form: a wildcard in the middle, or a bare `Bash` under allow, does nothing. See `/help permissions`.

## Plif does not start, or asks for the key every time
- `invalid …/config.toml` names the line. An unknown key or a wrong type is enough. Fix that line and leave the rest, see `/help config`.
- `no API key for …` in `plif exec`: run `plif` once and enter it, or set the variable.
- "The API key was not saved": neither the keychain of the system nor the private file in `~/.plif` could be written. Look at the free space and at who owns that folder. An environment variable always works.
- `the interface needs a terminal`: Plif runs inside a pipe or a script. Use `plif exec`.
- `cannot open DIR`: the folder given with `-C` does not exist or cannot be read.

## Something is missing
- **A tool:** compare with the mode in `session_state`. During `/ultrareview` only some are offered.
- **MCP tools:** `session_state` says what happened to each server, see `/help mcp`.
- **A skill in the `@` list:** see `/help skills`.
- **A file in the `@` list:** Git ignores it, it is a link, or it lies in a folder such as `node_modules`, `target` or `.venv`. The user can write its path in the message.
- **Images:** `Images:` in "This session" says whether this model sees them. With a compatible provider the user sets `vision = true`.
- **Commands in the sandbox:** SANDBOX_UNAVAILABLE, see `/help sandbox`.

## A turn ended by itself
| Message | What it means |
|---|---|
| `Auto paused after 3 consecutive or 20 total blocks` | too many refused calls. The user reads the last ones and says what is wanted |
| `the model kept repeating a … call` | the same call failed 6 times. A new message with another idea starts again |
| `the model replied 4 times in a row without taking a step or finishing` | a goal without progress. Send a message, or write the goal more precisely |
| `Compaction failed. History kept.` | the summary did not work. Nothing was lost. Try `/compact` again, or `/clear` |

## The screen or the keys
- A picture that looks broken: Ctrl+L draws it again.
- Shift+Enter sends instead of adding a line: some terminals do not pass it on. Ctrl+J always works.
- An image is not pasted: some terminals keep that key for themselves. The user can save the picture in the project and attach it with `@`.
- A key press answered nothing: an approval ignores keys in its first half second.

## Is it a defect of Plif?
It is when a guide says one thing and the program does another, or when an error says TOOL_CRASHED. Then help the user to write it down: `plif --version`, the system and the terminal, the exact message, what they did right before, and whether it happens again in a new conversation. Leave out keys, private code and personal paths. Plif sends no report by itself.
