Get woken by a background task that bash started, instead of polling it. The call returns at once. A <notice> with the status and the end of the output comes when the task ends or when timeout_ms passes, whichever is first.

- With nothing else to do, end your turn. The notice starts a new one. In /goal and /ultrareview a reply without a tool call counts as idle: hold the turn with a foreground sleep instead.
- A task that already ended answers right away.
- When timeout_ms passes, the task keeps running: call again to keep waiting. A task has one monitor, and a new call replaces it.
- timeout_ms is required unless stop is true. It is in milliseconds, from 1000 to 3600000.
- stop: true kills the task and every process it started.
