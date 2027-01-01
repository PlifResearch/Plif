use std::path::Path;

use plif_protocol::ToolCall;
use plif_tools::Toolset;
use serde_json::Value;

const CASE_INSENSITIVE_PATHS: bool = cfg!(any(windows, target_os = "macos"));
const COMMAND_SEPARATORS: [char; 7] = [';', '|', '&', '\n', '\r', '(', ')'];

pub(super) struct Target {
    pub(super) spellings: Vec<String>,
    effective: Vec<String>,
}

impl Target {
    fn same(value: String) -> Self {
        Self {
            spellings: vec![value.clone()],
            effective: vec![value],
        }
    }

    fn command(command: &str) -> Self {
        let mut spellings = vec![command.trim().to_owned()];
        spellings.extend(
            command
                .split(COMMAND_SEPARATORS)
                .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|part| !part.is_empty()),
        );
        Self {
            spellings,
            effective: vec![command.trim().to_owned()],
        }
    }

    fn path(cwd: &Path, raw: &str) -> Self {
        let mut spellings = vec![raw.to_owned()];
        if let Ok(path) = plif_tools::resolve_path(cwd, raw) {
            spellings.extend(relative_and_absolute(cwd, &path));
        }
        let effective: Vec<String> = plif_tools::real_path(cwd, raw)
            .zip(plif_tools::real_path(cwd, "."))
            .map(|(path, root)| relative_and_absolute(&root, &path))
            .unwrap_or_default();
        spellings.extend(effective.iter().cloned());
        Self {
            spellings,
            effective,
        }
    }
}

impl Target {
    pub(super) fn also_under(&mut self, copy: &Path, project: &Path) {
        let (copy, project) = (slashed(copy), slashed(project));
        let there: Vec<String> = self
            .spellings
            .iter()
            .filter(|spelling| spelling.contains(&copy))
            .map(|spelling| spelling.replace(&copy, &project))
            .collect();
        self.spellings.extend(there);
    }
}

fn relative_and_absolute(root: &Path, path: &Path) -> Vec<String> {
    let mut forms = vec![slashed(path)];
    if let Ok(relative) = path.strip_prefix(root) {
        forms.push(if relative.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            slashed(relative)
        });
    }
    forms
}

fn slashed(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

pub(super) fn argument(call: &ToolCall, key: &str) -> String {
    serde_json::from_str::<Value>(&call.arguments)
        .ok()
        .and_then(|input| input[key].as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub(super) fn targets(cwd: &Path, call: &ToolCall) -> Vec<Target> {
    let targets: Vec<Target> = match call.name.as_str() {
        "bash" => vec![Target::command(&argument(call, "command"))],
        "webfetch" => vec![Target::same(argument(call, "url"))],
        name => Toolset::call_paths(name, &call.arguments)
            .iter()
            .map(|raw| Target::path(cwd, raw))
            .collect(),
    };
    if targets.is_empty() {
        vec![Target::same(String::new())]
    } else {
        targets
    }
}

pub(super) fn matching_rule<'a>(
    rules: &'a [String],
    name: &str,
    targets: &[Target],
) -> Option<&'a str> {
    rules
        .iter()
        .find(|rule| {
            targets
                .iter()
                .flat_map(|target| &target.spellings)
                .any(|value| rule_matches(rule, name, value, false))
        })
        .map(String::as_str)
}

pub(super) fn every_target_is_allowed(rules: &[String], name: &str, targets: &[Target]) -> bool {
    targets.iter().all(|target| {
        target.effective.iter().any(|value| {
            rules
                .iter()
                .any(|rule| rule_matches(rule, name, value, true))
        })
    })
}

pub(super) fn rule_matches(rule: &str, name: &str, target: &str, allow: bool) -> bool {
    let Some((tool, pattern)) = rule.strip_suffix(')').and_then(|s| s.split_once('(')) else {
        return (!allow || name != "bash")
            && (rule.eq_ignore_ascii_case(name) || (!allow && rule == "*"));
    };
    if !tool.eq_ignore_ascii_case(name) {
        return false;
    }
    if Toolset::is_file_tool(name) {
        return path_matches(pattern, target, allow);
    }
    if allow
        && name == "bash"
        && let Some(prefix) = pattern.strip_suffix('*')
        && (prefix.split_whitespace().count() < 2
            || !prefix.ends_with(' ')
            || target.contains([
                ';', '|', '&', '<', '>', '$', '\x60', '\n', '\r', '(', ')', '\\',
            ]))
    {
        return false;
    }
    pattern_matches(pattern, target, allow)
}

fn path_matches(pattern: &str, target: &str, allow: bool) -> bool {
    let pattern = if cfg!(windows) {
        pattern.replace('\\', "/")
    } else {
        pattern.to_owned()
    };
    let pattern = pattern.strip_prefix("./").unwrap_or(&pattern);
    pattern_matches(pattern, target, allow)
        || (!allow
            && CASE_INSENSITIVE_PATHS
            && pattern_matches(&pattern.to_lowercase(), &target.to_lowercase(), allow))
}

fn pattern_matches(pattern: &str, target: &str, allow: bool) -> bool {
    match pattern.strip_suffix('*') {
        Some("") => !allow,
        Some(prefix) => target.starts_with(prefix),
        None => !pattern.is_empty() && target == pattern,
    }
}

pub(super) fn secret_url(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    [".plif/keys.toml", "private key", "id_rsa", "id_ed25519"]
        .iter()
        .any(|key| url.contains(key))
}
