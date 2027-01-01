use super::*;

struct Shot {
    name: &'static str,
    interface: Interface,
    permission: Permission,
    interactive: bool,
    sandbox: bool,
}

const SHOTS: [Shot; 6] = [
    Shot {
        name: "1-read-only",
        interface: Interface::Terminal,
        permission: Permission::ReadOnly,
        interactive: true,
        sandbox: false,
    },
    Shot {
        name: "2-plan",
        interface: Interface::Terminal,
        permission: Permission::Plan,
        interactive: true,
        sandbox: false,
    },
    Shot {
        name: "3-auto",
        interface: Interface::Terminal,
        permission: Permission::Auto,
        interactive: true,
        sandbox: false,
    },
    Shot {
        name: "4-auto-sandbox",
        interface: Interface::Terminal,
        permission: Permission::Auto,
        interactive: true,
        sandbox: true,
    },
    Shot {
        name: "5-bypass",
        interface: Interface::Terminal,
        permission: Permission::Bypass,
        interactive: true,
        sandbox: false,
    },
    Shot {
        name: "6-exec",
        interface: Interface::Exec,
        permission: Permission::Auto,
        interactive: false,
        sandbox: false,
    },
];

async fn first_request(shot: &Shot, cwd: &Path, home: &Path) -> Value {
    let server = MockServer::start().await;
    script(&server, vec![text_reply("ok")]).await;
    let config = SessionConfig {
        cwd: cwd.to_path_buf(),
        client: client(&server),
        user_instructions: None,
        vision: true,
        hidden_env: Vec::new(),
        home: PlifHome::at(home.to_path_buf()),
        permission: shot.permission,
        mcp_servers: BTreeMap::new(),
        auto_compact_tokens: None,
        permissions: plif_config::Permissions {
            sandbox: shot.sandbox,
            ..plif_config::Permissions::default()
        },
        interactive: shot.interactive,
    };
    let mut handle = spawn_in(shot.interface, config, Conversation::default());
    say(&handle, "Explain what this project does.").await;
    loop {
        match handle.events.recv().await.unwrap() {
            Event::Interaction { id, .. } => {
                handle.replies.send_replace((id, Reply::Cancel));
            }
            Event::TurnEnded { .. } => break,
            _ => {}
        }
    }
    let request = bodies(&server).await.remove(0);
    handle.shutdown().await;
    request
}

fn readable(request: &Value) -> String {
    let mut text = String::new();
    for (index, message) in request["messages"].as_array().unwrap().iter().enumerate() {
        let content = message["content"]
            .as_str()
            .map_or_else(|| message["content"].to_string(), str::to_owned);
        text.push_str(&format!(
            "===== message {index} · {} · {} bytes =====\n{content}\n\n",
            message["role"].as_str().unwrap(),
            content.len()
        ));
    }
    let tools = &request["tools"];
    text.push_str(&format!(
        "===== tools · {} bytes of JSON =====\n",
        tools.to_string().len()
    ));
    for tool in tools.as_array().unwrap() {
        let function = &tool["function"];
        text.push_str(&format!(
            "\n--- {} ---\n{}\nparameters: {}\n",
            function["name"].as_str().unwrap(),
            function["description"].as_str().unwrap(),
            function["parameters"]
        ));
    }
    text
}

#[tokio::test]
#[ignore = "writes the assembled prompt of every mode to PLIF_PROMPT_DUMP"]
async fn dump_the_prompt_of_every_mode() {
    let out = PathBuf::from(std::env::var_os("PLIF_PROMPT_DUMP").unwrap());
    let project = PathBuf::from(std::env::var_os("PLIF_PROMPT_PROJECT").unwrap());
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let mut sizes = String::from("mode\tsystem bytes\tother message bytes\ttools\ttool bytes\n");
    for shot in &SHOTS {
        let request = first_request(shot, &project, home.path()).await;
        let messages = request["messages"].as_array().unwrap();
        let size = |message: &Value| message["content"].as_str().map_or(0, str::len);
        sizes.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            shot.name,
            size(&messages[0]),
            messages[1..].iter().map(size).sum::<usize>(),
            request["tools"].as_array().unwrap().len(),
            request["tools"].to_string().len()
        ));
        std::fs::write(out.join(format!("{}.txt", shot.name)), readable(&request)).unwrap();
        std::fs::write(
            out.join(format!("{}.json", shot.name)),
            serde_json::to_string_pretty(&request).unwrap(),
        )
        .unwrap();
    }
    std::fs::write(out.join("tamanhos.tsv"), sizes).unwrap();
}
