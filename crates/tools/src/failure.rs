use std::io;
use std::path::Path;

use plif_protocol::{ErrorCode, ToolOutput};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) code: ErrorCode,
    pub(crate) what: String,
    pub(crate) next: String,
}

impl Failure {
    pub(crate) fn new(code: ErrorCode, what: impl Into<String>, next: impl Into<String>) -> Self {
        Self {
            code,
            what: what.into(),
            next: next.into(),
        }
    }

    pub(crate) fn arguments(what: impl Into<String>, next: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadArguments, what, next)
    }

    pub(crate) fn interrupted(work: &str) -> Self {
        Self::new(
            ErrorCode::TurnInterrupted,
            format!("{work} stopped because the user interrupted the turn."),
            "Follow the user's next message and repeat this only if it still helps.",
        )
    }

    pub(crate) fn directory(display: &str) -> Self {
        Self::new(
            ErrorCode::NotAFile,
            format!("{display} is a directory."),
            format!(
                "List it with {} and give the path of a file inside it.",
                call("ls", &[("path", json!(display))])
            ),
        )
    }

    pub(crate) fn special_file(display: &str) -> Self {
        Self::new(
            ErrorCode::NotAFile,
            format!("{display} is not a regular file: it is a link, a pipe or a device."),
            "Use the path of the real file. ls shows the type of each entry in its first column.",
        )
    }

    pub(crate) fn io(error: &io::Error, display: &str) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::missing(display),
            io::ErrorKind::IsADirectory => Self::directory(display),
            io::ErrorKind::PermissionDenied => Self::new(
                ErrorCode::FileAccess,
                format!("The operating system denied access to {display}."),
                "This is a permission on the user's computer, not a decision made by Plif. Leave the permission alone and tell the user which path you could not open.",
            ),
            _ => Self::new(
                ErrorCode::FileIo,
                format!("{display}: {error}"),
                "Try once more. If the same message comes back, give it to the user word for word: it comes from the operating system.",
            ),
        }
    }

    fn missing(display: &str) -> Self {
        let name = Path::new(display)
            .file_name()
            .map_or_else(|| display.to_owned(), |name| name.to_string_lossy().into());
        Self::new(
            ErrorCode::FileNotFound,
            format!("{display} does not exist."),
            format!(
                "Look for the right path with {} or list the folder with ls.",
                call("find", &[("name", json!(name))])
            ),
        )
    }
}

impl From<Failure> for ToolOutput {
    fn from(failure: Failure) -> Self {
        Self::failure(failure.code, failure.what, failure.next)
    }
}

pub(crate) fn call(tool: &str, arguments: &[(&str, Value)]) -> String {
    let fields: Vec<String> = arguments
        .iter()
        .map(|(name, value)| format!("\"{name}\":{value}"))
        .collect();
    format!("{tool} {{{}}}", fields.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_call_is_valid_json_in_the_order_it_was_given() {
        let text = call(
            "read",
            &[("path", json!("a \"b\".txt")), ("offset", json!(3))],
        );
        assert_eq!(text, r#"read {"path":"a \"b\".txt","offset":3}"#);
        let arguments = text.strip_prefix("read ").unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(arguments).unwrap(),
            json!({ "path": "a \"b\".txt", "offset": 3 })
        );
    }
}
