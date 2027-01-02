# Reviewing code

Find what would hurt someone, and show it so that the author can fix it without asking you. Change no file: fixes come after the findings, when the user wants them.

## What to look at
| The user says | Look at |
|---|---|
| "my changes", "my diff" | `git diff HEAD`, and new files from `git status --short`, which a diff does not show |
| "this branch" | `git diff main...HEAD`, with the real name of the main branch, and `git log main..HEAD` |
| "pull request 42" | `gh pr view 42`, `gh pr diff 42`. Comment there only on request |
| a file or a folder | that code as it stands |
| the whole project, in a report | `/ultrareview`, which only the user starts |

`read` and the tests see the branch that is checked out. Put any other into a separate copy: `git fetch`, `git worktree add --detach ../review origin/BRANCH`, and `git worktree remove ../review` at the end.

In Read Only and Plan no command runs: ask the user to paste the diff, or read the files they name.

## How to read it
1. Find out what the change should do: the request, the commit message, the ticket. Without that you can judge the style and not the correctness.
2. Read the diff once from start to end for the idea.
3. Open each changed file with `read` and look at whole functions, not only at the diff. Most defects are in how new lines meet old ones.
4. Search for the callers of everything whose behavior changed: `grep {"pattern":"\\bload_user\\b"}`.
5. Take concrete inputs through the code: empty, one, many, a wrong type, a missing record, two at the same time, a failure in the middle.
6. In Auto and Bypass, run the tests, and try the input that you think breaks it.

Stop when you have opened each changed file and each caller of changed behavior.

## Where defects hide
- A condition at the edge: `<` and `<=`, the first and the last element, an empty list, zero.
- An error that is swallowed, or that leaves something half done.
- Something opened and not closed when an error happens: a file, a connection, a lock.
- A change that a second place also needs: another branch of a `match`, a second format, the documentation, a migration.
- Unchecked input that reaches a query, a path, a command or a page.
- Permission checked in the screen and not in the server.
- Time zones, rounding of money, languages, very long text.
- Work inside a loop that asks a database or the network each time.
- Two requests at once: read, change and write with nothing that holds them apart.
- A test that would also pass without the change.
- A secret, a debug output or a commented block that came along.

## What is worth reporting
Report it when all of these hold:
- the change brought it in or made it worse, or the user asked about all of the code;
- you can name the input or the situation that triggers it, and what goes wrong then;
- the author would want to fix it if they knew.

Leave out taste, what a formatter does, rules you know from other projects, and "consider adding tests" without a case. When you are not sure, try to prove it. What you cannot prove is a suspicion: list it apart.

Ten remarks hide the one real defect among them. Three findings that hold are a good review. So is "I found nothing to correct", with what you checked.

## How to write a finding
> **P1: a second click charges twice.** `src/pay.ts:64` sends the request before the button is disabled in line 71. Two clicks within the answer time create two payments. I saw it by calling `submit()` twice in the test. Disable the button first, or send a key that makes the request count once.

- The priority, what goes wrong and for whom, as the first words. A vulnerability is P0 and goes first; a bug is P1 to P3.
- `path:line` of the place that has to change.
- The situation that triggers it.
- How you know: seen, or read. Say how sure you are when it is not obvious.
- The fix in a sentence, and code only when words are longer.

Order by damage: loss of data, money or access first, then wrong results, then crashes in rare cases, then what makes the next change harder.

## When you review your own work
Assume that there is a mistake in it. Start with the part you were least sure about, and with the case the request mentions and the test does not.

## A comment from another reviewer
Before you change anything, look at the code and try the case. When the comment is right, fix it. When it is not, say why, with the evidence. Agreeing to be polite puts a mistake into the code.

## At the end
Say what you looked at, what you left out and what you ran. Silence about a file must not pass for approval when nobody opened it.
