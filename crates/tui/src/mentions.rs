use std::path::Path;

use ignore::WalkBuilder;
use plif_config::PlifHome;
use plif_protocol::Task;

use crate::composer::Atom;
use crate::prompt;
use crate::text::{Line, sanitize, width_of};
use crate::theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mention {
    Path {
        path: String,
        directory: bool,
    },
    Skill {
        id: String,
        name: String,
        description: String,
        python: bool,
    },
}

impl Mention {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Path { path, directory } => {
                format!("@{path}{}", if *directory { "/" } else { "" })
            }
            Self::Skill { id, .. } => format!("@{id}"),
        }
    }

    fn description(&self) -> String {
        match self {
            Self::Path {
                directory: true, ..
            } => "folder".to_owned(),
            Self::Path { .. } => "file".to_owned(),
            Self::Skill {
                name,
                description,
                python,
                ..
            } => {
                let kind = if *python { "Python skill" } else { "skill" };
                format!("{kind} · {name} {description}")
            }
        }
    }
}

pub(crate) fn attach(atoms: &[Atom], task: &mut Task) {
    for atom in atoms {
        let Atom::Mention(mention) = atom else {
            continue;
        };
        let (items, value) = match mention {
            Mention::Skill { id, .. } => (&mut task.skills, id),
            Mention::Path { path, .. } => (&mut task.paths, path),
        };
        if !items.contains(value) {
            items.push(value.clone());
        }
    }
}

pub(crate) fn index(cwd: &Path, home: &PlifHome) -> Vec<Mention> {
    let mut entries = Vec::new();
    for skill in home.skills().unwrap_or_default() {
        entries.push(Mention::Skill {
            id: skill.id,
            name: skill.name,
            description: sanitize(&skill.description).into_owned(),
            python: skill.startup.extension().is_some_and(|s| s == "py"),
        });
    }
    let walker = WalkBuilder::new(cwd)
        .require_git(false)
        .hidden(false)
        .follow_links(false)
        .filter_entry(|e| {
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some(".git" | "target" | "node_modules" | ".venv" | "__pycache__")
                )
        })
        .build();
    for entry in walker.flatten().skip(1) {
        let Some(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() && !kind.is_dir() {
            continue;
        }
        let Some(path) = entry.path().strip_prefix(cwd).ok().and_then(Path::to_str) else {
            continue;
        };
        if path.contains(char::is_control) {
            continue;
        }
        entries.push(Mention::Path {
            path: path.replace(std::path::MAIN_SEPARATOR, "/"),
            directory: kind.is_dir(),
        });
    }
    entries
}

#[derive(Default)]
pub(crate) struct Mentions {
    entries: Vec<(Mention, String)>,
    query: Option<String>,
    matches: Vec<usize>,
    selected: usize,
    dismissed: bool,
    loading: bool,
}

impl Mentions {
    pub(crate) fn sync(&mut self, query: Option<String>) -> bool {
        if self.query == query {
            return false;
        }
        let refresh = self.query.is_none() && query.is_some() && !self.loading;
        self.loading |= refresh;
        self.query = query;
        self.dismissed = false;
        self.filter();
        refresh
    }

    pub(crate) fn loaded(&mut self, entries: Vec<Mention>) {
        self.loading = false;
        self.entries = entries
            .into_iter()
            .map(|entry| {
                let search = match &entry {
                    Mention::Path { path, .. } => path.clone(),
                    Mention::Skill { id, name, .. } => format!("{id} {name} skills"),
                };
                (entry, search.to_lowercase())
            })
            .collect();
        self.filter();
    }

    fn filter(&mut self) {
        self.matches.clear();
        self.selected = 0;
        let Some(query) = &self.query else { return };
        let query = query.replace('\\', "/").to_lowercase();
        let mut matches: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, (entry, key))| {
                let at = key.find(&query)?;
                let base = key.rsplit('/').next().unwrap_or(key);
                let rank = if matches!(entry, Mention::Skill { .. }) || base == query {
                    0
                } else if base.starts_with(&query) {
                    1
                } else if at == 0 {
                    2
                } else {
                    3
                };
                Some((rank, key.len(), key, i))
            })
            .collect();
        matches.sort_unstable();
        self.matches
            .extend(matches.into_iter().map(|(_, _, _, i)| i));
    }

    pub(crate) fn open(&self) -> bool {
        self.query.is_some() && !self.dismissed
    }
    pub(crate) fn dismiss(&mut self) {
        self.dismissed = true;
    }

    pub(crate) fn step(&mut self, up: bool) {
        let len = self.matches.len().max(1);
        self.selected = (self.selected + if up { len - 1 } else { 1 }) % len;
    }

    pub(crate) fn choice(&self) -> Option<Mention> {
        self.matches
            .get(self.selected)
            .map(|&i| self.entries[i].0.clone())
    }

    pub(crate) fn lines(&self, rows: usize, width: usize) -> Vec<Line> {
        if rows == 0 || !self.open() {
            return Vec::new();
        }
        if self.matches.is_empty() {
            let text = if self.loading {
                "Searching project…"
            } else {
                "No files or skills found · esc to close"
            };
            return vec![Line::styled(text, theme::muted()).truncate(width)];
        }
        let rows = rows.min(8);
        let start = (self.selected + 1).saturating_sub(rows);
        let visible = self.matches.iter().skip(start).take(rows);
        let name_width = visible
            .clone()
            .map(|&i| width_of(&self.entries[i].0.label()))
            .max()
            .unwrap_or_default()
            .min(width.saturating_mul(2) / 3);
        visible
            .enumerate()
            .map(|(index, &i)| {
                let item = &self.entries[i].0;
                prompt::choice(
                    &item.label(),
                    &item.description(),
                    start + index == self.selected,
                    name_width,
                    width,
                )
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "mentions_tests.rs"]
mod tests;
