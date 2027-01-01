Get woken by a background task that bash started. The call returns at once and the wake-up arrives later as a <notice>.

- The notice comes when the task ends or when timeout_ms passes, whichever is first, with the exit status and the end of the output.
- A task that already ended answers right away.
- Each task has one monitor: a new call replaces it. When a monitor expires the task keeps running, so arm another one to keep waiting.
- With nothing else to do, end your turn. The notice starts a new one.
- stop: true kills the task and every process it started.
