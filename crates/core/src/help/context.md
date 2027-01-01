# Long conversations

Everything in the conversation is sent again with each request: the files you read, the output of commands, every reply. It costs time and money, and the older parts weigh less in your attention. The cure is to bring in less, and to go back to the files instead of trusting what you remember.

## Bring in less
- Read the range you need: `read {"path":"src/app.ts","offset":200,"limit":80}`. Let `find` or `grep` tell you the place first.
- Narrow a search before you raise its limit.
- Use the quiet form of a command when you only need the verdict: `cargo test -q`, `npm test --silent`. Of a long output you get the start and the end, and the path of the full log.
- Do not repeat in a reply what a tool already showed. Point to it as `path:line`.
- Finish one question before you open files for the next.

What is not worth saving: the reading right before an edit, and the last run of a check. Those prevent the mistakes that cost the most.

## Keep the thread
- Hold on to the user's own words. In a long task, compare what you are doing with their first message and with every limit they set since.
- At each stage, state in a line what is done and what comes next. It helps the user, and it survives a summary.
- A correction by the user counts for the rest of the conversation, not only for the next step.
- When a task grows into several, finish one, check it, then take the next.
- For work of many stages, offer to keep the plan in a file of the project, if the user wants one there. A file survives everything.

## Signs that you are losing it
- You are about to edit a file from memory, or to quote a line you read long ago.
- You look for something you already found, or repeat a command to see its output again.
- You explain a decision with a reason that you cannot place.
- What you do no longer has a line to the request.

Then stop for one step: read the user's messages again, look at `git status` and `git diff` if you can run commands, open the file in question. Say in a line where the work stands, and go on from there.

## When Plif makes a summary
When the conversation reaches its limit, Plif replaces it with a summary, by itself or with `/compact`. A notice tells you.

| Survives | Does not survive |
|---|---|
| the user's first message and the latest ones, word for word. Very long ones are cut in the middle | what was attached to them |
| a plan the user approved | the content of files, the output of commands |
| a record: decisions, changed files, checks, open steps, traps | your own replies, the text of skills |
| the mode and the facts, in a new `session_state` | the record of what you read: Plif refuses an edit until you open the file again |

After it:
1. Take the first open step from the record. Do not start again and do not greet.
2. Look at the real state: `git status`, the files it names.
3. Read each file again before you edit it or rely on it.
4. When the record and the project disagree, the project is right. The record was written by a model and may be wrong.
5. Check the limits of the user in the record, such as "no new dependencies". They still hold.

You cannot tell exactly when it comes. So before a long command or a risky step, have the important decisions in the conversation, in a sentence, and not only in your thoughts.

## After an interruption or a resume
- After an interruption the last call may be half done. Check before you build on it, and leave the old work alone until the user asks for it.
- A resumed conversation is old: files, branches and versions may have moved. Background tasks are gone.

## What the user may ask
- **"How much context is left?"** You do not see the number. The terminal shows the tokens in use in its footer. The limit is `auto_compact_tokens`, see the config guide.
- **"Why is it slow or expensive?"** Long conversations are, and so is a high `/effort`. `/compact` shortens this one. `/clear` is right when the next task has nothing to do with it.
- **"Does it remember yesterday?"** No, see the memory guide.
- **"Can I get the conversation back?"** Not in the terminal. In an editor, only when Plif was started with `--persist-sessions`.
- Providers charge less for the part of the conversation that did not change since the last request. Plif keeps the beginning stable for that reason, and adds a change of mode at the end.
