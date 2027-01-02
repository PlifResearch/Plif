use std::sync::Arc;

use tauri::State;

use crate::contract::{
    AppState, BranchInfo, ChatOpened, ChatStorage, FileChange, ImageInput, Permission, PluginList,
    Preferences, ProjectInfo, Reply, SessionInfo, TaskKind,
};
use crate::engine::Engine;
use crate::messages;
use crate::outgoing::Message;
use crate::session::Command;
use crate::setup::Request;

type Host<'a> = State<'a, Arc<Engine>>;

#[tauri::command]
pub(crate) async fn app_state(engine: Host<'_>) -> Result<AppState, String> {
    engine.app_state().await
}

#[tauri::command]
pub(crate) async fn setup(
    engine: Host<'_>,
    provider: String,
    model: String,
    base_url: Option<String>,
    api_key: String,
) -> Result<AppState, String> {
    engine
        .setup(Request {
            provider,
            model,
            base_url,
            api_key,
        })
        .await
}

#[tauri::command]
pub(crate) async fn open_session(engine: Host<'_>, project: String) -> Result<SessionInfo, String> {
    engine.open_session(&project).await
}

#[tauri::command]
pub(crate) async fn close_session(engine: Host<'_>, session: String) -> Result<(), String> {
    engine.close_session(&session).await
}

#[tauri::command]
pub(crate) async fn send(
    engine: Host<'_>,
    session: String,
    text: String,
    paths: Vec<String>,
    skills: Vec<String>,
    images: Vec<ImageInput>,
    kind: TaskKind,
) -> Result<(), String> {
    let message = Message {
        text,
        paths,
        skills,
        images,
        kind,
    };
    engine
        .tell(&session, |answer| Command::Send(message, answer))
        .await
}

#[tauri::command]
pub(crate) async fn interrupt(engine: Host<'_>, session: String) -> Result<(), String> {
    engine.tell(&session, Command::Interrupt).await
}

#[tauri::command]
pub(crate) async fn set_permission(
    engine: Host<'_>,
    session: String,
    permission: Permission,
) -> Result<(), String> {
    engine
        .tell(&session, |answer| Command::Permission(permission, answer))
        .await
}

#[tauri::command]
pub(crate) async fn set_effort(
    engine: Host<'_>,
    session: String,
    effort: Option<String>,
) -> Result<(), String> {
    engine.set_effort(&session, effort).await
}

#[tauri::command]
pub(crate) async fn set_sandbox(
    engine: Host<'_>,
    session: String,
    enabled: bool,
) -> Result<(), String> {
    engine.set_sandbox(&session, enabled).await
}

#[tauri::command]
pub(crate) async fn get_preferences(engine: Host<'_>) -> Result<Preferences, String> {
    Ok(crate::preferences::read(&engine.preferences_path()))
}

#[tauri::command]
pub(crate) async fn set_preferences(
    engine: Host<'_>,
    preferences: Preferences,
) -> Result<(), String> {
    crate::preferences::write(&engine.preferences_path(), &preferences)
}

#[tauri::command]
pub(crate) async fn set_model(
    engine: Host<'_>,
    session: String,
    model: String,
) -> Result<SessionInfo, String> {
    engine.set_model(&session, model).await
}

#[tauri::command]
pub(crate) async fn answer_approval(
    engine: Host<'_>,
    session: String,
    id: u64,
    allow: bool,
) -> Result<(), String> {
    engine
        .tell(&session, |answer| Command::Approval(id, allow, answer))
        .await
}

#[tauri::command]
pub(crate) async fn answer_interaction(
    engine: Host<'_>,
    session: String,
    id: u64,
    reply: Reply,
) -> Result<(), String> {
    engine
        .tell(&session, |answer| Command::Interaction(id, reply, answer))
        .await
}

#[tauri::command]
pub(crate) async fn search_files(
    engine: Host<'_>,
    session: String,
    query: String,
) -> Result<Vec<String>, String> {
    engine.search_files(&session, query).await
}

#[tauri::command]
pub(crate) async fn list_branches(
    engine: Host<'_>,
    session: String,
) -> Result<Vec<BranchInfo>, String> {
    engine.list_branches(&session).await
}

#[tauri::command]
pub(crate) async fn branch_changes(
    engine: Host<'_>,
    session: String,
    branch: String,
) -> Result<Vec<FileChange>, String> {
    engine.branch_changes(&session, &branch).await
}

#[tauri::command]
pub(crate) async fn list_projects(engine: Host<'_>) -> Result<Vec<ProjectInfo>, String> {
    Ok(engine.list_projects())
}

#[tauri::command]
pub(crate) async fn remove_project(engine: Host<'_>, project: String) -> Result<(), String> {
    engine.remove_project(&project);
    Ok(())
}

#[tauri::command]
pub(crate) async fn open_chat(
    engine: Host<'_>,
    project: String,
    chat: String,
) -> Result<ChatOpened, String> {
    engine.open_chat(&project, &chat).await
}

#[tauri::command]
pub(crate) async fn rename_chat(
    engine: Host<'_>,
    project: String,
    chat: String,
    title: String,
) -> Result<(), String> {
    engine.rename_chat(&project, &chat, &title)
}

#[tauri::command]
pub(crate) async fn delete_chat(
    engine: Host<'_>,
    project: String,
    chat: String,
) -> Result<(), String> {
    engine.delete_chat(&project, &chat).await
}

#[tauri::command]
pub(crate) async fn delete_all_chats(engine: Host<'_>) -> Result<(), String> {
    engine.delete_all_chats().await
}

#[tauri::command]
pub(crate) async fn chat_storage(engine: Host<'_>) -> Result<ChatStorage, String> {
    Ok(engine.chat_storage())
}

#[tauri::command]
pub(crate) async fn set_defaults(
    engine: Host<'_>,
    model: Option<String>,
    effort: Option<String>,
) -> Result<(), String> {
    engine.set_defaults(model, effort).await
}

#[tauri::command]
pub(crate) async fn list_plugins(
    engine: Host<'_>,
    project: Option<String>,
) -> Result<PluginList, String> {
    drop(project);
    engine.list_plugins()
}

#[tauri::command]
pub(crate) fn stop_workflow(
    session: String,
    workflow: String,
    agent: Option<String>,
) -> Result<(), String> {
    drop((session, workflow, agent));
    Err(messages::WORKFLOWS_UNAVAILABLE.to_owned())
}

#[tauri::command]
pub(crate) fn help_topic(topic: String) -> Result<String, String> {
    plif_core::help::topic(topic.trim())
        .map(str::to_owned)
        .ok_or_else(|| messages::UNKNOWN_TOPIC.to_owned())
}
