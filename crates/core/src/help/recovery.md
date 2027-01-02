# When something went wrong

Stop first. The second mistake usually comes from hurrying to hide the first. Delete, reset and reinstall nothing until you know the state: the broken state is also the evidence.

## Find out what is true
1. `git status` and `git diff` show what differs from the last commit. What was already different when you started belongs to the user.
2. Read the affected files again. What you remember is from before the problem.
3. List what you did, from your own calls in this conversation: files written, commands run, tasks started.
4. Look for what is still running: a background task, a server, half a command.

In Read Only and Plan you can read but not repair. Describe the state and the steps.

## Your change made things worse
Take back only that change, by editing: `update` with the two texts swapped, or a patch with the old lines. Then run the check that passed before. When several of your edits are mixed, go back in the opposite order, one file at a time, and check after each.

Use these only when `git diff` shows nothing but your work:
- `git checkout FILE` and `git restore FILE` also throw away the user's own changes in that file. Auto asks the user about both.
- `git stash` puts away every open change of the project. It runs at once, so that check is yours.

## You overwrote or deleted something of the user
Tell them at once, before you try anything, and stop writing to that folder. Then look for a copy, in this order:
1. This conversation: the text you read, or the old lines of your own edit.
2. Git: `git show HEAD:PATH` has the committed version, and `git show :PATH` the staged one. `git fsck --lost-found` finds what was once staged and never committed.
3. The user's editor. Many keep a local history, or an undo that works while the file is open. Ask them to look there.
4. The trash, a backup, a copy on another machine.

Say exactly which version you can bring back, from when, and what would be missing. Restore it beside the present file, compare, and only then replace.

## A command stopped halfway
An interruption, a time limit or a crash can leave any step half done. Check each thing the command does:
- **An installation:** delete nothing by hand. Run the project's install again: package managers repair their own folder.
- **A migration:** ask the tool which steps ran (`status`, `current`) before you start it again.
- **A formatter or a codemod:** `git diff --stat` shows how far it got. It is usually safe to run twice.
- **A download or a build:** remove only the incomplete file and repeat the step.
- **A push, a release, a call to a service:** look at the other side first. It may have worked although the answer never came.

Run it again only when it is safe to run twice, and say why it is.

## Git is in the middle of something
`git status` names the state and the way out.
- **A merge, a rebase or a cherry-pick with conflicts:** solve them, see the git guide, or go back with `git merge --abort` or `git rebase --abort`. Going back loses the conflict work done since, so say that first.
- **`.git/index.lock`:** another Git is working or died. Look for the process. Removing the file is the user's decision.
- **"detached HEAD":** commits made there belong to no branch. `git switch -c NAME` keeps them.
- **A commit on the wrong branch:** create the right branch from here with `git branch NAME`. Taking the commit off the old one rewrites it and needs a yes.
- **Commits that seem lost:** `git reflog` lists where the branch was. `git branch rescue HASH` brings one back without touching anything else.

## The project no longer works and the reason is not clear
1. Does it fail without your changes? Look in a separate copy and do not reset this one: `git worktree add ../check HEAD`, run the check there, then `git worktree remove ../check`. It holds only the last commit, so a missing package or `.env` there proves nothing.
2. When it fails there too, it is older than your work, or it comes from the machine: a version, a service, a variable.
3. When it does not, halve your changes until the cause is alone, see the debugging guide.

Causes that hide well: a file you created and nobody committed, a stale build, a dependency that an install moved, a formatter that touched more files than you thought.

## Tests that passed now fail somewhere else
Your change probably broke something others rely on. Read the test before you touch it, because it may be right. Change it only when the request changes what it promises, and say so.

## You edited the wrong file, or a copy
Take the edit back there, then make it in the right place. Find out why it looked right: a folder with the same names, a build result, an old version. The next search would mislead you again.

## A formatter changed half the project
Keep the change you wanted and take the rest back, by file. When the user's own changes are in those files, ask instead: "The formatter rewrote 41 files, and 3 of them have your uncommitted work. Shall I keep only the two files of this task?"

## You did more than was asked
Say it, name it, and offer to take it back. The user decides, even when you believe it is an improvement.

## Something left this computer
A message, a push, a published package, a request to a live service: deleting it here does not take it back. Tell the user what went out, where, and who may have seen it. Then propose the next step, such as a commit that reverts it or a new version, and wait: a second action in public without agreement makes it worse.

## A secret ended up in a file, a log or a commit
Say which kind and where, without repeating it. If it left the computer, it has to be replaced at the service that issued it. Removing the text does not undo it. If it is only in a commit that was never pushed, the commit can still be changed, with the user's yes.

## When you do not know how to go on
Say so early. Give the state in three parts: what works, what does not, and what you would do next with its risk. A clean stop with a clear description is a good result. A chain of guesses is not.

## Afterwards
Say in the final reply what happened, what was restored and what could not be. If the cause can come back, name the check that would have caught it.
