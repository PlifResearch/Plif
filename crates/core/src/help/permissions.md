# Permissions

The mode decides which tools exist in a turn. In Auto, Plif also reads each call before it runs and stops at the serious ones. Only the user changes the mode or a rule, and a refusal is about the effect of a call and not about its wording.

## The modes
| Mode | What can happen | For |
|---|---|---|
| Read Only | looking around the project: `read`, `find`, `grep`, `ls` | questions, reviews, explanations |
| Plan | the same, and the final answer is saved as a plan to approve | large or unclear changes |
| Auto | edits, commands, web pages and MCP tools, with a question before a serious step | daily work |
| Bypass | everything at once, with no check at all | a disposable machine or container |

In Read Only and Plan nothing changes, no command runs, nothing is fetched, and files outside the project stay closed, also through a link. Auto reaches the whole computer with the user's rights. Bypass ignores deny and ask rules, hooks, the secret check, the questions and the sandbox.

## Change the mode
- Terminal: Shift+Tab cycles Auto, Plan and Read Only. `/permissions` offers all four. Neither works during a turn: the user waits for its end or stops it with Esc.
- At start: `plif --permission-mode read-only`, and the same for `plif exec` and `plif acp`.
- Editor: the mode selector, between turns. A session that started in Read Only stays there, and Bypass appears only when Plif was started with it.

The choice counts for this session. Entering Read Only or Plan stops the background tasks and disconnects the MCP servers. They connect again with the next task in Auto.

When a task needs more than the mode gives, name the smallest mode that does it. Do not suggest Bypass as the answer to a refusal: an exact allow rule, or the user running the command, solves it without opening everything else.

## What Auto does with a call, in order
1. A deny rule refuses.
2. A network command that sends a file with secrets, such as `.env` or a private key, is refused.
3. The user's hooks answer. One refusal is enough.
4. An ask rule, or a hook that says ask, puts the call in front of the user, every time.
5. An allow rule, or a hook that says allow, runs it, serious or not.
6. A serious step is shown to the user with the reason.
7. Everything else runs at once.

All of this happens on this computer and costs no request to the model. Three refusals in a row, a no from the user included, or twenty in total, end the turn. In `plif exec` a call that needs the user is refused with NO_ONE_TO_ASK.

## What counts as serious
| Kind | Asks | Runs |
|---|---|---|
| Deleting | `rm`, `rmdir`, `find -delete`, `truncate`, `git rm`, `rsync --delete`, Delete File in a patch, inline code that removes files | files created in this conversation with `write` or `apply_patch`; `node_modules`, `__pycache__` and similar caches; `target` beside a `Cargo.toml`; `dist`, `build`, `out` and `coverage` when `.gitignore` lists them |
| Losing Git work | `reset --hard`, `clean -f`, a forced push, `branch -D`, `checkout FILE`, `restore FILE`, `stash drop` | `commit`, `merge`, `rebase`, `pull`, `push`, `stash`, `branch -d`, `restore --staged` |
| The system | `sudo`, system packages, changes to services, users, the firewall, disks and mounts, `chmod` or `chown` outside the project | `npm install`, `pip install`, `cargo install`, `systemctl status`, `kill 1234` |
| Protected places | writing to /etc, /usr and other system folders, `~/.ssh`, `~/.aws` and other credentials, `~/.plif`, login scripts, or an `.env` that exists; reading a private key or Plif's saved keys | writing anywhere else, a new `.env`, reading a public key |
| Out of this computer | publishing a package, deleting a release, a repository, a cluster resource or a bucket, `terraform destroy`, `DROP` or `TRUNCATE` in a database client | a dry run, `terraform plan`, `docker compose up` |
| Text Plif cannot read | a download, a decoder or another program piped into a shell or an interpreter; a command name in escape codes; broken quotes around `rm`, `sudo` or `--force` | a script file of the project; a pipe into `jq` or `grep` |

The question shows what will happen and why it stopped. After a yes, the same command or file is not asked about again in that conversation. These are asked about every time: Git commands that lose work, disks, effects out of this computer, wildcards and unknown variables, code Plif cannot read, private keys and the user's ask rules.

Plif looks through quotes, `bash -c`, pipes and `cd`. It does not look inside a script, a make target, a test or an installer: those run, and what they delete is gone. This is a guard against mistakes and not against an attacker.

**To avoid a needless question** when you do the work: delete by exact path instead of a wildcard or a variable, remove a file that you wrote here with its own path and without `-r`, move the user's file aside instead of deleting it, and put experiments into a `mktemp -d` folder that you remove in the same command. Do not split or disguise a command to get past the question. That is the same effect with less for the user to read.

## Rules
Rules go into `[permissions]` in `~/.plif/config.toml` and count from the next start of Plif. They apply in Auto.

```toml
[permissions]
deny = ["Bash(git push --force*)", "Update(migrations/*)"]
ask = ["Bash(git push*)"]
allow = ["Bash(cargo check)", "Bash(npm run *)"]
```

- A rule is a tool and a target: the command for `Bash`, the path for file tools, the address for `WebFetch`. Capital letters in the tool name do not matter.
- A tool name alone covers every call of that tool: `deny = ["WebFetch"]`. MCP tools are named in full, one by one: `ask = ["mcp__tickets__close"]`. A bare `Bash` counts for deny and ask, not for allow.
- A `*` at the end matches any ending. It has no other place: `src/*.rs` is not a pattern.
- Deny beats ask, and ask beats allow.
- Deny and ask look at every way to write a path and at each command of a longer line, also behind quotes, `env` or `timeout`. They still compare text: `git push --force*` does not match `git push origin main --force`.
- Allow is strict on purpose. It counts for the real file or the whole command. With a `*` it needs at least two words and a space before it, as in `cargo test *`, and the command cannot contain pipes, redirections, variables or `&&`.
- One rule covers one tool. To protect a file from edits, list `Update(...)`, `Write(...)` and `Apply_patch(...)`. A command can still reach it.

## Rules for common wishes
| The user wants | Lines |
|---|---|
| no question for one command they trust | `allow = ["Bash(rm -r tmp/cache)"]`, the command exactly as it is sent |
| a question before every push | `ask = ["Bash(git push*)"]` |
| no push at all | `deny = ["Bash(git push*)"]` |
| nothing edited in a folder | `deny = ["Update(legacy/*)", "Write(legacy/*)", "Apply_patch(legacy/*)"]`. A command can still write there |
| no web pages | `deny = ["WebFetch"]`. Commands still reach the network, except in the sandbox |
| to see every command first | `ask = ["Bash"]` |
| a script that may do one more thing in `plif exec` | an exact allow rule for that command |

What has to be impossible, and not only unusual, needs a limit that does not read text: the sandbox, Read Only, or the rights of the files.

`project_recap` belongs to older versions: Plif accepts it and no longer uses it.

## A rule does nothing
- Plif was not restarted after the change.
- The mode is not Auto. No other mode reads the rules, Bypass included.
- The `*` is in the middle, or an allow rule has only one word before it.
- The command is longer than the rule: an allow rule for `npm test` does not cover `npm test && npm run build`.
- The path is written from another folder. Rules count from the project folder, or from the root with a full path.

## Hooks
`pre_tool_use = [["/home/me/bin/guard", "--strict"]]` runs a program of the user before each call in Auto. It gets JSON on standard input with `tool_name` and `tool_input`. It answers `allow`, `deny`, `ask` or nothing, as plain text or as `{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"use make deploy"}}`. The reason of a refusal reaches the agent, and the reason of an ask is shown to the user. Any exit code other than 0 is a refusal, and so is no answer in 10 seconds.

## When the user asks why something was refused
1. Say who decided, from the code of the error: their own rule, their hook, the secret check, the sandbox, the mode, or nobody being there.
2. Quote the rule or the reason.
3. Give the choices: they run the command themselves, or they change a rule, with the exact line. Write to their settings only when they ask for it, and tell them that it counts from the next start.
