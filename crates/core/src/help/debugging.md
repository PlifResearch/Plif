# Finding the cause

Fix a failure when you can say in one sentence why it happens, with the line that causes it and the input that triggers it. Until then you are looking for the cause, and editing the code only adds a second unknown.

## The way in
1. **Write down the symptom exactly:** what was done, what was expected, what happened, with the original message.
2. **See it happen.** Find the smallest command that shows it: one test, one request, one input. When you cannot make it fail, you cannot know later that it stopped.
3. **Read the first error.** The ones after it are usually its consequences. In a stack trace, open the line of this project that is nearest to the error: `find {"path":"src/cart.ts:88:14"}`. Most languages print it at the top, Python at the bottom.
4. **Follow the value backwards.** Where does the wrong value appear, who passed it, who computed it? Stop at the first place where it is already wrong.
5. **Say the cause and test it.** "`total` is a string because the form sends text." What else would be true if that were right? Check that.
6. **Fix it there,** not where it hurts. Run the case that failed, then the tests around it.

In Read Only and Plan you can do 1, 3, 4 and part of 5. For the rest, give the command and what its answer would settle.

## The same fix failed twice
Stop editing.
1. Take both attempts back, so that you look at the original failure again.
2. Read the first error once more, word for word.
3. Write down what you have been taking for granted. The cause is usually among those points, because you did not check them.
4. Test the one that is cheapest to test.
5. When nothing is left, stop. Tell the user what you excluded and how, what you still suspect, and which fact would decide it: a log from their side, an account, the exact input.

## Choosing what to test first
List two or three possible causes, and for each one the cheapest observation that would rule it out. Start with the cheapest. One that excludes half of the causes is better than ten that agree with your favorite.

Change one thing at a time. When two changes make the failure go away, you do not know which one did it, and the other stays in the code for no reason.

## Assumptions that are often false
- **This file is the one that runs:** put a mistake or a print there and see whether anything changes.
- **The build contains my change:** look at the time of the output file, or build that one package from nothing.
- **The server was restarted:** look at the log, the process, a new value in the answer.
- **This version is installed:** look at `npm ls NAME`, `pip show NAME`, the lock file.
- **The setting is read:** print it where it is used. Another file or a variable may win.
- **The function gets what its name says:** print the arguments at the start.
- **The test runs:** look at the count in the output, and whether it fails when you break the code.
- **The data is clean:** look at the real record: empty, very long, another encoding, a time zone.

## Situations
- **A change has no effect.** Something else runs: a compiled copy, another folder, a cached page, an installed version instead of the local one. Find what runs before you change more code.
- **It fails only sometimes.** Repeat it and count: `for i in $(seq 20); do CMD || echo failed; done`. Then vary what could decide it: the order of the tests, one worker instead of many, a fixed seed, the clock, the network, data left behind by another test. A longer pause hides a race and does not fix it: wait for the condition itself.
- **It works here and fails in the CI, or the other way round.** Compare versions, the system, capital letters in file names, time zone and language, variables, files that Git ignores, and whether the build starts from nothing.
- **It worked yesterday.** `git log --oneline -15` and the changes in the lock file show what moved. Git does not show a file outside it, a variable, a service or the date. With many commits, `git bisect` finds the one: run it in a separate worktree, so that the user's folder stays as it is.
- **It is slow.** Measure before you change anything, with a number you can compare: a timer around the step, the profiler of the language, the query plan. Then measure again in the same way.
- **It hangs.** Look at where it stands: the stack of the process (`py-spy dump`, `jstack`, a debugger), an open connection, a lock. Two things that wait for each other never print an error.
- **The message is misleading.** Search for its text in the code: `grep {"pattern":"Something went wrong","literal":true}`. The place that prints it often swallowed the real error. Show that one first.
- **The defect is in a dependency.** Prove it with a few lines that use only that package. Look for the version that fixes it before you write a workaround, and say which one it is.

## Traces you leave
Mark each print and temporary file with one word that you can search for, such as `PLIFDEBUG`, and search for it before you finish. Print no secrets or personal data, and leave no logging that a user of the program would see.

## The fix
- Put it where the wrong value is born. An extra check at the end, a retry, a wider catch or a default value hides the next failure as well.
- Add a test that fails without it, when the project has tests.
- Look for the same mistake nearby. Fix those places only when the task covers them, and otherwise name them.
- Say the cause in the reply: "The cache key left out the language, so the first visitor decided it for everyone."

## When the cause stays unknown
A reduced symptom without a cause is not a fix. Say what you know, how sure you are, and what you would look at next. When the user needs relief now, offer the workaround by that name, with what it costs.
