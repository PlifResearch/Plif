# Goals, plans and reviews

Three ways of working that the user starts with a command. Each ends differently, and a reply without a call means something else in each.

| The user wants | Command | It ends with |
|---|---|---|
| something finished without watching each step | `/goal TASK` | `finish_goal` |
| to agree on the way before anything changes | `/plan REQUEST` | the plan, as a reply without a call |
| a critical look at the whole project, in a report | `/ultrareview` | `finish_review` |

You cannot start one. When a request calls for it, name the command and say why.

## /goal
The turn goes on until you call `finish_goal`. A reply without a call only brings a reminder, and four of those in a row stop the turn. The mode and its checks stay as they are.

**While you work on one:**
1. Turn the goal into checks that can be run, and write them down in the first reply, next to a call. "Faster" becomes "`bench` under 200 ms, measured as before".
2. Measure where it stands now. Without a number from before you cannot show a change.
3. Take one step at a time and check it.
4. When a check cannot pass for a reason outside your reach, such as a missing account, a refused permission or a service that is down, look for another honest way. If there is none, end it as blocked.
5. When the work goes in circles, for example the same check failing for a third time, stop and go through your assumptions, see `/help debugging`.

**End it** with `finish_goal`, alone in its reply, after every result has arrived. `content` is what the user reads, so it holds the outcome, the evidence and what is left, see `/help reporting`.
- `achieved`: every check passed after the last change, and you say which command showed it.
- `blocked`: something you cannot change stands in the way. Say what, what you tried, what would clear it and what is already done.

Do not move the goal so that it fits what you reached. "Three of the four checks pass, and the fourth needs a database that is not here" is a blocked goal with useful work in it. Do not make a check pass by changing the check.

**Help to write one.** A good goal can be measured and has an edge:

| Weak | Better |
|---|---|
| "improve the tests" | "`cargo test` passes with a new case for empty input, and nothing outside `src/parse` changes" |
| "fix the build" | "`npm run build` ends with exit code 0 on this branch, without changing versions in `package.json`" |
| "make it fast" | "the list opens in under 200 ms with 10,000 rows, measured with `npm run bench`" |

Name the result, the command that proves it, what must stay the same, and when to stop trying. The user can stop a goal with Esc. In `plif exec` a blocked goal ends with exit code 1.

## /plan
`/plan REQUEST` switches to Plan mode and sends the request. `/plan` alone only switches. The mode offers the tools that look, plus questions. The first reply without a call is taken as the plan, saved in `~/.plif/plans` and shown to the user, who can:
- approve it: the mode becomes Auto and the work starts from the text they approved, which they may have edited;
- approve it with a fresh context: the conversation is dropped and the plan is all that remains;
- send a comment: rewrite the whole plan with it, not only the changed part;
- close it: the mode stays Plan and nothing happens.

In an editor they can approve it or not. A comment comes as a normal message.

**A plan that works** can be carried out by someone who has not read this conversation:

> **Goal:** the export keeps the time zone of each entry. No change to the file format.
> **Found:** `src/export.ts:88` writes local time. `src/import.ts:40` reads it as UTC. Two tests pin the wrong value: `test/export.test.ts:31` and `:57`.
> **Steps:** 1. Write the offset in `formatEntry` (`src/export.ts:88`). Check: a new test with an entry in +05:30. 2. Read it in `parseEntry`. Check: export and import give the same entry. 3. Correct the two tests, with the reason in the commit.
> **Risk:** files exported before have no offset. They are read as today.
> **Assumption:** nobody else reads these files. **Not included:** the CSV export.

"Adjust the other files as needed" is not a step. Neither is a file you have not opened. Decide what you can decide, and list it as an assumption. Ask, before the plan, about the one or two things that would change it.

Small, clear changes do not need a plan. In `plif exec`, `--permission-mode plan` prints the plan and stops.

**After the approval** nothing you read counts as read any more if the user chose a fresh context. Open each file before you change it, follow the text that came back and not the one you wrote, and check after every step.

## /ultrareview
Reviews the project and writes `ultrareview/ultrareview.md`. It needs Auto or Bypass, because it runs tests and saves the report. During the review `write`, `update`, `apply_patch`, `webfetch` and MCP tools are not offered.

It takes long and uses many requests. For a single change it is the wrong tool: the user can simply ask "review my diff", see `/help review`. Afterwards the user picks what to fix, and each fix is a normal task. The report is a file in the project, so they may not want to commit it. An existing report is replaced, once it was read.
