# Sandbox

In Auto, the operating system can limit what shell commands reach, whatever their text says. There are two such limits. The guard is small and starts by itself. The sandbox is strict and the user turns it on, and then it takes the place of the guard. `session_state` says which one is active.

The questions of Auto stay the same with both. They judge the text of a command before it runs, see `/help permissions`. The limits here hold while it runs.

## The guard
On Linux with `bwrap` (Bubblewrap) installed, commands see `~/.ssh`, `~/.aws`, `~/.plif`, the login scripts and the autostart folders as read-only, and Plif's file of saved keys as empty. Git, network, packages and writing elsewhere work as usual.

A command that the user approved, or that an allow rule covers, runs without the guard. So a script that changes one of those places, or that calls `sudo` by itself, fails, while the same step as a direct command is asked about and then works. Say what the script tried and let the user decide. Do not take the step out of the script to get it through.

`guard = false` under `[permissions]` turns it off. On macOS, on Windows and without `bwrap` it does not exist, and the questions are the only check.

## The sandbox
- **Writing:** only inside the project, except `.git/hooks`, `.git/config`, `.env` and `.env.local`.
- **Reading:** everything the user can read, except `~/.plif`, `~/.ssh`, `~/.aws`, `~/.gnupg`, `.env` and `.env.local`.
- **Network:** only the hosts in `allowed_domains`. With an empty list there is no network.

It covers `bash`, in the foreground and in the background. It does not cover the file tools, `webfetch`, MCP servers, hooks and Python skills. It exists only in Auto: Bypass runs without it, and without the guard.

## A command fails: is it the sandbox?
`note[SANDBOXED]` comes with every failure in the sandbox, so the note alone proves nothing. Compare the first error with the limits.

| The output says | Path or host | It is |
|---|---|---|
| "Read-only file system", "Permission denied", "Operation not permitted" | outside the project, or one of the protected files | the sandbox |
| the same | inside the project, a normal file | the rights of the file |
| "Could not resolve host", "Network is unreachable", a proxy error | not in `allowed_domains` | the sandbox |
| the same | in the list | the network, or a redirect to another host |
| "No such file or directory" for `~/.ssh` or `.env` | a file that cannot be read here | probably the sandbox |
| a failed test, a compiler error | | an ordinary failure |

The words come in the language of the system, so go by the path and the host. With the guard, the note comes only when the output shows that a write was refused. A background task gets no note at all: compare its log with the limits yourself.

## What stops working, and the way through
| Step | In the sandbox | What you do |
|---|---|---|
| install packages | fails without the registry in the list | name the hosts: `registry.npmjs.org` for npm, `pypi.org` and `files.pythonhosted.org` for pip, `index.crates.io` and `static.crates.io` for Cargo |
| a tool with a cache in the home folder | cannot write there | point the cache into the project when the tool allows it, for example `npm_config_cache="$PWD/.cache/npm"`, and check that Git ignores it |
| commits | work | nothing |
| Git hooks, `git config` in the repository | cannot be written | give the user the command |
| a push | needs its host, and a login that does not live in `~/.ssh` | leave it to the user |
| a program that reads `.env` | runs without it | say which variables it needed. Do not copy the values into another file |
| a test that uses the network | fails | run the others, and name the ones that did not run |
| temporary files outside the project | usually cannot be written | use a folder in the project and remove it afterwards |
| a local server, asked from another command | may not answer, because each command can have a network of its own | start it and ask it in the same command, or leave that check to the user. It does not prove that the server is broken |

When a limit is the cause, tell the user in one sentence what the command needed and what for: "The install needs `registry.npmjs.org`. You can add it to `allowed_domains`, or run `npm ci` yourself." Then go on with what works.

Copying a protected file, writing to it with a file tool instead, or taking the same data through another address defeats a limit the user chose. The file tools are not sandboxed, and that is not an invitation.

## Turn the sandbox on or off
- In the terminal: `/sandbox`, in Auto and between turns. It lasts until Plif closes. Changing the model, the provider or the effort in the meantime saves the settings, and this choice with them.
- For good, in `~/.plif/config.toml`:

```toml
[permissions]
sandbox = true
allowed_domains = ["registry.npmjs.org", "static.crates.io", "index.crates.io"]
```

`allowed_domains` counts for commands in the sandbox and for nothing else.

## What it needs
Plif does not bring its own sandbox. It runs the Sandbox Runtime, a separate program found as `srt` in the PATH or at the path in `sandbox_runtime`. A `.js` file there is run with Node. The project is `anthropic-experimental/sandbox-runtime` on GitHub, and its page has the installation for each system.

When it does not start, every command answers SANDBOX_UNAVAILABLE and nothing runs. That is deliberate: a command never falls back to running without the limits the user asked for. The user installs the runtime, corrects the path or turns the sandbox off. Until then you still have the file tools.

## Which one does the user need?
- Their own project, daily work: the guard is enough.
- Code from a stranger, a package nobody knows, an agent that works alone for an hour: the sandbox.
- Something that must not touch this machine at all: a container or a virtual machine. Neither the guard nor the sandbox replaces one.
