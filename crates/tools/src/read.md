Read a text file, an image or a directory listing.

- Text comes back as `N<TAB>line`, with 1-based line numbers. The number and the tab are not in the file: leave them out when you copy text into update or apply_patch.
- Up to 2000 lines per call. Use offset and limit for part of a longer file. The last line of the result says where to continue.
- Lines longer than 2000 characters are cut, and the cut is marked.
- A directory returns its entries, with / after each folder.
- Reading is what unlocks an edit: write, update and apply_patch only accept a file you read since this conversation started or was last summarized.
