# When Plif itself misbehaves

You see the errors of tools. Errors of the provider, the settings and the screen reach the user and not you, so ask for the exact message and for what they did right before it. Never ask for a key.

Find the message below. Say the cause and how sure you are, then the one step to try first and what to do when it does not help. For the messages of an editor, see the acp guide.

## The provider
| Message | Cause | What helps |
|---|---|---|
| `the API key was rejected` (401) | the key is wrong, expired or from another provider | enter it again with `/provider`. If the message returns at the next start, a variable such as `DEEPSEEK_API_KEY` in the shell is winning over the saved key |
| `insufficient balance` (402) | the account has no credit | top up at the provider |
| `HTTP 429`, with "Retrying in …" | too many requests or tokens per minute for this account | wait: Plif tries up to 6 times, with growing pauses, and it waits up to two minutes for the one the provider asks for. When the provider asks for more than 15 minutes, it stops at once and says when the limit opens again |
| `HTTP 5xx`, `stream interrupted`, `network error` | the provider or the connection | the same retries. After `gave up after 6 attempts` the work so far is kept, and a new message goes on from there |
| `the provider rejected the request (400)` | the model name, an effort the model does not know, `max_output_tokens` above its limit, or a conversation larger than the model takes | correct the setting, or `/compact` |
| `The response hit the output token limit` | one answer was too long and was cut | go on in smaller steps, or raise `max_output_tokens` |
| `The provider's content filter stopped the response` | a filter of the provider | rephrase the request |

**429 again and again.** The limit belongs to the account, so every program with the same key counts, a second Plif too. Long conversations use up tokens per minute: `/compact` or `/clear`. A higher tier at the provider is the last resort.

**Is it the key or the network?** `/provider` tests a key that is typed in: "The API key was rejected" is the key, "Could not reach the provider" the network. For a key in a variable, the user can run this in a terminal, without showing the key: `curl -sS -o /dev/null -w '%{http_code}' -H "Authorization: Bearer $DEEPSEEK_API_KEY" https://api.deepseek.com/models`. 200 means that both work, 401 is the key, 000 the network. You cannot run it: the variable is hidden from your commands.

## It is slow
See where the time goes:
- **Thinking:** a high `/effort`, or a long conversation, which `/compact` shortens.
- **"Retrying in …":** the provider, see above.
- **The first task in Auto or Bypass:** MCP servers that do not answer hold it for up to 20 seconds.
- **Commands:** builds and tests take much longer on a machine short of memory.

## A setting has no effect
| Setting | Counts from |
|---|---|
| `config.toml` | the next start of Plif (in an editor, the next conversation). `/clear` is not enough. Its rules and hooks count only in Auto |
| `plif.md` | the next conversation |
| `/permissions`, `/sandbox` | now, until Plif closes |

- An environment variable wins over a saved key, and `-m` over the saved model.
- `/model`, `/provider` and `/effort` write the settings back as they were when Plif started. A change made by hand since then is lost.
- A rule with a wildcard in the middle, or a bare `Bash` under allow, does nothing. See the permissions guide.

## Plif does not start, or asks for the key every time
- `invalid …/config.toml` names the line. An unknown key, a key below the wrong `[table]` or a wrong type is enough. Correct that line and leave the rest, see the config guide.
- `no API key for …` in `plif exec`: run `plif` once and enter it, or set the variable.
- `the keychain cannot be read`: it is locked, or gave no answer in 30 seconds. Unlock it and start Plif again, or set the variable.
- "The API key was not saved": neither the keychain of the system nor the private file in `~/.plif` could be written. Look at the free space and at who owns that folder. A variable always works.
- `the interface needs a terminal`: Plif runs inside a pipe or a script. Use `plif exec`.
- `cannot open DIR`: the folder given with `-C` does not exist or cannot be read.

## Something is missing
- **A tool:** compare with the mode in `session_state`. During `/ultrareview` only some are offered.
- **MCP tools:** `session_state` says what happened to each server, see the mcp guide.
- **A skill in the `@` list:** see the skills guide.
- **A file in the `@` list:** Git ignores it, it is a link, or it lies in a folder such as `node_modules`, `target` or `.venv`. The user can write its path in the message.
- **Images:** `Images:` in "This session" says whether this model sees them. With an `openai-compatible` provider, the user sets `vision = true` for a model that does.
- **Commands:** when each one answers SANDBOX_UNAVAILABLE, see the sandbox guide.

## A turn ended by itself
| Message | What it means |
|---|---|
| `Auto paused after 3 consecutive or 20 total blocks` | too many refused calls. The user reads the last ones and says what is wanted |
| `the model kept repeating a … call` | the same call failed 6 times in a row. A new message with another idea starts again |
| `the model replied 4 times in a row without taking a step or finishing` | a goal or a review without progress. Start it again with a more precise goal, or send a message to go on without one |
| `Compaction failed. History kept.` | the summary did not work. Nothing was lost. Try `/compact` again, or `/clear` |

## The screen or the keys of the terminal
- **The screen looks broken:** Ctrl+L draws it again.
- **Shift+Enter sends instead of adding a line:** some terminals do not pass it on. Ctrl+J always works.
- **An image is not pasted:** some terminals keep one of the keys for themselves. Try both Ctrl+V and Alt+V, or save the picture in the project and attach it with `@`.
- **A key answered nothing:** an approval or a question counts keys only after half a second without one. Esc works at once.

## Is it a defect of Plif?
It is when a guide says one thing and the program does another, when an error says TOOL_CRASHED, or when the user reads `The session stopped unexpectedly`. Then help the user to write it down: `plif --version`, the system and the terminal, the exact message, what they did right before, and whether it happens again in a new conversation. Leave out keys, private code and personal paths. Plif sends no report by itself.
