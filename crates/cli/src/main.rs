mod exec;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "plif",
    version,
    about = "Plif, a coding agent for your terminal.",
    long_about = "Plif, a coding agent for your terminal.\n\nRun `plif` alone to open the interface.",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    options: SessionOptions,
}

#[derive(Args)]
struct SessionOptions {
    #[arg(long, value_parser = parse_permission, default_value = "auto", help = "Permissions: read-only, plan, auto, bypass")]
    permission_mode: plif_protocol::Permission,
    #[arg(short, long, help = "Model to use instead of the saved one.")]
    model: Option<String>,
    #[arg(
        short = 'C',
        long = "cd",
        value_name = "DIR",
        help = "Work in this directory instead of the current one."
    )]
    cwd: Option<PathBuf>,
}

fn parse_permission(value: &str) -> Result<plif_protocol::Permission, String> {
    use plif_protocol::Permission;
    match value {
        "read-only" => Ok(Permission::ReadOnly),
        "plan" => Ok(Permission::Plan),
        "auto" => Ok(Permission::Auto),
        "bypass" => Ok(Permission::Bypass),
        _ => Err("expected read-only, plan, auto or bypass".into()),
    }
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Serve the Agent Client Protocol over stdin and stdout.")]
    Acp {
        #[arg(
            long,
            help = "Save ACP conversation history under ~/.plif/acp for use after restarting."
        )]
        persist_sessions: bool,
        #[arg(long, value_parser = parse_permission, default_value = "auto")]
        permission_mode: plif_protocol::Permission,
        #[arg(short, long, help = "Default model for new sessions.")]
        model: Option<String>,
    },
    #[command(about = "Run one task without the interface and print the answer.")]
    Exec {
        #[arg(help = "The task. Read from stdin when omitted or -.")]
        prompt: Option<String>,
        #[command(flatten)]
        options: SessionOptions,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Command::Acp {
            persist_sessions,
            permission_mode,
            model,
        }) => plif_acp::run(permission_mode, model, persist_sessions)
            .await
            .map(|()| ExitCode::SUCCESS),
        Some(Command::Exec { prompt, options }) => run_exec(prompt, options).await,
        None => run_interface(cli.options).await,
    };
    result.unwrap_or_else(|error| {
        eprintln!("error: {error:#}");
        ExitCode::FAILURE
    })
}

async fn run_exec(prompt: Option<String>, options: SessionOptions) -> Result<ExitCode> {
    let cwd = working_directory(options.cwd.as_deref())?;
    exec::run(exec::ExecOptions {
        permission: options.permission_mode,
        prompt,
        model: options.model,
        cwd,
    })
    .await
}

async fn run_interface(options: SessionOptions) -> Result<ExitCode> {
    let cwd = working_directory(options.cwd.as_deref())?;
    plif_tui::run(plif_tui::TuiOptions {
        permission: options.permission_mode,
        cwd,
        model: options.model,
    })
    .await?;
    Ok(ExitCode::SUCCESS)
}

fn working_directory(requested: Option<&Path>) -> Result<PathBuf> {
    let cwd = match requested {
        Some(cwd) => cwd.to_owned(),
        None => std::env::current_dir().context("cannot read the current directory")?,
    };
    dunce::canonicalize(&cwd).with_context(|| format!("cannot open {}", cwd.display()))
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
