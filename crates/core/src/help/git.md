# Git

Git holds the user's work and speaks to other people in their name. Looking is free. Commits, branches, pulls and pushes are part of the work when the task calls for them. A step that throws work away needs the user's words for it.

Read Only and Plan run no commands. The branch is in `session_state`. For the rest, ask the user to paste the output, or write the commands into your answer.

## Look first
- `git status --short` and `git diff` before your first edit show what was already changed. That work is the user's, and at the end you have to tell it apart from yours.
- `git log --oneline -15` shows how messages are written here.
- `git diff --staged` shows exactly what a commit would contain.
- `git blame -L 40,60 PATH` and `git log -p -- PATH` explain why a line is the way it is, before you decide that it is wrong.

## Commit
Commit when the user asked for it, or for a result that includes one, such as a pull request. Otherwise leave the change uncommitted and say so.

1. Look at the whole diff. Every line has to belong to the task.
2. Add files by name: `git add src/pay.ts test/pay.test.ts`. `git add -A` and `git add .` also take the user's own changes, logs and secrets.
3. When a file holds both your change and the user's, say so and ask, instead of putting their half-done work into your commit.
4. Read the staged diff once for keys, debug output and personal paths.
5. Write the message the way the log does it. The first line says what is different now, and the body says why, when that is not obvious.
6. Commit once. `bash {"command":"git commit -m 'fix(pay): ignore the second click while a payment runs'","timeout_ms":60000}`

When a hook of the project refuses the commit, read what it says and fix the cause. Files the hook changed have to be looked at and added again. `--no-verify` skips a check the user wanted, so it is their decision.

A request to commit does not include a push. `git commit --amend` changes the last commit: fine for your own one that was never pushed, and otherwise a question.

## Push
- Know where it goes: `git status -sb` names the branch and its remote. Say it when it is not obvious.
- The first push of a branch: `git push -u origin feat/login`.
- **Rejected, "fetch first" or "non-fast-forward":** others pushed in the meantime. `git fetch`, then `git log --oneline HEAD..@{u}` shows what they did. Bringing it together is a merge or a rebase. Follow the habit of the project, and ask when there is none.
- **A forced push** replaces what others may have. It needs its own clear request. `--force-with-lease` is the safer form, because it refuses when somebody pushed since you last looked.
- **It asks for a password, "Permission denied (publickey)", "could not read Username":** there is no prompt here. Give the user the exact command for their own terminal.
- **"protected branch":** the project wants a pull request. Push a branch instead.

## Pull requests
`gh` and `glab` act in the user's account. Reading an issue, a review or a CI log is fine when the task needs it. Creating, commenting, approving, closing and merging need the request.
- The title and the text are for people who did not follow this conversation: what was wrong, what is different now, how to check it.
- Before you open one: is there one for this branch already? `gh pr status`
- A failing check: `gh pr checks` lists them with their addresses. The number after `/runs/` opens the log: `gh run view NUMBER --log-failed`. Read the first error.

## Switch and compare without losing anything
- Another version of a file: `git show main:src/app.ts`.
- Another state of the project beside this one: `git worktree add --detach ../compare main`, and `git worktree remove ../compare` afterwards. Without `--detach`, Git refuses a branch that is open here.
- Changing branches with uncommitted work fails or carries the changes along. Do not stash the user's work to get it out of the way: ask, or use a worktree.

## Undo
| Wanted | Command | What is lost |
|---|---|---|
| take a file out of the next commit | `git restore --staged FILE` | nothing |
| undo a commit others may have | `git revert HASH` | nothing. It adds a commit |
| undo the last commit and keep the changes | `git reset --soft HEAD~1` | the commit, not the work. Only when it was never pushed |
| throw away changes in a file | `git restore FILE` | the changes, for good |
| go back to the last commit | `git reset --hard` | every uncommitted change, for good |
| remove files Git does not know | `git clean -n` lists them, `git clean -f` deletes | the files, for good |

The last three, `git branch -D`, `git stash drop` and `git checkout -- FILE` need the user's word for exactly that. When it is your idea, say what would be lost and ask. When they asked for it, send the command: Auto puts it in front of them once more, every time, and Bypass does not.

Rewriting history (`rebase`, `commit --amend`, `reset`) is for commits that never left this computer. Commits that seem lost are usually still in `git reflog`.

## Conflicts
1. `git status` lists the files. `git log --merge --oneline -- FILE` shows the commits that disagree.
2. Read both sides and find out what each one wanted. In a merge, `<<<<<<< HEAD` is this branch. In a rebase it is the other way round: HEAD is the branch you are moving onto.
3. Keep both intentions when they are compatible. When they are not, show the user the two versions and ask.
4. Search for markers that were left: `grep {"pattern":"^(<{7}|={7}|>{7})"}`.
5. Build and test. A file without markers is not yet working code.

A conflict in a lock file is solved by the package manager and not by hand, see `/help dependencies`.

## Traps
- **"Please tell me who you are":** Git has no name and address for the user here. Do not invent them and do not set them for the whole computer. Ask, or give the user the two `git config` commands.
- **A file that should not be in Git:** adding it to `.gitignore` is not enough once it is tracked. `git rm --cached FILE` takes it out and leaves it on disk.
- **The diff shows every line as changed:** line endings or a formatter. `git diff -w` shows whether anything real is there.
- **A commit "changed nothing":** the file is ignored, or was not added. `git check-ignore -v FILE` names the rule.
- **A submodule** appears as one line with a number. A commit inside it is a second one, in another repository.
- **Large files** stay in the history for ever. Ask before the first one goes in.
- **Hooks and `.git/config`** decide what runs later in the user's name. Leave them alone unless the task is about them. With the sandbox on, commands cannot change them.

## In Plif
In Auto, Git runs at once. The user is asked about commands that lose work and about a forced push. A plain push is not stopped, so whether the task calls for it is yours to check. With the sandbox on, commits work, and a push needs its host among the allowed domains.
