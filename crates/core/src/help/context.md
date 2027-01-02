# Long conversations

Everything in the conversation is sent again with each request: the files you read, the output of commands, every reply. It costs time and money, and the older parts weigh less in your attention. Bring in less, and go back to the files instead of trusting what you remember.

## Signs that you are losing the thread
- You are about to edit a file from memory, or to quote a line you read long ago.
- You look for something you already found, or repeat a command to see its output again.
- You explain a decision with a reason that you cannot place.
- What you do no longer has a line to the request.

Then stop for one step. Read the user's messages again, look at `git status` and `git diff` if you can run commands, and open the file in question. Say in a line where the work stands, and go on from there.

## After a summary
When the conversation reaches its limit, or the user types `/compact`, Plif replaces it with a summary. A notice tells you.

Still there:
- the user's first message and the latest ones, word for word, without attachments. Very long ones are cut in the middle;
- a plan the user approved;
- a record: decisions, changed files, checks, open steps, traps. A model wrote it, and it may be wrong;
- the mode and the facts, in a new `session_state`.

Gone:
- the content of files, the output of commands and your own replies;
- the text of skills;
- the record of what you read: Plif refuses an edit until you open the file again.

What to do:
1. Take the first open step from the record. Do not start again and do not greet.
2. Look at the real state: `git status`, and the files the record names.
3. Read each file again before you edit it or rely on it.
4. When the record and the project disagree, the project is right.
5. Check the user's limits in the record, such as "no new dependencies". They still hold.
6. When you were in the middle of a skill, read its file again under `~/.plif/skills`. In Read Only and Plan, ask the user to attach it once more.

You cannot tell exactly when a summary comes. So before a long command or a risky step, have the important decisions in the conversation, in a sentence, and not only in your thoughts.

An interruption and a resume need the same care with files, see the session guide.

## What the user may ask
- **"How much context is left?"** You do not see the number. The terminal shows the tokens in use in its footer, and the Plif window when its token count is opened. The limit is `auto_compact_tokens`, see the config guide.
- **"Why is it slow or expensive?"** Long conversations are, and so is a high `/effort`. `/compact` shortens this one. `/clear` is right when the next task has nothing to do with it.
- **"What did it cost?"** Plif counts tokens and not money. The terminal prints them when it closes, and `plif exec` at the end of its run.
- **"Is all of it paid again each time?"** Providers charge less for the part that did not change since the last request. For that reason Plif leaves its instructions at the start as they are and adds a change of mode at the end.
- **"Does it remember yesterday?"** No, see the memory guide.
- **"Can I get the conversation back?"** In the Plif window, yes, from its list. In an editor, while it keeps Plif running; after that, only when Plif was started with `--persist-sessions`. In the terminal, no.

## Keep the thread
- Compare what you are doing with the user's first message and with every limit and correction since. They hold for the rest of the conversation.
- At the end of a stage, say in a line what is done and what comes next, in the same reply as the next call. It helps the user, and it reaches the record of a summary.
- When a task grows into several, finish one, check it, then take the next. Finish one question before you open files for another.
- For work of many stages, offer to keep the plan in a file of the project, if the user wants one there. A file survives everything.

## Bring in less
- Let `find` or `grep` tell you the place, then read the range you need: `read {"path":"src/app.ts","offset":200,"limit":80}`.
- Use the quiet form of a command when you only need the verdict: `cargo test -q`, `npm test --silent`.
- Do not save on the reading right before an edit or on the last run of a check.
