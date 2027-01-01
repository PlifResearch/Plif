use std::io::ErrorKind;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use plif_protocol::ToolCall;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use super::Decision;
use super::danger::Risk;
use crate::refusal::Block;
use crate::state::one_line;

const REASON_CHARS: usize = 500;

fn asked(line: String) -> Decision {
    Decision::Ask(Risk {
        line,
        repeatable: false,
    })
}

fn short(reason: &str) -> String {
    one_line(reason).chars().take(REASON_CHARS).collect()
}

pub(super) async fn run(
    hook: &[String],
    cwd: &Path,
    call: &ToolCall,
    hidden: &[String],
    cancel: &CancellationToken,
) -> Decision {
    let Some((program, args)) = hook.split_first() else {
        return asked("An empty entry in pre_tool_use covers this call".to_owned());
    };
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for key in hidden {
        cmd.env_remove(key);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let run = async {
        let mut child = cmd.spawn()?;
        let data = json!({"hook_event_name":"PreToolUse","tool_name":call.name,"tool_input":serde_json::from_str::<Value>(&call.arguments).unwrap_or_default()});
        if let Some(mut stdin) = child.stdin.take()
            && let Err(error) = stdin.write_all(data.to_string().as_bytes()).await
            && error.kind() != ErrorKind::BrokenPipe
        {
            return Err(error);
        }
        child.wait_with_output().await
    };
    let result = tokio::select! {
        _ = cancel.cancelled() => return asked(String::new()),
        output = tokio::time::timeout(Duration::from_secs(10), run) => output,
    };
    let program = Path::new(program).file_name().map_or_else(
        || program.clone(),
        |name| name.to_string_lossy().into_owned(),
    );
    let Ok(Ok(output)) = result else {
        return Decision::Deny(Block::HookFailed { program });
    };
    let body = String::from_utf8_lossy(&output.stdout);
    let data = serde_json::from_str::<Value>(&body).unwrap_or_default();
    let answer = &data["hookSpecificOutput"];
    let refused = |reason: &str| {
        Decision::Deny(Block::Hook {
            program: program.clone(),
            reason: short(reason),
        })
    };
    let reason = answer["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    if !output.status.success() {
        return if reason.is_empty() {
            refused(&output.status.to_string())
        } else {
            refused(reason)
        };
    }
    match answer["permissionDecision"]
        .as_str()
        .unwrap_or_else(|| body.trim())
    {
        "allow" => Decision::Allow,
        "deny" => refused(reason),
        "" | "continue" => Decision::Pass,
        _ if reason.is_empty() => asked(format!("The hook {program} asks about this call")),
        _ => asked(format!(
            "The hook {program} asks about this call: {}",
            short(reason)
        )),
    }
}
