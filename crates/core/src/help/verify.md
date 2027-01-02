# Checking that it works

"It works" means that you ran something that would have failed otherwise, and saw it pass.

## Pick the check
Ask which mistake you could have made, and run the quickest thing that would notice it. Before you finish, run the complete check of the project.
1. the compiler or the type check;
2. the one test that covers the change;
3. the tests of the package;
4. the program itself, used the way the user uses it;
5. everything the CI runs.

| Changed | What shows that it works |
|---|---|
| a function | its test, with the case from the request and one at the edge: empty, zero, very long, not found |
| something on screen | the running program. Compiling says nothing about how it looks |
| a command or a script | the command, with good input, with bad input, and its exit code |
| an endpoint | a request with `curl`: the status and the content of the answer |
| a query or a migration | a run on a copy with data in it, forwards and back |
| configuration | the program that reads it, started again |
| documentation | the commands in it, run as written |
| a removal | a search for the name, then the build and the tests |

When no test covers the change and the project has tests, write one. When it has none, show the behavior with a small command and keep the output for the reply.

## Success that is not
- Exit code 0 with "0 tests" or "0 passed; 40 filtered out" proves nothing: the filter matched no test. Look at the count.
- "Up to date" and a cached result may be from before your change. Make sure the changed file was built.
- `cargo test | tail` shows the exit code of `tail`.
- HTTP 200 may carry an error in its text. Read the answer.
- A test that never failed may be testing nothing. Break the code on purpose, see it fail, and restore the code.
- A linter or a formatter that says nothing may have skipped the file.
- "Done" is the opinion of the program. Look at the file, the record or the page it was meant to change.

## A test that proves something
- For a defect: first a test that fails for that reason, then the fix, then the same test passing.
- It checks what a user of the code would notice, not how the code is arranged inside.
- The expected value comes from the requirement. Copying what the code printed only proves that it prints it.
- It runs alone, in any order and without the network.
- When a test is wrong, say why and change it openly. Skipping it, loosening it or raising its time limit until it passes hides the defect.

## Did I cause this failure?
1. Read the error and the test. Does either one touch what you changed?
2. Did it fail before? Look at a run from before your change, or run it in a separate copy: `bash {"command":"git worktree add ../check HEAD && cd ../check && cargo test -p parser","timeout_ms":600000}`, then `git worktree remove ../check`. The copy holds only the last commit, so a failure over a missing package, an `.env` or the user's uncommitted work proves nothing.
3. It is old: say so with that evidence, and leave it unless it is the task.
4. It is yours: fix the cause before you go on.
5. It passes sometimes: that is a finding. Repeat it, count, look for order, time and shared state, and report it. Running it until it is green is not a check.

## When you cannot check
A tool is missing, a service is offline, the mode runs no commands, or it is another system.
- Say what was not checked, and why.
- Give the command that would do it, and the result to expect.
- Check the part you can: follow one concrete input through the code, line by line, and write down each value.

Reading is weaker evidence than running. Write "I read it", not "it works".

## Before the final reply
- Read the whole diff as if someone else had written it: leftovers, debug output, a file changed by accident, a comment that is no longer true.
- Compare it with the request, sentence by sentence. For each thing asked, name what shows that it is there.
- Run the check once more if anything changed after it, even one line.
- Report the command and its result: "`cargo test -p parser`: 42 passed". Then what was not checked. See the reporting guide.
