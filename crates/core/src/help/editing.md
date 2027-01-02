# Editing safely

Plif refuses an edit to a file that you did not read or that changed on disk. Whether it is the right file, the right place and all of the places is up to you.

## After a refused edit
TEXT_NOT_FOUND and PATCH_MISMATCH mean that the file does not hold the text you sent: you quoted it from memory, the file changed since, or this is another copy of it.
1. Read those lines again and build the call from them.
2. After the second refusal in the same place, stop editing. Read the whole function, and check that this is the right file and the right branch.
3. Choose a shorter old text: two or three lines that appear only once.
4. When one hunk of a patch keeps failing, change that place with `update` and leave it out of the patch.

## Pick the tool
- `update`: one place, or the same text everywhere in one file.
- `apply_patch`: several places or files, a rename, a deletion.
- `write`: a new file, or nearly every line of a small file after reading all of it. For five lines you would have to retype the rest, and a line lost on the way goes unnoticed.
- Not `sed -i`, `echo >` or a heredoc in a command: they skip the record of what you read, so your next edit of that file is refused.

## One edit
1. Read the region with some lines around it: `read {"path":"src/page.ts","offset":30,"limit":40}`. Do it again when anything came in between: another edit in this file, a command, a notice, a few replies of other work.
2. Think of what the change pulls along: an import, a comma, a closing brace, a caller, a type.
3. Copy the old text from that reading, without the number and the tab that `read` puts before each line.
4. Edit. Read the result when the change was large or the structure around it matters.
5. Run the check that covers it.

## update
`read` showed lines 41 and 42 as `const limit = 10;` and `return rows.slice(0, limit);`, both indented by two spaces.
- Wrong, because the line number came along: `update {"path":"src/page.ts","old_string":"41\t  const limit = 10;","new_string":"  const limit = 20;"}`
- Wrong when `limit = 10` is also in another function: `update {"path":"src/page.ts","old_string":"limit = 10","new_string":"limit = 20"}`
- Right, because the second line makes the place unique: `update {"path":"src/page.ts","old_string":"  const limit = 10;\n  return rows.slice(0, limit);","new_string":"  const limit = 20;\n  return rows.slice(0, limit);"}`

Every character has to match: tabs, trailing spaces, quotes. Write `\n` even in a file with CRLF: Plif handles the line endings. The more you quote, the more there is to get wrong.

`replace_all` changes every occurrence in the file, also inside longer names, comments and strings: replacing `user` turns `username` into something else. Search first and look at each one.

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

- The first character of a line decides: a space keeps the line, `-` removes it, `+` adds it. The indentation comes after it, so a kept line indented by two spaces starts with three.
- `@@` opens a hunk. The text after it is optional and narrows the place: one complete line of the file, such as the first line of the function. A fragment of that line is not found. The search goes on below it, so do not repeat it in the hunk.
- Three lines of context are enough. Copy their indentation exactly: a hunk is found even when it differs, and the context is written back as you sent it.
- The hunks of a file go in the order of the file, and each file appears once.
- A hunk with only `+` lines goes in right after the line named by `@@`, or at the end of the file when none is named.
- When one hunk does not match, no file changed: correct it and send the whole patch again.
- This is not a unified diff. `---`, `+++` and line numbers after `@@` are refused.

## The same change in many places
1. Find and count every place, also in hidden files such as the CI: `grep {"pattern":"\\bparse_args\\b","hidden":true,"limit":200}`. When the answer says "Partial results", count folder by folder.
2. Sort them: real uses, other things with the same name, text in documentation, names kept in stored data or a public interface. The last kind may have to stay.
3. Change one and run the check, so that a wrong approach costs one edit and not thirty.
4. Change the rest in patches of a few files. Keep a definition and its callers in the same patch, so that the project is never half renamed.
5. Search for the old name again. What is left is either deliberate or forgotten.

A purely mechanical change over dozens of files is work for the tool of the language: `cargo fix`, `gofmt -r`, a codemod. Look at `git status` first: in files with the user's uncommitted work, both changes would mix. Read its diff afterwards, and read each file it touched again before you edit it.

## A new file
- Look at two files of the same kind first: the name, the folder, the header, the way they export.
- Register it where the project expects it: the list of modules, the index, the routes, the build file. A file that nothing imports does nothing.
- FILE_EXISTS from a patch, and FILE_NOT_READ or "Overwrote" from `write`, mean that the path was taken. Stop and compare: that file may be what you were about to write.

## Moving and deleting
- Before you move a file, search for its path and its module name in code, configuration, scripts, the CI, tests and documentation, and change them in the same patch.
- Before you delete one, read it and search for who uses it. `Delete File` does not require a reading, and Plif has no undo. In Auto the user is asked, except for caches, build output and files you created here with `write` or `apply_patch`.
- When the request does not name the deletion, say which file looks unused and why, and leave it.

## Files that need more care
- **Generated code, build output, lock files:** the next run of the generator erases your edit. Change the source and run the generator, which the header of the file or the scripts of the project usually name. For lock files, see the dependencies guide.
- **JSON, YAML, TOML:** keep the order, the comments and the indentation, and parse the file afterwards, for example with `jq . package.json`. One extra comma stops the whole project.
- **Files that other programs run:** Git hooks, CI workflows, package scripts, shell profiles. An edit there runs later on someone else's machine or account. Change them only when the task is about them, and say so.
- **Migrations that already ran:** add a new one. Changing the old one leaves databases that no longer match the code.
- **A test snapshot:** update it only after you looked at the difference and it is the one you intended.
- **Very long lines, other encodings, files above 20 MB:** see the reading guide.

## Someone else is in the file
FILE_CHANGED means that the user, a formatter or a command of yours wrote to the file after you read it. Read it again and put only your change on top of what is there. When the user is changing the same lines, say so and ask which version stays.

Changes from before you started are the user's work, even when they look unfinished. Do not tidy, complete or revert them.

## When the mode has no edits
In Read Only, write the change out with the path, the exact old text and the new text, each in a code block, and say that it was not applied. In Plan, make it a step of the plan, with the check that proves it.

## Before you go on
- `git diff --stat`, or your own list of calls, shows only files you meant to touch.
- Nothing is left from the investigation: prints, commented code, temporary names.
- Imports, documentation and tests that mention the old behavior were changed too.
- The check ran after the last edit.
