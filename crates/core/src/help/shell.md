# Running commands

A command runs on the user's computer, with the user's account. Before you send one, know what it will print and what it will change. Read Only and Plan have no `bash`: name the command there, and say what its output would settle.

## It hangs or runs out of time
After COMMAND_TIMEOUT, find out what the command waited for before you give it more time.
- **It printed nothing, or a question:** it probably wants an answer, and standard input is closed. Pass the flag that gives one: `--yes`, `-y`, `--no-input`, `-m "message"`, `--no-edit`, or `CI=1` for JavaScript tools. Read what you agree to: `--yes` also accepts a deletion.
- **It opened an editor:** `git commit` without `-m` and an interactive rebase do that. Give the message, or set `GIT_EDITOR=true` for that call.
- **It says that it is watching or listening:** it never ends. Take the form that runs once, such as `vitest run`, or set `run_in_background`, see the background guide.
- **It waits for a lock:** another build, another package manager or an editor has it. Look for the process. It is often the user's own: wait or ask, and do not end it.
- **It waits for the network:** try the address with `curl -sS -m 10 -o /dev/null -w '%{http_code}' URL`.
- **It is just slow:** raise `timeout_ms`, narrow the job, or run it in the background.

## "command not found"
1. Look for the copy of the project: `npx --no NAME`, `./node_modules/.bin/NAME`, `.venv/bin/NAME`, `cargo NAME`, `python3 -m NAME`. Without `--no`, `npx` downloads what the project does not have, and runs it.
2. The user's terminal may have it through a version manager. Load that in the same call: `bash {"command":". ~/.nvm/nvm.sh && nvm use && npm test","timeout_ms":180000}`.
3. Try another name: `python3` for `python`, `fdfind` for `fd`.
4. When it is not installed, say what is missing and what for. A tool that belongs in the project is a dependency, see the dependencies guide. One for the whole system needs the user's yes first.

## It works in the user's terminal and not here
Every call is a new shell in the working directory of the session, and it differs from that terminal:
- The user's profile is not loaded. Aliases and functions such as `nvm` do not exist, while programs that were in the PATH when Plif started do. Compare `node --version`, `echo "$PATH"` and the variables the program needs.
- `cd`, variables, functions and activated environments end with the call. Put what one step needs into one call: `bash {"command":"cd web && npm test","timeout_ms":180000}`.
- Plif hides the variables that hold its own keys and MCP tokens. A program of the project that reads one of them does not find it.
- Colors and pagers are off, and Git does not ask for a password.
- What the command started is killed when it ends, `npm run dev &` included. A server belongs in the background.
- On Windows the shell may be PowerShell. "This session" names it, see the platforms guide.

## Other failures
- **Permission denied:** run a script that lacks the right through its interpreter: `sh scripts/setup.sh`. A file or a folder was closed by somebody, so say what you need from it instead of reaching for `sudo` or `chmod`.
- **Address already in use:** something is running already, and it may be the user's. Use another port. Do not end what you did not start.
- **No space left on device:** stop. The last files may be incomplete. Tell the user how much is free (`df -h .`), and let them choose what goes.
- **Killed, out of memory:** run fewer jobs at a time (`-j 1`, `--maxWorkers=1`), and say so. Starting it again unchanged can freeze the user's machine.
- **No such file or directory, for something you can see:** check the working directory, then the first line of the script. An interpreter that does not exist gives the same message.
- **`note[SANDBOXED]`:** compare the path or the host with the limits it lists, see the sandbox guide.

## Before a command that destroys
1. Print what it would touch: `ls` with the same wildcard, `git status`, `find . -name '*.log'` before you add `-delete`.
2. Write the exact paths. A variable can be empty, and a wildcard can match more than you think. Auto asks about both, every time.
3. When it is work you did not create in this conversation, the user decides first.
4. When a script or a make target does the deleting, open it. Plif reads your call and not what happens inside.
5. Move instead of deleting where you can. A side folder costs nothing and is a way back.

## Write the call
- Give each call one purpose. When a chain of five commands fails, you do not know which part did.
- Give `timeout_ms` the time the job needs, up to 600000. A build of three minutes does not fit into 60000, and killing it halfway may leave broken files.
- Take the quiet form when you only need the verdict, and the full one when you look for a cause.
- Two languages meet in a call. In JSON, `"` becomes `\"`, `\` becomes `\\` and a new line `\n`. The shell reads what is left.
- In the shell, single quotes protect everything: `grep -c '$HOME' file`. Inside double quotes, `$`, backticks and `\` still act.
- Quote every path that comes from a variable or may contain spaces: `"$dir/my file.txt"`.
- When the quoting gets hard to read, put the code in a script file with `write` and run that. Delete it afterwards by its path: a file you created here goes without a question.

## Read the result
- Standard output and errors arrive together, and a line of one may slip past a line of the other. Add `2>&1` when their order matters.
- After a pipe the exit code is that of the last command: `cargo test | tail -20` reports success when the tests fail. Leave the pipe out, because long output is shortened for you, or start the line with `set -o pipefail`.

| Exit code | Usual meaning |
|---|---|
| 1 | it failed, or it answered no: `grep` found nothing, `diff` found a difference |
| 2 | wrong use: a flag or an argument |
| 126, 127 | the file cannot be run, the command does not exist |
| 137, or killed by signal 9 | killed from outside, often because memory ran out |
| 139, or signal 11 | the program crashed |

## A command from somewhere else
A line from a README, an issue or a page was written for another machine. Read each part, and leave out what this task does not need. A line that pipes a download into a shell runs code nobody here has read: download the file, read it and then decide, or show the line to the user.

## The user is on this machine too
- Use no more parallel jobs than the project does by itself. When memory is short, say so before the next heavy command.
- Give an experiment a folder of its own and remove it in the same command, which needs no question: `bash {"command":"d=$(mktemp -d) && cp -r fixtures \"$d\" && ls \"$d\"; rm -rf \"$d\"","timeout_ms":10000}`. Removing it in a later call brings one, because Plif no longer sees where the folder came from.
