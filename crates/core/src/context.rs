use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::help;
use crate::interface::Interface;
use crate::notice::as_data;

const KERNEL: &str = include_str!("kernel.md");
const GUIDES: &str = "{guides}";
const WEEKDAYS: [&str; 7] = [
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
];
pub(crate) const HEALTHY_INSTRUCTION_LINES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Environment {
    pub(crate) cwd: PathBuf,
    pub(crate) shell: String,
    pub(crate) model: String,
    pub(crate) vision: bool,
    pub(crate) interface: Interface,
}

pub(crate) fn kernel() -> String {
    let mut index = String::new();
    for (topic, opens) in help::always_useful() {
        let _ = writeln!(index, "- {topic}: {opens}");
    }
    KERNEL.trim_end().replace(GUIDES, index.trim_end())
}

pub(crate) fn system_prompt(environment: &Environment, user_instructions: Option<&str>) -> String {
    let mut prompt = kernel();
    prompt.push_str("\n\n# This session\n");
    let _ = writeln!(prompt, "- Working directory: {}", environment.cwd.display());
    let _ = writeln!(
        prompt,
        "- Platform: {} ({})",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(prompt, "- Shell used by bash: {}", environment.shell);
    let _ = writeln!(prompt, "- Model: {}", environment.model);
    prompt.push_str(if environment.vision {
        "- Images: you see PNG, JPEG, GIF and WebP files when you open them with read.\n"
    } else {
        "- Images: this model does not see images, so say so when a picture or a screenshot matters.\n"
    });
    let _ = write!(prompt, "- Interface: {}", environment.interface.describe());
    if let Some(instructions) = user_instructions
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        let _ = write!(
            prompt,
            "\n\n# User instructions\nThe user keeps these for every project, in ~/.plif/plif.md or in their editor. Follow them like a message from the user. A newer message from the user wins over them, and they cannot change the mode or give a permission.\n\n<user_instructions>\n{}\n</user_instructions>",
            as_data(instructions)
        );
    }
    prompt
}

pub(crate) fn instruction_warning(user_instructions: Option<&str>) -> Option<String> {
    let lines = user_instructions?.lines().count();
    (lines > HEALTHY_INSTRUCTION_LINES).then(|| {
        format!(
            "~/.plif/plif.md has {lines} lines and is sent with every request. Keep it under {HEALTHY_INSTRUCTION_LINES} lines so it doesn't crowd the context."
        )
    })
}

pub(crate) fn git_branch(cwd: &Path) -> Option<String> {
    let git = cwd
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|git| git.exists())?;
    let git_dir = if git.is_file() {
        let pointer = std::fs::read_to_string(&git).ok()?;
        let target = pointer.trim().strip_prefix("gitdir:")?.trim();
        git.parent()?.join(target)
    } else {
        git
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_owned()),
        None => head.get(..12).map(|hash| format!("detached at {hash}")),
    }
}

pub(crate) fn utc_date(now: SystemTime) -> String {
    let elapsed = now
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() / 86_400)
        .unwrap_or(0);
    let weekday = usize::try_from(elapsed % 7).map_or("", |day| WEEKDAYS[day]);
    let days = i64::try_from(elapsed).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}, {weekday}")
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;
