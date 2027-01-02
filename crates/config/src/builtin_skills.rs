use anyhow::Result;

use crate::PlifHome;

const BUILT_IN: [(&str, &str, &str); 2] = [
    (
        "chrome-remote",
        include_str!("../builtin/skills/chrome-remote/skill.toml"),
        include_str!("../builtin/skills/chrome-remote/SKILL.md"),
    ),
    (
        "developing-kit",
        include_str!("../builtin/skills/developing-kit/skill.toml"),
        include_str!("../builtin/skills/developing-kit/SKILL.md"),
    ),
];

impl PlifHome {
    pub(crate) fn install_built_in_skills(&self) -> Result<()> {
        for (id, manifest, instructions) in BUILT_IN {
            let dir = self.root.join("skills").join(id);
            if dir.join("skill.toml").exists() {
                continue;
            }
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("SKILL.md"), instructions)?;
            std::fs::write(dir.join("skill.toml"), manifest)?;
        }
        Ok(())
    }
}
