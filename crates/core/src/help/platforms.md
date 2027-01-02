# Windows, macOS, Linux

"This session" names the system and the shell, in its lines "Platform" and "Shell used by bash". A command that is right on one system can fail, or do something else, on another. Look at both lines before you write one from habit.

## Which shell runs your command
| Shell in "This session" | Where | Write |
|---|---|---|
| `bash (...)` | Linux, macOS | bash |
| `Git Bash (...)` | Windows with Git installed | bash, with the programs of Windows behind it |
| `sh (...)` | a system without bash, such as Alpine | plain sh: no `[[ ]]`, no arrays, no `set -o pipefail` in old versions |
| `PowerShell (...)` | Windows without Git Bash | PowerShell: version 7 when the path ends in `pwsh.exe`, version 5 when it is `powershell.exe` |

## PowerShell in place of bash
| bash | PowerShell |
|---|---|
| `A && B` | `A; if ($?) { B }`. `&&` exists only from version 7 on |
| `export NAME=value` | `$env:NAME = "value"` |
| `$HOME/x` | `"$HOME\x"` |
| `command -v NAME` | `Get-Command NAME` |
| `cat x \| head -20` | `Get-Content x -TotalCount 20` |
| `mktemp -d` | `New-Item -ItemType Directory -Path "$env:TEMP\$(New-Guid)"` |
| `curl URL` | `curl.exe URL`. In version 5, `curl` is the name of something else |

- Double quotes inside an argument of a program are often lost in version 5. Put the text into a file and pass the file.
- `>` in version 5 writes UTF-16, which many programs do not read. Use `Set-Content -Encoding utf8`, or better the `write` tool.
- Auto looks for `Remove-Item`, `del` and similar names, and knows bash much better than PowerShell. So check a destructive command yourself, with `-WhatIf` first.

## Windows and macOS
- There is no guard, see the sandbox guide.
- Capital letters in file names do not count: `Readme.md` and `README.md` are one file. A rename that changes only them is refused, because the target seems to exist. In Auto, `git mv` does it.

## Windows
- **Paths:** file tools take `src/app.ts` with `/` on every system. In JSON a backslash is written twice: `"C:\\work\\app"`.
- **Names:** `aux`, `con`, `nul`, a colon or a space at the end cannot be file names.
- **A file in use** cannot be deleted or replaced. An editor, a server or a virus scanner holds it. Close that first.
- **Line endings:** `git config core.autocrlf` may turn them around at every checkout. Plif keeps what a file has.
- **Scripts:** `npm` and `npx` are `.cmd` files. A program that starts them without a shell needs `npm.cmd`.
- **Rights:** something that asks for an administrator is the user's decision and happens in their window.
- **WSL** is a Linux with a file system of its own. A path like `/mnt/c/...` is slow and changes rights.

## macOS
- **The tools are the BSD versions:** `sed -i ''` instead of `sed -i`, `date -v+1d` instead of `date -d`, no `grep -P`, no `readlink -f` on older systems. `gsed` and `gdate` exist only when the user installed them.
- **`/bin/bash` is version 3.2:** no `declare -A`, no `${name,,}`, no `mapfile`.
- **"Operation not permitted"** in Documents, Desktop or Downloads: the system asks the user to give the terminal access to that folder.
- **`~/Library/...`** holds the settings of programs. Leave it alone unless the task is about it.

## Linux
- Distributions differ in the package manager and in names: `fd` is `fdfind` on Debian and Ubuntu, `python` may not exist beside `python3`.
- Alpine and other small systems have `musl` instead of `glibc`. A program that was compiled elsewhere may answer "not found" although it is there.
- The guard needs `bwrap`. Without it, or where the system does not allow it, Plif goes on without the guard and without a message. `session_state` mentions it only while it is on.

## Work that has to run on all three
- Build paths with the function of the language (`path.join`, `pathlib`, `Path::join`), never by joining text with `/`.
- Read and write text as UTF-8 by name, and accept both line endings.
- Do not rely on the order of files in a folder, on capital letters in names, or on a folder called /tmp.
- In `package.json`, avoid `rm -rf`, `export` and single quotes. Use a small script in the language of the project.
- Put the executable right into Git: `git update-index --chmod=+x script.sh`. Windows does not know it.
- Time zones and language differ. Tests set both.

You can check only the system you are on. Name the others in the reply as not tried, unless the CI covers them, and then look at its result.
