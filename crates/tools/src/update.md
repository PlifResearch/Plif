Replace an exact piece of text in an existing file: old_string becomes new_string.

- The default way to change code: a few lines, a whole function, a block inserted next to a line that you repeat, a block deleted.
- old_string must match the file character for character, indentation and blank lines included, and appear only once. Add neighboring lines until it does, or set replace_all to change every occurrence.
- Copy the text from read, without the `N<TAB>` prefix.
- Read the file first. When something else wrote to it after that, the edit is refused and you read it again. Your own edits do not count.
- Line endings and BOM stay as they are.
