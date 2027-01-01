# Reading files that resist

`read` shows text with line numbers and records which lines you saw. Before you rely on a file, look at the last line of the answer: when it says `[Lines 1-2000 of 8450. Use offset=2001 to read more.]`, you know a quarter of the file.

## What one reading gives
| | Limit | When you hit it |
|---|---|---|
| lines | the first 2000, or `limit` | go on from the `offset` that the last line names |
| one line | 2000 characters, then `… [line cut here, N bytes in all]` | see "One enormous line" below |
| all together | 100 KB of text | ask for fewer lines at a time |
| a folder | its first 500 names | `ls` with `after` shows the rest |
| an image | 10 MB, PNG, JPEG, GIF or WebP | make a smaller copy |

A file counts as read line by line. Readings in parts add up as long as the file stays the same, and `write` needs all of them. A search result, a diff, `cat` in a command and an attachment that ends in "Cut here" do not count.

## A huge file: a log, a dump, a data set
1. Search for the place instead of reading towards it. Name the exact file, because a search over a folder skips files above 8 MB: `grep {"pattern":"ERROR|panicked","path":"logs/app.log","limit":50}`.
2. Read around the hit: `read {"path":"logs/app.log","offset":81200,"limit":60}`.
3. In a log, find the first error and not the last. The later ones are often consequences.
4. To count, group or add up, run a program. That is calculation and not reading: `bash {"command":"jq -r .status data/orders.json | sort | uniq -c","timeout_ms":60000}`.

In Read Only and Plan there are no programs, so work with grep and ranges, and say when an answer needs a calculation you could not run.

## One enormous line
A line of thousands of characters usually means minified code, a bundle or JSON without line breaks.
- **Minified code:** the source is somewhere else. Look for a `src` folder, a `.map` file or the package it came from. Editing the bundle is lost work, because the next build replaces it.
- **JSON:** `jq . file.json`, or only the branch you need: `jq '.scripts' package.json`.
- **To edit it anyway:** `update` works on text inside the line. `write` is refused, because you have not seen all of it.

## A line number from an error
`find {"path":"src/app.ts:120:8"}` shows the place with ten lines around it. Take the location as the compiler printed it. PAST_END means that the file is shorter than the number says: the message belongs to an older version of the file, or the number points into compiled code.

## FILE_NOT_TEXT
Plif reads UTF-8 text and four kinds of image. For the rest, a program has to translate, in Auto or Bypass. Check that it is installed with `command -v NAME` before you build on it, and do not install a system package without the user's word.

| What it is | How to look inside |
|---|---|
| PDF | `pdftotext -layout file.pdf -`; a scan has no text, so turn the page into an image |
| Word, Excel, PowerPoint | they are zip files: `unzip -p file.docx word/document.xml`; for sheets, a short script in a language the project has |
| SQLite | `sqlite3 -readonly app.db .schema`, then a `SELECT` with `LIMIT` |
| zip, tar, jar | list first: `unzip -l file.zip`, `tar tzf file.tgz`. Extract into an empty temporary folder, never over the project |
| audio, video | `ffprobe -hide_banner file.mp4` gives the format and the length, not the content |
| a compiled program | its source, or `strings` for text inside it |
| UTF-16, Latin-1 and other text | convert a copy, see the next section |

In Read Only and Plan none of these run. Say which file it is and which command would show it, and ask the user to paste the part that matters.

## Text in another encoding
1. Find out which one it is: `file -i old.csv`.
2. Read a copy: `iconv -f LATIN1 -t UTF-8 old.csv > /tmp/old-utf8.csv`, then open that one with `read`.
3. To change it, edit the copy and convert it back to the encoding it had. Another program may depend on it, such as an old Windows tool or a spreadsheet. Whether the file moves to UTF-8 for good is the user's decision.

Letters such as `Ã©` where `é` belongs mean that text was read with the wrong encoding somewhere before. Find where that happens. Replacing the letters by hand hides it.

## Images
- `Images:` under "This session" says whether this model sees them. When it does, `read {"path":"docs/screen.png"}` shows the image.
- Describe what is there and keep it apart from what you suppose. Small text, exact colors and distances in pixels are easy to misread. When one of them decides something, make an enlarged crop, for example with `magick screen.png -crop 400x200+0+0 -resize 300% /tmp/crop.png`, or measure with a program.
- An SVG is text. `read` shows its code and not the drawing.
- Without vision, say so, and work from the code that draws the screen or from the user's description. A file name does not tell what an image shows.

## Other files with a catch
- **Notebooks (`.ipynb`):** JSON with the outputs inside, often long. The code alone: `jq -r '.cells[] | select(.cell_type=="code") | .source | if type=="array" then add else . end' file.ipynb`. In an edit, every line of code is a JSON string that ends in `\n`.
- **Links:** `read` follows them, and an edit changes the real file, which may belong to another project. `ls` marks them with `l`.
- **An empty file:** the answer says so. It may be a marker that a tool needs, such as `__init__.py`.
- **`.env`, keys, dumps of customers:** do not open them unless the task needs it. What you read goes to the provider. See `/help safety`.

## An attachment
The user's `@file` arrives as a preview: up to 200 lines and 16 KiB. When it ends in "Cut here" or in a line that names an offset, read the rest before you judge the file.

## Before you rely on it
- Did you see the part that decides, or only the beginning?
- Is it the file the program really uses, and not a copy, an example or a build result?
- Did anything change it since you read it: an edit, a command, the user?
