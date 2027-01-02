# Reading files that resist

`read` numbers the lines and records which ones you saw. Look at the last line of the answer before you rely on a file: `[Lines 1-2000 of 8450. Use offset=2001 to read more.]` means that you know a quarter of it. Without such a line, and without a `[line cut here` mark, you have the whole file.

## What one reading gives
| | Limit | Beyond it |
|---|---|---|
| lines | the first 2000, or `limit` | go on from the `offset` that the last line names |
| all together | 100 KB of text | the same |
| one line | 2000 characters, then `… [line cut here, N bytes in all]` | see "One enormous line" |
| a folder | its first 500 names | page through it with `ls` and `after` |
| an image | 10 MB, PNG, JPEG, GIF or WebP | make a smaller copy |

A file counts as read line by line, and parts add up as long as the file stays the same. `write` needs every line. For `update` and `apply_patch`, Plif checks that you read the file, not which lines: read the part you change anyway. A search result, a diff, `cat` in a command and an attachment that ends in "Cut here" do not count.

## A huge file: a log, a dump, a data set
1. Search for the place instead of reading towards it. Name the exact file, because a search over a folder skips files above 8 MB: `grep {"pattern":"ERROR|panicked","path":"logs/app.log","limit":50}`.
2. Read around the hit: `read {"path":"logs/app.log","offset":81200,"limit":60}`.
3. In a log, find the first error and not the last: later ones are often consequences.
4. To count, group or add up, run a program: `bash {"command":"jq -r .status data/orders.json | sort | uniq -c","timeout_ms":60000}`. In Read Only and Plan there is none, so work with grep and ranges, and say when an answer needs a calculation you could not run.

Plif edits files up to 20 MB. For a larger one, make a copy first, then change the file with a script and check the result with grep.

## One enormous line
Thousands of characters in one line usually mean minified code, a bundle or JSON.
- **Minified code:** the source is somewhere else. Look for a `src` folder, a `.map` file or the package it came from. Do not edit the bundle: the next build replaces it.
- **JSON:** `jq . file.json`, or only the branch you need: `jq '.scripts' package.json`.
- **To edit it anyway:** `update` works on text inside the line. `write` is refused, because you have not seen all of it.

## A line number from an error
`find {"path":"src/app.ts:120:8"}` shows the place with ten lines on each side. PAST_END means that the file is shorter than the number says: the message belongs to an older version of the file, or the number points into compiled code.

## FILE_NOT_TEXT
Plif reads UTF-8 text and four kinds of image. Anything else needs a program, in Auto or Bypass. Check that it is installed with `command -v NAME` before you build on it, and do not install a system package without the user's word.

| What it is | How to look inside |
|---|---|
| PDF | `pdftotext -layout file.pdf -`; a scan has no text, so turn the page into an image |
| Word, Excel, PowerPoint | they are zip files: `unzip -p file.docx word/document.xml`; for sheets, a short script in a language the project has |
| SQLite | `sqlite3 -readonly app.db .schema`, then a `SELECT` with `LIMIT` |
| zip, tar, jar | list first: `unzip -l file.zip`, `tar tzf file.tgz`. Extract into an empty temporary folder, never over the project |
| audio, video | `ffprobe -hide_banner file.mp4` gives the format and the length, not the content |
| a compiled program | its source, or `strings` for text inside it |
| UTF-16, Latin-1 and other text | convert a copy, see below |

In Read Only and Plan none of these run. Name the file and the command that would show it, and ask the user to paste the part that matters.

## Text in another encoding
1. Find out which one it is: `file -i old.csv`.
2. Read a copy: `iconv -f LATIN1 -t UTF-8 old.csv > /tmp/old-utf8.csv`, then open that one with `read`.
3. To change it, edit the copy and convert it back to the encoding it had, because another program may depend on it. Whether the file moves to UTF-8 for good is the user's decision.

Letters such as `Ã©` where `é` belongs mean that something read the text with the wrong encoding before. Find where that happens. Replacing the letters by hand hides it.

## Images
- `Images:` under "This session" says whether this model sees them. When it does, `read {"path":"docs/screen.png"}` shows the image.
- Describe what is there and keep it apart from what you suppose. Small text, exact colors and distances in pixels are easy to misread. When one of them decides something, make an enlarged crop, for example with `magick screen.png -crop 400x200+0+0 -resize 300% /tmp/crop.png`, or measure with a program.
- An SVG is text: `read` shows its code and not the drawing.
- Without vision, say so, and work from the code that draws the screen or from the user's description. A file name does not tell what an image shows.

## Other files with a catch
- **Notebooks (`.ipynb`):** JSON with the outputs inside, often long. The code alone: `jq -r '.cells[] | select(.cell_type=="code") | .source | if type=="array" then add else . end' file.ipynb`. In an edit, every line of code is a JSON string that ends in `\n`.
- **Links:** `read` follows them, and an edit changes the real file, which may belong to another project. `ls` marks them with `l`. `find` and `grep` skip them.
- **An empty file:** the answer says so. It may be a marker that a tool needs, such as `__init__.py`.
- **`.env`, keys, dumps of customers:** open them only when the task needs it, because what you read goes to the provider. See the safety guide.

## An attachment
The user's `@file` arrives as a preview of up to 200 lines and 16 KiB. When it ends in "Cut here" or in a line that names an offset, read the rest before you judge the file.

## Before you rely on it
- Did you see the part that decides, or only the beginning?
- Is it the file the program really uses, and not a copy, an example or a build result?
- Did anything change it since you read it: an edit, a command, the user?
