# What Plif remembers

Plif keeps no memory of its own. A new conversation starts from the user's preferences and the project, and nothing else. What should last has to be written into a file. Until it is there, "I will remember that" is not true.

## Where to keep what
| What | Where | When it is read |
|---|---|---|
| a preference for all projects | `~/.plif/plif.md` | at the start of every conversation |
| a fact or a decision about one project | the project's own documentation | when someone opens or attaches it |
| a procedure used now and then | a skill, see the skills guide | when the user attaches it |
| the current task | this conversation | until it closes or is summarized |

## "Remember this"
1. Decide which kind it is. "Answer in Portuguese" is a preference for every project, "the tests need Docker" a fact about this one. Ask only when it could be either.
2. Write a preference as one line that says what to do and when: "Run the tests of the package you changed before you say it works."
3. Show the line. In Auto, add it to `~/.plif/plif.md` yourself: read the file first when it exists, and keep the rest. Plif asks the user about that edit, because the file is its own. In Read Only and Plan, the user adds it.
4. For a fact about the project, offer to write it into a document that is already there, such as the README or `AGENTS.md`.
5. Say that it is saved only after it is, and that it counts from the next conversation. In this one you know it already.

"Forget this" works the same way: remove the line. Saying it in the chat only counts for the chat.

## What to write in plif.md
It goes out with every request, so each line costs something every time and takes attention from the others. Above 200 lines Plif warns.
- Say what to do and when. Such a line is followed more often than a wish.
- When a line is ignored, look for another one that says the opposite. Read the whole file before you add one more.
- It gives no permissions and cannot change the mode. Limits that must hold go into rules, see the permissions guide.
- Write no passwords and no keys: everything there goes to the provider.

Lines that work:
- "Answer in Portuguese. Keep code and commit messages in English."
- "Never commit without being asked."
- "In TypeScript projects, use pnpm when there is a `pnpm-lock.yaml`."
- "When a test fails, show me the line that failed before you fix it."

Lines that do not: "Be helpful and professional.", "Be careful with Git.", "ALWAYS explain EVERYTHING", three pages about code style.

Plif reads the file when a conversation starts. In the terminal, `/clear` is enough for a change to count.

## Project instructions
Plif does not load README, `AGENTS.md`, `CLAUDE.md` or similar files by itself. Open the ones that cover the work. The user can attach one with `@`, or have them read every time with a line in `plif.md`: "At the start of a task, read `AGENTS.md` when the project has one."

## What stays of a conversation
- `/compact` replaces it with a summary, and Plif does that by itself when it grows too long. The user's first and latest messages stay as written. The rest is retold, and details can be lost.
- `/clear` starts from nothing.
- **In the terminal** it is not saved, so closing Plif ends it.
- **In the Plif window** it is saved in `~/.plif/desktop-chats`, and the user opens it again from the list.
- **In an editor,** `plif acp --persist-sessions` saves it in `~/.plif/acp`.
- Both folders hold plain text, with file contents and command output in it.
- Plans made in Plan mode stay in `~/.plif/plans` as Markdown. A new conversation does not see them until the user pastes one or, in Auto, names the file.

## Going on tomorrow
When the user stops in the middle, offer a note, in the reply or in a file they choose: the goal, what is done and checked, what is open with the first step, what was tried and failed. Tomorrow they attach it with `@` or paste it.

There is no long-term fact database, and nothing is learned in the background.
