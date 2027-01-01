use serde_json::Value;

const MAX_PREVIEW_CHARS: usize = 100;

pub fn tool_verb(name: &str, running: bool) -> &str {
    let (active, done) = match name {
        "read" => ("Reading", "Read"),
        "find" => ("Finding", "Looked up"),
        "grep" => ("Searching", "Searched"),
        "ls" => ("Listing", "Listed"),
        "write" => ("Writing", "Wrote"),
        "update" => ("Editing", "Edited"),
        "apply_patch" => ("Patching", "Patched"),
        "bash" => ("Running", "Ran"),
        "task_monitor" => ("Monitoring", "Monitored"),
        "webfetch" => ("Fetching", "Fetched"),
        "plif_help" => ("Checking help", "Checked help"),
        "AskUserQuestion" => ("Asking", "Asked"),
        "finish_goal" => ("Finishing goal", "Finished goal"),
        "finish_review" => ("Saving review", "Saved review"),
        "workflow_plan" => ("Planning workflow", "Planned workflow"),
        "agent_start" => ("Starting agent", "Started agent"),
        "agent_message" => ("Messaging agent", "Messaged agent"),
        "agent_status" => ("Checking agents", "Checked agents"),
        "agent_diff" => ("Reviewing agent", "Reviewed agent"),
        "agent_merge" => ("Merging agent", "Merged agent"),
        "agent_stop" => ("Stopping agent", "Stopped agent"),
        "workflow_finish" => ("Finishing workflow", "Finished workflow"),
        _ => return name,
    };
    if running { active } else { done }
}

pub fn call_preview(name: &str, arguments: &str) -> String {
    let value: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let field = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let flag = |key: &str| value.get(key) == Some(&Value::Bool(true));
    let text = match name {
        "read" | "write" | "update" => field("path"),
        "ls" => value["path"].as_str().unwrap_or(".").to_owned(),
        "grep" => {
            let path = value["path"].as_str().unwrap_or(".");
            let scope = value["glob"]
                .as_str()
                .map_or(String::new(), |glob| format!(" ({glob})"));
            format!("“{}” in {path}{scope}", field("pattern"))
        }
        "find" => {
            let mut target = field("path");
            if let Some(line) = value["line"].as_u64() {
                target.push_str(&format!(":{line}"));
            }
            let query = ["name", "symbol", "text"]
                .into_iter()
                .filter_map(|key| value[key].as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            match (query.is_empty(), target.is_empty()) {
                (true, _) => target,
                (_, true) => query,
                _ => format!("{query} in {target}"),
            }
        }
        "plif_help" => field("topic"),
        "AskUserQuestion" => value["questions"][0]["question"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        "finish_goal" | "finish_review" | "workflow_finish" => String::new(),
        "workflow_plan" => value["name"]
            .as_str()
            .or_else(|| value["note"].as_str())
            .unwrap_or_default()
            .to_owned(),
        "agent_start" => field("label"),
        "agent_diff" if value["path"].is_string() => {
            format!("{} · {}", field("agent"), field("path"))
        }
        "agent_message" | "agent_status" | "agent_diff" | "agent_merge" | "agent_stop" => {
            field("agent")
        }
        "webfetch" => field("url"),
        "bash" => {
            let command = field("command");
            let first = command.lines().next().unwrap_or_default().trim().to_owned();
            if flag("run_in_background") {
                format!("{first}  (background)")
            } else {
                first
            }
        }
        "task_monitor" if flag("stop") => format!("{} (stop)", field("task_id")),
        "task_monitor" => field("task_id"),
        "apply_patch" => field("patch")
            .lines()
            .filter_map(|line| {
                ["*** Update File: ", "*** Add File: ", "*** Delete File: "]
                    .iter()
                    .find_map(|prefix| line.strip_prefix(prefix))
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => arguments.trim().to_owned(),
    };
    let text = text.replace(char::is_control, " ");
    if text.chars().count() > MAX_PREVIEW_CHARS {
        format!(
            "{}…",
            text.chars().take(MAX_PREVIEW_CHARS).collect::<String>()
        )
    } else {
        text
    }
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
