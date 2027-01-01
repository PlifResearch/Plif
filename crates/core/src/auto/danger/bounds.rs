use super::*;

const WORKS_THERE: &str = "works in the project folder, which this agent has only as a copy";
const SHARED: &str = "changes what the project and every copy of it share";
const LEAVES: &str = "leaves the branch of this copy";
const PUBLISHES: &str = "publishes, which is for the main conversation to decide";

impl Walk<'_> {
    pub(super) fn names_the_project(&mut self, text: &str) {
        let Some(enclosure) = &self.ground.enclosure else {
            return;
        };
        let named = enclosure
            .project
            .iter()
            .any(|root| mentions(text, &root.to_string_lossy()));
        if named {
            self.out_of_bounds(WORKS_THERE);
        }
    }

    pub(super) fn stays_in_the_copy(&mut self, command: &Simple) {
        let Some(enclosure) = &self.ground.enclosure else {
            return;
        };
        let there = |path: &Path| enclosure.project.iter().any(|root| path.starts_with(root));
        let cwd = command.cwd.as_deref();
        let named = |word: &Word| {
            let text = word.text.as_str();
            let value = text.split_once('=').map(|(_, value)| value);
            [Some(text), value]
                .into_iter()
                .flatten()
                .filter(|text| text.contains(['/', '~']) || text.starts_with(".."))
                .flat_map(|text| self.forms(cwd, text))
                .any(|path| there(&path))
        };
        let words = command.words.iter();
        let targets = command.redirects.iter().map(|redirect| &redirect.target);
        if cwd.is_some_and(there) || words.chain(targets).any(named) {
            self.out_of_bounds(WORKS_THERE);
        }
    }

    pub(super) fn leaves_shared_git_alone(&mut self, cwd: Option<&Path>, sub: &str, rest: &[Word]) {
        if !self.ground.agent {
            return;
        }
        let operands = operands(rest);
        let flag = |letters: &str, names: &[&str]| {
            letters.chars().any(|letter| short(rest, letter))
                || names.iter().any(|name| long(rest, name))
        };
        let reason = match sub {
            "push" => PUBLISHES,
            "stash" | "worktree" | "update-ref" | "symbolic-ref" | "gc" | "prune" | "repack"
            | "pack-refs" | "maintenance" | "filter-branch" | "filter-repo" | "replace"
            | "notes" => SHARED,
            "reflog" if matches!(first(rest), "expire" | "delete") => SHARED,
            "branch"
                if flag(
                    "dDmMcCfu",
                    &[
                        "--delete",
                        "--move",
                        "--copy",
                        "--force",
                        "--set-upstream-to",
                    ],
                ) || !operands.is_empty()
                    && !flag("l", &["--list", "--contains", "--merged", "--no-merged"]) =>
            {
                SHARED
            }
            "tag"
                if flag("dfasm", &["--delete", "--force", "--annotate", "--sign"])
                    || !operands.is_empty()
                        && !flag("ln", &["--list", "--contains", "--points-at", "--merged"]) =>
            {
                SHARED
            }
            "remote" if operands.len() > 1 && !matches!(first(rest), "show" | "get-url") => SHARED,
            "config"
                if operands.len() > 1 && !matches!(first(rest), "get" | "list")
                    || flag(
                        "e",
                        &["--unset", "--unset-all", "--add", "--replace-all", "--edit"],
                    ) =>
            {
                SHARED
            }
            "switch" => LEAVES,
            "checkout"
                if flag("bB", &["--orphan", "--detach"])
                    || !has(rest, &["--"])
                        && !operands.is_empty()
                        && !operands.iter().any(|word| {
                            word.glob
                                || word.text == "."
                                || cwd.is_some_and(|cwd| cwd.join(&word.text).exists())
                        }) =>
            {
                LEAVES
            }
            _ => return,
        };
        self.out_of_bounds(reason);
    }

    fn out_of_bounds(&mut self, reason: &'static str) {
        self.found.bounds.get_or_insert(reason);
    }
}

fn ends_the_name(rest: &str) -> bool {
    !rest.starts_with(|next: char| next.is_alphanumeric() || matches!(next, '-' | '_' | '.'))
}

fn mentions(text: &str, root: &str) -> bool {
    !root.is_empty()
        && text
            .match_indices(root)
            .any(|(at, _)| ends_the_name(&text[at + root.len()..]))
}

pub(crate) fn moved(text: &str, from: &str, to: &str) -> String {
    let mut moved = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(from).filter(|_| !from.is_empty()) {
        let after = &rest[at + from.len()..];
        moved.push_str(&rest[..at]);
        moved.push_str(if ends_the_name(after) { to } else { from });
        rest = after;
    }
    moved.push_str(rest);
    moved
}
