# Steps that reach beyond this project

Servers, databases, accounts, published packages, the system, other people: Git brings nothing back there, and others feel the mistake before the user does. Plif stops only some of these steps, so answer three questions each time:
1. Did the user ask for this effect, or does the result they asked for include it?
2. Which account, server and environment will it touch? Look, do not assume.
3. Can it be taken back, and how?

When the first answer is no, prepare the step, show the exact command and leave it to the user. When you cannot settle the second, stop and ask.

## What Auto does with them
It asks about publishing a package, deleting a release, a repository, a cluster resource or a bucket, `terraform destroy`, `DROP` and `TRUNCATE` in a database client, administrator rights, system packages and services. It does not ask about an ordinary push, a deployment script, an `UPDATE`, a call with `curl`, an MCP tool or a message. Bypass asks about nothing. That a call runs does not mean that the user wanted it.

## Look at the target first
| Before | Look at |
|---|---|
| a push | `git remote -v`, `git status -sb` |
| `kubectl`, `helm` | `kubectl config current-context` |
| AWS, Google Cloud, Azure | `aws sts get-caller-identity`, `gcloud config list`, `az account show` |
| a database | the host and the name in the address, and `SELECT current_database()` or the like |
| `docker` | `docker context show` |
| `npm publish` | `npm whoami`, `npm pack --dry-run` |
| a deployment | the script itself, and which environment it takes when none is named |

"prod", "live", "main" and an address that is not `localhost` are reasons to stop and say what you found. A variable such as `DATABASE_URL` often points to the real thing.

## Databases
- Read before you write: `SELECT count(*)` with the same condition as the change you plan. If the number surprises you, stop.
- Give every `UPDATE` and `DELETE` a condition, run it inside a transaction, and show the count before the commit.
- Try a migration on a copy first, forwards and back. Ask whether there is a backup.
- For tests, take a local database with invented data. Real customer records do not belong in a test, in the conversation or in a log.

## Servers and services
- Over `ssh` you work on another real machine. Look first, with commands that only read.
- Copy a configuration file before you change it, test it with the program's own check (`nginx -t`, `sshd -t`), and keep the open connection until the new one works.
- A restart interrupts people. Say so, and ask when it suits.

## Requests to an API
- `GET` only looks, in most cases. `POST`, `PUT`, `PATCH` and `DELETE` change something. Use the test environment of the service when there is one.
- A request that failed may have worked. Look before you send it again, or repeat it with the same idempotency key.
- Services count and charge. A loop over a thousand records is the user's decision.
- Pass the key through a variable: `curl -H "Authorization: Bearer $API_KEY" https://api.example.com/v1/me`. To check it, print its length and not the key: `echo ${#API_KEY}`.

## In the name of the user
Issues, comments, reviews, e-mails, chat messages, pull requests: other people read them as the user's words, and what reached a mailbox stays there.
- Write only what was asked, in the user's voice, and show the text first when they have not seen it.
- One place, once. Check that it does not exist already.
- No private code, names or internal addresses in a public place.

## Publishing
A version number cannot be used again on most registries, and a package may be copied within minutes. Publish only when all four are true:
1. The request names the package, the version and the registry.
2. The complete check passed, on the commit that will be published.
3. The content is what you think: `npm pack --dry-run`, `cargo package --list`. Look for `.env`, keys and test data.
4. The user said yes to that exact command. Where Auto asks about it, that question is enough.

## The system
- System packages, services, users, the firewall, disks: the user decides, and usually runs it. Give the command, what it changes and how to go back.
- A profile such as `~/.bashrc`, or a scheduled job, keeps acting after this conversation. Say so before you touch it.
- Look for the answer inside the project first: a virtual environment, a container, a tool in `node_modules`.

## Money
Cloud resources, paid APIs, large models, messages: say what it costs, or that you do not know, before you start it. Remove what you created for a test, and say when you could not.

## A switch that turns a protection off
`--no-verify`, `--force`, `--insecure`, `-k`, `verify=False`, `--break-system-packages`, `chmod 777`, a firewall rule for everyone: each silences the message and leaves the problem. Find out what the protection saw. If the switch is still right, for a test server for example, it is the user's decision, and it does not go into the code.

## Afterwards
Check the effect at the target and not in the answer of the command: the page that is live, the record in the table, the version in the registry. Then report what is different out there now, and how to take it back.
