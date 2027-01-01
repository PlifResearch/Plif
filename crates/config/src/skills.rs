use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::PlifHome;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub startup: PathBuf,
}

#[derive(Deserialize)]
struct Manifest {
    skill: Metadata,
}

#[derive(Deserialize)]
struct Metadata {
    name: String,
    version: String,
    startup: PathBuf,
    #[serde(default)]
    description: String,
}

impl PlifHome {
    pub fn skills(&self) -> Result<Vec<Skill>> {
        let entries = match std::fs::read_dir(self.root.join("skills")) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut skills = Vec::new();
        for entry in entries.flatten() {
            if let Some(id) = entry.file_name().to_str()
                && let Ok(skill) = self.skill(id)
            {
                skills.push(skill);
            }
        }
        skills.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(skills)
    }

    pub fn skill(&self, id: &str) -> Result<Skill> {
        ensure!(
            matches!(Path::new(id).components().next(), Some(Component::Normal(name)) if name == id)
                && !id.contains(char::is_control),
            "Invalid skill id"
        );
        let root = self.root.join("skills").canonicalize()?;
        let dir = root.join(id).canonicalize()?;
        ensure!(
            dir.parent() == Some(root.as_path()),
            "Invalid skill directory"
        );
        let manifest = dir.join("skill.toml").canonicalize()?;
        ensure!(
            manifest.starts_with(&dir) && manifest.metadata()?.len() <= 64 * 1024,
            "Invalid manifest"
        );
        let text = std::fs::read_to_string(manifest)?;
        let skill = toml::from_str::<Manifest>(&text)?.skill;
        ensure!(
            !skill.name.trim().is_empty() && !skill.name.contains(char::is_control),
            "Invalid skill name"
        );
        semver::Version::parse(&skill.version).context("Invalid skill version")?;
        ensure!(
            skill
                .startup
                .components()
                .all(|p| matches!(p, Component::Normal(_) | Component::CurDir)),
            "Invalid startup path"
        );
        let startup = dir.join(skill.startup).canonicalize()?;
        ensure!(
            startup.starts_with(dir)
                && startup.is_file()
                && matches!(
                    startup.extension().and_then(|s| s.to_str()),
                    Some("md" | "py")
                ),
            "Invalid skill startup"
        );
        Ok(Skill {
            id: id.to_owned(),
            name: skill.name,
            description: skill.description,
            version: skill.version,
            startup,
        })
    }
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
