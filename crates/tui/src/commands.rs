use crate::fields::Picker;
use crate::prompt;
use crate::text::{Line, width_of, wrap};
use crate::theme;
use plif_protocol::Permission;

const KEYS_WIDTH: usize = 22;
const HELP_INDENT: usize = 4;
const MIN_WHAT_WIDTH: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Help,
    Clear,
    Model,
    Provider,
    Permissions,
    Effort,
    Goal,
    UltraReview,
    Compact,
    Plan,
    Sandbox,
    Exit,
}

pub(crate) struct Command {
    pub(crate) name: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) action: Action,
}

pub(crate) const COMMANDS: [Command; 12] = [
    Command {
        name: "/help",
        summary: "commands, keys and local guides",
        action: Action::Help,
    },
    Command {
        name: "/clear",
        summary: "start a new conversation",
        action: Action::Clear,
    },
    Command {
        name: "/model",
        summary: "choose a model for this provider",
        action: Action::Model,
    },
    Command {
        name: "/provider",
        summary: "change provider or API key",
        action: Action::Provider,
    },
    Command {
        name: "/permissions",
        summary: "choose which tools may run",
        action: Action::Permissions,
    },
    Command {
        name: "/effort",
        summary: "set reasoning effort",
        action: Action::Effort,
    },
    Command {
        name: "/goal",
        summary: "keep working until the goal is verified",
        action: Action::Goal,
    },
    Command {
        name: "/ultrareview",
        summary: "review the project and save a report",
        action: Action::UltraReview,
    },
    Command {
        name: "/compact",
        summary: "summarize this conversation",
        action: Action::Compact,
    },
    Command {
        name: "/plan",
        summary: "plan with questions before editing",
        action: Action::Plan,
    },
    Command {
        name: "/sandbox",
        summary: "toggle OS isolation for Auto shell commands",
        action: Action::Sandbox,
    },
    Command {
        name: "/exit",
        summary: "quit Plif",
        action: Action::Exit,
    },
];

pub(crate) const PERMISSIONS: [(Permission, &str, &str); 4] = [
    (
        Permission::ReadOnly,
        "Read Only",
        "inspect project files only",
    ),
    (Permission::Plan, "Plan Mode", "inspect and propose a plan"),
    (
        Permission::Auto,
        "Auto Mode",
        "all tools, asks before serious steps",
    ),
    (
        Permission::Bypass,
        "Bypass Mode",
        "all tools without approval",
    ),
];

pub(crate) fn mode_name(mode: Permission) -> &'static str {
    PERMISSIONS
        .iter()
        .find(|(p, _, _)| *p == mode)
        .map_or("", |item| item.1)
}

pub(crate) struct Menu {
    pub(crate) action: Action,
    pub(crate) picker: Picker,
}

impl Menu {
    pub(crate) fn new(action: Action, mode: Permission, effort: Option<&str>) -> Self {
        let picker = if action == Action::Permissions {
            Picker::new(
                PERMISSIONS
                    .iter()
                    .map(|(_, name, detail)| (name.to_string(), detail.to_string()))
                    .collect(),
                Some(mode_name(mode)),
            )
        } else {
            let levels = [
                ("default", "provider default"),
                ("none", "off"),
                ("low", "quick tasks"),
                ("high", "deeper reasoning"),
                ("max", "maximum reasoning"),
                ("plif", "maximum reasoning, and agents work in parallel"),
            ];
            Picker::new(
                levels
                    .into_iter()
                    .map(|(label, hint)| (label.to_owned(), hint.to_owned()))
                    .collect(),
                effort,
            )
        };
        Self { action, picker }
    }

    pub(crate) fn lines(&self, rows: usize, width: usize) -> Vec<Line> {
        let title = if self.action == Action::Permissions {
            "Permissions"
        } else {
            "Reasoning effort"
        };
        let mut options = self.picker.lines(width);
        let mut lines = Vec::new();
        if rows > options.len() {
            lines.push(
                Line::styled(title, theme::accent().bold())
                    .with("   ↑↓ choose · enter select · esc cancel", theme::muted())
                    .truncate(width),
            );
        }
        let selected = options
            .iter()
            .position(|l| l.text().starts_with('›'))
            .unwrap_or(0);
        options.drain(..(selected + 1).saturating_sub(rows));
        lines.extend(options.into_iter().take(rows));
        lines
    }
}

pub(crate) fn is_command(text: &str) -> bool {
    text.strip_prefix('/').is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|character| character.is_ascii_alphabetic())
    })
}

pub(crate) fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

#[derive(Default)]
pub(crate) struct Popup {
    query: Option<String>,
    selected: usize,
    dismissed: bool,
}

impl Popup {
    pub(crate) fn sync(&mut self, query: Option<String>) {
        if self.query != query {
            self.query = query;
            self.selected = 0;
            self.dismissed = false;
        }
    }

    fn matches(&self) -> Vec<&'static Command> {
        match &self.query {
            Some(query) if !self.dismissed => COMMANDS
                .iter()
                .filter(|command| command.name.starts_with(query.as_str()))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.matches().is_empty()
    }

    pub(crate) fn next(&mut self) {
        let count = self.matches().len();
        if count > 0 {
            self.selected = (self.selected + 1) % count;
        }
    }

    pub(crate) fn previous(&mut self) {
        let count = self.matches().len();
        if count > 0 {
            self.selected = (self.selected + count - 1) % count;
        }
    }

    pub(crate) fn dismiss(&mut self) {
        self.dismissed = true;
    }

    pub(crate) fn selected(&self) -> Option<&'static Command> {
        self.matches().get(self.selected).copied()
    }

    pub(crate) fn lines(&self, rows: usize, width: usize) -> Vec<Line> {
        let matches = self.matches();
        let name_width = matches
            .iter()
            .map(|command| command.name.len())
            .max()
            .unwrap_or(0);
        matches
            .iter()
            .enumerate()
            .skip((self.selected + 1).saturating_sub(rows))
            .take(rows)
            .map(|(index, command)| {
                let chosen = index == self.selected;
                prompt::choice(command.name, command.summary, chosen, name_width, width)
            })
            .collect()
    }
}

pub(crate) fn help_lines(width: usize) -> Vec<Line> {
    let (paste, image) = paste_keys();
    let keys = [
        ("Enter", "send"),
        ("Shift+Tab", "cycle permissions"),
        ("@, ↑ ↓, Tab", "find and attach a file, folder or skill"),
        ("/goal <task>", "work until completion · esc to stop"),
        ("Shift+Enter, Ctrl+J", "new line"),
        ("↑ ↓", "move, then browse what you sent before"),
        ("Ctrl+A, Ctrl+E", "start, end of the line"),
        ("Ctrl+W, Ctrl+U", "delete a word, delete to the start"),
        (paste, "paste text"),
        (image, "paste an image"),
        ("Esc", "interrupt the model"),
        ("Ctrl+C", "clear, interrupt, or quit when pressed twice"),
        ("Ctrl+L", "redraw the screen"),
    ];
    let conversation = [
        ("Wheel, PgUp, PgDn", "scroll"),
        ("Ctrl+Home, Ctrl+End", "jump to the start, to the end"),
        ("Drag, double click", "select and copy"),
        ("Right click", "paste, or copy again what is selected"),
    ];
    let mut lines = vec![heading("Commands")];
    for command in &COMMANDS {
        lines.extend(help_row(command.name, command.summary, width));
    }
    let topics: Vec<&str> = plif_core::help::topics().map(|(topic, _)| topic).collect();
    lines.push(Line::default());
    lines.push(heading("Guides"));
    lines.extend(help_row("/help <topic>", &topics.join(", "), width));
    lines.extend(help_row(
        "/help <code>",
        "what an error code such as TEXT_NOT_FOUND means",
        width,
    ));
    for (title, rows) in [("Keys", &keys[..]), ("Conversation", &conversation[..])] {
        lines.push(Line::default());
        lines.push(heading(title));
        for (keys, what) in rows {
            lines.extend(help_row(keys, what, width));
        }
    }
    lines
}

fn heading(text: &str) -> Line {
    Line::styled(text, theme::accent().bold()).behind(Line::raw("  "))
}

fn help_row(keys: &str, what: &str, width: usize) -> Vec<Line> {
    let indent = " ".repeat(HELP_INDENT);
    let what = Line::styled(what, theme::muted());
    let beside = HELP_INDENT + KEYS_WIDTH;
    if width >= beside + MIN_WHAT_WIDTH {
        let mut keys = Line::styled(keys, theme::accent());
        keys.pad_to(KEYS_WIDTH);
        return wrap(&what, width - beside)
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                if index == 0 {
                    let mut line = keys.clone();
                    line.append(row);
                    line.behind(Line::raw(&indent))
                } else {
                    row.behind(Line::raw(&" ".repeat(beside)))
                }
            })
            .collect();
    }
    let nested = format!("{indent}  ");
    let mut lines = vec![Line::styled(keys, theme::accent()).behind(Line::raw(&indent))];
    lines.extend(
        wrap(&what, width.saturating_sub(width_of(&nested)))
            .into_iter()
            .map(|row| row.behind(Line::raw(&nested))),
    );
    lines
}

fn paste_keys() -> (&'static str, &'static str) {
    if cfg!(windows) {
        ("Ctrl+V", "Alt+V")
    } else if cfg!(target_os = "macos") {
        ("Cmd+V", "Ctrl+V")
    } else {
        ("Ctrl+Shift+V", "Ctrl+V, Alt+V")
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
