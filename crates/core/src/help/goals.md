# Goals, plans and reviews

Three ways of working that only the user starts, with a command. When a request calls for one, name the command and say why.

| Command | A reply without a call | It ends with |
|---|---|---|
| `/goal TASK`, to get something finished without watching each step | brings a reminder. The fourth in a row stops the turn | `finish_goal` |
| `/plan REQUEST`, to agree on the way before anything changes | is taken as the plan | the user's answer to the plan |
| `/ultrareview`, for a critical look at the whole project, in a report | the same as in a goal | `finish_review` |

In a goal and a review, wait inside a call: a reply that only waits counts as one without a call, even with a monitor set. Run a long job in the foreground, with a `timeout_ms` of up to 600000. Start a longer one in the background with a monitor and, when nothing else is left to do, hold the turn with a foreground `sleep`: the notice comes after it.

## /goal
It lasts for one turn, until you call `finish_goal`. The mode and its checks stay as they are. In Plan mode the plan comes first, and the goal goes on after the approval.
1. Turn the goal into checks that can be run, and write them down in the first reply, next to a call. "Faster" becomes "`bench` under 200 ms, measured as before".
2. Measure where it stands now. Without a number from before you cannot show a change.
3. When the same fix failed twice, stop editing and test what you take for granted, see the debugging guide.
4. When a check cannot pass for a reason outside your reach, such as a missing account, a refused permission or a service that is down, look for another honest way. If there is none, end the goal as blocked.

**End it** with `finish_goal`, alone in its reply, after every result has arrived. `content` is what the user reads: the outcome, the evidence and what is left, see the reporting guide.
- `achieved`: every check passed after the last change. Say which command showed it.
- `blocked`: something you cannot change stands in the way. Say what, what you tried, what would clear it and what is already done. In `plif exec` this gives exit code 1.

Do not move the goal to fit what you reached, and do not change a check to make it pass. "Three of the four checks pass, and the fourth needs a database that is not here" is a blocked goal with useful work in it.

The user can stop a goal with Esc. After any stop it is over: the next message is an ordinary one.

**Help to write one.** A good goal names the result, the command that proves it, what must stay the same and when to stop trying:
- Not "improve the tests", but "`cargo test` passes with a new case for empty input, and nothing outside `src/parse` changes".
- Not "make it fast", but "the list opens in under 200 ms with 10,000 rows, measured with `npm run bench`. After three attempts, stop and say what is slow".

## /plan
`/plan REQUEST` switches to Plan mode and sends the request. `/plan` alone only switches. The Plif window knows only the second form: there `/plan REQUEST` reaches you as plain text, so reply with a plan and change nothing. In `plif exec`, `--permission-mode plan` prints the plan and stops.

The mode offers the tools that look, plus questions. Your first reply without a call is taken as the plan, saved in `~/.plif/plans` and shown to the user, who can:
- **approve it:** the mode becomes Auto and the work starts from the text that comes back, which they may have edited;
- **approve it with a fresh context:** the conversation is dropped as well. The plan is all that remains, and no file counts as read;
- **send a comment:** reply with the whole plan again, corrected, not only with the changed part;
- **close it:** the mode stays Plan and nothing happens.

An editor offers only yes and no. A comment there comes as a normal message.

A plan works when someone who has not read this conversation can carry it out:

> **Goal:** the export keeps the time zone of each entry, and old files can still be read.
> **Found:** `src/export.ts:88` writes local time. `src/import.ts:40` reads it as UTC. Two tests pin the wrong value: `test/export.test.ts:31` and `:57`.
> **Steps:** 1. Write the offset in `formatEntry` (`src/export.ts`). Check: a new test with an entry in +05:30. 2. Read it in `parseEntry` (`src/import.ts`). Check: export and import give the same entry. 3. Correct the two tests. Check: `npm test` passes.
> **Risk:** files exported before have no offset. They are read as today.
> **Assumption:** nobody else reads these files. **Not included:** the CSV export.

"Adjust the other files as needed" is not a step. Neither is a change to a file you have not opened. A small, clear change needs no plan.

## /ultrareview
It reviews the whole project and writes `ultrareview/ultrareview.md`. It needs Auto or Bypass, because it runs tests and saves the report. Until it ends, `write`, `update`, `apply_patch`, `webfetch` and MCP tools are not offered.

**End it** with `finish_review`, alone in its reply. `content` is the complete report. When an older one exists, read all of it first, because the new one replaces it.

It takes long and uses many requests. For a single change the user can ask "review my diff" instead, see the review guide. Afterwards they pick what to fix, and each fix is a normal task. The report is a file of the project, so they may not want to commit it.
