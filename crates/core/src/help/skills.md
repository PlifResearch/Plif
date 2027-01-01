# Personal skills

A skill is a written procedure that the user attaches to a message, for work that repeats: a review routine, a release checklist, the way to write a migration. For something that always applies, `~/.plif/plif.md` is better, see `/help memory`.

## Use one
Type `@` and the name, press Tab, write the task, send. The instructions come before that message and are meant for that request. The text stays in the conversation, but it does not count for later requests on its own.

You cannot attach a skill. `session_state` lists the installed ones with their descriptions. When one fits the request, name it and let the user decide: "Your skill `review` describes this. Attach it with `@review` if you want me to follow it." Skills are attached in the terminal and in the Plif window. `plif exec` and editors have no way to attach them.

When one is attached, follow its steps in order and do its checks. The user's message says what to apply it to, and wins where the two disagree. A skill gives no permission that the mode does not give.

## Create one
One folder per skill, `~/.plif/skills/review/`, with two files. The folder name is the name to type after `@`, so keep it to letters, digits, `-` and `_`.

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
5. Write the description for the moment of choosing: what it does and when to use it.
6. Try it on a real case, and correct the step that was misunderstood.

`~/.plif` belongs to Plif, so in Auto the user is asked about each file you write there. In Read Only and Plan, give them the two files to paste.

## When one does not appear
A skill with a mistake is left out of the list without a message. Check that:
- the file is `skill.toml`, inside a folder of its own under `~/.plif/skills`;
- `name`, `version` and `startup` are there, under `[skill]`;
- `version` has three numbers, as in `1.0.0`;
- `startup` is a `.md` or `.py` file inside that same folder.

When it appears and is not followed: the text may be too general, too long, or say something else than the user's message. Shorten it, and put the most important step first.

## Python skills
A `.py` startup file runs on the user's computer when the skill is attached, and what it prints becomes the instructions. It is for skills that have to look something up first, such as the open tasks of today. It has 30 seconds. Like a `.md` file, its text may have up to 64 KiB. Auto and Bypass run it, Read Only and Plan refuse it. Neither the sandbox nor the guard covers it. Listing skills never runs them.

A skill from somewhere else is a program and a set of orders. Read both files before the user installs it, and say what they do.
