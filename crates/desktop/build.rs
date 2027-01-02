use std::path::Path;

const PLACEHOLDER: &str = r#"<!doctype html>
<html lang="pt-BR">
<head><meta charset="utf-8"><title>Plif</title></head>
<body>
<h1>A interface ainda não foi gerada</h1>
<p>Em crates/desktop/ui, rode <code>npm install</code> e <code>npm run build</code>. Depois compile o plif-desktop de novo.</p>
</body>
</html>
"#;

const COMMANDS: &[&str] = &[
    "app_state",
    "setup",
    "open_session",
    "close_session",
    "send",
    "interrupt",
    "set_permission",
    "set_effort",
    "set_sandbox",
    "set_model",
    "answer_approval",
    "answer_interaction",
    "search_files",
    "list_branches",
    "branch_changes",
    "help_topic",
    "get_preferences",
    "set_preferences",
    "list_projects",
    "remove_project",
    "open_chat",
    "rename_chat",
    "delete_chat",
    "delete_all_chats",
    "chat_storage",
    "set_defaults",
    "list_plugins",
    "stop_workflow",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dist = Path::new("ui/dist");
    let index = dist.join("index.html");
    if !index.exists() {
        std::fs::create_dir_all(dist)?;
        std::fs::write(&index, PLACEHOLDER)?;
    }
    println!("cargo:rerun-if-changed=ui/dist");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )?;
    Ok(())
}
