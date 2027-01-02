# Permissions

The mode decides which tools exist in a turn. In Auto, Plif also reads each call before it runs and stops at the serious ones. Only the user changes the mode or a rule, and a refusal covers the effect of a call, not its wording.

## Explain a refusal
1. Say who decided, from the code of the error: the user, their rule, their hook, the secret check, the mode, the sandbox, or nobody being there.
2. Quote the rule or the reason.
3. Give the choices, with the exact command or line: they run it themselves, or change what refused it. An allow rule lifts only the question about a serious step, not a deny or ask rule, a hook or the secret check.
4. Write to their settings only when they ask for it, and say that it counts from the next start of Plif, or from the next conversation in an editor.

When the task needs another mode, name the smallest one that does it. Do not suggest Bypass as the answer to a refusal: it opens everything else too.

## The modes
| Mode | What can happen | For |
|---|---|---|
| Read Only | looking around the project: `read`, `find`, `grep`, `ls`. No change, command or web page, and no file outside, not even through a link | questions, reviews, explanations |
| Plan | the same, and the final reply is saved as a plan to approve | large or unclear changes |
| Auto | edits, commands, web pages and MCP tools, on the whole computer with the user's rights. A serious step brings a question | daily work |
| Bypass | everything at once, without rules, hooks, the secret check, questions or the sandbox | a disposable machine or container |

## Change the mode
- In the terminal: Shift+Tab cycles Auto, Plan and Read Only, and `/permissions` offers all four. Neither works during a turn: wait for its end or stop it with Esc.
- In an editor: the mode selector, between turns. A session that started in Read Only stays there, and Bypass appears only when Plif was started with it.
- At start: `plif --permission-mode read-only`, or `plan`, `auto`, `bypass`. `plif exec` and `plif acp` take the same option.

In the terminal the choice counts until Plif closes, also after `/clear`. In an editor it counts for that conversation. Entering Read Only or Plan stops the background tasks and disconnects the MCP servers, which connect again with the next task in Auto.

## What Auto does with a call
The first line that applies decides. It all happens on this computer and costs no request to the model.
1. A deny rule: refused.
2. A network command that sends a file with secrets, such as `.env` or a private key: refused.
3. A hook that says no: refused.
4. An ask rule, or a hook that says ask: the user is asked, every time.
5. An allow rule, or a hook that says allow: it runs, serious or not.
6. A serious step: the user is asked, with the reason.
7. Everything else runs at once.

Three refusals in a row, a no from the user included, or twenty in total, end the turn. In `plif exec` a call that needs the user is refused with NO_ONE_TO_ASK.

## What counts as serious
| Kind | Asks | Runs |
|---|---|---|
| Deleting | `rm`, `rmdir`, `find -delete`, `truncate`, `git rm`, `rsync --delete`, Delete File in a patch, inline code that removes files | files you created here with `write` or `apply_patch`; `node_modules`, `__pycache__` and similar caches; `target` beside a `Cargo.toml`; `dist`, `build`, `out` and `coverage` when `.gitignore` lists them |
| Losing Git work | `reset --hard`, `clean -f`, a forced push, `branch -D`, `checkout FILE`, `restore FILE`, `stash drop` | `commit`, `merge`, `rebase`, `pull`, `push`, `stash`, `branch -d`, `restore --staged` |
| The system | `sudo`, system packages, changes to services, users, the firewall, disks and mounts, `chmod` or `chown` outside the project | `npm install`, `pip install`, `cargo install`, `systemctl status`, `kill 1234` |
| Protected places | writing to /etc, /usr and other system folders, `~/.ssh`, `~/.aws` and other credentials, `~/.plif`, login scripts, or an `.env` that exists; reading a private key or Plif's saved keys | writing anywhere else, a new `.env`, reading a public key |
| Out of this computer | publishing a package, deleting a release, a repository, a cluster resource or a bucket, `terraform destroy`, `DROP` or `TRUNCATE` in a database client | a dry run, `terraform plan`, `docker compose up` |
| Text Plif cannot read | a download, a decoder or another program piped into a shell or an interpreter; a command name in escape codes; broken quotes around `rm`, `sudo` or `--force` | a script file of the project; a pipe into `jq` or `grep` |

The question shows what will happen and why Plif stopped. After a yes, the same command, or the same tool on the same file, is not asked about again in that conversation. Asked about every time: Git commands that lose work, disks, effects out of this computer, private keys, code Plif cannot read, and deletes through wildcards, unknown variables, `rsync --delete` or inline code.

Plif looks through quotes, `bash -c`, pipes and `cd`. It does not look inside a script, a make target, a test or an installer: those run, and what they delete is gone. This protects against mistakes, not against an attacker.

## Avoid a needless question
- Delete by exact path, not through a wildcard or a variable.
- Remove a file you wrote here by its own path, without `-r`.
- Move the user's file aside instead of deleting it.
- Put an experiment into a `mktemp -d` folder and remove it in the same command.
- Do not split or disguise a command to get past the question: the effect is the same, and the user has less to read.

## Rules
They go into `[permissions]` in `~/.plif/config.toml`, count from the next start of Plif (in an editor, from the next conversation) and apply only in Auto. An ordinary call needs none: allow is for a serious step the user trusts. The form:

```toml
[permissions]
deny = ["Bash(git push --force*)", "Update(migrations/*)"]
ask = ["Bash(git push*)"]
allow = ["Bash(cargo check)", "Bash(npm run *)"]
```

- A rule is a tool and a target: the command for `Bash`, the path for file tools, the address for `WebFetch`. Capital letters in the tool name do not matter.
- A tool name alone covers every call of that tool: `deny = ["WebFetch"]`. A bare `Bash` counts for deny and ask, not for allow. MCP tools are named in full, one by one: `ask = ["mcp__tickets__close"]`.
- A `*` works only at the end and matches any ending. `src/*.rs` is not a pattern.
- A path starts at the project folder, or at the root when written in full. `~` is not expanded.
- Deny and ask look at every way to write a path and at each command of a longer line, also behind quotes, `env` or `timeout`. They still compare text: `git push --force*` does not match `git push origin main --force`.
- Allow is strict. It counts for the real file or the whole command. With a `*` it needs at least two words and a space before it, as in `cargo test *`, and the command cannot contain pipes, redirections, variables or `&&`.

`project_recap` belongs to older versions: Plif accepts it and ignores it.

## Rules for common wishes
| The user wants | Lines |
|---|---|
| no question for one command they trust | `allow = ["Bash(rm -r tmp/cache)"]`, the command exactly as it is sent |
| a question before every push | `ask = ["Bash(git push*)"]` |
| no push at all | `deny = ["Bash(git push*)"]` |
| nothing edited in a folder | one rule for each tool: `deny = ["Update(legacy/*)", "Write(legacy/*)", "Apply_patch(legacy/*)"]`. A command can still write there |
| no web pages | `deny = ["WebFetch"]`. Commands still reach the network, except in the sandbox |
| to see every command first | `ask = ["Bash"]` |
| a script that may do one more thing in `plif exec` | an exact allow rule for that command |

What must be impossible needs a limit that does not read text: the sandbox, Read Only, or the rights of the files.

## A rule does nothing
- Plif was not started again after the change. Until then, `/model`, `/provider` and `/effort` also write the old settings back.
- The mode is not Auto. No other mode reads the rules, Bypass included.
- The `*` is in the middle, or an allow rule has only one word before it.
- The command is longer than the rule: allow for `npm test` does not cover `npm test && npm run build`.
- The path is written from another folder, or with `~`.

## Hooks
`pre_tool_use = [["/home/me/bin/guard", "--strict"]]` under `[permissions]` runs a program of the user before each call in Auto.
- It gets JSON on standard input, with `tool_name` and `tool_input`.
- It answers `allow`, `deny`, `ask` or nothing, as plain text or as `{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"use make deploy"}}`. Any other text counts as ask.
- The reason of a refusal reaches you, and the reason of an ask is shown to the user.
- An exit code other than 0 is a refusal. So is a program that does not start or gives no answer in 10 seconds.
