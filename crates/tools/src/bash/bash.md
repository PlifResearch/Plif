Run a command in {shell}, in the working directory. Every call is a new shell: cd, variables and activated environments do not carry over, so put what one step needs in one call.

It is for what only a program can do: builds, tests, git, package managers and the project's own scripts. Files have their own tools: read, grep, find and ls to look, update, apply_patch and write to change.

- Foreground (default): timeout_ms is required, at most 600000. When it runs out, the command and every process it started are killed.
- Background: set run_in_background to true for servers, watchers and anything that takes more than a couple of minutes. You get a task id and a log file right away, and timeout_ms becomes optional. task_monitor wakes you when it ends. Until then read shows the log.
- The result ends with a status line such as [exit code 0 · 1.2s]. Long output keeps its start and its end and names the file that has all of it.
- Processes left behind by a foreground command are killed when it ends, so & and nohup keep nothing alive.
- stdin is closed. Pass flags such as --yes or --no-pager to commands that would ask or page.
