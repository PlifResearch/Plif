mod app;
mod clipboard;
mod commands;
mod composer;
mod console;
mod dialog;
mod display;
mod fields;
mod frames;
mod home;
mod input;
mod markdown;
mod mentions;
mod onboarding;
mod pacer;
mod paste;
mod prompt;
mod terminal;
mod text;
mod theme;
mod transcript;
mod workflow;

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use plif_config::{FallbackStore, PlifHome, SecretStore, resolve_api_key};
use tokio::sync::mpsc::unbounded_channel;

use crate::app::{App, Parts, Startup};
use crate::clipboard::SystemClipboard;
use crate::console::FullScreen;
use crate::paste::Pastes;
use crate::terminal::Renderer;
use crate::transcript::NoteKind;

pub struct TuiOptions {
    pub cwd: PathBuf,
    pub model: Option<String>,
    pub permission: plif_protocol::Permission,
}

pub async fn run(options: TuiOptions) -> Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        bail!("the interface needs a terminal; use `plif exec` in scripts and pipes");
    }
    let home = PlifHome::locate()?;
    let store: Arc<dyn SecretStore> = Arc::new(FallbackStore::system(&home));
    let startup = plan_startup(&home, Arc::clone(&store)).await?;
    let pastes = Pastes::temporary();
    let screen = FullScreen::enter()?;
    let output = console::output().context("cannot write to the terminal")?;
    let (columns, rows) = crossterm::terminal::size().context("cannot read the terminal size")?;
    let (sender, inputs) = unbounded_channel();
    input::spawn(sender).context("cannot read the keyboard")?;
    let mut app = App::new(Parts {
        renderer: Renderer::new(output, columns, rows),
        inputs,
        home,
        store,
        clipboard: Arc::new(SystemClipboard::default()),
        pastes,
        cwd: options.cwd,
        model: options.model,
        startup,
    })?;
    if options.permission != plif_protocol::Permission::Auto {
        app.set_mode(options.permission);
    }
    let outcome = app.run().await;
    drop(screen);
    if let Some(farewell) = app.farewell() {
        let _ = writeln!(std::io::stdout(), "{farewell}");
    }
    if let Some(note) = app.shutdown().await {
        let _ = writeln!(std::io::stdout(), "{note}");
    }
    outcome
}

async fn plan_startup(home: &PlifHome, store: Arc<dyn SecretStore>) -> Result<Startup> {
    let Some(config) = home.load_config()? else {
        return Ok(Startup::Setup {
            existing: None,
            note: None,
        });
    };
    let wanted = config.clone();
    let found = tokio::task::spawn_blocking(move || resolve_api_key(&wanted, store.as_ref()))
        .await
        .context("the key lookup stopped")?;
    Ok(match found {
        Ok(Some(key)) => Startup::Ready { config, key },
        Ok(None) => Startup::Setup {
            existing: Some(config),
            note: None,
        },
        Err(error) => Startup::Setup {
            existing: Some(config),
            note: Some((NoteKind::Warning, format!("{error:#}"))),
        },
    })
}
