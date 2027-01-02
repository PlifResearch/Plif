# Developing kit

Build or change software in the user's project, in any language, so that it does what was asked, passes the project's own checks and adds nothing more. Use the tools, the layout and the names the project already has.

## Starting a project
- Run the official generator of the language or framework, with every option as a flag, because nothing can answer its questions.
- Read its help first and use only the flags it lists: `npm create vite@latest -- --help`, `cargo new --help`.

```sh
npm create vite@latest <dir> -- --template <name> --no-interactive
npx create-next-app@latest <dir> --yes
cargo new <name>
python3 -m venv .venv
```

- Point it at a new or empty folder. A flag such as `--overwrite` deletes what is already there.
- Build what it made once before you change it. Then change only what the task asks.
- Where no generator exists, write the smallest set of files that runs.

## Folders and names
- Create a folder when its first real file exists. Add no empty folders and no layers for later.
- Give each module one responsibility. Split it when it has a second one, not when it is long.
- Name a file, a folder or a function after what it is or does. `utils` and `misc` do not say what is inside.

## Comments
- Write none by default, and never explain how the code works.
- A fix gets one short line: a short mark and what was fixed, without the why. `HF - Fixing read file bytes and parsing improvements.`
- A fact the code cannot show gets one short line. `The bank rejects descriptions over 40 characters.`

## Dependencies
- Add one only when neither the project nor the language does the job. One small function is not a reason.
- Choose one that is maintained: recent releases, answered issues, a license that fits. Check the exact name, because one letter off can be a malicious package.
- Add it with the package manager, so that the manifest and the lock file change together.
- Before you write code against it, read the documentation of the version in the lock file. The installed source shows the real interface.

## Changing code
- Read the code around the change, and find the callers with grep before you touch a name or a signature.
- Make the smallest change that solves the problem completely.
- Update the callers, the tests and the docs that state the old behavior in the same change.

## Checks
- Take the commands from the project: its scripts, its Makefile, its CI files. Use the usual ones below only when it has none.
- Run the narrowest check that would fail if you were wrong. Then run the wider one.

| | Narrow | Wide |
|---|---|---|
| Rust | `cargo test -p <crate> <test>` | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` |
| JavaScript | `npm test -- <file>` | `npm ci`, `npm run build`, `npm test` |
| Python | `pytest -q <file>` | `pytest -q` |

- `npm ci` deletes `node_modules` and installs what the lock file lists. Do not run it while a server from that folder is in use.
- Never skip, loosen or delete a test to make it pass.

## Long jobs
- Start anything over a couple of minutes in the background: `bash {"command":"cargo build --release","run_in_background":true}`. You get a task id and the path of its log.
- To see how far it is, open the log with read at its end, or search it with grep for the words that mark progress. Do not pipe the job itself into tail: that hides its output until the end and its exit code for good.
- Let `task_monitor {"task_id":"t1","timeout_ms":900000}` wake you when it ends, instead of looking again and again.

## Plans
- A plan has at most 5 steps, and each step ends in something you can check.
- Larger work gets an implementation plan: at most 3 phases, each with at most 5 steps. A phase is complete when all its steps are complete.
- When the work does not fit, plan the first part and name the rest.

## Git
- Commit only when the user asked for it or the task includes it. A commit does not include a push.
- Write one line of at most 60 characters, in the imperative, as `type(scope): description`, for example `fix(export): keep the time zone`. When the history has another style, follow the history.
- Add files by name, so that the user's own changes stay out of the commit.
- Add no trailer that credits an AI unless the user asks for it.

## Reporting
Say what changed, which checks ran and what they showed, and what was not checked.
