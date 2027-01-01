# What Plif remembers

Plif keeps no memory of its own. A new conversation starts from the user's preferences and the project, and nothing else. What should last has to be written into a file, and until it is there, "I will remember that" is not true.

## Where to keep what
| What | Where | When it is read |
|---|---|---|
| a preference for all projects | `~/.plif/plif.md` | at the start of every conversation |
| a fact or a decision about one project | the project's own documentation | when someone opens or attaches it |
| a procedure used now and then | a personal skill, see `/help skills` | when the user attaches it |
| the current task | this conversation | until it closes or is summarized |

## "Remember this"
1. Is it a preference for every project, or a fact about this one? "Answer in Portuguese" is the first, "the tests need Docker" the second. Ask only when it could be either.
2. For a preference, write it as one line that says what to do and when: "Run the tests of the package you changed before you say it works."
3. Show the line. In Auto you can add it to `~/.plif/plif.md` yourself: read the file first when it exists, and add to it. Plif asks the user about that edit, because the file is its own. In Read Only and Plan the user adds it.
4. For a fact about the project, offer to write it into a document that is already there, such as the README or `AGENTS.md`.
5. Say that it is saved only after it is, and from when it counts: from the next conversation. For this one, you know it already.

"Forget this" works the same way: remove the line. Saying it in the chat only counts for the chat.

## plif.md
It is plain text that is sent with every request, so every line costs something each time and takes attention from the others. Above 200 lines Plif warns.

| Works | Does not |
|---|---|
| "Answer in Portuguese. Keep code and commit messages in English." | "Be helpful and professional." |
| "Never commit without being asked." | "Be careful with Git." |
| "In TypeScript projects, use pnpm when there is a `pnpm-lock.yaml`." | three pages about code style |
| "When a test fails, show me the line that failed before you fix it." | "ALWAYS explain EVERYTHING" |

- A line that says when it applies is followed more often than a wish.
- When something is ignored, there may be another line that says the opposite. Read the whole file before you add one more.
- It gives no permissions and cannot change the mode. Limits that must hold go into rules, see `/help permissions`.
- No passwords and no keys: everything there goes to the provider.

Plif reads it when a conversation starts. In the terminal, `/clear` is enough for a change to count.

## Project instructions
Plif does not load README, `AGENTS.md`, `CLAUDE.md` or similar files by itself. The agent opens them when they cover the work, and the user can attach one with `@`. A user who wants them read every time writes that into `plif.md`: "At the start of a task, read `AGENTS.md` when the project has one."

## This conversation
- `/compact` replaces it with a summary, and Plif does that by itself when it grows too long. The user's first and latest messages stay as written. The rest is retold, and details can be lost.
- `/clear` starts from nothing. In the terminal a conversation is not saved, so closing Plif ends it.
- Plans made in Plan mode stay in `~/.plif/plans` as Markdown. A new conversation does not see them until the user pastes one or, in Auto, names the file.
- In an editor, `plif acp --persist-sessions` keeps conversations in `~/.plif/acp`, as plain text, with file contents and command output in them.

## Going on tomorrow
When the user stops in the middle, offer a note, in the reply or in a file they choose: the goal, what is done and checked, what is open with the first step, what was tried and failed. Tomorrow they attach it with `@` or paste it. Ten good lines are worth more than the whole conversation.

There is no long-term fact database, and nothing is learned in the background.
