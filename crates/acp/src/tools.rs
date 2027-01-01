use std::path::Path;

use agent_client_protocol::v1::schema as acp;
use plif_protocol::{FileChange, Part};
use plif_tools::Toolset;
use serde_json::{Value, json};

fn kind(name: &str, input: &Value) -> acp::ToolKind {
    use acp::ToolKind::*;
    match name {
        "read" | "ls" | "plif_help" | "agent_status" | "agent_diff" => Read,
        "grep" | "find" => Search,
        "write" | "update" | "finish_review" | "agent_merge" => Edit,
        "apply_patch" => {
            let patch = input["patch"].as_str().unwrap_or_default();
            if patch.lines().any(|s| s.starts_with("*** Move to: ")) {
                Move
            } else if patch.lines().any(|s| s.starts_with("*** Delete File: ")) {
                Delete
            } else {
                Edit
            }
        }
        "bash" | "task_monitor" | "python" => Execute,
        "webfetch" => Fetch,
        "workflow_plan" => Think,
        _ => Other,
    }
}

fn locations(cwd: &Path, name: &str, args: &str, input: &Value) -> Vec<acp::ToolCallLocation> {
    let paths = if name == "finish_review" {
        vec!["ultrareview/ultrareview.md".to_owned()]
    } else {
        Toolset::call_paths(name, args)
    };
    let diagnostic_line = (name == "find")
        .then(|| input["path"].as_str())
        .flatten()
        .and_then(|path| plif_tools::find_location(path).1)
        .and_then(|line| u32::try_from(line).ok());
    let line = input[if name == "find" { "line" } else { "offset" }]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or(diagnostic_line)
        .filter(|n| *n > 0);
    paths
        .iter()
        .filter_map(|path| plif_tools::resolve_path(cwd, path).ok())
        .map(|path| acp::ToolCallLocation::new(path).line(line))
        .collect()
}

pub fn call(cwd: &Path, id: String, name: &str, args: &str) -> acp::ToolCall {
    let input = serde_json::from_str(args).unwrap_or_else(|_| Value::String(args.into()));
    let preview = plif_tools::call_preview(name, args);
    acp::ToolCall::new(id, format!("{name} {preview}").trim())
        .name(name.to_owned())
        .kind(kind(name, &input))
        .locations(locations(cwd, name, args, &input))
        .raw_input(input)
        .status(acp::ToolCallStatus::Pending)
}

pub fn permission(call: acp::ToolCall) -> acp::ToolCallUpdate {
    let fields = acp::ToolCallUpdateFields::new()
        .title(call.title)
        .name(call.name)
        .kind(call.kind)
        .status(call.status)
        .raw_input(call.raw_input)
        .locations(call.locations)
        .content(call.content);
    acp::ToolCallUpdate::new(call.tool_call_id, fields)
}

pub fn status(id: acp::ToolCallId, status: acp::ToolCallStatus) -> acp::SessionUpdate {
    acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(
        id,
        acp::ToolCallUpdateFields::new().status(status),
    ))
}

pub fn finished(
    id: acp::ToolCallId,
    failed: bool,
    summary: String,
    parts: Vec<Part>,
    changes: Vec<FileChange>,
) -> acp::SessionUpdate {
    let mut content = Vec::new();
    let mut text = Vec::new();
    for part in parts {
        let block = match part {
            Part::Text(s) => {
                text.push(s.clone());
                acp::ContentBlock::Text(acp::TextContent::new(s))
            }
            Part::Image(img) => {
                acp::ContentBlock::Image(acp::ImageContent::new(img.data, img.media_type))
            }
        };
        content.push(acp::ToolCallContent::Content(acp::Content::new(block)));
    }
    for change in changes {
        let diff = acp::Diff::new(change.path, change.new).old_text(change.old);
        content.push(acp::ToolCallContent::Diff(diff));
    }
    let result = json!({"isError":failed, "summary":summary, "text":text.join("\n")});
    let status = if failed {
        acp::ToolCallStatus::Failed
    } else {
        acp::ToolCallStatus::Completed
    };
    let fields = acp::ToolCallUpdateFields::new()
        .status(status)
        .content(content)
        .raw_output(result);
    acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(id, fields))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_locations_use_the_actual_file_and_one_based_line() {
        let input = json!({"path":"src/lib.rs:42:7"});
        let cwd = std::env::current_dir().unwrap();
        let results = locations(&cwd, "find", &input.to_string(), &input);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].path, cwd.join("src/lib.rs"));
        assert_eq!(results[0].line, Some(42));
        assert_eq!(kind("find", &input), acp::ToolKind::Search);
        assert_eq!(kind("grep", &input), acp::ToolKind::Search);
        assert_eq!(kind("ls", &input), acp::ToolKind::Read);
    }
}
