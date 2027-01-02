Run a command in {shell}, in the working directory. Every call is a new shell: cd, variables and activated environments do not carry over, so put what one step needs in one call.

Use it for what only a program can do: builds, tests, git, package managers, generators and the project's own scripts. Files have their own tools: read, grep, find and ls to look, update, apply_patch and write to change.

- Foreground (default): timeout_ms is required, in milliseconds, at most 600000 (120000 is two minutes). When it runs out, the command is killed. What the command started ends with it, so & and nohup keep nothing alive.
- Background: set run_in_background to true for servers, watchers and anything over a couple of minutes. You get a task id and a log file at once, and timeout_ms is optional. task_monitor wakes you when the task ends. Until then read shows the log.
- The result ends with a status line such as [exit code 0 · 1.2s]. Of output above 32 KiB you get the first 8 KiB, the last 24 KiB and the path of the full log.
- stdin is closed, so nothing can answer a prompt: pass flags such as --yes. Pagers are off.
