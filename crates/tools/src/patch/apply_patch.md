Change one or more files with one patch. Use it for several hunks at once and to add, rename or delete files.

*** Begin Patch
*** Update File: src/app.rs
@@ fn handle_request(request: Request) -> Response {
 unchanged line (starts with a space)
-line to remove
+line to add
 unchanged line
*** Add File: src/new.rs
+every line of a new file starts with +
*** Delete File: src/old.rs
*** End Patch

- Every section is checked before anything is written. When one does not fit, no file changes.
- One section per file, with its hunks in the order of the file. Paths are relative to the working directory.
- Each hunk starts with @@. Text after @@ is optional and helps to find the place: one complete line above the change, such as the first line of the function. A part of a line is not found.
- Give 2 or 3 unchanged lines before and after each change, copied from read without the line numbers.
- To rename a file, put `*** Move to: new/path` right after its `*** Update File:` line. Hunks are optional then.
- Files under Update need to have been read, as with update. Add File never replaces an existing file.
