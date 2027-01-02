# plif exec

`plif exec "TASK"` runs one task without a screen, prints the answer and ends. Nobody watches and nobody can answer.

## When you run in it
"Interface" in "This session" says so.

- **Everything you write is output.** Each sentence goes to standard output, the ones between two calls too, and often into a file or another program. So call tools without comments, and write only the answer, in the form that was asked for. When JSON was asked for, the first character is `{`: no greeting, no code fence.
- **Nobody approves.** A call that needs a yes comes back as NO_ONE_TO_ASK. Do the rest, and name the exact command that was left out. Three such calls in a row end the run without an answer, so do not try variations.
- **Nobody answers questions.** Take the careful reading and state it in the answer. When the form leaves no room for that, leave that part undone.
- **The end is the end.** When your turn ends, background tasks are stopped, except those a monitor waits for. Nothing opens the conversation again, so finish the check before you answer.
- **Say failure clearly.** The exit code is 0 when the turn ended normally, whatever you wrote. The reader may see only your first line, so it has to say whether the task was done.

## Give it a task
- As an argument: `plif exec "Explain what src/main.rs does"`.
- From standard input, when there is no argument or it is `-`: `plif exec < task.md`.
- Not both. `git diff | plif exec "Review this"` ignores the diff. Put them together: `(echo "Review this diff"; git diff) | plif exec`.
- `/goal TASK` and `/ultrareview` work as the task. No other command does.
- Attachments with `@` and skills do not exist here. Name the file in the task, and it will be read.

| Flag | What it does |
|---|---|
| `--permission-mode read-only` | looks and changes nothing. Right for questions and reviews |
| `--permission-mode plan` | prints a plan and stops |
| `-m MODEL` | another model for this run |
| `-C DIR` | another folder as the project |

Without a flag it runs in Auto, with edits and commands.

## What comes out
- Standard output: the text of the agent. `plif exec "TASK" > answer.md` saves only that.
- Standard error: the calls, notices, warnings and the tokens used.

| Exit code | Meaning |
|---|---|
| 0 | the turn ended normally. It does not say that the task succeeded |
| 1 | an error, or a goal that ended as blocked |
| 124 | the `timeout` around it ran out |
| 130 | interrupted with Ctrl+C |
| 143 | ended from outside, by `kill`, the CI or the system |

## In a script or in CI
Build in these points:
1. **The verdict.** Because 0 only means that the turn ended, use `/goal`, which gives 1 when it is blocked, or ask for a fixed last line, PASS or FAIL alone, and check it. Better still, let a test decide and not the text.
2. **The mode.** `--permission-mode read-only` for everything that only reads. For changes, Auto with exact allow rules, see the permissions guide. Bypass belongs in a container that is thrown away.
3. **The key.** From a variable such as `DEEPSEEK_API_KEY`, stored as a secret of the CI and not in the file. Another provider also needs its settings on that machine, see the config guide. Without a key: "no API key for ...", exit code 1.
4. **A time limit** around it: `timeout 20m plif exec ...`.
5. **Text from strangers.** A task that contains the text of an issue or a pull request lets its author speak to the agent. Run those in Read Only, without secrets in the environment.
6. **A clean copy,** and a look at `git diff` afterwards, before anything is committed.

```sh
#!/bin/sh
set -eu
report=$(mktemp)
(echo "Review this diff. One finding per line as path:line: problem. Write NONE when there is none."; git diff origin/main...HEAD) \
  | timeout 15m plif exec --permission-mode read-only > "$report"
cat "$report"
test "$(tail -1 "$report")" = "NONE"
```

## When it does not work
- **It prints nothing and waits:** the model is working, and standard error shows its calls. Without a task as an argument it waits for the end of standard input.
- **"give the task as an argument or pipe it through stdin":** there was no task.
- **It ends with "Auto paused after 3 consecutive or 20 total blocks":** the task needs approvals. Allow the exact command, or take the step out of the task.
- **"error: gave up after 6 attempts":** the provider. See the troubleshooting guide.
- **It ends when the terminal is closed:** start it with `nohup`. Then only `kill` ends it.
