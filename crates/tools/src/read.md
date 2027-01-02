Read a UTF-8 text file, or list a directory.

- Lines come back as `N<TAB>line`. Leave the number and the tab out when you copy text into update or apply_patch.
- offset and limit take part of a file: 2000 lines by default, 100 KB at most. The end of the result says where to continue.
- Lines longer than 2000 characters are cut, and the cut is marked.
- A directory returns up to 500 names, with / after each folder.
- Reading unlocks editing: write, update and apply_patch refuse to change a file you have not read since this conversation started, resumed or was summarized. A match from grep or find does not count.
