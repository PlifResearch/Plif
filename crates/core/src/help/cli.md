# Using Plif

Commands, keys and flags of the terminal. When the user asks how to do something, give the exact command or key, what it does to the conversation, and when it works. What is not on this page does not exist: there is no undo, no custom command, and no way to reopen an old conversation in the terminal. The Plif window and the editors have other buttons, so ask what the user sees before you name one. For editors, see the acp guide.

## Start
| Command | What it does |
|---|---|
| `plif` | opens the interface in the current folder, in Auto mode |
| `plif -C DIR` | works in another folder |
| `plif -m MODEL` | uses another model for this launch, without saving it |
| `plif --permission-mode MODE` | starts in `read-only`, `plan`, `auto` or `bypass` |
| `plif exec "TASK"` | runs one task without the interface and prints the answer, see the exec guide |
| `plif acp` | serves a code editor, see the acp guide |
| `plif --help`, `plif --version` | list the options, show the version |

The project is the folder where Plif starts. Relative paths and commands begin there, and in Read Only and Plan the agent opens nothing outside it, so the right folder matters more than any setting. To change it, close Plif and start it with `plif -C DIR`. The first start asks for the provider and the key.

## Commands in the terminal
Type `/` to see them, arrows to choose, Tab to complete, Enter to run.

| Command | What it does | Good to know |
|---|---|---|
| `/help` | lists commands and keys | `/help config` opens a guide, and an error code works too. The guides are the ones the agent reads |
| `/clear` | starts an empty conversation, for a new subject | reads `plif.md` again; background tasks of the old conversation are stopped |
| `/compact` | replaces the conversation with a summary | frees context, which makes the next requests cheaper; the user's first and latest messages are kept |
| `/model` | chooses the model | saved; starts a new conversation |
| `/provider` | changes the provider or the API key | saved; starts a new conversation |
| `/effort` | sets the reasoning effort: default, none, low, high, max or plif | saved; the conversation goes on; not during a turn; the provider has to support it. plif adds agents, see the workflows guide |
| `/permissions` | chooses the mode | until Plif closes, also after `/clear`; not during a turn; Read Only and Plan stop background tasks |
| `/plan` | switches to Plan mode: nothing changes before the user approves a plan. `/plan REQUEST` also sends the request | leave it by approving a plan or choosing another mode |
| `/sandbox` | turns the sandbox for Auto commands on or off | only in Auto, between turns; lasts until Plif closes, unless `/model`, `/provider` or `/effort` saves it with the rest |
| `/goal TASK` | works until the goal is reached or blocked | see the goals guide |
| `/ultrareview` | reviews the whole project and writes a report | runs in Auto or Bypass |
| `/exit` | closes Plif | stops background tasks |

## Keys
| Key | What it does |
|---|---|
| Enter | sends |
| Shift+Enter, Alt+Enter, Ctrl+J | adds a line. Ctrl+J works in every terminal |
| Shift+Tab | cycles the mode: Auto, Plan, Read Only. From Bypass it goes to Auto |
| Esc | interrupts the turn |
| Ctrl+C | copies the selection if there is one, else clears the text, else interrupts. Twice within two seconds it quits |
| Ctrl+D | quits when the text is empty |
| Up, Down | move in the text, then through the messages sent before |
| Ctrl+A, Ctrl+E, Ctrl+W, Ctrl+U | start and end of the line, delete a word, delete to the start |
| PgUp, PgDn, wheel | scroll. Ctrl+Home and Ctrl+End jump to the start and the end |
| drag, double click | select and copy |
| right click | pastes, or copies the selection again |
| Ctrl+L | redraws a screen that another program disturbed |

## How do I ...
| The user wants | Answer |
|---|---|
| stop what is running | Esc. The next message can say what to do instead |
| look without risk | Shift+Tab to Read Only |
| stop being asked about one command | an allow rule, see the permissions guide |
| keep a preference for ever | `~/.plif/plif.md`, see the memory guide |
| undo an edit | Plif has no undo. The agent can edit it back, or Git can |
| see the full output of a command | ask the agent. A long output is kept in a log until the conversation ends, and the agent has its path |

## Attach things
- Type `@` and part of a name, choose, press Tab. It attaches a file, a folder or a personal skill to that message. Files that Git ignores are not listed.
- A file arrives as a preview of up to 200 lines, a folder as a list of its names. The agent reads the rest when it needs it.
- A picture is pasted with Ctrl+V or Alt+V, where the terminal passes them on. The model has to see images.
- A pasted text that is long or has several lines appears as a placeholder in the box and is sent whole.

## While Plif works
- A message sent during a turn waits in line and goes out when the turn ends. For something urgent, Esc first. If the turn is interrupted or fails, the message returns to the text box.
- An approval shows the exact call and why Plif stopped at it. `y` allows it. `n`, Enter and Esc refuse it. In the first half second `y`, `n` and Enter are ignored, so that typing does not answer by accident.
- A question shows options. Space marks one when several are allowed, Other takes free text, Esc closes it without an answer.
- A plan can be approved, approved with a fresh context, or sent back with a comment. Ctrl+G edits it first. Approval switches the mode to Auto. Esc closes it, and the mode stays Plan.
- The line at the bottom shows the model, the effort, the folder, the mode, the sandbox and the tokens in use.

## Where things are kept
| What | Where |
|---|---|
| settings | `~/.plif/config.toml` |
| preferences for every project | `~/.plif/plif.md` |
| skills | `~/.plif/skills` |
| plans | `~/.plif/plans` |
| the conversation | in memory. It ends with Plif |

Before the user closes Plif on unfinished work, offer to write down where it stopped, in a file of the project or in the reply.
