mod branches;
mod chats;
mod commands;
pub mod contract;
mod engine;
mod events;
mod exit;
mod journal;
mod library;
mod messages;
mod navigation;
mod outgoing;
mod plugins;
mod preferences;
mod project;
mod recents;
mod search;
mod session;
mod setup;
mod vault;

use std::sync::Arc;

use plif_config::{FallbackStore, PlifHome};
use tauri::{Emitter, Manager, Runtime};

pub use engine::{Engine, Sink};
pub use plif_config::SecretStore;

pub const EVENT_NAME: &str = "plif-event";
const RECENTS_FILE: &str = "recent-projects.json";

pub fn context<R: Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
}

pub fn builder<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(navigation::guard())
        .invoke_handler(tauri::generate_handler![
            commands::app_state,
            commands::setup,
            commands::open_session,
            commands::close_session,
            commands::send,
            commands::interrupt,
            commands::set_permission,
            commands::set_effort,
            commands::set_sandbox,
            commands::set_model,
            commands::answer_approval,
            commands::answer_interaction,
            commands::search_files,
            commands::list_branches,
            commands::branch_changes,
            commands::help_topic,
            commands::get_preferences,
            commands::set_preferences,
            commands::list_projects,
            commands::remove_project,
            commands::open_chat,
            commands::rename_chat,
            commands::delete_chat,
            commands::delete_all_chats,
            commands::chat_storage,
            commands::set_defaults,
            commands::list_plugins,
            commands::stop_workflow,
        ])
}

pub fn emitter<R: Runtime>(app: tauri::AppHandle<R>) -> Sink {
    Arc::new(move |envelope| {
        let _ = app.emit(EVENT_NAME, envelope);
    })
}

pub fn run() -> Result<(), String> {
    let home = PlifHome::locate().map_err(|error| format!("{error:#}"))?;
    let keys = FallbackStore::system(&home);
    let app = builder(tauri::Builder::default())
        .setup(move |app| {
            let recents = app.path().app_config_dir()?.join(RECENTS_FILE);
            app.manage(Arc::new(Engine::new(
                home,
                Box::new(keys),
                recents,
                emitter(app.handle().clone()),
            )));
            exit::on_signal(app.handle().clone());
            Ok(())
        })
        .build(context())
        .map_err(|error| error.to_string())?;
    app.run(exit::drain_sessions);
    Ok(())
}
