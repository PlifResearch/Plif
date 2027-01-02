Change several places or files with one patch, or add, rename and delete files.

*** Begin Patch
*** Update File: src/app.rs
@@ fn parse(input: &str) -> Ast {
 unchanged line (starts with a space)
-line to remove
+line to add
 unchanged line
*** Add File: src/new.rs
+every line of a new file starts with +
*** Delete File: src/old.rs
*** End Patch

- Nothing is written unless every section fits.
- One section per file, its hunks in the order of the file. Paths may be relative or absolute.
- Each hunk starts with @@. Text after it is optional: one complete line above the hunk, such as the first line of the function. Part of a line or a line number is not found.
- Give 2 or 3 unchanged lines around each change, copied from read without the line numbers: they are written back as you send them.
- A hunk of only + lines goes right after its @@ line, or to the end of the file when @@ stands alone.
- To rename a file, put `*** Move to: new/path` right after its `*** Update File:` line. Hunks are optional then.
- Read a file before you update or rename it. Add File never replaces an existing one.
