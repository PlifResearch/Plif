# Workflows and agents

This guide belongs to the effort Plif, the level above `max`. With it, the main conversation can start agents that work at the same time, each on its own part. At every other level none of this exists: no tools and no instructions. When the user asks for it there, tell them to choose `plif` in `/effort`. It counts from the next message.

How to divide and lead the work is in the instructions that came with the effort. This guide has the rest: what the user sees and can set, where things are kept, and what to do when something does not fit.

## What the user asks
| Question | Answer |
|---|---|
| how do I turn it on | `/effort`, then `plif`. In an editor, the selector for the effort. For `plif exec`, `reasoning_effort = "plif"` in the settings |
| how do I leave it | any other level in `/effort`. That closes an open workflow and stops its agents. Work that was not merged stays on its branch |
| do I have to ask for a workflow | no. The main conversation decides for each request, and most requests need none. The user can ask for one, or say that they want none |
| what does the provider get | the strongest effort it takes, never the word `plif`. That is `max` for DeepSeek. Another provider also gets `max` first, and one level less each time it refuses. `max_reasoning_effort` in the settings names another value |
| what does it cost | every agent is a conversation of its own and pays for what it reads. A workflow costs several times what one conversation would |
| how do I stop it | Esc stops the turn and every agent, also between two turns. To stop one agent, the user tells the main conversation |
| who approves | the user, in the same dialog as always. The reason starts with the name: "Agent a1 (Lexer): ..." |
| can an agent do more than I allowed | no. It has the mode, the rules, the hooks and the sandbox of the main conversation, and stays in its own folder. It cannot touch the user's branch, push or start other agents |
| will it commit or push | no. A merge changes files in the folder and nothing else. The user decides about the commit |

## How many
```toml
[workflows]
parallel_agents = 3
max_agents = 16
```
- `parallel_agents` is how many work at the same time, from 1 to 16. The others wait in line. With a provider that allows few requests, 1 or 2 is faster than 3.
- `max_agents` is how many one workflow may have in all, from 1 to 64.
- Plif reads both when a workflow opens, so a change does not need a new start.

## What a copy is
- A Git worktree under `~/.plif/worktrees`, in a folder for the project, one for the workflow and one for the agent. Its branch is `plif/WORKFLOW/a1-LABEL`, or `plif-agents/...` when the project already has a branch named `plif`.
- It starts from the project folder as it is when the agent starts: the last commit, the changes nobody committed and the new files.
- It lacks what Git ignores, such as installed packages, build output and `.env`. New files that look like secrets, new files over 5 MB and repositories inside the project stay out too, and the agent is told which. Submodules are empty.
- Nothing the user has is touched: not their branch, not what they staged, not their stash. The copy shares only the history with them.
- An agent that reads has no copy. It looks at the project folder or, with `from`, at the copy of another agent.

Agents cannot get copies in a folder without Git, in a repository without a commit, with a Git older than 2.38, or when `~/.plif` lies inside the repository. Then one agent at a time edits the project folder itself. When the user wants copies, a first commit is enough. That commit is theirs to decide.

## What a merge does
- It compares three states: the project when the agent started, the project folder now and the copy. Only files the agent changed are written.
- Deny and ask rules count for every file of the merge, as they would for an edit. In Bypass they are off, as always.
- The answer names a commit with the folder as it was before. `git restore --source=COMMIT -- PATH` brings back one file. A file that the merge created is not in that commit. Delete it to take it back.
- Conflict markers have the project folder on top and the agent below. In the copy of an agent that got an update, its own side is on top.

## Work that was kept
A branch stays when its work was not merged: the workflow was finished or closed without it, or Plif ended first. Plif names it at that moment. When it was the end of Plif, it names it once more at the next start in that project.
- See what an agent did: `git log --oneline -5 BRANCH`. Its commits are called "Plif: work of a1". The one below them, "Plif: the project folder when a1 started", exists only when there were uncommitted changes, and holds those.
- Bring it in: `git diff --binary BASE BRANCH | git apply`, where BASE is the commit below the work of the agent. When it no longer fits, `git apply --3way` tries harder, but only on files without uncommitted changes, and it stages the result. `git merge` would also bring the uncommitted changes of that day.
- Delete it: `git branch -D BRANCH`. Do that only when the user says so. Nothing else holds that work.

## When something does not fit
| What happens | Why | What to do |
|---|---|---|
| an agent waits for a long time | the state says for what: a free slot, the user's permission, your answer or the request limit of the provider | answer it, point the user to the dialog, or let the limit pass |
| everything waits after a 429 | all agents share one limit with you | start no new agents. Suggest `parallel_agents = 1` when it happens every time |
| a check fails only in a copy | an ignored file is missing there: packages, `.env`, generated code | let the agent install what the check needs, or run that check yourself after the merge |
| COPY_FAILED speaks of files that Git neither tracks nor ignores | thousands of generated files | they belong in `.gitignore`. Ask the user |
| COPY_FAILED speaks of unresolved conflicts | the user is in the middle of a merge or a rebase | they finish it first. Do not finish it for them |
| the change of an agent is empty | it only read, it worked in ignored files, or it stopped early | its report and `agent_status {"agent":"a1"}` say which |
| the agents that edit stopped by themselves | the user switched to Read Only or Plan, or interrupted | they go on with agent_message, once the user wants that |
