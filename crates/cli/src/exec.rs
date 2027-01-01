use std::borrow::Cow;
use std::collections::BTreeSet;
use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use plif_config::{FallbackStore, PlifHome, resolve_api_key};
use plif_core::{Conversation, Interface, SessionConfig, spawn_in};
use plif_protocol::{AgentStatus, Event, Op, Part, TurnOutcome, Usage, WorkflowState};
use plif_provider::Client;
use plif_tools::call_preview;

const TERMINATED: u8 = 128 + 15;

pub struct ExecOptions {
    pub prompt: Option<String>,
    pub model: Option<String>,
    pub cwd: PathBuf,
    pub permission: plif_protocol::Permission,
}

pub async fn run(options: ExecOptions) -> Result<ExitCode> {
    let home = PlifHome::locate()?;
    let config = home.load_config()?.unwrap_or_default();
    let prompt = read_prompt(options.prompt)?;
    let Some(api_key) = resolve_api_key(&config, &FallbackStore::system(&home))? else {
        let fallback = config
            .key_env()
            .map(|name| format!(", or set {name}"))
            .unwrap_or_default();
        bail!(
            "no API key for {}. Run `plif` to set one up{fallback}.",
            config.provider.name()
        );
    };
    let model = options.model.unwrap_or_else(|| config.model.clone());
    let vision = config.vision_for(&model);
    let client = Client::new(config.provider_config(api_key.value, &model)?)?;
    let session = SessionConfig {
        cwd: options.cwd,
        client,
        user_instructions: home.instructions()?,
        vision,
        hidden_env: config.hidden_env(),
        auto_compact_tokens: config.auto_compact_tokens,
        mcp_servers: config.mcp_servers,
        home,
        permission: options.permission,
        interactive: false,
        permissions: config.permissions,
    };
    let mut handle = spawn_in(Interface::Exec, session, Conversation::default());
    let kind = match prompt.split_whitespace().next() {
        Some("/goal") if prompt.split_whitespace().nth(1).is_some() => {
            plif_protocol::TaskKind::Goal
        }
        Some("/ultrareview") => plif_protocol::TaskKind::UltraReview,
        _ => plif_protocol::TaskKind::Chat,
    };
    handle
        .ops
        .send(Op::Task(plif_protocol::Task {
            kind,
            parts: vec![Part::text(prompt)],
            ..Default::default()
        }))
        .await
        .context("the session stopped before it started")?;
    let mut printer = Printer::default();
    let mut turn_running = true;
    let mut interrupting = false;
    let terminated = plif_core::terminated();
    tokio::pin!(terminated);
    let code = loop {
        tokio::select! {
            event = handle.events.recv() => match event {
                Some(Event::TurnStarted) => {
                    turn_running = true;
                    interrupting = false;
                }
                Some(Event::TurnEnded { outcome, armed_monitors }) => {
                    turn_running = false;
                    printer.finish_line();
                    match outcome {
                        TurnOutcome::Completed if armed_monitors > 0 => {
                            eprintln!("· {}", printer.waits_for(armed_monitors));
                        }
                        TurnOutcome::Completed if printer.goal_blocked => {
                            break ExitCode::FAILURE;
                        }
                        TurnOutcome::Completed => break ExitCode::SUCCESS,
                        TurnOutcome::Interrupted => break ExitCode::from(130),
                        TurnOutcome::Failed(reason) => {
                            eprintln!("error: {}", printable(&reason));
                            break ExitCode::FAILURE;
                        }
                    }
                }
                Some(event) => printer.show(event),
                None => break ExitCode::FAILURE,
            },
            signal = tokio::signal::ctrl_c() => {
                if signal.is_err() || !turn_running || interrupting {
                    break ExitCode::from(130);
                }
                interrupting = true;
                printer.finish_line();
                eprintln!("· interrupting; press Ctrl+C again to quit");
                let _ = handle.ops.send(Op::Interrupt).await;
            }
            () = &mut terminated => break ExitCode::from(TERMINATED),
        }
    };
    let kept = handle
        .into_history()
        .await
        .ok()
        .and_then(|conversation| conversation.kept_note());
    printer.print_totals();
    if let Some(kept) = kept {
        eprintln!("{}", printable(&kept));
    }
    Ok(code)
}

fn read_prompt(argument: Option<String>) -> Result<String> {
    let prompt = match argument.filter(|prompt| prompt != "-") {
        Some(prompt) => prompt,
        None => {
            let mut stdin = std::io::stdin();
            if stdin.is_terminal() {
                bail!("give the task as an argument or pipe it through stdin");
            }
            let mut prompt = String::new();
            stdin
                .read_to_string(&mut prompt)
                .context("cannot read stdin")?;
            prompt
        }
    };
    if prompt.trim().is_empty() {
        bail!("the task is empty");
    }
    Ok(prompt)
}

fn printable(text: &str) -> Cow<'_, str> {
    let hidden = |character: char| character.is_control() && !matches!(character, '\n' | '\t');
    if text.contains(hidden) {
        Cow::Owned(text.replace(hidden, ""))
    } else {
        Cow::Borrowed(text)
    }
}

#[derive(Default)]
struct Printer {
    usage: Usage,
    mid_line: bool,
    goal_blocked: bool,
    active_agents: usize,
    told: BTreeSet<String>,
}

impl Printer {
    fn show(&mut self, event: Event) {
        match event {
            Event::TextDelta(text) => {
                let mut stdout = std::io::stdout().lock();
                let shown = if stdout.is_terminal() {
                    printable(&text)
                } else {
                    Cow::Borrowed(text.as_str())
                };
                let _ = stdout.write_all(shown.as_bytes());
                let _ = stdout.flush();
                self.mid_line = !text.ends_with('\n');
            }
            Event::ToolStarted {
                name, arguments, ..
            } => {
                self.finish_line();
                let verb = plif_tools::tool_verb(&name, true);
                eprintln!(
                    "  • {} {}",
                    printable(verb),
                    call_preview(&name, &arguments)
                );
            }
            Event::ToolFinished {
                name,
                content,
                is_error,
                summary,
                ..
            } => {
                self.goal_blocked =
                    name == "finish_goal" && content == [Part::text(plif_core::GOAL_BLOCKED)];
                eprintln!(
                    "    └ {}{}",
                    if is_error { "Failed · " } else { "" },
                    printable(&summary)
                );
            }
            Event::Retrying {
                attempt,
                max_attempts,
                delay,
                reason,
            } => {
                self.finish_line();
                eprintln!(
                    "· retrying in {}s ({attempt}/{max_attempts}): {}",
                    delay.as_secs(),
                    printable(&reason)
                );
            }
            Event::Warning(text) => {
                self.finish_line();
                eprintln!("warning: {}", printable(&text));
            }
            Event::Usage(usage) | Event::SideUsage(usage) => self.usage += usage,
            Event::Interaction { .. } | Event::ModeChanged(_) | Event::ToolRunning { .. } => {}
            Event::Compacted {
                usage,
                estimated_tokens,
            } => {
                self.usage += usage;
                self.finish_line();
                eprintln!("· context compacted to about {estimated_tokens} tokens");
            }
            Event::ApprovalRequested { .. } => unreachable!("noninteractive mode never prompts"),
            Event::Notice(text) => {
                self.finish_line();
                eprintln!("· {}", printable(&text));
            }
            Event::Workflow(state) => {
                for line in self.news_of(&state) {
                    self.finish_line();
                    eprintln!("· {}", printable(&line));
                }
            }
            Event::TurnStarted | Event::TurnEnded { .. } => {}
        }
    }

    fn news_of(&mut self, workflow: &WorkflowState) -> Vec<String> {
        self.active_agents = 0;
        let mut news = Vec::new();
        for agent in &workflow.agents {
            self.active_agents += usize::from(agent.status.is_active());
            let now = match agent.status {
                AgentStatus::Running => "at work",
                AgentStatus::Waiting => agent.activity.as_deref().unwrap_or("Waiting"),
                _ => continue,
            };
            let line = format!("{} ({}) · {now}", agent.id, agent.label);
            if self.told.insert(format!("{} {line}", workflow.id)) {
                news.push(line);
            }
        }
        news
    }

    fn waits_for(&self, armed_monitors: usize) -> String {
        let agents = self.active_agents.min(armed_monitors);
        let monitors = armed_monitors - agents;
        match (agents, monitors) {
            (0, _) => format!("waiting for {monitors} background task monitor(s)"),
            (_, 0) => format!("waiting for {agents} agent(s)"),
            _ => format!(
                "waiting for {agents} agent(s) and {monitors} background task monitor(s)"
            ),
        }
    }

    fn finish_line(&mut self) {
        if self.mid_line {
            println!();
            self.mid_line = false;
        }
    }

    fn print_totals(&self) {
        let usage = self.usage;
        if usage.input_tokens > 0 {
            eprintln!(
                "tokens: {} in ({} cached) · {} out",
                usage.input_tokens, usage.cached_input_tokens, usage.output_tokens
            );
        }
    }
}

#[cfg(test)]
#[path = "exec_tests.rs"]
mod tests;
