# Editing safely

The text you replace has to come from a reading you made a moment ago. Plif refuses an edit to a file that you did not read or that changed on disk, and that protects the file. Whether it is the right file, the right place and all of the places is still up to you.

## Pick the tool
| The change | Tool |
|---|---|
| one place, or the same text everywhere in one file | `update` |
| several places, several files, a rename or a deletion | `apply_patch` |
| a new file | `write`, or `apply_patch` with Add File |
| nearly every line of a small file | `write`, after reading all of it |

To change five lines with `write` you would have to retype the whole file, and a line lost on the way goes unnoticed. In a command, `sed -i`, `echo >` and heredocs skip the record of what you read, so your next edit of that file is refused.

## The rhythm of one edit
1. Read the region with some lines around it: `read {"path":"src/page.ts","offset":30,"limit":40}`.
2. Think of what the change pulls along: an import, a comma, a closing brace, a caller, a type.
3. Copy the old text from that reading. The number and the tab at the start of each line belong to `read` and not to the file.
4. Edit.
5. Read the result when the change was large or the structure around it matters.
6. Run the check that covers it.

Go back to step 1 right before the edit when anything happened in between: another edit in this file, a command, a notice, a few replies of other work. Reading 40 lines again costs less than an edit in the wrong place.

When an edit is refused, read those lines again and build the call from them. After the second refusal in the same place, stop editing: read the whole function, check that this is the right file and the right branch, and choose a shorter old text.

## update
Suppose `read` showed lines 41 and 42 as `const limit = 10;` and `return rows.slice(0, limit);`, both with two spaces of indentation.

- Wrong, because the line number came along: `update {"path":"src/page.ts","old_string":"41\t  const limit = 10;","new_string":"  const limit = 20;"}`
- Wrong when `limit = 10` is also in another function: `update {"path":"src/page.ts","old_string":"limit = 10","new_string":"limit = 20"}`
- Right, because the second line makes the place unique: `update {"path":"src/page.ts","old_string":"  const limit = 10;\n  return rows.slice(0, limit);","new_string":"  const limit = 20;\n  return rows.slice(0, limit);"}`

Every character has to match: tabs, trailing spaces, quotes, line breaks. Line endings are handled for you, so write `\n` even in a file with CRLF. Two or three lines are usually enough. The more you quote, the more there is to get wrong.

`replace_all` changes every occurrence in the file, also inside longer names, comments and strings. Search first and look at each one. To rename `user` with it turns `username` into something else.

## apply_patch
One text with one section per file. This patch renames a file while changing it, adds a second and deletes a third:

```
*** Begin Patch
*** Update File: src/page.ts
*** Move to: src/list.ts
@@ export function page(rows: Row[]) {
-  const limit = 10;
+  const limit = LIMIT;
   return rows.slice(0, limit);
*** Add File: src/limits.ts
+export const LIMIT = 20;
*** Delete File: src/old.ts
*** End Patch
```

- Inside a section, a line starts with a space (it stays), `-` (it goes) or `+` (it is new). The marker comes before the indentation: a line indented by two spaces that stays starts with three.
- `@@` opens a hunk. The text after it is optional and narrows the place: it has to be one complete line of the file, such as the first line of the function, and the search goes on below it. A fragment of that line is not found.
- Three lines of context are enough. The hunks of a file go in the order of the file, and each file appears once in the patch.
- A hunk with only `+` lines goes in right after the line named by `@@`, or at the end of the file when none is named.
- Plif checks the whole patch before it writes. When one hunk does not match, no file changed, so correct it and send all of it again.
- The format is not a unified diff. `---`, `+++` and line numbers after `@@` are refused.

## The same change in many places
1. Search for every place and count them: `grep {"pattern":"\\bparse_args\\b","path":"src","limit":200}`.
2. Sort them: real uses, other things with the same name, text in documentation, names kept in stored data or a public interface. The last kind may have to stay.
3. Change one and run the check. You learn whether the approach holds before it costs thirty edits.
4. Change the rest in patches of a few files. Keep a definition and its callers in the same patch, so that the project is never half renamed.
5. Search for the old name again. What is left is either deliberate or forgotten.

A purely mechanical change over dozens of files is work for the tool of the language: `cargo fix`, `gofmt -r`, a codemod. Before you run it, look at `git status`: files with uncommitted work of the user would mix both changes. Afterwards read its diff. Every file it touched has to be read again before you edit it.

## A new file
- Look at two files of the same kind first, for the name, the folder, the header and the way they export.
- Register it where the project expects it: the list of modules, the index, the routes, the build file. A file that nothing imports breaks nothing and does nothing.
- `write` replaces a file that is already there. When you expected a new one and the result says "Overwrote", stop and compare.

## Moving and deleting
- Before you move a file, search for its path and its module name in code, configuration, scripts, tests and documentation, and change them in the same patch.
- Before you delete one, read it and search for who uses it. `Delete File` does not require a reading, and Plif has no undo. In Auto the user is asked, except for files you created here with `write` or `apply_patch`.
- When the request does not name the deletion, say which file looks unused and why, and leave it.

## Files that need more care
- **Generated code, build output, lock files:** the next run of the generator erases your edit. Find the source and run the generator. The header of the file or the scripts of the project usually name it. For lock files, see `/help dependencies`.
- **JSON, YAML, TOML:** keep the order, the comments and the indentation, and parse the file afterwards, for example with `jq . package.json`. One extra comma stops the whole project.
- **Files that other programs run:** Git hooks, CI workflows, package scripts, shell profiles. An edit there runs later on someone else's machine or account, so change them only when the task is about them, and say so.
- **Migrations that already ran:** add a new one. Changing the old one leaves databases that no longer match the code.
- **A test snapshot:** update it only after you looked at the difference and it is the one you intended.
- **Very long lines, other encodings, files above 20 MiB:** see `/help reading`.

## Someone else is in the file
The user may be editing at the same time. FILE_CHANGED means exactly that, or that a command of yours rewrote the file. Read it again and put only your change on top of what is there. When both of you are in the same lines, say so and ask which version stays.

Changes that were there before you started are the user's work, even when they look unfinished. Do not tidy them, complete them or take them back.

## When the mode has no edits
In Read Only and Plan, give a change so that it can be applied without you: the path, the exact old text and the new text, each in a code block. Say that it was not applied. "Change the limit in page.ts" is not enough.

## Before you go on
- `git diff --stat`, or your own list of calls, shows only files you meant to touch.
- Nothing is left from the investigation: prints, commented code, temporary names.
- Imports, documentation and tests that mention the old behavior were changed too.
- The check ran after the last edit, and not before it.
