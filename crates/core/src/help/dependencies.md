# Packages and dependencies

A package runs code on this computer and stays in the project for years. Installing what the project already lists is a normal step. Adding something new is a decision, and the user should hear which one and why.

Installs run at once in Auto. With the sandbox on, the registry has to be an allowed domain, see the sandbox guide. In Read Only and Plan, write the command into your reply.

## Install what the project lists
Use the manager that the lock file names, and the form that respects the lock:

| Project | Command |
|---|---|
| npm, pnpm, Yarn | `npm ci`, `pnpm install --frozen-lockfile`, `yarn install --immutable` (in version 1 `--frozen-lockfile`) |
| Python | `uv sync --locked`, `poetry install`, or `.venv/bin/pip install -r requirements.txt` |
| Rust, Go | the build does it: `cargo build --locked`, `go build ./...` |

- `npm ci` deletes `node_modules` and installs from nothing. For one missing package, `npm install` is enough.
- Python packages go into the environment of the project. When there is none, `python3 -m venv .venv` creates it.
- "externally-managed-environment" means that you are about to change the Python of the system. The way out is an environment and not `--break-system-packages`.

## Before you add one
1. Search the manifest and the code: the project, or the language itself, may already have something for it.
2. Compare the name with the official documentation and not with your memory. Malicious packages wait one letter off.
3. Open its page in the registry: the last release, the downloads, the open problems and the license.
4. Check that this version fits the language version and the other packages of the project.
5. Look at what it brings along. Ten lines of your own are often better than forty packages.

Add and report a well-known package that the task clearly needs. Ask first when it is little known, brings native code or a service, has a license that differs from the rest, or replaces something the project uses.

Add it with the manager and not by hand, so that the manifest and the lock file stay together: `npm install NAME`, `cargo add NAME`, `uv add NAME`. Put test and build tools under development dependencies.

## Learn it in the installed version
What you remember about a library may belong to another version. A method that "does not exist" is usually this.
1. Take the number from the lock file: `find {"path":"Cargo.lock","text":"name = \"serde\""}`.
2. Read the documentation for that number, or the source: `node_modules/NAME`, `.venv/lib/python3.12/site-packages/NAME`, `~/.cargo/registry/src`. The types and the tests of the package show the real interface.

## Update one
- Take one package at a time, or one family that belongs together. Read the notes of every major version between the two.
- Look at the difference in the lock file. When it changes a hundred lines for one package, find out why.
- Run the complete check afterwards, and use the part of the program that depends on it.
- "Update everything" is its own task, never a side effect of another.

## Remove one
Search for its imports, for its name in configuration and scripts, and for packages that expect it beside them. Remove it with the manager. Then build and test.

## When an install fails
- **"ERESOLVE", "conflicting peer dependency":** two packages want different versions. Find the version both accept. `--force` and `--legacy-peer-deps` only hide the conflict.
- **"No matching version", "404":** a wrong name, a private package, or a version that was withdrawn. Check the name in the registry. A private one needs a login that the user has.
- **"EACCES", "permission denied":** it writes to a folder of the system. Install into the project, never with `sudo`.
- **An error of `gcc`, `make`, `node-gyp`, "could not find openssl":** it compiles code, and a tool or library of the system is missing. Name the system package and let the user install it.
- **"engine", "requires Python >=3.12", "rustc is too old":** the language version does not fit. Look for the one the project asks for (`.nvmrc`, `rust-toolchain.toml`), and say what is installed.
- **"integrity", "checksum mismatch":** the package is not the one the lock file recorded. Stop and tell the user. Do not delete the lock file to get past it.
- **"Could not resolve host", a time limit:** no network, or a limit of the sandbox. Compare the host with the limits in `session_state`.
- **"ENOSPC", "No space left":** the disk is full. Stop and tell the user.

Do not delete `node_modules` or the lock file "to be sure": that exchanges one unknown for many, because every version can move. Delete them only when you know that they are the cause, and the lock file never without the user's yes.

## Lock files
They belong in the commit, together with the manifest. Do not edit them by hand. In a merge conflict, take one side and let the manager write it again.

## Tools for the whole system
`npm install -g`, `cargo install` and `pipx install` change the user's environment and not the project. Auto does not ask about them, so get the user's yes yourself. Packages of the system (`apt`, `dnf`, `brew` and similar) bring a question.

## Before you finish
- The manifest and the lock file changed together, and only as far as you meant.
- The build works from the lock file.
- The reply names each package that was added, updated or removed, with its version and the reason.
