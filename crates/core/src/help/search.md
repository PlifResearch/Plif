# Searching the project

A search answers one question. Ask it narrowly, and read "No matches" as "not with these words, in this folder, among the files that were searched".

## Pick the call
- Part of a file name: `find {"name":"config"}`
- A place from a compiler or a stack trace: `find {"path":"src/main.rs:42:7"}`
- A function or a method: `find {"symbol":"parse_args","path":"src"}`
- A class, a type or a constant: `grep {"pattern":"(struct|enum|trait|type) Config\\b","glob":"*.rs"}`
- Text on the screen, an error message, a setting: `grep {"pattern":"Session expired","literal":true}`
- Only the folder: `ls {"path":"src"}`, then read

They all run side by side. When you are not sure of a name, send three guesses in one reply.

## Nothing found
Go through this list before you say that something does not exist:
1. Other spellings: `user_id`, `userId`, `UserID`, `user-id`. Search for them at once: `grep {"pattern":"user[_-]?id","ignore_case":true}`.
2. Only a part of it. A message may be put together from pieces, and a name may be built while the program runs: `"on" + event`.
3. The folder and the glob. `*.js` does not include `.mjs`, `.jsx` or `.ts`. A glob with a folder in it starts at `path`: with `"path":"web"` it is `src/**/*.ts` and not `web/src/**/*.ts`.
4. The end of the answer. "Partial results" and "Skipped" mean that files were left out: too large, not text, or too many. Search again in a smaller folder, or name the large file in `path`.
5. Hidden files, with `"hidden":true`: `.github`, `.env.example`, tool settings.
6. What Git ignores: `node_modules`, build results, logs. The rules of the whole repository count in each of its folders. Name such a folder in `path` and it is searched: `grep {"pattern":"class Router","path":"node_modules/express/lib"}`.
7. Links. `find` and `grep` do not follow them, so search the folder they lead to.
8. Text that lives elsewhere: a translation file, a database, a server, a dependency.

Then stop, and say what you searched and where: "no use of `legacyAuth` in `src`, `web` and `scripts`" is a statement the user can check.

## A flood of matches
Add what only the right place has: the word that defines it (`fn `, `def `, `class `, `export const `), the folder, the kind of file, `\b` at both ends. To see which files are affected and not each line, search folder by folder.

## find
- `name` matches any part of the path, in capital or small letters. It gives 30 paths in alphabetical order, up to 100 with `limit`. After "Partial results" the file you want may be missing, so use a longer part: `web/config` instead of `config`.
- It leaves out hidden files, what Git ignores, and `target`, `node_modules`, `__pycache__` and `.venv`. `ls` shows everything, and `read` opens any exact path.
- `symbol` takes the exact name of a function or method in Rust, Python, JavaScript, TypeScript, Go, Java, C, C++ or C#. It shows the first one of that name in each file, and stops after 3 files unless you raise `limit`. A long one comes as its first ten lines, its last ten and the lines around a match, so read the middle before you change it. Add `text` to land on a part of it: `find {"symbol":"parse_args","text":"--verbose"}`.
- The file list is at most two minutes old, and Plif makes a new one when nothing was found. When a file that a program just created is missing from a list with other results, add `"refresh":true`.

## grep
- The pattern is a Rust regular expression, one line at a time: `\w`, `\b`, `|` and `(?i)` work. Lookahead, backreferences and matches over two lines do not: search for the first line and read from there.
- Characters such as `(`, `[`, `{`, `.`, `*`, `+`, `?`, `$` and `|` have a meaning. To search for text that contains them, set `literal`. Wrong, because it opens a group: `grep {"pattern":"render(","path":"src"}`. Right: `grep {"pattern":"render(","path":"src","literal":true}`.
- `glob` takes a pattern for names: `*.rs`, `src/**/*.ts`, `*.{ts,tsx}`. With `!` in front it leaves files out: `grep {"pattern":"createUser","glob":"!*.test.ts"}`.
- It gives 50 lines, up to 200 with `limit`. Narrow the pattern, the folder or the glob before you raise it: a wall of matches hides the one that matters and stays in the conversation.

## The source of a dependency
It settles what the documentation leaves open, in the version this project really uses.
- JavaScript: `node_modules/NAME`, in the project.
- Python: `.venv/lib/python3.12/site-packages/NAME`, with the version of the project.
- Rust: `~/.cargo/registry/src`, one folder per registry, then `NAME-VERSION`.
- Go: `~/go/pkg/mod`, with the path of the module.

The last two are outside the project. Auto and Bypass open them with `read` and `grep`. In Read Only and Plan they stay closed, so say what you could not check.

## How does this work?
1. Start from what the user sees: the text on the screen, the address, the command, the error message.
2. Follow it to the function that produces it, and from there to its callers: `grep {"pattern":"\\bbuild_report\\b"}`.
3. Read the test that covers it. Tests say what the code promises.
4. Events, routes, plugins and names resolved from configuration do not show up as calls. Search for the place that registers them.
5. Stop when you can name the file and the line that decide the behavior, and one more reading shows that nothing changes it on the way.

## Where does this value come from?
Search for the name of the setting, then for each place that writes it: the default in the code, the configuration file, the environment variable, the flag, the test. The last one to write wins, so the order matters more than the list.

## Before you rename or remove
Search for the name everywhere: code, tests, documentation, configuration, scripts, text in quotes, and the CI with `"hidden":true`. Search for its parts too. When it is part of a public interface, tell the user: code outside this project may use it, and no search here shows that.

## When history has the answer
In Auto and Bypass, ask Git for what is gone: `git log --oneline -S "legacyAuth"` lists the commits that added or removed the text, `git log -p -- PATH` shows how a file changed, and `git blame -L 40,60 PATH` who wrote the lines and in which commit. The message of that commit often gives the reason that the code does not.
