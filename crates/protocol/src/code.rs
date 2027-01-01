use std::fmt;

macro_rules! error_codes {
    ($($code:ident $text:literal)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum ErrorCode {
            $($code,)+
        }

        impl ErrorCode {
            pub const ALL: &'static [Self] = &[$(Self::$code,)+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$code => $text,)+
                }
            }
        }
    };
}

error_codes! {
    UnknownTool "UNKNOWN_TOOL"
    ToolNotInMode "TOOL_NOT_IN_MODE"
    BadArguments "BAD_ARGUMENTS"
    UnknownTopic "UNKNOWN_TOPIC"
    RepeatedFailure "REPEATED_FAILURE"
    FinishRejected "FINISH_REJECTED"
    ToolCrashed "TOOL_CRASHED"

    OutOfProject "OUT_OF_PROJECT"
    DeniedByRule "DENIED_BY_RULE"
    SecretExport "SECRET_EXPORT"
    DeniedByHook "DENIED_BY_HOOK"
    HookFailed "HOOK_FAILED"
    DeniedByUser "DENIED_BY_USER"
    NoOneToAsk "NO_ONE_TO_ASK"
    QuestionsCancelled "QUESTIONS_CANCELLED"

    TurnInterrupted "TURN_INTERRUPTED"
    AutoPaused "AUTO_PAUSED"
    TurnStopped "TURN_STOPPED"

    FileNotFound "FILE_NOT_FOUND"
    FileNotRead "FILE_NOT_READ"
    FilePartlyRead "FILE_PARTLY_READ"
    FileChanged "FILE_CHANGED"
    FileExists "FILE_EXISTS"
    NotAFile "NOT_A_FILE"
    FileNotText "FILE_NOT_TEXT"
    FileTooLarge "FILE_TOO_LARGE"
    FileAccess "FILE_ACCESS"
    FileIo "FILE_IO"
    ImageUnsupported "IMAGE_UNSUPPORTED"
    PastEnd "PAST_END"

    TextNotFound "TEXT_NOT_FOUND"
    TextAmbiguous "TEXT_AMBIGUOUS"
    NothingToChange "NOTHING_TO_CHANGE"
    PatchInvalid "PATCH_INVALID"
    PatchMismatch "PATCH_MISMATCH"
    PatchPartial "PATCH_PARTIAL"
    SymbolUnsupported "SYMBOL_UNSUPPORTED"

    CommandTimeout "COMMAND_TIMEOUT"
    CommandInterrupted "COMMAND_INTERRUPTED"
    ShellFailed "SHELL_FAILED"
    SandboxUnavailable "SANDBOX_UNAVAILABLE"
    Sandboxed "SANDBOXED"
    TaskUnknown "TASK_UNKNOWN"
    TaskLimit "TASK_LIMIT"
    TaskStuck "TASK_STUCK"

    WebBlockedAddress "WEB_BLOCKED_ADDRESS"
    WebHttpStatus "WEB_HTTP_STATUS"
    WebFailed "WEB_FAILED"
    WebContent "WEB_CONTENT"

    McpError "MCP_ERROR"
    McpTimeout "MCP_TIMEOUT"
    McpDisconnected "MCP_DISCONNECTED"

    WorkflowMissing "WORKFLOW_MISSING"
    AgentUnknown "AGENT_UNKNOWN"
    AgentBusy "AGENT_BUSY"
    AgentLimit "AGENT_LIMIT"
    AgentBounds "AGENT_BOUNDS"
    DiffNotSeen "DIFF_NOT_SEEN"
    MergeConflict "MERGE_CONFLICT"
    CopyFailed "COPY_FAILED"
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_shout_only_in_snake_case() {
        let mut seen = std::collections::HashSet::new();
        for code in ErrorCode::ALL {
            let text = code.as_str();
            assert!(seen.insert(text), "{text} is repeated");
            assert!(
                text.bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte == b'_'),
                "{text}"
            );
        }
    }
}
