Create a file, or replace the whole content of an existing one.

- What you leave out of content is gone. To change part of a file, use update or apply_patch.
- Read every line of an existing file first: Plif refuses to replace lines you have not seen.
- Missing folders are created. An existing file keeps its BOM and its main line ending, LF or CRLF. A new one gets LF.
