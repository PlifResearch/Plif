Replace exact text in an existing file: old_string becomes new_string.

- The default way to change code. To insert, repeat a neighboring line in both strings. To delete, leave new_string empty.
- Copy old_string from read, without the `N<TAB>` prefix. It must match the file character for character, indentation and blank lines included, and appear only once. Add neighboring lines until it does, or set replace_all to change every occurrence.
- Read the file first, and again after a command, a formatter or the user wrote to it, or the edit is refused. Your own edits do not bring that refusal, but they move lines, so copy from a fresh reading.
- The file keeps its BOM and its main line ending, LF or CRLF.
