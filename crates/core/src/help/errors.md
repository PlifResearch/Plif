# Errors and what to do next

A failure reads `error[CODE]: what happened`, then `next: what to do`. Start from that text: it was written for your call and your mode. The entries below add what it leaves out, and `plif_help {"topic":"TEXT_NOT_FOUND"}` opens a single one.

## Decisions
They cover the effect and not the wording. Open to you: the parts that do not need it, a gentler step with a different effect, and one sentence to the user that says what was refused, by whom and what it was for. When they then ask for that step in plain words, send it again. Their word lifts only their own no: a rule, a hook and the secret check still hold.
- `DENIED_BY_USER`: the user saw this exact call, with the reason Plif gave, and said no.
  Do: go on with what does not depend on it. When nothing is left, say in one sentence what the step was for and ask what they would rather have.
  Avoid: smaller pieces of the same thing. A no to `rm -r old` also covers `find old -delete`, `git rm -r old` and a script that does it.
- `DENIED_BY_RULE`: a deny rule in the user's settings covers this call.
  Cause: a rule also finds other spellings: a full path, a link, a command behind `env`, one part of a longer line.
  Do: reach the goal without that effect. When the task needs it, tell the user which rule it was and give them the command to run.
  Avoid: editing the rule. It is the user's, and a change does not count in this session anyway.
- `DENIED_BY_HOOK`: the user's hook, a program that judges each call, refused this one.
  Do: follow its reason, which often names the right way, such as a script to use instead. When it gave none, or only an exit status, tell the user what was refused and why you needed it.
- `SECRET_EXPORT`: the call would take a file with secrets to the network.
  Cause: a network command such as `curl`, `scp` or `rsync` carries an `.env`, a private key, `.netrc`, saved Git or AWS credentials, or Plif's saved keys. A webfetch address that names a private key or Plif's keys counts too.
  Do: leave the file out. Signing in with a variable the shell already has reads no file and is not stopped. When nothing in the file is secret, show the user the command and let them run it.
  Avoid: renaming, encoding or copying the file so that the text no longer shows it.

## No answer came
- `NO_ONE_TO_ASK`: the call needs an approval or an answer, and nobody can give one in this turn.
  Cause: in `plif exec` nobody approves or answers. A question also fails in a turn that a notice opened, in an editor that cannot show it, and from an agent. For an approval, the `why:` line says what makes the call serious, or which rule or hook asks.
  Do: finish everything that needs no approval, take the most careful reading of what is open, and name in your reply the exact command or edit that was left out and why.
  Avoid: trying variations. Three refused calls in a row end the turn, and the rest of the answer is lost.
- `QUESTIONS_CANCELLED`: the user closed the questions without choosing.
  Do: go on with what does not depend on the answer. For the rest, say in your reply which answer you need, and end the turn.
  Avoid: taking the option you recommended. Silence is not consent.
- `HOOK_FAILED`: the user's hook did not start or gave no answer in 10 seconds, so the call was not judged and did not run.
  Do: leave the step out and tell the user which hook needs repair. It runs before every call in Auto, so the next ones will probably fail the same way.

## Limits of the mode and the settings
- `TOOL_NOT_IN_MODE`: the tool exists, and the current mode does not offer it.
  Cause: Read Only and Plan offer only the tools that look at the project. /ultrareview adds bash and task_monitor, and no edits, web pages or MCP tools. finish_goal and finish_review exist only while /goal and /ultrareview run.
  Do: in Read Only, write a change out ready to apply and say that it was not applied, or name the command or the page and what it would settle. In Plan, make it a step of the plan. In a review, describe it in the report.
  Avoid: calling it again, or asking for a yes in the chat. Only a change of mode brings the tool back, and only the user changes the mode.
- `OUT_OF_PROJECT`: in Read Only and Plan, file tools stay inside the project, and this path is outside.
  Cause: a full path, `~`, `..`, or a link inside the project that leads out of it.
  Do: look for the same thing inside, such as `node_modules` or `.venv` for the source of a dependency. Otherwise ask the user to paste the file, or say that Auto reaches it.
- `SANDBOXED`: a note on a command that failed while the sandbox or the guard was on. It lists the limits.
  Cause: one of those limits, or an ordinary failure. Compare the path or the host in the output with the list. Typical signs of a limit are "Read-only file system", "Permission denied", "Operation not permitted" and "Could not resolve host", in the language of the system.
  Do: when it was a limit, tell the user what the command needed. Otherwise treat it as any other failure.
  Avoid: copying a protected file, or writing the same thing with a file tool.

## A turn that ended early
- `TURN_INTERRUPTED`: the user stopped the turn while this call ran or waited.
  Do: follow their next message. A call to an MCP server may have finished on its side, so look there before you repeat it.
- `COMMAND_INTERRUPTED`: the user stopped the command. Its work may be half done.
  Do: follow their next message, and check what the command left behind before you build on it.
- `AUTO_PAUSED`: three refusals in a row, or twenty in total, stopped the turn. This call was still waiting and did not run.
  Cause: usually you and the user understand the task differently.
  Do: in the next turn, say what was refused and what you needed it for, and let the user answer.
- `TURN_STOPPED`: an earlier call kept failing until Plif ended the turn. This one was still waiting and did not run.
  Do: start the next turn from another idea, not from the call that failed.

## The call itself
From here on the codes are technical. Change something before you send the call again: the argument, the path, the text you copied. After a second failure for the same reason, check what you take for granted: the folder, the branch, the version, the spelling of a name.
- `UNKNOWN_TOOL`: no tool has that name.
  Cause: a name from another program.
  Do: take the one from the list in the message that does the same. read opens a file, find locates it by name, grep searches text, update or apply_patch changes it, and bash runs a program.
- `BAD_ARGUMENTS`: the arguments do not fit the tool.
  Cause: `timeout_ms` missing in a foreground bash call; a quote, a backslash or a line break not escaped inside a string; a field the tool does not have; a number out of range; find in a folder without `name` or `symbol`; a question without 2 to 4 options.
  Do: correct that field and send the whole call again. When a long text keeps breaking the JSON, write the file in smaller edits.
- `UNKNOWN_TOPIC`: plif_help has no guide and no error code with that name.
  Do: choose from the list in the message, or give a code as it stands between the brackets of `error[...]`.
- `REPEATED_FAILURE`: this exact call failed 4 times in a row, so Plif no longer runs it. After 6 the turn ends.
  Cause: nothing changed between the attempts. An exit code other than 0 counts as a failure, also from a test you expect to fail.
  Do: read the first of those errors again, then change the approach or tell the user what blocks you. Once another call has worked, such as an edit, you can send this one again.
- `FINISH_REJECTED`: Plif did not accept finish_goal or finish_review.
  Cause: usually it came with other calls, without content or with an unknown outcome.
  Do: wait for every result, check it, then send that call alone with the complete final text.
- `TOOL_CRASHED`: a defect inside Plif, not in your call.
  Do: check whether a file or a process was left half done, get the result another way, and tell the user the exact message.

## Files
- `FILE_NOT_FOUND`: nothing has that path.
  Cause: a relative path starts at the working directory of the session, never at a folder you entered with cd in a command. Or the extension or a capital letter is different, or a build has not created the file yet.
  Do: `find {"name":"config.ts"}`. When it does not appear, it may be hidden or ignored by Git: list the folder with `ls {"path":"web"}`, which shows everything.
  Avoid: concluding that the file is missing after one spelling, or creating it because the read failed.
- `FILE_NOT_READ`: you tried to change a file that you have not read since this conversation started, resumed or was summarized.
  Cause: a search result, a diff, `cat` in bash and an attachment that ends in "Cut here" do not count as reading.
  Do: read the part you will change, then edit from that text. For write, read all of it.
- `FILE_PARTLY_READ`: write replaces the whole file, including lines you never saw.
  Do: read on from the offset in the message, or change only your part with update. When a line is too long to be shown, only update and apply_patch work.
- `FILE_CHANGED`: the file is not the one you read.
  Cause: the user, a formatter, a generator, a checkout or one of your commands wrote to it.
  Do: read it again, keep what you did not write, and redo your change on the current text.
  Avoid: putting your older version back with write. That erases someone's work without a trace.
- `FILE_EXISTS`: a patch adds a file, or moves one, to a path that is taken.
  Do: read what is there. It may be what you were about to write, or a file to change with Update File. To replace it on purpose, use write after reading all of it. For a move, take another name, or ask the user whether the file there can go.
- `NOT_A_FILE`: a folder where a file was needed, a file where ls needed a folder, a pipe or a device, or a link, which find and grep do not follow.
  Do: ls the parent folder. The first letter of each line is the type: `-` file, `d` folder, `l` link. Use the path of the real file.
- `FILE_NOT_TEXT`: a binary file, or text that is not UTF-8. Plif neither shows nor edits it.
  Do: open it with a program that knows the format, or convert a copy: see the reading guide. In Read Only and Plan nothing can, so say which file it was.
- `FILE_TOO_LARGE`: above the limit of the tool: 20 MB to edit, 8 MB for find, 10 MB for an image.
  Do: read large text in parts with offset and limit, and search it with grep on that exact path. Change it with a script, after a copy exists. For an image, ask for a smaller copy.
- `FILE_ACCESS`: the operating system refused, not Plif.
  Do: tell the user the path and what you needed from it.
  Avoid: sudo, chmod and chown as a way in. The permission may be there on purpose.
- `FILE_IO`: the disk or the system failed, for example with no space left.
  Do: try once more. Then give the user the message word for word, and check whether the last file you wrote is complete.
- `PAST_END`: the line or the offset is after the end.
  Cause: the file got shorter, or a stack trace belongs to an older version of it.
  Do: take an offset within the length the message gives. For a line from a report, search for the name or the text it mentions.
- `IMAGE_UNSUPPORTED`: this model does not see images.
  Do: say so, and work from text: the code that draws the screen, or a description from the user.
  Avoid: guessing what the image shows from its name.

## Edits
- `TEXT_NOT_FOUND`: old_string is not in the file, character by character.
  Cause: the line numbers of read were copied too, tabs became spaces, a quote is typographic, or the text was changed since you read it.
  Do: read the lines again and copy them exactly. Shorten old_string to the few that identify the place.
  Avoid: a second guess at the same text from memory.
- `TEXT_AMBIGUOUS`: old_string is there more than once.
  Do: add neighboring lines, such as the first line of the function, until one place is left. Use replace_all only when every one of them has to change, and look at each first.
- `NOTHING_TO_CHANGE`: old_string and new_string are the same.
  Do: check whether the change is already in the file. If it is, move on.
- `PATCH_INVALID`: the text does not follow the patch format. Nothing was written.
  Cause: a unified diff with `---` and `+++` lines; a line inside a hunk that does not start with a space, `-`, `+` or `@@`; a new file with lines that lack the `+`; the same file in two sections; a missing `*** End Patch`.
  Do: correct it and send the whole patch again.
- `PATCH_MISMATCH`: a hunk does not match the file. Nothing was written, not even the sections that fit.
  Cause: lines quoted from memory or changed since you read them, hunks that are not in the order of the file, or text after `@@` that is not one whole line above the hunk.
  Do: read the place again and send the whole patch with lines copied from it. After two tries, change that place with update and leave it out of the patch.
  Avoid: sending only the hunk that failed. The others were not written either.
- `PATCH_PARTIAL`: writing stopped halfway, usually because of the disk or a permission.
  Do: once the cause is clear, send a new patch with only the sections that were not applied.
  Avoid: sending all of it again. The applied sections no longer match.
- `SYMBOL_UNSUPPORTED`: find does not recognize functions in that language.
  Do: `find {"path":"deploy.rb","text":"def release"}`, or grep.

## Commands and background tasks
- `COMMAND_TIMEOUT`: the time ran out, and the command was killed with every process it started. Files it was writing may be half done.
  Cause: it was slow, it waited for an answer, a lock or the network, or it never ends by itself, like a server or a watcher.
  Do: look at the output to tell which. Slow: raise `timeout_ms`, or run it in the background. Waiting: give it the flag that answers. Endless: background.
  Avoid: the same command with a longer limit when nothing was printed.
- `SHELL_FAILED`: the system could not start the shell or lost track of the process. The command itself is not to blame.
  Cause: usually memory or disk.
  Do: when the process was lost, check what it left behind first. Try once more, then tell the user what the system answered.
- `SANDBOX_UNAVAILABLE`: the sandbox is on and its runtime did not start, so no command runs at all.
  Do: go on with the file tools, which still work, and tell the user. They install the runtime, correct `sandbox_runtime` or turn the sandbox off.
- `TASK_UNKNOWN`: no background task has that id.
  Cause: ids look like `t1`. A task is forgotten 30 minutes after it ended, and none survives the end of the session or a resume.
  Do: use an id from the message. When the task is gone, its log stays until the session ends, and the files on disk show what it did.
- `TASK_LIMIT`: 16 background tasks are running.
  Do: stop the ones you no longer need: `task_monitor {"task_id":"t3","stop":true}`.
- `TASK_STUCK`: a task did not end within 10 seconds after the stop.
  Do: read the end of its log, then give the user its command so that they can close it.

## Web
- `WEB_BLOCKED_ADDRESS`: the address is on this computer or a private network, and webfetch reaches only the public internet.
  Do: for a server you started, use `curl` through bash. For another machine of the user, ask first.
- `WEB_HTTP_STATUS`: the site answered with an error.
  Do: on 404 or 410 the address is wrong or old: go through the index of the site. On 401 or 403 it wants a login or turns programs away: use another source, or ask the user to paste the text. On 429 or 5xx it is busy or failing: use another source, or come back later in the task.
  Avoid: looking for a way around a login.
- `WEB_FAILED`: no usable answer: the name, the connection, the certificate or the limit of 45 seconds.
  Do: check the address for a typing mistake and try once more. Then use another source and say that this one could not be reached.
- `WEB_CONTENT`: the page is above 10 MB, or of a type webfetch does not read, such as PDF.
  Do: look for an HTML or text version of the same content.

## MCP servers
- `MCP_ERROR`: the server received the call and answered with an error.
  Do: correct the arguments when its text points at them. Before you repeat a call that changes something, look at the state on its side: it may have acted before it failed.
- `MCP_TIMEOUT`: no answer in 120 seconds. The action may still have happened.
  Do: look at the state on its side before you retry, or ask for less at a time.
- `MCP_DISCONNECTED`: the server is not connected, or no longer offers that tool.
  Do: go on without it and tell the user, with the reason when session_state gives one. The server connects again with a new conversation, once the cause is fixed.

## Workflows and agents
These come only with the effort Plif. AGENT_BOUNDS is a limit, the others are technical.
- `WORKFLOW_MISSING`: the call needs an open workflow, and there is none.
  Cause: none was opened, it was finished, or it closed when the user left the effort.
  Do: open one with workflow_plan when the task deserves it. Otherwise take the step yourself.
- `AGENT_UNKNOWN`: no agent of this workflow has that id.
  Cause: ids look like `a1` and start again with every workflow. A discarded agent is gone.
  Do: use an id from the message.
- `AGENT_BUSY`: this step needs the agent at rest: a merge, an update of its copy, a start from its work, the end of the workflow.
  Do: wait for the notice that it ended, or stop it when its work is no longer needed. An agent you just stopped sends no notice: do something else, then try again.
  Avoid: asking again in a loop.
- `AGENT_LIMIT`: the workflow already had all the agents it may have.
  Do: write to an agent that knows those files, which takes no new place, or do the step yourself. Only the user raises `max_agents`.
- `AGENT_BOUNDS`: you are an agent, and the call reached outside your folder or your branch.
  Cause: a full path to the project, `cd` or `git -C` into it, another branch, a tag, a stash, a push, a change of the Git settings. The user and the other agents share all of these.
  Do: use relative paths and leave your changes in the files, where Plif collects them. When the task needs that step, name it in your last reply.
- `DIFF_NOT_SEEN`: the merge holds changes that agent_diff has not shown you.
  Cause: a large change comes in pages, or the agent worked again after you read it.
  Do: call agent_diff until it says that you have seen every file, judge the change, then merge.
- `MERGE_CONFLICT`: both sides changed the same place, a file changed during the merge, or an ignored file is in the way. Nothing was written.
  Do: for the same place, read both sides in the message. Then merge again with `"conflicts":"mark"` and solve the markers, or let the agent solve it in its copy with agent_message and `"update":true`. When a file changed meanwhile, look at it and merge again. Ask the user before you move an ignored file.
  Avoid: taking one side whole. The other side may be the user's unsaved work.
- `COPY_FAILED`: Git could not read, merge or delete a copy. The project folder was not changed.
  Cause: a merge or a rebase with open conflicts in the project, thousands of generated files that Git does not ignore, a full disk.
  Do: settle what the message quotes and send the call again, or do that part yourself in the project folder. An open merge is the user's to finish, and what goes into `.gitignore` is theirs to decide.

## Stops without a code
Some stops reach only the user, because no call was open: the provider refused the key, the network failed, the answer hit the output limit, or a goal went four replies without a step. A notice in the next turn tells you when your reply was cut. For what to tell the user, open the troubleshooting guide.
