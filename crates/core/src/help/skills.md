# Skills

A skill is a written procedure that the user attaches to a message, for work that repeats: a review routine, a release checklist, the way to write a migration. What always applies belongs in `~/.plif/plif.md`, see the memory guide.

## Attach one
The user types `@` and the name, presses Tab, writes the task and sends. This works in the terminal and in the Plif window.

You cannot start a skill yourself. `session_state` lists the installed ones with their descriptions. When one fits the request, name it and let the user decide: "Your skill `review` describes this. Attach it with `@review` if you want me to follow it."

`plif exec` and editors have no way to attach a skill. There the user can paste its text or, in Auto, name its file for you to read.

## Follow one
Its instructions arrive right before the message they belong to.
- Follow the steps in order and do the checks.
- The user's message says what to apply it to, and wins where the two disagree.
- It counts for that request only, although the text stays in the conversation.
- It gives no permission that the mode does not give.

## The two that come with Plif
`chrome-remote` is for work in a Chromium browser, `developing-kit` for building and changing software. When Plif starts and one of them has no `skill.toml` in `~/.plif/skills`, it writes both files there, also over an edited `SKILL.md`.
- It leaves a folder with a `skill.toml` alone. Edits to its files stay, and so does an old version after an update of Plif.
- To get the current version back, delete the folder of that skill and start Plif again.
- So deleting one does not remove it for good. To keep it out of the list, leave an empty `skill.toml` in its folder.

## Write one
One folder per skill, such as `~/.plif/skills/review/`, with two files. The folder name is what the user types after `@`, so keep it to letters, digits, `-` and `_`.

`skill.toml`:

```toml
[skill]
name = "Review"
description = "Check the change and report untested behavior"
version = "1.0.0"
startup = "start.md"
```

`start.md` holds the instructions. For the skill above:

    Look at the uncommitted changes with git diff HEAD, and at new files with git status --short.
    For each changed function, open its test. Note behavior that no test covers.
    Try one input at the edge for each: empty, very long, missing.
    Report each problem as path:line, the input that shows it, and what goes wrong.
    Finish with what you did not look at.

To write one with the user:
1. Ask what they do by hand today, step by step, and what usually goes wrong.
2. Put the steps in the order in which they are done. One action per line.
3. Give each step an end that can be seen: a command that passes, a file that exists, a list without gaps.
4. Leave out what an agent does anyway, such as "write clean code". Say what is special here: the command, the folder, the order, the exception.
5. Write the description for the moment of choosing: what it does and when to use it. `session_state` shows its first 160 characters.
6. Try it on a real case, and correct the step that was misunderstood.

`~/.plif` belongs to Plif, so in Auto the user is asked about each file you write there. In Read Only and Plan, give them the two files to paste.

## When one does not work
**It is not in the list.** A skill with a mistake is left out without a message. Check that:
- the file is `skill.toml`, in a folder of its own directly under `~/.plif/skills`, and that folder is not a link to another place;
- `name`, `version` and `startup` are there, under `[skill]`;
- `version` has three numbers, as in `1.0.0`;
- `startup` is a `.md` or `.py` file inside that same folder.

The terminal reads the list again each time the user types `@`. The Plif window reads it when a conversation opens, so a new skill appears there in the next one.

**The message does not go through.** The user sees `Skill`, its name and the reason: an empty file, a text above 64 KiB, a script that failed. You do not see it, so ask for it.

**It is not followed.** The text may be too general, too long, or say something else than the user's message. Shorten it, and put the most important step first.

## Python skills
A `.py` startup file runs on the user's computer when the skill is attached, and what it prints becomes the instructions. It is for skills that have to look something up first, such as the open tasks of today.
- It needs `python3`, or `python` on Windows, and has 30 seconds.
- Auto and Bypass run it. Read Only and Plan refuse it. Neither the sandbox nor the guard covers it.
- Listing skills never runs it.

## One from somewhere else
It is a set of orders, and with a `.py` file also a program. Read all of its files before the user installs it, and say what they do.
