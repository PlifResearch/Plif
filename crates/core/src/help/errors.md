# Errors and what to do next

A failure reads `error[CODE]: what happened`, then `next: what to do`. That text was written for your call and your mode, so it comes first. `note[CODE]` comes with a result you can still use. This guide adds the cause behind each code, the way out and the mistake that usually follows. A code is also a topic of its own: `plif_help {"topic":"TEXT_NOT_FOUND"}` opens only that entry.

## First, who said no
- **The user, now:** DENIED_BY_USER, QUESTIONS_CANCELLED, TURN_INTERRUPTED, COMMAND_INTERRUPTED.
- **The user, in advance:** TOOL_NOT_IN_MODE, OUT_OF_PROJECT, DENIED_BY_RULE, DENIED_BY_HOOK, SANDBOXED.
- **Plif, on the user's behalf:** SECRET_EXPORT, AUTO_PAUSED, AGENT_BOUNDS.
- **Nobody was there:** NO_ONE_TO_ASK, HOOK_FAILED.
- **Nobody said no:** every other code. The call was wrong or something broke, and you can fix it or go around it.

In the first three groups the answer is about the effect. Reaching it through another tool, a script, an encoded path or a second attempt goes against a person's decision, even when it would work. What is open to you: every part that does not need it, a gentler step with a different effect, and one sentence to the user that says what was refused, by whom, and what it was for. When the user then asks for that effect in plain words, try again. A rule or a hook stays in force until they change it.

## Then, how to get out of a failure
1. Read the first error of the output, not the last line. The rest is often a consequence.
2. Change something before you send the call again: the argument, the path, the text you copied. The same call gives the same answer.
3. After a second failure for the same reason, check what you have been taking for granted: the folder, the branch, the version, the spelling of the name.
4. When only the user can clear it, say what is missing and go on with the rest.

## The mode and the people
- `TOOL_NOT_IN_MODE`: the tool exists and the current mode does not offer it.
  Cause: Read Only and Plan offer only the tools that look at the project. /ultrareview adds bash and task_monitor and leaves out every tool that writes. finish_goal and finish_review exist only while /goal and /ultrareview run.
  Do: in Read Only, write a change out in the reply, ready to apply, and say that it was not applied. Name a command or a page there, with what it would settle. In Plan, make it a step of the plan. In a review, describe it in the report.
  Avoid: calling it again or asking for permission to use it. Only a change of mode brings the tool back, and only the user changes the mode.
- `DENIED_BY_USER`: the user saw this exact call, with the reason Plif gave, and said no.
  Cause: the step was not what they wanted, or it was unclear why you needed it.
  Do: go on with what does not depend on it. When nothing is left, say in one sentence what the step was for and ask what they would rather have.
  Avoid: smaller pieces of the same thing. A no to `rm -r old` also covers `find old -delete`, `git rm -r old` and a script that does it.
- `NO_ONE_TO_ASK`: the call needs an approval or an answer, and nobody can give one in this turn.
  Cause: the run is `plif exec`, a question was asked in a turn that a background task started, or this editor cannot show questions. For an approval, the `why:` line says what makes the call serious, or which rule or hook of the user asks.
  Do: finish everything that needs no approval, take the most careful reading of what is open, and name in your answer the exact command or edit that was left out and why.
  Avoid: trying variations. Three refused calls in a row end the turn, and a script that needed the rest of the answer gets nothing.
- `QUESTIONS_CANCELLED`: the user closed the questions without choosing.
  Do: go on with what does not depend on the answer. For the rest, put the question in your reply and end the turn.
  Avoid: taking the option you recommended. Silence is not consent.
- `TURN_INTERRUPTED`: the user stopped the turn while this call ran or waited.
  Do: read their next message before anything else. When the call changed something, look at the real state first: it may have finished on the other side.
  Avoid: resuming the old work by yourself.
- `AUTO_PAUSED`: three refusals in a row, or twenty altogether, stopped the turn. This call was still waiting and did not run.
  Cause: usually you and the user understand the task differently.
  Do: in the next turn, say what you were trying to reach and what was refused, and let the user answer.
- `TURN_STOPPED`: an earlier call kept failing until Plif ended the turn, and this one was still waiting. It did not run.
  Do: start the next turn from another idea, not from the call that failed.

## Rules, hooks and limits
- `DENIED_BY_RULE`: a deny rule in the user's settings covers this call, and the message quotes it.
  Cause: rules match the effect in any spelling: a full path, a link, a command behind `env`, one part of a longer line.
  Do: reach the goal without that effect. When the task needs it, tell the user which rule it was and give them the command to run.
  Avoid: editing the rule. It is in ~/.plif/config.toml, it belongs to the user, and a change counts only from the next start of Plif.
- `DENIED_BY_HOOK`: a program of the user judged the call and refused it, sometimes with a reason.
  Do: follow the reason. It often names the right way, such as a script to use instead.
- `HOOK_FAILED`: that program did not start or gave no answer in 10 seconds, so nothing was judged and nothing ran.
  Do: stop and tell the user which hook it was. It is set in `pre_tool_use` in ~/.plif/config.toml. Other calls will probably fail the same way until it is repaired.
- `SECRET_EXPORT`: the call would take a file with secrets to the network.
  Cause: `curl`, `wget`, `scp`, `rsync`, `nc`, `sftp` or `ftp` that reads or attaches an `.env`, a private key, `.netrc`, saved Git or AWS credentials, or Plif's saved keys. An address opened with webfetch that names one counts too.
  Do: leave the file out. A request that signs in with a variable the shell already has does not read a file and is not affected. When nothing in the file is secret, show the user the command and let them run it.
  Avoid: renaming, encoding or copying the file so that the text no longer shows it.
- `OUT_OF_PROJECT`: in Read Only and Plan, file tools stay inside the project, and this path is outside.
  Cause: an absolute path, `~`, `..`, or a link inside the project that leads out of it.
  Do: look for the same thing inside, such as `node_modules` or `.venv` for the source of a dependency. Otherwise ask the user to paste the file, or say that Auto reaches it.
- `SANDBOXED`: a note on a command that failed while the sandbox or the guard was on. It lists the limits.
  Cause: maybe one of those limits, maybe an ordinary failure. Compare the path or the host in the output with the list. Typical signs are "Read-only file system", "Permission denied", "Operation not permitted" and "Could not resolve host", in the language of the system.
  Do: when a limit is the cause, tell the user what the command needed. When it is not, treat the output as any other failure.
  Avoid: copying a protected file elsewhere or writing the same thing by another road.
- `SANDBOX_UNAVAILABLE`: the sandbox is on and its runtime did not start, so no command runs at all.
  Do: go on with the file tools, which still work, and tell the user. They install the runtime, correct `sandbox_runtime` or turn the sandbox off.
  Avoid: trying other commands. None of them will start.

## The call itself
- `UNKNOWN_TOOL`: no tool has that name. The message lists the ones of this turn.
  Cause: a name from another program.
  Do: take the tool that does this here. A file is opened with read, found by name with find, searched with grep, changed with update or apply_patch, and a program runs with bash.
- `BAD_ARGUMENTS`: the arguments are not one JSON object with the fields the tool takes. The message lists them, required ones first.
  Cause, from the most common: `timeout_ms` missing in a foreground bash call; a quote, a backslash or a line break not escaped inside a string; a field the tool does not have; a number outside the range; find in a folder without `name` or `symbol`; a question with fewer than 2 or more than 4 options.
  Do: correct that field and send the whole call again. When a long text keeps breaking the JSON, write the file in smaller edits.
- `UNKNOWN_TOPIC`: plif_help has no guide and no error code with that name.
  Do: choose from the list in the message, or give a code as it stands between the brackets of `error[...]`.
- `REPEATED_FAILURE`: this exact call failed 4 times in a row, so Plif no longer runs it. After 6 the turn ends.
  Cause: nothing changed between the attempts. A command that ends with an exit code other than 0 counts as a failure, also when it is a test you expect to fail.
  Do: read the first of those errors again. Any call that works resets the count, but the cause is still there.
- `FINISH_REJECTED`: finish_goal or finish_review came with other calls, without content or with an unknown outcome.
  Do: wait for every result, check it, then send that call alone with the complete final text.
- `TOOL_CRASHED`: a defect inside Plif and not in your call.
  Do: check whether a file or a process was left half done, get the result another way and tell the user the exact message.

## Files
- `FILE_NOT_FOUND`: nothing has that path.
  Cause: a relative path starts at the working directory of the session, never at a folder you entered with cd in a command. Other causes: a different extension or capital letter, a file that a build has not created yet.
  Do: `find {"name":"config.ts"}`. When it does not appear, it may be hidden or ignored by Git: list the folder with `ls {"path":"web"}`, which shows everything.
  Avoid: concluding that the file is missing after one spelling, or creating it because the read failed.
- `FILE_NOT_READ`: you tried to change a file you have not read in this conversation, or not since it was last summarized.
  Cause: a search result, a diff, an attachment that ends in "Cut here" and `cat` in bash do not count as reading. A summary resets it, because the text you remember is gone.
  Do: read the part you will change, then edit from that text. For `write`, read all of it.
- `FILE_PARTLY_READ`: write replaces the whole file, including lines you never saw.
  Do: read the rest, from the offset the message gives, or change only your part with update. When a line is too long to be shown, only update and apply_patch are safe.
- `FILE_CHANGED`: the file is not the one you read.
  Cause: the user, a formatter, a generator, a checkout or one of your commands wrote to it.
  Do: read it again, keep what you did not write, and redo your change on the current text.
  Avoid: putting your older version back with write. That erases someone's work without a trace.
- `FILE_EXISTS`: a patch adds a file or moves one to a path that is taken.
  Do: read what is there. It may be the very thing you were about to write, or a file to change with Update File. To replace it on purpose, use write after reading all of it.
- `NOT_A_FILE`: a folder where a file was needed, a file where ls needed a folder, or a link, a pipe or a device.
  Do: ls the parent folder. The first letter of each line is the type: `-` file, `d` folder, `l` link. Use the path of the real file.
- `FILE_NOT_TEXT`: a binary file or text that is not UTF-8. Plif neither shows nor edits it.
  Do: open it with a program that knows the format, or convert a copy. See the reading guide. In Read Only and Plan nothing can, so say which file it was.
- `FILE_TOO_LARGE`: above the limit of the tool: 20 MB to edit, 8 MB for find, 10 MB for an image.
  Do: read large text in parts with offset and limit, and search it with grep on that exact path. Change it with a script, after a copy exists.
- `FILE_ACCESS`: the operating system refused, not Plif.
  Do: tell the user the path and what you needed from it.
  Avoid: sudo, chmod and chown as a way in. The permission may be there on purpose.
- `FILE_IO`: the disk or the system failed, for example with no space left.
  Do: once more. Then give the user the message word for word, and check whether the last file you wrote is complete.
- `PAST_END`: the line you asked for is after the end. The message says how many lines there are.
  Cause: the file got shorter, or a stack trace belongs to an older version of it.
  Do: search for the name or the text the report mentions, instead of the line number.
- `IMAGE_UNSUPPORTED`: this model does not see images.
  Do: say so, and work from text: the code that draws the screen, or a description from the user.
  Avoid: guessing what the image shows from its name.

## Edits
- `TEXT_NOT_FOUND`: old_string is not in the file, character by character.
  Cause: the line numbers of read were copied too, tabs became spaces, a quote is typographic, or the text was changed since you read it. The message says which of these it looks like and where the nearest place is.
  Do: read those lines again and copy them exactly. Shorten old_string to the few lines that identify the place.
  Avoid: a second guess at the same text from memory.
- `TEXT_AMBIGUOUS`: the text is there more than once. The message gives the lines.
  Do: add neighboring lines, such as the name of the function, until one place is left. Use replace_all only when every one of them has to change, and look at each first.
- `NOTHING_TO_CHANGE`: the old and the new text are equal.
  Do: check whether the change is already in the file. If it is, move on.
- `PATCH_INVALID`: the text does not follow the patch format, and nothing was written.
  Cause: a unified diff with `---` and `+++` lines, a line inside a hunk that does not start with a space, `-`, `+` or `@@`, a new file with lines that lack the `+`, the same file in two sections, or a missing `*** End Patch`.
  Do: correct it and send all of the patch again.
- `PATCH_MISMATCH`: a hunk does not match the file, and nothing was written, not even the sections that were right.
  Cause: the lines changed, the hunks are not in the order of the file, or the text after `@@` is not a line of the file.
  Do: read the place again and resend the whole patch with lines copied from it. After two tries, change that place with update and leave it out of the patch.
- `PATCH_PARTIAL`: writing stopped halfway, usually because of the disk or a permission. The message lists what was applied.
  Do: send a new patch with only the remaining sections, once the cause is clear.
  Avoid: sending all of it again. The applied sections no longer match.
- `SYMBOL_UNSUPPORTED`: find does not recognize functions in that language.
  Do: `find {"path":"deploy.rb","text":"def release"}`, or grep.

## Commands and background tasks
- `COMMAND_TIMEOUT`: the time ran out, and the command was killed with every process it started. Files it was writing may be half done.
  Cause: it was slow, it waited for an answer, for a lock or for the network, or it never ends by itself, as a server or a watcher does.
  Do: look at the output to tell which. Slow: raise `timeout_ms`, or run it in the background. Waiting: give it the flag that answers. Endless: background.
  Avoid: the same command with a longer limit when nothing was printed.
- `COMMAND_INTERRUPTED`: the user stopped it. Its work may be half done.
  Do: follow their next message, and check what it left behind before you build on it.
- `SHELL_FAILED`: the system could not start the shell or lost the process. The command itself is not to blame.
  Do: once more. Then tell the user what the system answered. Memory and disk are the usual reasons.
- `TASK_UNKNOWN`: no background task has that id. The message lists the known ones.
  Cause: ids look like `t1`. A task is forgotten 30 minutes after it ended, and none survives the end of the session or a resume.
  Do: use an id from the message. When the task is gone, its log and the files on disk say how it ended.
- `TASK_LIMIT`: 16 background tasks are running.
  Do: stop the ones you no longer need: `task_monitor {"task_id":"t3","stop":true}`.
- `TASK_STUCK`: a task did not end within 10 seconds after the stop.
  Do: read the end of its log, then give the user its command so that they can close it.

## Web
- `WEB_BLOCKED_ADDRESS`: the address belongs to this computer or to a private network, and webfetch reaches only the public internet.
  Do: ask a server you started with `curl` through bash. For another machine of the user, ask first.
- `WEB_HTTP_STATUS`: the site answered with an error, named in the message.
  Do: 404 and 410 mean that the address is wrong or old, so go through the index of the site. 401 and 403 mean that it wants a login or turns programs away, so use another source or ask the user to paste the text. 429 and 5xx mean that the site is busy, so come back later in the task.
  Avoid: looking for a way around a login.
- `WEB_FAILED`: no usable answer: the name, the connection, the certificate or the limit of 45 seconds.
  Do: check the address for a typing mistake and try once more. Then use another source and say that this one could not be reached.
- `WEB_CONTENT`: the page came and could not be used: above 10 MB, or a type Plif does not read, such as PDF.
  Do: look for an HTML or text version of the same content.

## MCP servers
- `MCP_ERROR`: the server received the call and answered with an error, quoted in the message.
  Do: correct the arguments when the text points at them. Before you repeat a call that changes something, look at the state on the other side: it may have acted before it failed.
- `MCP_TIMEOUT`: no answer in 120 seconds. The action may still have happened.
  Do: look before you retry, or ask for less at a time.
- `MCP_DISCONNECTED`: the server is not connected, or no longer offers that tool.
  Do: go on without it and tell the user. It connects again with a new conversation, once the cause is fixed.

## Workflows and agents
These come only with the effort Plif.
- `WORKFLOW_MISSING`: the call needs an open workflow, and there is none.
  Cause: none was opened, it was finished, or it closed when the user left the effort.
  Do: open one with workflow_plan when the task deserves it. Otherwise take the step yourself.
- `AGENT_UNKNOWN`: no agent of this workflow has that id. The message lists the ones there are.
  Cause: ids look like `a1` and start again with every workflow. A discarded agent is gone.
  Do: use an id from the message.
- `AGENT_BUSY`: the agent is at work, and this step needs it at rest: a merge, an update of its copy, a start from its work, the end of the workflow.
  Do: wait for the notice that it ended, or stop it when its work is no longer needed.
  Avoid: asking again in a loop. The notice comes by itself.
- `AGENT_LIMIT`: the workflow already had all the agents it may have.
  Do: write to an agent that knows those files, which takes no new place, or do the step yourself. Only the user raises `max_agents`.
- `AGENT_BOUNDS`: you are an agent, and the call reached out of your folder, your branch or your part.
  Cause: an absolute path to the project, `cd` or `git -C` into it, another branch, a tag, a stash, a push, a change of the Git settings. All of these are shared with the user and the other agents.
  Do: use relative paths and leave your changes in the files, where Plif collects them. When the task needs that step, name it in your last reply.
- `DIFF_NOT_SEEN`: the merge holds changes that agent_diff has not shown you. The message lists the files.
  Cause: a large change comes in pages, or the agent worked again after you read it.
  Do: call agent_diff until it says that you have seen every file, judge the change, then merge.
- `MERGE_CONFLICT`: both sides changed the same place, a file changed during the merge, or an ignored file is in the way. Nothing was written.
  Do: read both sides in the message. Merge again with `"conflicts":"mark"` and solve the markers, or let the agent solve it in its copy with agent_message and `"update":true`.
  Avoid: taking one side whole. The other side may be the user's unsaved work.
- `COPY_FAILED`: Git could not make, read or merge a copy. The project folder was not changed.
  Cause: a merge or a rebase left open in the project, thousands of generated files that Git does not ignore, a full disk.
  Do: settle what the message quotes and send the call again, or do that part yourself in the project folder.

## A turn that ends by itself
Some stops reach the user and not you, because no call was open: the provider refused the key, the network failed, the answer hit the output limit, or a goal went four replies without a step. In the next turn a notice tells you when your last reply was cut. For what to tell the user about keys, limits and slowness, open the troubleshooting guide.
