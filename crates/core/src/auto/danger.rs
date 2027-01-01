use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use plif_tools::Toolset;

mod bounds;
mod git;
mod paths;
mod system;

pub(crate) use bounds::moved;

use system::{disk, outbound, system_package, system_state};

use super::shell::{self, Simple, Word};

const DEPTH: usize = 6;
const NAMED: usize = 120;
const CACHES: [&str; 7] = [
    "node_modules",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".next",
    ".turbo",
];
const BUILT: [&str; 4] = ["dist", "build", "out", "coverage"];
const SYSTEM: [&str; 17] = [
    "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/boot", "/sys", "/proc", "/dev",
    "/var", "/opt", "/root", "/srv", "/System", "/Library",
];
const PRIVATE_HOME: [&str; 19] = [
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".docker/config.json",
    ".netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".config/gh",
    ".config/gcloud",
    ".plif",
    ".bashrc",
    ".bash_profile",
    ".profile",
    ".zshrc",
    ".zprofile",
];
const STARTUP_HOME: [&str; 5] = [
    ".zshenv",
    ".bash_login",
    ".config/fish",
    ".config/autostart",
    ".config/systemd",
];
const SHELLS: [&str; 8] = ["bash", "sh", "zsh", "dash", "ksh", "fish", "ash", "csh"];
const INTERPRETERS: [&str; 7] = ["python", "python3", "node", "perl", "ruby", "deno", "bun"];
const OPAQUE: [&str; 7] = ["curl", "wget", "base64", "xxd", "openssl", "rev", "tr"];
const NETWORK: [&str; 11] = [
    "curl",
    "wget",
    "scp",
    "rsync",
    "nc",
    "ncat",
    "netcat",
    "sftp",
    "ftp",
    "iwr",
    "invoke-webrequest",
];
const READERS: [&str; 20] = [
    "cat", "head", "tail", "less", "more", "bat", "grep", "rg", "awk", "sed", "cut", "base64",
    "xxd", "od", "strings", "cp", "mv", "tar", "zip", "openssl",
];
const REMOVES_CODE: [&str; 11] = [
    "rmtree",
    "os.remove",
    "os.unlink",
    "rmdir",
    "rmSync",
    "unlinkSync",
    "fs.rm",
    "FileUtils.rm",
    "File.delete",
    "unlink",
    "rm -",
];

#[derive(Debug, Clone, Default)]
pub(super) struct Ground {
    pub cwd: PathBuf,
    pub home: Option<PathBuf>,
    pub plif_home: Option<PathBuf>,
    pub temp: PathBuf,
    pub session_dir: Option<PathBuf>,
    pub created: HashSet<PathBuf>,
    pub agent: bool,
    pub enclosure: Option<Enclosure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Enclosure {
    pub copy: PathBuf,
    pub project: Vec<PathBuf>,
    pub project_cwd: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Risk {
    pub line: String,
    pub repeatable: bool,
}

#[derive(Debug, Default)]
pub(super) struct Analysis {
    pub risk: Option<Risk>,
    pub secret: bool,
    pub commands: Vec<String>,
    pub bounds: Option<&'static str>,
}

pub(super) fn command(ground: &Ground, script: &str) -> Analysis {
    let mut walk = Walk {
        ground,
        found: Analysis::default(),
    };
    walk.names_the_project(script);
    walk.script(script, Some(ground.cwd.clone()), 0, false);
    walk.found
}

pub(super) fn files(ground: &Ground, name: &str, arguments: &str) -> Option<Risk> {
    let mut walk = Walk {
        ground,
        found: Analysis::default(),
    };
    let cwd = Some(ground.cwd.as_path());
    let paths = Toolset::call_paths(name, arguments);
    match name {
        "write" | "update" | "apply_patch" => {
            for path in &paths {
                walk.writes(cwd, &word(path));
            }
        }
        "read" | "grep" => {
            for path in &paths {
                walk.reads_key(cwd, &word(path));
            }
        }
        _ => {}
    }
    if name == "apply_patch" {
        let patch = serde_json::from_str::<serde_json::Value>(arguments)
            .ok()
            .and_then(|input| input["patch"].as_str().map(str::to_owned))
            .unwrap_or_default();
        for path in patch
            .lines()
            .filter_map(|line| line.trim().strip_prefix("*** Delete File:"))
        {
            let target = word(path.trim());
            if !walk.disposable(cwd, &target, false) {
                walk.deletes(&[&target], false);
            }
        }
    }
    walk.found.risk
}

fn word(text: &str) -> Word {
    Word {
        text: text.to_owned(),
        ..Word::default()
    }
}

fn base(text: &str) -> &str {
    let text = text.trim_end_matches('/');
    text.rsplit('/').next().unwrap_or(text)
}

fn short(args: &[Word], letter: char) -> bool {
    args.iter()
        .take_while(|a| a.text != "--")
        .any(|a| a.text.starts_with('-') && !a.text.starts_with("--") && a.text.contains(letter))
}

// git and GNU tools accept any unambiguous prefix of a long option
fn long(args: &[Word], full: &str) -> bool {
    args.iter().take_while(|a| a.text != "--").any(|a| {
        let name = a.text.split('=').next().unwrap_or_default();
        name.len() >= 4 && name.starts_with("--") && full.starts_with(name)
    })
}

fn has(args: &[Word], any: &[&str]) -> bool {
    args.iter().any(|a| any.contains(&a.text.as_str()))
}

fn operands(args: &[Word]) -> Vec<&Word> {
    let mut all = false;
    args.iter()
        .filter(|a| {
            if all {
                return true;
            }
            if a.text == "--" {
                all = true;
                return false;
            }
            !a.text.starts_with('-') || a.text == "-"
        })
        .collect()
}

fn after<'a>(args: &'a [Word], flags: &[&str]) -> Option<&'a Word> {
    args.iter()
        .position(|a| flags.contains(&a.text.as_str()))
        .and_then(|at| args.get(at + 1))
}

fn first(args: &[Word]) -> &str {
    operands(args).first().map_or("", |w| w.text.as_str())
}

pub(super) fn secret_file(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let name = base(&lower);
    let env = (name == ".env" || name.starts_with(".env."))
        && ![".example", ".sample", ".template"]
            .iter()
            .any(|end| name.ends_with(end));
    env || matches!(
        name,
        "id_rsa" | "id_ed25519" | ".netrc" | ".git-credentials"
    ) || lower.ends_with(".plif/keys.toml")
        || lower.ends_with(".aws/credentials")
}

struct Walk<'a> {
    ground: &'a Ground,
    found: Analysis,
}

impl Walk<'_> {
    fn ask(&mut self, what: &str, why: &str, repeatable: bool) {
        let line = format!("{what}. Paused because {why}.");
        match &mut self.found.risk {
            Some(risk) => risk.repeatable &= repeatable,
            None => self.found.risk = Some(Risk { line, repeatable }),
        }
    }

    fn deletes(&mut self, targets: &[&Word], recursive: bool) {
        let literal = !targets.is_empty() && targets.iter().all(|t| !t.dynamic && !t.glob);
        let mut names = targets
            .iter()
            .map(|t| self.shown(&t.text))
            .collect::<Vec<_>>()
            .join(", ");
        if names.is_empty() {
            "files named while it runs".clone_into(&mut names);
        }
        let all = if recursive {
            " and everything in it"
        } else {
            ""
        };
        self.ask(
            &format!("Deletes {names}{all}"),
            "this cannot be undone",
            literal,
        );
    }

    fn script(&mut self, text: &str, cwd: Option<PathBuf>, depth: usize, remote: bool) {
        if depth > DEPTH {
            self.unreadable(text);
            return;
        }
        let context = shell::Context {
            cwd,
            home: self.ground.home.as_deref(),
            temp: &self.ground.temp,
        };
        let parsed = shell::parse(text, &context);
        if parsed.broken {
            self.unreadable(text);
        }
        for index in 0..parsed.commands.len() {
            self.simple(&parsed.commands, index, depth, remote);
        }
    }

    fn unreadable(&mut self, text: &str) {
        let risky = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .any(|w| {
                matches!(
                    w,
                    "rm" | "rmdir" | "sudo" | "dd" | "mkfs" | "--hard" | "--force"
                )
            });
        if risky {
            self.ask(
                "Runs a script that Plif could not read to the end",
                "it mentions a destructive command",
                false,
            );
        }
    }

    fn simple(&mut self, all: &[Simple], index: usize, depth: usize, remote: bool) {
        let command = &all[index];
        let cwd = command.cwd.as_deref().filter(|_| !remote);
        if !remote {
            self.stays_in_the_copy(command);
        }
        for sub in command
            .words
            .iter()
            .chain(command.redirects.iter().map(|r| &r.target))
            .flat_map(|w| &w.subs)
            .chain(&command.input_subs)
        {
            self.script(sub, command.cwd.clone(), depth + 1, remote);
        }
        for redirect in &command.redirects {
            if redirect.write {
                self.writes(cwd, &redirect.target);
            } else {
                self.reads_key(cwd, &redirect.target);
            }
        }
        let mut words = command.words.as_slice();
        loop {
            while words
                .first()
                .is_some_and(|w| shell::assignment(&w.text).is_some())
            {
                words = &words[1..];
            }
            let Some(head) = words.first() else { return };
            let name = base(&head.text).to_owned();
            let rest = &words[1..];
            let skip = |valued: &[&str], extra: usize| {
                let mut at = 0;
                while let Some(word) = rest.get(at) {
                    if valued.contains(&word.text.as_str()) {
                        at += 2;
                    } else if word.text.starts_with('-') || shell::assignment(&word.text).is_some()
                    {
                        at += 1;
                    } else {
                        break;
                    }
                }
                &rest[(at + extra).min(rest.len())..]
            };
            words = match name.as_str() {
                "env" => {
                    if let Some(text) = after(rest, &["-S", "--split-string"]) {
                        self.script(&text.text, command.cwd.clone(), depth + 1, remote);
                    }
                    skip(&["-u", "-C", "-S", "--unset", "--chdir"], 0)
                }
                "nohup" | "setsid" | "builtin" | "busybox" | "toybox" | "chronic" | "unbuffer" => {
                    rest
                }
                "time" | "stdbuf" => skip(&["-o", "-i", "-e"], 0),
                "strace" | "ltrace" => skip(&["-o", "-e", "-p", "-s"], 0),
                "nice" => skip(&["-n"], 0),
                "ionice" => skip(&["-c", "-n", "-p"], 0),
                "timeout" => skip(&["-s", "-k", "--signal", "--kill-after"], 1),
                "exec" => skip(&["-a"], 0),
                "chroot" => skip(&[], 1),
                "unshare" | "systemd-run" => skip(&["--unit", "-u", "-p", "--property"], 0),
                "taskset" => skip(&["-c"], usize::from(!has(rest, &["-c"]))),
                "script" if after(rest, &["-c", "--command"]).is_some() => {
                    if let Some(text) = after(rest, &["-c", "--command"]) {
                        self.script(&text.text, command.cwd.clone(), depth + 1, remote);
                    }
                    return;
                }
                "npx" | "bunx" => skip(&["-p", "--package"], 0),
                "command" if !has(rest, &["-v", "-V"]) => skip(&[], 0),
                "flock" => {
                    if let Some(text) = after(rest, &["-c"]) {
                        self.script(&text.text, command.cwd.clone(), depth + 1, remote);
                        return;
                    }
                    skip(&["-w", "-E"], 1)
                }
                "watch" => {
                    let text = join(skip(&["-n", "-d"], 0));
                    self.script(&text, command.cwd.clone(), depth + 1, remote);
                    return;
                }
                "xargs" | "parallel" => {
                    let inner = skip(&["-I", "-n", "-P", "-d", "-a", "-E", "-L", "-s", "-j"], 0);
                    if inner.is_empty() {
                        return;
                    }
                    let mut text = join(inner);
                    text.push_str(" \"$PLIF_STDIN\"");
                    self.script(&text, command.cwd.clone(), depth + 1, remote);
                    return;
                }
                _ => break,
            };
        }
        let head = &words[0];
        let args = &words[1..];
        let mut name = base(&head.text).to_owned();
        let windows = name.to_ascii_lowercase();
        if matches!(windows.as_str(), "del" | "rd" | "erase" | "remove-item") {
            name = windows;
        }
        self.found.commands.push(join(words));
        if head.escaped {
            self.ask(
                "Runs a command whose name is written in escape codes",
                "that hides what it does",
                false,
            );
        }
        if (head.dynamic && name.contains('$')) || (head.glob && name != "[" && name != "[[") {
            let destructive = args.iter().any(|a| {
                matches!(
                    a.text.as_str(),
                    "-r" | "-f" | "-rf" | "-fr" | "-R" | "--force" | "--hard" | "/" | "/*"
                ) || self
                    .ground
                    .home
                    .as_ref()
                    .is_some_and(|home| Path::new(a.text.trim_end_matches('*')) == home)
            });
            if destructive {
                self.ask(
                    "Runs a program chosen while the script runs, with destructive arguments",
                    "Plif cannot tell what it will remove",
                    false,
                );
            }
            return;
        }
        if NETWORK.contains(&name.as_str()) && self.sends_secret(all, index, &name, args) {
            self.found.secret = true;
        }
        if READERS.contains(&name.as_str()) {
            for target in operands(args) {
                self.reads_key(cwd, target);
            }
        }
        self.written(cwd, &name, args);
        self.run(all, index, &name, args, depth, remote);
    }

    fn sends_secret(&self, all: &[Simple], index: usize, name: &str, args: &[Word]) -> bool {
        let command = &all[index];
        if args
            .iter()
            .any(|a| a.text.to_ascii_lowercase().contains(".plif/keys.toml"))
        {
            return true;
        }
        let attached = args.iter().any(|a| {
            let text = a.text.as_str();
            let file = ["@", "<"].iter().find_map(|mark| {
                text.strip_prefix(mark)
                    .or_else(|| text.strip_prefix("-d").and_then(|t| t.strip_prefix(mark)))
                    .or_else(|| text.split_once(&format!("={mark}")).map(|(_, file)| file))
            });
            file.is_some_and(|file| secret_file(file.split(';').next().unwrap_or(file)))
                || ["--post-file=", "--body-file=", "--upload-file="]
                    .iter()
                    .any(|flag| text.strip_prefix(flag).is_some_and(secret_file))
        });
        let encoded = after(args, &["--data-urlencode"]).is_some_and(|value| {
            value
                .text
                .split_once('@')
                .is_some_and(|(_, file)| secret_file(file))
        });
        let uploaded = after(args, &["-T", "--upload-file", "--post-file", "--body-file"])
            .is_some_and(|file| secret_file(&file.text));
        let copied = !matches!(name, "curl" | "wget" | "iwr" | "invoke-webrequest")
            && args
                .iter()
                .enumerate()
                .any(|(at, a)| (at == 0 || args[at - 1].text != "-i") && secret_file(&a.text));
        let redirected = command
            .redirects
            .iter()
            .any(|r| !r.write && secret_file(&r.target.text));
        let reads = |text: &str| {
            text.split(|c: char| c.is_whitespace() || "<>|;&()'\"".contains(c))
                .any(secret_file)
        };
        let substituted = args.iter().flat_map(|a| &a.subs).any(|sub| reads(sub));
        let mut piped = false;
        let mut from = command.piped_from;
        while let Some(at) = from.filter(|at| *at < index) {
            piped |= all[at].words.iter().any(|w| secret_file(&w.text))
                || all[at]
                    .redirects
                    .iter()
                    .any(|r| secret_file(&r.target.text));
            from = all[at].piped_from.filter(|next| *next < at);
        }
        attached || encoded || uploaded || copied || redirected || substituted || piped
    }

    fn written(&mut self, cwd: Option<&Path>, name: &str, args: &[Word]) {
        let targets: Vec<Word> = match name {
            "tee" | "touch" => operands(args).into_iter().cloned().collect(),
            "cp" | "mv" | "ln" | "install" | "rsync" | "scp" => {
                let into = after(args, &["-t", "--target-directory"]).cloned();
                let into = into.or_else(|| {
                    args.iter()
                        .find_map(|a| a.text.strip_prefix("--target-directory=").map(word))
                });
                let operands = operands(args);
                let mut targets: Vec<Word> = into
                    .or_else(|| (operands.len() > 1).then(|| operands[operands.len() - 1].clone()))
                    .into_iter()
                    .collect();
                if name == "mv" {
                    targets.extend(operands.into_iter().cloned());
                }
                targets
            }
            "sed" | "perl" if short(args, 'i') || long(args, "--in-place") => {
                operands(args).into_iter().cloned().collect()
            }
            "dd" => args
                .iter()
                .filter_map(|a| a.text.strip_prefix("of=").map(word))
                .collect(),
            "curl" | "wget" => args
                .iter()
                .enumerate()
                .filter_map(|(at, a)| {
                    let text = a.text.as_str();
                    let letter = if name == "curl" { 'o' } else { 'O' };
                    let cluster = text.starts_with('-') && !text.starts_with("--");
                    if cluster && text.ends_with(letter) || text == "--output" {
                        args.get(at + 1).cloned()
                    } else if let Some(path) = cluster
                        .then(|| text.split_once(letter))
                        .flatten()
                        .map(|(_, path)| path)
                        .filter(|path| path.starts_with(['/', '~']))
                    {
                        Some(word(path))
                    } else {
                        text.strip_prefix("--output=")
                            .or_else(|| text.strip_prefix("--output-document="))
                            .map(word)
                    }
                })
                .collect(),
            "tar" => after(args, &["-C", "--directory"])
                .cloned()
                .into_iter()
                .collect(),
            "unzip" => after(args, &["-d"]).cloned().into_iter().collect(),
            "git" if first(args) == "clone" => {
                let operands = operands(args);
                (operands.len() > 2)
                    .then(|| operands[operands.len() - 1].clone())
                    .into_iter()
                    .collect()
            }
            _ => return,
        };
        for target in &targets {
            self.writes(cwd, target);
        }
    }

    fn fetched(&self, words: &[Word]) -> bool {
        let context = shell::Context {
            cwd: None,
            home: None,
            temp: &self.ground.temp,
        };
        words.iter().flat_map(|w| &w.subs).any(|sub| {
            shell::parse(sub, &context)
                .commands
                .iter()
                .any(|c| c.words.iter().any(|w| OPAQUE.contains(&base(&w.text))))
        })
    }

    fn opaque(&mut self) {
        self.ask(
            "Runs text that arrives from a download, a decoder or another program",
            "Plif cannot read it before it runs",
            false,
        );
    }

    // A shell or an interpreter that takes its program from standard input
    fn stdin(&mut self, all: &[Simple], index: usize, shell: bool, depth: usize, remote: bool) {
        let command = &all[index];
        if let Some(text) = &command.input {
            if shell {
                self.script(text, command.cwd.clone(), depth + 1, remote);
            } else {
                self.code(text);
            }
            return;
        }
        let mut stages = Vec::new();
        let mut from = command.piped_from;
        while let Some(at) = from.filter(|at| *at < index) {
            stages.push(&all[at]);
            from = all[at].piped_from.filter(|next| *next < at);
        }
        let named = |stage: &Simple| stage.words.first().map(|w| base(&w.text).to_owned());
        if stages.iter().all(|s| named(s).as_deref() == Some("cat")) {
            for text in stages.iter().filter_map(|s| s.input.as_ref()) {
                if shell {
                    self.script(text, command.cwd.clone(), depth + 1, remote);
                } else {
                    self.code(text);
                }
            }
            return;
        }
        let printed = match stages.as_slice() {
            [only] if matches!(named(only).as_deref(), Some("echo" | "printf")) => only,
            _ => {
                self.opaque();
                return;
            }
        };
        let args = &printed.words[1..];
        if args.iter().any(|a| a.dynamic) {
            self.opaque();
            return;
        }
        let text = operands(args)
            .iter()
            .map(|a| a.text.replace("\\n", "\n"))
            .collect::<Vec<_>>()
            .join(" ");
        if shell {
            self.script(&text, command.cwd.clone(), depth + 1, remote);
        } else {
            self.code(&text);
        }
    }

    fn code(&mut self, text: &str) {
        if REMOVES_CODE.iter().any(|call| text.contains(call)) {
            self.ask(
                "Runs inline code that deletes files",
                "this cannot be undone",
                false,
            );
        }
    }

    fn run(
        &mut self,
        all: &[Simple],
        index: usize,
        name: &str,
        args: &[Word],
        depth: usize,
        remote: bool,
    ) {
        let command = &all[index];
        let cwd = command.cwd.as_deref().filter(|_| !remote);
        let whole = |walk: &Self| walk.shown(&format!("{name} {}", join(args)));
        let sub = first(args);
        match name {
            "rm" | "rmdir" | "unlink" | "shred" | "srm" | "truncate" | "del" | "rd" | "erase"
            | "remove-item" | "rimraf" => {
                if has(args, &["--help", "--version"]) {
                    return;
                }
                let recursive = short(args, 'r') || short(args, 'R') || long(args, "--recursive");
                let mut targets = operands(args);
                if name == "truncate" {
                    let size = after(args, &["-s", "--size"]).map(|w| w.text.clone());
                    targets.retain(|t| Some(&t.text) != size.as_ref());
                }
                let spared = matches!(name, "rm" | "rmdir" | "unlink")
                    && !targets.is_empty()
                    && targets.iter().all(|t| self.disposable(cwd, t, recursive));
                if !spared {
                    self.deletes(&targets, recursive);
                }
            }
            "find" => self.find(cwd, command, args, depth, remote),
            "git" => self.git(cwd, args),
            "eval" => {
                if self.fetched(args) {
                    self.opaque();
                }
                self.script(&join(args), command.cwd.clone(), depth + 1, remote);
            }
            "trap" => {
                if let Some(text) = operands(args).first() {
                    self.script(&text.text, command.cwd.clone(), depth + 1, remote);
                }
            }
            "source" | "." => {
                if self.fetched(args) {
                    self.opaque();
                } else if args.first().is_some_and(|a| a.text == "/dev/stdin")
                    && (command.input.is_some() || command.piped_from.is_some())
                {
                    self.stdin(all, index, true, depth, remote);
                }
            }
            "awk" | "gawk" | "mawk" => {
                let removes = args.iter().any(|a| {
                    a.text.contains("system(")
                        && a.text
                            .split(|c: char| !c.is_alphanumeric())
                            .any(|w| matches!(w, "rm" | "rmdir" | "sudo"))
                });
                if removes {
                    self.ask(
                        "Runs inline code that deletes files",
                        "this cannot be undone",
                        false,
                    );
                }
            }
            "cmd" | "cmd.exe" | "powershell" | "pwsh" | "powershell.exe" => {
                if let Some(at) = args.iter().position(|a| {
                    matches!(
                        a.text.to_ascii_lowercase().as_str(),
                        "/c" | "-c" | "-command"
                    )
                }) {
                    self.script(
                        &join(&args[at + 1..]),
                        command.cwd.clone(),
                        depth + 1,
                        remote,
                    );
                }
            }
            shell if SHELLS.contains(&shell) => {
                if self.fetched(args) {
                    self.opaque();
                }
                if let Some(at) = args.iter().position(|a| {
                    a.text.starts_with('-') && !a.text.starts_with("--") && a.text.contains('c')
                }) {
                    if let Some(text) = args[at + 1..].iter().find(|a| !a.text.starts_with('-')) {
                        self.script(&text.text, command.cwd.clone(), depth + 1, remote);
                    }
                } else if operands(args).iter().all(|a| a.text == "-") || has(args, &["-s"]) {
                    let fed = command.input.is_some() || command.piped_from.is_some();
                    if fed {
                        self.stdin(all, index, true, depth, remote);
                    }
                }
            }
            program if INTERPRETERS.contains(&program) || program.starts_with("python3.") => {
                if let Some(code) = after(args, &["-c", "-e", "-p", "--eval", "eval"]) {
                    self.code(&code.text);
                } else if self.fetched(args) {
                    self.opaque();
                } else if operands(args).iter().all(|a| a.text == "-")
                    && !has(args, &["-m", "--version", "-V"])
                    && (command.input.is_some() || command.piped_from.is_some())
                {
                    self.stdin(all, index, false, depth, remote);
                }
            }
            "ssh" => {
                let mut at = 0;
                while let Some(arg) = args.get(at) {
                    if ["-i", "-p", "-o", "-l", "-L", "-R", "-D", "-F", "-J"]
                        .contains(&arg.text.as_str())
                    {
                        at += 2;
                    } else if arg.text.starts_with('-') {
                        at += 1;
                    } else {
                        break;
                    }
                }
                if args.len() > at + 1 {
                    self.script(&join(&args[at + 1..]), None, depth + 1, true);
                } else if command.input.is_some() || command.piped_from.is_some() {
                    self.stdin(all, index, true, depth, true);
                }
            }
            "sudo" | "doas" | "su" | "pkexec" | "run0" => {
                let what = format!("Runs as administrator: {}", whole(self));
                self.ask(&what, "it can change anything on this computer", true);
            }
            "chmod" | "chown" | "chgrp" | "setfacl" | "chattr" => self.permissions(cwd, args),
            "mv" if operands(args).last().is_some_and(|w| w.text == "/dev/null") => {
                self.deletes(&operands(args)[..operands(args).len() - 1], false);
            }
            "rsync"
                if args
                    .iter()
                    .any(|a| a.text.starts_with("--del") || a.text.starts_with("--remove-s")) =>
            {
                let what = format!("Deletes files while copying: {}", whole(self));
                self.ask(&what, "this cannot be undone", false);
            }
            "tar" if long(args, "--remove-files") => self.deletes(&[], false),
            "dd" => self.disk_copy(cwd, args),
            _ => {
                if system_package(name, args) {
                    let what = format!("Changes system packages: {}", whole(self));
                    self.ask(&what, "it changes the system", true);
                } else if system_state(name, args) {
                    let what = format!("Changes a service or the machine: {}", whole(self));
                    self.ask(&what, "it changes the system", true);
                } else if disk(name, args, sub) {
                    let what = format!("Changes disks or mounts: {}", whole(self));
                    self.ask(&what, "data can be lost", false);
                } else if outbound(&all[..=index], name, args) {
                    let what = format!("Publishes or deletes something remote: {}", whole(self));
                    self.ask(&what, "this cannot be undone", false);
                }
            }
        }
    }

    fn find(
        &mut self,
        cwd: Option<&Path>,
        command: &Simple,
        args: &[Word],
        depth: usize,
        remote: bool,
    ) {
        let roots: Vec<&Word> = args
            .iter()
            .skip_while(|a| matches!(a.text.as_str(), "-H" | "-L" | "-P"))
            .take_while(|a| !a.text.starts_with('-') && a.text != "!" && a.text != "(")
            .collect();
        let dot = word(".");
        let roots = if roots.is_empty() { vec![&dot] } else { roots };
        let mut removes = has(args, &["-delete"]);
        let mut at = 0;
        while at < args.len() {
            if matches!(
                args[at].text.as_str(),
                "-exec" | "-execdir" | "-ok" | "-okdir"
            ) {
                let end = args[at + 1..]
                    .iter()
                    .position(|a| a.text == ";" || a.text == "+")
                    .map_or(args.len(), |end| at + 1 + end);
                let inner = &args[at + 1..end];
                if inner.first().is_some_and(|w| {
                    matches!(
                        base(&w.text),
                        "rm" | "rmdir" | "unlink" | "shred" | "truncate"
                    )
                }) {
                    removes = true;
                } else {
                    self.script(&join(inner), command.cwd.clone(), depth + 1, remote);
                }
                at = end;
            }
            at += 1;
        }
        if !removes {
            return;
        }
        let action = args
            .iter()
            .position(|a| a.text.starts_with("-exec") || a.text == "-delete")
            .unwrap_or(0);
        let names: Vec<&str> = args[..action]
            .windows(2)
            .filter(|pair| pair[0].text == "-name")
            .map(|pair| pair[1].text.as_str())
            .collect();
        let caches = !names.is_empty()
            && names.iter().all(|n| CACHES.contains(n) || *n == "*.pyc")
            && !has(args, &["-o", "-or", "-not", "!", ","]);
        let inside = roots.iter().all(|root| {
            !root.dynamic
                && !root.glob
                && !self.forms(cwd, &root.text).is_empty()
                && self
                    .forms(cwd, &root.text)
                    .iter()
                    .all(|path| Self::inside(path, &self.ground.cwd))
        });
        if !(caches && inside) {
            self.deletes(&roots, true);
        }
    }

    fn permissions(&mut self, cwd: Option<&Path>, args: &[Word]) {
        let recursive = short(args, 'R') || long(args, "--recursive");
        let mode = |text: &str| {
            !text.is_empty()
                && (text.chars().all(|c| c.is_ascii_digit())
                    || text.contains(['+', '=', ','])
                        && text.chars().all(|c| "ugoarwxXst+-=,".contains(c)))
        };
        let mut targets = operands(args);
        let referenced = args.iter().any(|a| a.text.starts_with("--reference"));
        let removes_mode = args
            .iter()
            .any(|a| matches!(a.text.as_str(), "-r" | "-w" | "-x" | "-rw" | "-rwx"));
        if !referenced && !removes_mode && !targets.is_empty() {
            targets.remove(0);
        }
        targets.retain(|t| !mode(&t.text));
        let outside = targets.iter().any(|target| {
            if target.dynamic {
                return recursive;
            }
            let forms = self.forms(cwd, &target.text);
            forms.is_empty()
                || forms
                    .iter()
                    .any(|path| !self.own(path) && !self.ground.created.contains(path))
        });
        if outside {
            let names = targets
                .iter()
                .map(|t| self.shown(&t.text))
                .collect::<Vec<_>>()
                .join(", ");
            self.ask(
                &format!("Changes permissions or owner of {names}"),
                "that is outside the project",
                true,
            );
        }
    }

    fn disk_copy(&mut self, cwd: Option<&Path>, args: &[Word]) {
        for target in args.iter().filter_map(|a| a.text.strip_prefix("of=")) {
            let destroys = self.forms(cwd, target).iter().any(|path| {
                let device = path.starts_with("/dev")
                    && !["/dev/null", "/dev/zero", "/dev/stdout"]
                        .iter()
                        .any(|d| path == Path::new(d));
                device || path.is_file() && !self.own(path)
            });
            if destroys {
                let what = format!("Overwrites {} with dd", self.shown(target));
                self.ask(&what, "data can be lost", false);
            }
        }
    }
}

fn join(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn ignored(root: &Path, name: &str) -> bool {
    std::fs::read_to_string(root.join(".gitignore"))
        .is_ok_and(|text| text.lines().any(|l| l.trim().trim_matches('/') == name))
}

#[cfg(test)]
#[path = "danger_tests.rs"]
mod tests;
