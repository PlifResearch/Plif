use crossterm::event::{KeyCode, KeyEvent};
use plif_config::{ApiKey, Config, KeySource, ProviderKind};
use plif_provider::{KeyCheck, ProviderError};

use crate::fields::{Field, Picker};
use crate::home;
use crate::prompt;
use crate::terminal::Frame;
use crate::text::{Line, Style, wrap};
use crate::theme;
use crate::transcript::NoteKind;

const PANEL_WIDTH: usize = 66;
const MIN_PANEL_WIDTH: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Provider,
    BaseUrl,
    Key,
    Model,
}

const DEEPSEEK_STAGES: [Stage; 3] = [Stage::Provider, Stage::Model, Stage::Key];
const COMPATIBLE_STAGES: [Stage; 4] = [Stage::Provider, Stage::BaseUrl, Stage::Key, Stage::Model];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Stay,
    Lookup(Config),
    Check {
        id: u64,
        base_url: String,
        key: String,
    },
    Finish {
        config: Config,
        new_key: Option<String>,
        note: Option<(NoteKind, String)>,
    },
    Cancel,
}

pub(crate) struct Setup {
    stage: Stage,
    providers: Picker,
    base_url: Field,
    key: Field,
    models: Picker,
    existing: Option<Config>,
    saved: Option<ApiKey>,
    message: Option<(NoteKind, String)>,
    unchecked: Option<String>,
    check_id: u64,
    checking: bool,
    saving: bool,
    store: &'static str,
    cancellable: bool,
    model_only: bool,
}

impl Setup {
    pub(crate) fn new(existing: Option<Config>, store: &'static str, cancellable: bool) -> Self {
        let items = ProviderKind::ALL
            .iter()
            .map(|provider| (provider.name().to_owned(), provider.summary().to_owned()))
            .collect();
        let current = existing.as_ref().map(|config| config.provider.name());
        let base_url = existing
            .as_ref()
            .filter(|config| config.provider == ProviderKind::OpenaiCompatible)
            .and_then(|config| config.base_url.clone())
            .unwrap_or_default();
        let mut setup = Self {
            stage: Stage::Provider,
            providers: Picker::new(items, current),
            base_url: Field::plain(&base_url),
            key: Field::masked(),
            models: Picker::new(Vec::new(), None),
            existing,
            saved: None,
            message: None,
            unchecked: None,
            check_id: 0,
            checking: false,
            saving: false,
            store,
            cancellable,
            model_only: false,
        };
        setup.offer_models(Vec::new());
        setup
    }

    pub(crate) fn with_message(mut self, kind: NoteKind, text: String) -> Self {
        self.message = Some((kind, text));
        self
    }

    pub(crate) fn model(config: Config, store: &'static str) -> Self {
        let mut setup = Self::new(Some(config), store, true);
        setup.model_only = true;
        setup.stage = Stage::Model;
        setup
    }

    fn provider(&self) -> ProviderKind {
        let name = self.providers.choice().unwrap_or_default();
        ProviderKind::ALL
            .into_iter()
            .find(|provider| provider.name() == name)
            .unwrap_or_default()
    }

    fn stages(&self) -> &'static [Stage] {
        if self.model_only {
            return &[Stage::Model];
        }
        match self.provider() {
            ProviderKind::Deepseek => &DEEPSEEK_STAGES,
            ProviderKind::OpenaiCompatible => &COMPATIBLE_STAGES,
        }
    }

    fn position(&self) -> usize {
        self.stages()
            .iter()
            .position(|stage| *stage == self.stage)
            .unwrap_or(0)
    }

    fn current_model(&self) -> Option<String> {
        self.existing
            .as_ref()
            .filter(|config| config.provider == self.provider())
            .map(|config| config.model.clone())
    }

    fn offer_models(&mut self, listed: Vec<String>) {
        let known = self.provider().models();
        let items: Vec<(String, String)> = if listed.is_empty() {
            known
                .iter()
                .map(|choice| (choice.id.to_owned(), choice.summary.to_owned()))
                .collect()
        } else {
            listed
                .into_iter()
                .map(|id| {
                    let summary = known
                        .iter()
                        .find(|choice| choice.id == id)
                        .map(|choice| choice.summary.to_owned())
                        .unwrap_or_default();
                    (id, summary)
                })
                .collect()
        };
        let current = self.current_model();
        self.models = Picker::new(items, current.as_deref());
    }

    pub(crate) fn model_list(&mut self, listed: Vec<String>) {
        if self.model_only && self.models.choice().is_none() {
            self.offer_models(listed);
        }
    }

    fn config(&self) -> Config {
        let provider = self.provider();
        let mut config = match &self.existing {
            Some(existing) if existing.provider == provider => existing.clone(),
            _ => Config {
                provider,
                permissions: self
                    .existing
                    .as_ref()
                    .map(|c| c.permissions.clone())
                    .unwrap_or_default(),
                auto_compact_tokens: self.existing.as_ref().and_then(|c| c.auto_compact_tokens),
                workflows: self
                    .existing
                    .as_ref()
                    .map(|c| c.workflows)
                    .unwrap_or_default(),
                mcp_servers: self
                    .existing
                    .as_ref()
                    .map(|c| c.mcp_servers.clone())
                    .unwrap_or_default(),
                ..Config::default()
            },
        };
        if provider == ProviderKind::OpenaiCompatible {
            config.base_url = Some(self.base_url.value());
        }
        if let Some(model) = self.models.choice() {
            config.model = model;
        }
        config
    }

    fn enter(&mut self, stage: Stage) -> Outcome {
        self.stage = stage;
        if stage == Stage::Key {
            self.saved = None;
            Outcome::Lookup(self.config())
        } else {
            Outcome::Stay
        }
    }

    fn advance(&mut self) -> Outcome {
        match self.stages().get(self.position() + 1) {
            Some(&next) => self.enter(next),
            None => {
                self.saving = true;
                let key = self.key.value();
                Outcome::Finish {
                    config: self.config(),
                    new_key: (!key.is_empty()).then_some(key),
                    note: self.message.take(),
                }
            }
        }
    }

    fn back(&mut self) -> Outcome {
        self.message = None;
        if self.checking {
            self.checking = false;
            self.check_id += 1;
            return Outcome::Stay;
        }
        match self.position().checked_sub(1) {
            Some(previous) => {
                self.stage = self.stages()[previous];
                Outcome::Stay
            }
            None if self.cancellable => Outcome::Cancel,
            None => Outcome::Stay,
        }
    }

    pub(crate) fn key(&mut self, key: &KeyEvent) -> Outcome {
        if self.saving {
            return Outcome::Stay;
        }
        if key.code == KeyCode::Esc {
            return self.back();
        }
        if self.checking {
            return Outcome::Stay;
        }
        if key.code == KeyCode::Enter {
            return self.confirm();
        }
        let edited = match self.stage {
            Stage::Provider => self.providers.key(key),
            Stage::BaseUrl => self.base_url.key(key),
            Stage::Key => self.key.key(key),
            Stage::Model => self.models.key(key),
        };
        if edited {
            self.message = None;
            self.unchecked = None;
        }
        Outcome::Stay
    }

    pub(crate) fn paste(&mut self, text: &str) {
        if self.saving || self.checking {
            return;
        }
        let text = text.trim();
        match self.stage {
            Stage::Provider => {}
            Stage::BaseUrl => self.base_url.insert(text),
            Stage::Key => self.key.insert(text),
            Stage::Model => self.models.insert(text),
        }
        self.message = None;
        self.unchecked = None;
    }

    fn confirm(&mut self) -> Outcome {
        match self.stage {
            Stage::Provider => {
                self.offer_models(Vec::new());
                self.advance()
            }
            Stage::BaseUrl => match normalize_url(&self.base_url.value()) {
                Ok(url) => {
                    self.base_url = Field::plain(&url);
                    self.message = None;
                    self.advance()
                }
                Err(problem) => self.fail(problem),
            },
            Stage::Key => self.confirm_key(),
            Stage::Model if self.models.choice().is_none() => self.fail("Type the model id first."),
            Stage::Model => {
                self.message = None;
                self.advance()
            }
        }
    }

    fn confirm_key(&mut self) -> Outcome {
        let typed = self.key.value();
        let key = match (&self.saved, typed.is_empty()) {
            (None, true) => return self.fail("Paste the API key first."),
            (Some(_), true) if self.provider() == ProviderKind::Deepseek => return self.advance(),
            (Some(saved), true) => saved.value.clone(),
            (_, false) => typed.clone(),
        };
        if self.unchecked.as_deref() == Some(typed.as_str()) {
            self.message = Some((NoteKind::Warning, "The key was not checked.".to_owned()));
            self.relist(Vec::new());
            return self.advance();
        }
        self.check_id += 1;
        self.checking = true;
        self.message = None;
        Outcome::Check {
            id: self.check_id,
            base_url: self.config().base_url().unwrap_or_default().to_owned(),
            key,
        }
    }

    fn relist(&mut self, models: Vec<String>) {
        if self.provider() == ProviderKind::OpenaiCompatible {
            self.offer_models(models);
        }
    }

    fn fail(&mut self, problem: impl Into<String>) -> Outcome {
        self.message = Some((NoteKind::Error, problem.into()));
        Outcome::Stay
    }

    pub(crate) fn key_found(&mut self, found: Result<Option<ApiKey>, String>) {
        if self.stage != Stage::Key {
            return;
        }
        match found {
            Ok(saved) => self.saved = saved,
            Err(problem) => self.message = Some((NoteKind::Warning, problem)),
        }
    }

    pub(crate) fn checked(&mut self, id: u64, result: Result<KeyCheck, ProviderError>) -> Outcome {
        if id != self.check_id || !self.checking {
            return Outcome::Stay;
        }
        self.checking = false;
        match result {
            Ok(KeyCheck::Accepted(models)) => {
                self.relist(models);
                self.advance()
            }
            Ok(KeyCheck::Unverified(reason)) => {
                self.message = Some((
                    NoteKind::Warning,
                    format!("The key could not be checked: {reason}."),
                ));
                self.relist(Vec::new());
                self.advance()
            }
            Err(ProviderError::InsufficientBalance(_)) => {
                self.message = Some((
                    NoteKind::Warning,
                    "The key works, but the account has no balance.".to_owned(),
                ));
                self.relist(Vec::new());
                self.advance()
            }
            Err(error @ ProviderError::Unauthorized(_)) => {
                self.fail(capitalize(&error.to_string()))
            }
            Err(error) => {
                self.unchecked = Some(self.key.value());
                self.fail(format!(
                    "{}. Press Enter again to continue without checking the key.",
                    capitalize(&error.to_string())
                ))
            }
        }
    }

    pub(crate) fn save_failed(&mut self, problem: String) {
        self.saving = false;
        self.message = Some((NoteKind::Error, problem));
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.checking || self.saving
    }

    pub(crate) fn is_cancellable(&self) -> bool {
        self.cancellable
    }

    pub(crate) fn frame(&self, width: usize, height: usize, pulse: Style) -> Frame {
        let panel = width
            .saturating_sub(4)
            .clamp(MIN_PANEL_WIDTH.min(width), PANEL_WIDTH);
        let left = width.saturating_sub(panel) / 2;
        let place = |line: Line| prompt::indented(line, left);
        let wrapped = |line: Line| wrap(&line, panel).into_iter().map(place);
        let mut lines = Vec::new();
        let mut cursor = None;
        let position = self.position() + 1;
        let title = Line::styled("◢ ", theme::muted())
            .with(
                if self.model_only {
                    "Choose model"
                } else {
                    "Set up Plif"
                },
                Style::default().bold(),
            )
            .with(
                &format!("  {position}/{}", self.stages().len()),
                theme::muted(),
            );
        lines.push(place(title));
        lines.push(Line::default());
        let provider = self.provider().name();
        let question = match self.stage {
            Stage::Provider => "Which provider do you want to use?".to_owned(),
            Stage::BaseUrl => "Which base URL does the API answer on?".to_owned(),
            Stage::Key => format!("Paste your {provider} API key."),
            Stage::Model => "Which model do you want to use?".to_owned(),
        };
        lines.extend(wrapped(Line::styled(&question, Style::default().bold())));
        lines.push(Line::default());
        let field = match self.stage {
            Stage::Provider => None,
            Stage::BaseUrl => Some(&self.base_url),
            Stage::Key => Some(&self.key),
            Stage::Model => self.models.filter(),
        };
        if let Some(field) = field {
            let (line, column) = field.view(prompt::inner_width(panel));
            let (row_offset, column_offset) = prompt::CURSOR_OFFSET;
            cursor = Some((lines.len() + row_offset, left + column_offset + column));
            lines.extend(prompt::boxed(vec![line], panel).into_iter().map(place));
        }
        let options = match self.stage {
            Stage::Provider => self.providers.lines(panel),
            Stage::Model => self.models.lines(panel),
            Stage::BaseUrl | Stage::Key => Vec::new(),
        };
        lines.extend(options.into_iter().map(place));
        if let Some(hint) = self.hint() {
            lines.extend(wrapped(Line::styled(&hint, theme::muted())));
        }
        if self.checking || self.saving {
            let status = if self.checking {
                "Checking the key"
            } else {
                "Saving"
            };
            lines.push(Line::default());
            lines.push(place(
                Line::styled("• ", pulse).with(&format!("{status}…"), theme::muted()),
            ));
        } else if let Some((kind, text)) = &self.message {
            let (mark, style) = match kind {
                NoteKind::Notice => ("· ", theme::muted()),
                NoteKind::Warning => ("! ", theme::warning()),
                NoteKind::Error => ("× ", theme::failure()),
            };
            lines.push(Line::default());
            lines.extend(wrapped(Line::styled(&format!("{mark}{text}"), style)));
        }
        lines.push(Line::default());
        lines.extend(wrapped(Line::styled(self.keys_hint(), theme::muted())));
        home::page(lines, cursor, height)
    }

    fn hint(&self) -> Option<String> {
        match self.stage {
            Stage::Provider | Stage::Model => None,
            Stage::BaseUrl => Some(
                "The root of an OpenAI-compatible API, such as https://openrouter.ai/api/v1"
                    .to_owned(),
            ),
            Stage::Key => Some(match &self.saved {
                Some(ApiKey {
                    source: KeySource::Environment(name),
                    ..
                }) => format!("{name} is set and is used first. Press Enter to keep using it."),
                Some(_) => format!(
                    "A key is already saved in {}. Press Enter to keep it.",
                    self.store
                ),
                None => format!("It is stored in {}, never in a file.", self.store),
            }),
        }
    }

    fn keys_hint(&self) -> &'static str {
        let choosing = matches!(self.stage, Stage::Provider | Stage::Model);
        match (choosing, self.position() == 0, self.cancellable) {
            (true, true, true) => "↑↓ choose · enter next · esc cancel",
            (true, true, false) => "↑↓ choose · enter next · ctrl+c quit",
            (true, false, _) => "↑↓ choose · enter next · esc back",
            (false, _, _) => "enter next · esc back",
        }
    }
}

fn capitalize(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

fn normalize_url(value: &str) -> Result<String, &'static str> {
    let value = value.trim();
    let (scheme, rest) = value.split_once("://").unwrap_or(("https", value));
    let rest = rest.trim_end_matches('/');
    let rest = rest
        .strip_suffix("/chat/completions")
        .unwrap_or(rest)
        .trim_end_matches('/');
    if rest.is_empty() || rest.starts_with('/') || rest.contains(char::is_whitespace) {
        return Err("Type the base URL first.");
    }
    if !matches!(scheme, "http" | "https") {
        return Err("The base URL must start with http:// or https://.");
    }
    Ok(format!("{scheme}://{rest}"))
}

#[cfg(test)]
#[path = "onboarding_tests.rs"]
mod tests;
