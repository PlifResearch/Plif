# Sandbox

In Auto, the operating system can limit what a shell command reaches, whatever its text says. There are two such limits, and `session_state` says which one is on. The guard is small and starts by itself. The sandbox is strict, and when the user turns it on, it takes the place of the guard. When a limit stops a command, tell the user what it needed and go on with what works.

## The limits
| | Guard | Sandbox |
|---|---|---|
| Writing | everywhere the user can, except `~/.ssh`, `~/.aws`, `~/.plif`, the login scripts and the autostart folders | only inside the project, except `.git/hooks`, `.git/config`, `.env` and `.env.local` |
| Reading | everything the user can. Plif's file of saved keys looks empty | everything the user can, except `~/.plif`, `~/.ssh`, `~/.aws`, `~/.gnupg`, `.env` and `.env.local` |
| Network | open | only the hosts in `allowed_domains`, and none when the list is empty |
| After a yes, or with an allow rule | the command runs without it | the command stays inside it |

Both cover `bash`, in the foreground and in the background. Neither covers the file tools, `webfetch`, MCP servers, hooks or Python skills. Bypass runs without both. The questions of Auto stay the same: they judge the text of a command before it runs, see the permissions guide.

## A command failed: is it a limit?
Compare the path or the host in the first error with the limits. The words come in the language of the system.

| The output says | Path or host | It is |
|---|---|---|
| "Read-only file system", "Permission denied", "Operation not permitted" | one that the limits close | a limit |
| the same | any other | the rights of the file |
| "Could not resolve host", "Network is unreachable", a proxy error | not in `allowed_domains`, with the sandbox on | a limit |
| the same | any other | the network, or a redirect to another host |
| "No such file or directory" for `~/.ssh` or `.env` | a file that cannot be read here | probably a limit |
| a failed test, a compiler error | | an ordinary failure |

- In the sandbox, `note[SANDBOXED]` comes with every failure, so the note alone proves nothing.
- With the guard, it comes only when the output shows that a write was refused.
- A background task gets no note. Compare its log with the limits yourself.

When it is a limit, say in one sentence what the command needed and what for: "The install needs `registry.npmjs.org`. You can add it to `allowed_domains`, or run `npm ci` yourself." Do not copy a protected file, write to it with a file tool or get the same data through another address. That defeats a limit the user chose.

## A script that the guard stopped
A script that writes to a place the guard closes, or that calls `sudo` by itself, fails. As a direct command, the same step is asked about and, after a yes, runs without the guard. Say what the script tried and let the user decide. They can also run the script themselves, or add an allow rule for that exact command. Do not cut the step out of the script so that the rest gets through.

The guard needs Linux and a working `bwrap` (Bubblewrap). Without them, as on macOS and Windows, it does not exist, and the questions are the only check. `guard = false` under `[permissions]` turns it off.

## What stops working in the sandbox, and the way through
- **Installing packages** needs the registry in `allowed_domains`. Name the hosts: `registry.npmjs.org` for npm, `pypi.org` and `files.pythonhosted.org` for pip, `index.crates.io` and `static.crates.io` for Cargo.
- **A cache in the home folder** cannot be written. Point it into the project when the tool allows it, for example `npm_config_cache="$PWD/.cache/npm"`, and check that Git ignores it.
- **Git hooks and the repository's `git config`** cannot be written. Give the user the command. Commits work.
- **A push** needs its host, and a login that does not live in `~/.ssh`. Leave it to the user.
- **A program that reads `.env`** runs without it. Say which variables it needed. Do not copy the values into another file.
- **A test that uses the network** fails. Run the others, and name the ones that did not run.
- **Temporary files outside the project** usually cannot be written. Use a folder in the project and remove it afterwards.
- **A local server asked from another command** may not answer, because each command can have a network of its own. Start it and ask it in the same command, or leave that check to the user. It does not prove that the server is broken.

## Turn the sandbox on or off
- In the terminal: `/sandbox`, in Auto and between turns. It lasts until Plif closes. Changing the model, the provider or the effort in the meantime saves the settings, and this choice with them.
- For good, from the next start, in `~/.plif/config.toml`:

```toml
[permissions]
sandbox = true
allowed_domains = ["registry.npmjs.org", "static.crates.io", "index.crates.io"]
```

`allowed_domains` counts for commands in the sandbox and for nothing else.

## What the sandbox needs
Plif does not bring its own sandbox. It runs the Sandbox Runtime, a separate program found as `srt` in the PATH or at the path in `sandbox_runtime`. A `.js` file there is run with Node. The project is `anthropic-experimental/sandbox-runtime` on GitHub, and its page has the installation for each system.

When it does not start, every command answers SANDBOX_UNAVAILABLE and nothing runs: a command never falls back to running without the limits the user asked for. The user installs the runtime, corrects the path or turns the sandbox off. Until then you still have the file tools.

## Which one does the user need?
- Their own project, daily work: the guard is enough.
- Code from a stranger, a package nobody knows, an agent that works alone for an hour: the sandbox.
- Something that must not touch this machine at all: a container or a virtual machine. Neither the guard nor the sandbox replaces one.
