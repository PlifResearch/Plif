use super::*;

impl Walk<'_> {
    pub(super) fn git(&mut self, cwd: Option<&Path>, args: &[Word]) {
        let mut cwd = cwd.map(Path::to_owned);
        let mut at = 0;
        while let Some(arg) = args.get(at) {
            match arg.text.as_str() {
                "-C" => {
                    if let Some(dir) = args.get(at + 1) {
                        // (HotFix) | fixing the /c paths of Git Bash.
                        let home = self.ground.home.as_deref();
                        cwd = cwd.and_then(|base| shell::place(&dir.text, Some(&base), home));
                    }
                    at += 2;
                }
                "-c" => {
                    if args
                        .get(at + 1)
                        .is_some_and(|v| v.text.starts_with("alias.") && v.text.contains("=!"))
                    {
                        self.ask(
                            "Defines a git alias that runs a shell command",
                            "it hides what runs",
                            false,
                        );
                    }
                    at += 2;
                }
                "--git-dir" | "--work-tree" | "--namespace" => at += 2,
                text if text.starts_with('-') => at += 1,
                _ => break,
            }
        }
        let Some(sub) = args.get(at).map(|w| w.text.as_str()) else {
            return;
        };
        let rest = &args[at + 1..];
        self.leaves_shared_git_alone(cwd.as_deref(), sub, rest);
        let force = short(rest, 'f') || long(rest, "--force");
        let lost = match sub {
            "reset" => long(rest, "--hard") || long(rest, "--merge"),
            "clean" => force && !short(rest, 'n') && !long(rest, "--dry-run"),
            "push" => {
                force
                    || short(rest, 'd')
                    || ["--delete", "--mirror", "--prune"]
                        .iter()
                        .any(|f| long(rest, f))
                    || rest.iter().any(|a| a.text.starts_with("--force"))
                    || operands(rest)
                        .iter()
                        .any(|a| a.text.len() > 1 && a.text.starts_with([':', '+']))
            }
            "branch" => short(rest, 'D') || force,
            "checkout" => {
                force
                    || long(rest, "--patch")
                    || short(rest, 'p')
                    || rest
                        .iter()
                        .position(|a| a.text == "--")
                        .is_some_and(|at| at + 1 < rest.len())
                    || operands(rest).iter().any(|a| {
                        a.text == "."
                            || a.text.starts_with(':')
                            || a.glob
                            || cwd.as_ref().is_some_and(|d| d.join(&a.text).exists())
                    }) && !short(rest, 'b')
            }
            "switch" => force || long(rest, "--discard-changes"),
            "restore" => {
                let staged = short(rest, 'S') || long(rest, "--staged");
                let tree = short(rest, 'W') || long(rest, "--worktree");
                !staged || tree
            }
            "stash" => matches!(first(rest), "drop" | "clear"),
            "reflog" => matches!(first(rest), "expire" | "delete"),
            "gc" => rest
                .iter()
                .any(|a| matches!(a.text.as_str(), "--prune=now" | "--prune=all")),
            "update-ref" => short(rest, 'd'),
            "filter-branch" | "filter-repo" => true,
            "worktree" => first(rest) == "remove" && force,
            "rm" => !long(rest, "--cached") && !short(rest, 'n'),
            _ => false,
        };
        if lost {
            let what = format!("Runs git {sub} {}", join(rest));
            let what: String = what.trim().chars().take(NAMED).collect();
            self.ask(&what, "it can throw away work for good", false);
        }
    }
}
