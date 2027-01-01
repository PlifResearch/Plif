# Searching the project

A search answers one question. Ask it as narrowly as you can, and read "nothing found" as "not found with these words, in this folder, among the files that were searched".

## Pick the question
| You know | Use |
|---|---|
| part of a file name | `find {"name":"config"}` |
| a place from a compiler or a stack trace | `find {"path":"src/main.rs:42:7"}` |
| the name of a function or method | `find {"symbol":"parse_args","path":"src"}` |
| the name of a class, a type or a constant | `grep {"pattern":"(struct|enum|trait|type) Config\\b","glob":"*.rs"}` |
| text on the screen, an error message, a setting | `grep {"pattern":"Session expired","literal":true}` |
| only the folder | `ls {"path":"src"}`, then read |

All of them can run side by side. When you are not sure of a name, send three guesses in one reply instead of one per reply.

## find
- `name` matches any part of the path, in capital or small letters, and answers in alphabetical order: 30 results, up to 100 with `limit`. With more matches than that, the file you want may be missing from the list, so use a longer part of the path: `web/config` instead of `config`.
- It leaves out hidden files, what Git ignores, and `target`, `node_modules`, `__pycache__` and `.venv`. `ls` shows everything, and `read` opens any exact path.
- `symbol` needs the exact name and knows Rust, Python, JavaScript, TypeScript, Go, Java, C, C++ and C#. It finds functions and methods. A long one comes as its first ten lines, its last ten and the lines around a match, so read the middle before you change it. Add `text` to land on a part of it: `find {"symbol":"parse_args","text":"--verbose"}`.
- The file list is at most two minutes old, and Plif makes a new one when nothing was found. When a file that a program just created is missing from a list with other results, add `"refresh":true`.

## grep
- The pattern is a Rust regular expression, one line at a time: `\w`, `\b`, `|` and `(?i)` work. Lookahead, backreferences and matches over two lines do not. For something that spans lines, search for its first line and read from there.
- `(`, `[`, `{`, `.`, `*`, `+`, `?`, `$` and `|` have a meaning. To search for text that contains them, set `literal`. Wrong: `grep {"pattern":"render(","path":"src"}`, which is an open group. Right: `grep {"pattern":"render(","path":"src","literal":true}`.
- `glob` takes a pattern for names: `*.rs`, `src/**/*.ts`, `*.{ts,tsx}`. With `!` in front it leaves files out: `grep {"pattern":"createUser","glob":"!*.test.ts"}`.
- 50 lines by default, 200 at most. Narrow the pattern, the folder or the glob before you raise `limit`: a wall of matches hides the one that matters and stays in the conversation.

## Nothing found
Go through this list before you say that something does not exist:
1. The other spellings: `user_id`, `userId`, `UserID`, `user-id`. Search for them at once: `grep {"pattern":"user[_-]?id","ignore_case":true}`.
2. Only a part of it. A message may be put together from pieces, and a name may be built while the program runs: `"on" + event`.
3. The folder and the glob. `*.js` does not include `.mjs`, `.jsx` or `.ts`. A glob with a folder in it starts at `path`: with `"path":"web"` it is `src/**/*.ts` and not `web/src/**/*.ts`.
4. The end of the answer. "Partial results" and "Skipped" mean that files were left out: too large, not text, or too many. Search again in a smaller folder.
5. Hidden files, with `"hidden":true`: `.github`, `.env.example`, tool settings.
6. What Git ignores: `node_modules`, build results, logs. The rules of the whole repository count, also for a search in one of its folders. Name such a folder in `path` and it is searched: `grep {"pattern":"class Router","path":"node_modules/express/lib"}`.
7. Text that lives elsewhere: a translation file, a database, a server, a dependency.

Then say what you searched and where: "no use of `legacyAuth` in `src`, `web` and `scripts`" is a statement the user can check.

## A flood of matches
Add what only the right place has: the word that defines it (`fn `, `def `, `class `, `export const `), the folder, the kind of file, `\b` at both ends. To see which files are affected and not each line, search in one folder after the other.

## The source of a dependency
It often settles what its documentation leaves open, and it is the version this project really uses.
- JavaScript: `node_modules/NAME`, in the project.
- Python: `.venv/lib/python3.12/site-packages/NAME`, with the version of the project.
- Rust: `~/.cargo/registry/src`, one folder per registry, then `NAME-VERSION`.
- Go: `~/go/pkg/mod`, with the path of the module.

The last two are outside the project. Auto and Bypass open them with `read` and `grep`. In Read Only and Plan they stay closed, so say what you could not check.

## How does this work?
1. Start from what the user sees: the text on the screen, the address, the command, the error message.
2. Follow it to the function that produces it, and from there to its callers: `grep {"pattern":"\\bbuild_report\\b"}`.
3. Read the test that covers it. Tests say what the code promises.
4. Look for what a text search cannot follow: events, routes, plugins, names resolved from configuration. Search for the place that registers them.
5. Stop when you can name the file and the line that decide the behavior, and check with one more reading that nothing changes it on the way.

## Where does this value come from?
Search for the name of the setting, then for each place that writes it: the default in the code, the configuration file, the environment variable, the flag, the test. The last one to write wins, so the order matters more than the list.

## Before you rename or remove
Search for the name everywhere: code, tests, documentation, configuration, scripts, CI, and text in quotes. Search for its parts too. When it is part of a public interface, code outside this project may use it, and no search here shows that. Tell the user.

## When history has the answer
In Auto and Bypass, Git remembers what is gone: `git log --oneline -S "legacyAuth"` lists the commits that added or removed the text, `git log -p -- PATH` shows how a file changed, and `git blame -L 40,60 PATH` who wrote the lines and in which commit. The message of that commit often gives the reason that the code does not.
