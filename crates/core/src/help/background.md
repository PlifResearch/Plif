# Servers, watchers and long jobs

A command in the background goes on while you work and after your turn is over. Know two things about each one you start: how you will learn that it is ready or done, and when it will be stopped.

## Start one
`bash {"command":"npm run dev","run_in_background":true}`

You get an id such as `t1` and the path of its log.
- Use it for a server, a watcher and any job of more than a couple of minutes. A command of 30 seconds is simpler in the foreground.
- `timeout_ms` is optional here. Without it, the task runs until it ends, is stopped or the session closes.
- Do not add `&` or `nohup`. The shell would end at once, and Plif then stops everything it started.

## Wait for a job to end
Starting a task does not tell you when it ends. `task_monitor` does:

`task_monitor {"task_id":"t1","timeout_ms":900000}`

1. Start the job and call the monitor with a limit a little above what you expect, at most one hour.
2. Do other work that does not depend on it, or finish your reply. The turn may end: Plif opens a new one with a notice when the task ends.
3. The notice brings the state, the exit code, the last part of the output and the path of the log. Start from the first error, not from the last line. When it is not in that part, find it in the log with `grep`.
4. When the limit passes first, the notice says so and the task goes on. Look at the end of the log: if it moves, call the monitor again. If it does not, find out why.

Questions are not possible in a turn that a notice opened, because the user may be away. Put what they would settle into your reply.

## Use a server
1. Look whether one is running already: `curl -sS -m 3 -o /dev/null -w '%{http_code}' http://localhost:5173`. The user may have it open. If it is theirs and shows your change, use it and do not start a second.
2. Start it in the background, on a port that is free.
3. Wait until it is ready, not for a fixed time: `bash {"command":"curl -sS --retry 20 --retry-delay 1 --retry-connrefused -o /dev/null -w '%{http_code}' http://localhost:5173","timeout_ms":40000}`.
4. Read the address in the log. It may differ from the one you expected, because many servers take the next free port by themselves.
5. Use it with `curl`. `webfetch` does not open addresses of this computer.
6. Stop it: `task_monitor {"task_id":"t1","stop":true}`.

Leave it running only when the user wants it. Then name the id and the address, and say that it ends when they ask you to stop it or close Plif.

## Tests that watch
`vitest`, `jest --watch`, `cargo watch` and similar never finish. Take the form that runs once, whose exit code is the answer: `vitest run`, `jest --watchAll=false`, `cargo test`.

## When something is wrong
- **It ended at once:** read the log. The usual reasons are a missing variable, a port in use and a wrong folder.
- **The log is empty:** many programs hold back their output when nobody watches a terminal. Look for a flag such as `--verbose`, `python3 -u` or `PYTHONUNBUFFERED=1`, or check what the program does: a file that grows, an address that answers.
- **"address already in use":** a server from an earlier try, or the user's. End only a task you started, by its id. For anything else, use another port.
- **No answer, with the sandbox on:** start the server and ask it in the same command, see the sandbox guide.
- **TASK_STUCK:** it did not end within 10 seconds after the stop. Read the end of its log, then give the user its command so that they can close it.
- **TASK_UNKNOWN:** a finished task is forgotten after 30 minutes, and its log stays until the session ends. A new or resumed session has neither, so look at what the task left on disk.
- **TASK_LIMIT:** 16 at once. Stop the ones you no longer need.

## What ends a task
- `stop`, its own end or its time limit;
- the end of the session: `/clear`, another model, closing Plif;
- the user switching to Read Only or Plan, which a notice tells you;
- in `plif exec`, the end of the run, unless a monitor still waits for it.

Check what a stopped task left half done: a build folder, a lock file, a migration.

What has to outlive Plif is not a background task. Give the user the command for their own terminal, or start it with the service manager of the project, such as `docker compose up -d`, when the task asks for it.

## Long jobs on the user's computer
- Before a job of many minutes, say what it does and how long you expect it to take.
- Never run two heavy ones at once. A build and a test suite together can freeze the screen the user is working on.
- Give a job that may fail late a cheap trial first: one file, one test, ten records.

## Before you finish the turn
Go through the ids you started. Each one is either ended, watched by a monitor, or named in the reply because the user wants it to stay. In `/goal` and `/ultrareview`, wait as the goals guide says.
