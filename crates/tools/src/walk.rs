use std::path::Path;

use ignore::WalkBuilder;
use ignore::gitignore::Gitignore;

pub(crate) fn walker(root: &Path) -> WalkBuilder {
    let rules_above = follows_the_rules_above(root);
    let mut walker = WalkBuilder::new(root);
    walker
        .parents(rules_above)
        .require_git(rules_above)
        .git_global(false)
        .follow_links(false);
    walker
}

fn follows_the_rules_above(root: &Path) -> bool {
    let Some(repository) = root.ancestors().find(|folder| folder.join(".git").exists()) else {
        return false;
    };
    repository != root
        && !root
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(repository))
            .any(|folder| {
                let (rules, _) = Gitignore::new(folder.join(".gitignore"));
                rules.matched_path_or_any_parents(root, true).is_ignore()
            })
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
