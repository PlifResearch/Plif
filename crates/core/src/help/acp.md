# Plif in an editor

`plif acp` speaks the Agent Client Protocol over standard input and output. An editor that supports ACP starts it and shows the conversation, the calls and the diffs.

## When you work in one
- **You read the disk and not the screen.** Edits the user has not saved are invisible to you. When they mention code that is not in the file, ask them to save it.
- **They see your edits as diffs.** Explain why a change was made and leave out what the diff already shows.
- **Write places as links:** `src/app.rs:42`, relative to the project. Many editors open them with a click.
- **An attached file** comes as a preview of up to 200 lines, an attached piece of text as a whole. Only files of the project can be attached.
- **Questions:** in a form of the editor the user can only pick from your options, so make "Something else" the last one when none may fit. An editor without forms does not offer AskUserQuestion. Put the question into your reply there.
- **Approvals** appear in the editor, with the reason.
- **Plans** can be approved or not. A comment comes as a normal message, and the mode is still Plan.
- **Terminal commands do not exist here.** One that the user types, such as `/provider`, reaches you as plain text: say where it works. For a question about Plif, open the guide and answer it yourself.
- **Instructions of the editor** may arrive with the user's own, under "ACP client instructions". They are preferences and give no permission.

## Set it up
In the editor's agent settings, the command is `plif` with the argument `acp`. The key comes first: the user runs `plif` once in a terminal, or sets the variable where the editor can see it.

| Flag | What it does |
|---|---|
| `--permission-mode MODE` | the mode new sessions start in |
| `-m MODEL` | the model of new sessions |
| `--persist-sessions` | keeps conversations in `~/.plif/acp`, in plain text, so that they can be reopened. Without it they end with the editor |

With `read-only` every session stays in Read Only. `bypass` is offered only when Plif was started with it.

Many editors take the setting as JSON. The names of the fields differ, so check the documentation of the editor for them. The content is always this:

```json
{ "command": "plif", "args": ["acp"] }
```

## What the user can do here
- **Mode, model and effort** are selectors of the editor, and none of them changes while you answer. Changing the model keeps the conversation, and ends background tasks.
- **Commands** are typed in the message: `/plan`, `/goal TASK`, `/compact`, and `/ultrareview` in Auto and Bypass. The others belong to the terminal. In place of `/clear`, a new thread in the editor starts a new conversation.
- **Personal skills** cannot be attached. The user can paste the text of one.
- **MCP servers** can come from the editor, besides the ones in the user's settings. The same name must not be used twice.
- **Provider and key** are changed in a terminal, with `/provider`. The next session uses them.

## When it does not work
| What happens | Why | What to do |
|---|---|---|
| nothing when a session opens, or the editor says that the command does not exist | a program opened from the desktop does not see the PATH of the shell | give the full path, which `command -v plif` prints in a terminal |
| an error that names `config.toml` | the settings have a mistake | run `plif` in a terminal: it stops at once and shows the line. `plif acp` waits there in silence, with or without a mistake |
| "Authentication required", "Run plif in a terminal to configure ..." | the editor does not see the variable, or the key was never saved | run `plif` in a terminal and enter it, which saves it |
| a new session waits, then fails with "the keychain cannot be read" | the keychain asks for a password somewhere on the screen | answer it and open the session again. Plif waits 30 seconds for it, and so do the requests of other sessions |
| commands are not found that work in the terminal | the same missing PATH | start the editor from a terminal, or use the copy of the project, such as `npx NAME` |
| a message is refused with "Invalid project attachment" | the file is outside the project | copy the text into the message |
| the mode cannot be changed | the session started in Read Only | start Plif without that flag and open a new session |
| "A turn is already running in this session" | the user changed the mode, the model or the effort, or sent a message, while a turn ran | wait for its end or stop it, then do it again |
