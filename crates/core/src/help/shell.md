# Running commands

A command runs on the user's computer, with the user's account. Know what it will print and change before you send it, and read the result from its first error. Read Only and Plan have no commands: name the command there and say what its output would settle.

## What one call is
- A new `bash` in the working directory of the session. `cd`, variables, functions and activated environments end with it. Join what belongs together: `bash {"command":"cd web && npm test","timeout_ms":180000}`.
- `timeout_ms` is required, up to 600000. Give the time the job needs: a build of three minutes does not fit into 60000, and killing it halfway may leave broken files.
- Standard input is closed, so nothing can answer a question.
- It does not load the user's profile. Aliases and functions such as `nvm` do not exist, while programs that were in the PATH when Plif started do.
- Colors and pagers are off, and Git does not ask for a password. The variables that hold Plif's own keys are not visible.
- When it ends, the processes it started are killed. `npm run dev &` dies with the call: use `run_in_background`, see `/help background`.
- On Windows the shell may be PowerShell. "This session" names it. See `/help platforms`.

## Which command
- Prefer what the project defines: the scripts in `package.json`, the Makefile, the CI files, the README. The CI is the best witness, because it has to work.
- Files have their own tools. `cat`, `sed -i` and `echo >` go around the record of what you read, and your next edit is refused.
- One purpose per call. When a chain of five commands fails, you do not know which part did.
- Take the quiet form when you only need the verdict and the full one when you look for a cause.

## Quotes
Two languages meet in a call. In JSON, `"` becomes `\"`, `\` becomes `\\` and a new line `\n`. The shell reads what is left.
- Single quotes protect everything: `grep -c '$HOME' file`. Inside double quotes, `$`, backticks and `!` still act.
- Quote every path that comes from a variable or may contain spaces: `"$dir/my file.txt"`.
- When the quoting gets hard to read, put the code in a script file with `write` and run that. Delete it afterwards: a file you created here goes without a question.

## The output
- Standard output and errors arrive together, and a line of one may slip past a line of the other. Add `2>&1` when their order matters. The last line is `[exit code 0 · 1.2s]`.
- Of a long output you get the first 8 KiB and the last 24 KiB, with the path of the full log between them. Search that log with `grep` and open it with `read`. Running the command again to see the middle wastes the user's time.
- In a pipe the exit code is the one of the last command. `cargo test | tail -20` reports success when the tests fail. Run it without the pipe, since long output is shortened for you, or start the line with `set -o pipefail`.

| Exit code | Usual meaning |
|---|---|
| 1 | it failed, or it answered no: `grep` found nothing, `diff` found a difference |
| 2 | wrong use: a flag or an argument |
| 126, 127 | the file cannot be run, the command does not exist |
| 137, or killed by signal 9 | killed from outside, often because memory ran out |
| 139, or signal 11 | the program crashed |

## It hangs or runs into the time limit
Find out what it waits for before you raise the time.
- **Nothing was printed, or a question was:** it wants an answer. Use the flag that gives it: `--yes`, `-y`, `--no-input`, `-m "message"`, `--no-edit`, or `CI=1` for tools of the JavaScript world. Read what you agree to: `--yes` also accepts a deletion.
- **It opened an editor:** `git commit` without `-m`, or an interactive rebase. Give the message, or set `GIT_EDITOR=true` for that call.
- **It printed that it is watching or listening:** it never ends. Take the form that runs once, such as `vitest run`, or run it in the background.
- **It waits for a lock:** another build, another package manager, an editor. Look for the process. It is often the user's own.
- **It waits for the network:** try the address with `curl -sS -m 10 -o /dev/null -w '%{http_code}' URL`.
- **It is just slow:** raise `timeout_ms`, narrow the job, or send it to the background.

## "command not found"
1. Look for the copy of the project: `npx NAME`, `./node_modules/.bin/NAME`, `.venv/bin/NAME`, `cargo NAME`, `python3 -m NAME`.
2. The user's terminal may have it through a version manager. Load it in the same call: `bash {"command":". ~/.nvm/nvm.sh && nvm use && npm test","timeout_ms":180000}`.
3. Another name: `python3` for `python`, `fdfind` for `fd`.
4. Not installed: say what is missing and what for. Installing for the whole system asks the user first, and a tool that belongs in the project is a dependency, see `/help dependencies`.

## Other failures
- **Permission denied:** on a script, it lacks the right to run, so call its interpreter: `sh scripts/setup.sh`. On a file or a folder, somebody set it that way. Say what is needed instead of reaching for `sudo` or `chmod`.
- **Address already in use:** something is running already, and it may be the user's. Use another port. Do not end what you did not start.
- **No space left on device:** stop. The last files may be incomplete. Tell the user how much is free (`df -h .`), and let them choose what goes.
- **Killed, out of memory:** run fewer jobs at a time (`-j 1`, `--maxWorkers=1`), and say so. Starting it again unchanged can freeze the user's machine.
- **No such file or directory, for something you can see:** look at the working directory first, then at the first line of a script. An interpreter that does not exist gives the same message.
- **It works in the user's terminal and not here:** compare `node --version`, `echo "$PATH"` and the variables it needs. The profile is not loaded here.
- **It passed before:** what changed since? Your edits, the branch, a dependency, a file outside Git, the date.
- **`note[SANDBOXED]`:** compare the path or the host with the limits it lists, see `/help sandbox`.

## Before a command that destroys
1. Print what it would touch: `ls` with the same wildcard, `git status`, `find . -name '*.log'` before you add `-delete`.
2. Write the exact paths. A variable can be empty and a wildcard can match more than you think. Auto shows the user both, every time.
3. Is it work you did not create in this conversation? Then the user decides first.
4. Does a script or a make target do the deleting? Open it. Plif reads your call and not what happens inside.
5. Is there a way back? Moving to a side folder costs nothing.

## A command from somewhere else
A line from a README, an issue or a page was written for another machine. Read each part, and leave out what this task does not need. A line that pipes a download into a shell runs code nobody here has read: show it to the user, or download the file, read it and then decide.

## The user is on this machine too
One build or test suite at a time, and no more parallel jobs than the project uses by itself. When the machine is short of memory, say so before the next heavy command. Give an experiment a folder of its own and remove it in the same command, which needs no question: `bash {"command":"d=$(mktemp -d) && cp -r fixtures \"$d\" && ls \"$d\"; rm -rf \"$d\"","timeout_ms":10000}`. Removing it in a later call brings one, because Plif no longer sees where the folder came from.
