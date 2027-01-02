use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use plif_config::PlifHome;
use plif_desktop::{EVENT_NAME, Engine, SecretStore, builder, context, emitter};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{App, Listener, Manager, WebviewWindow, WebviewWindowBuilder};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-test-desktop-secret";
const WAIT: Duration = Duration::from_secs(30);

#[derive(Default, Clone)]
struct Memory(Arc<Mutex<HashMap<String, String>>>);

impl SecretStore for Memory {
    fn get(&self, account: &str) -> anyhow::Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().insert(account.into(), secret.into());
        Ok(())
    }

    fn location(&self) -> &'static str {
        "memory"
    }
}

struct Window {
    app: App<MockRuntime>,
    view: WebviewWindow<MockRuntime>,
    events: Receiver<Value>,
}

impl Window {
    fn open(home: &Path, recents: &Path) -> Self {
        Self::open_with(home, recents, Memory::default())
    }

    fn open_with(home: &Path, recents: &Path, store: Memory) -> Self {
        let app = builder(mock_builder()).build(context()).unwrap();
        app.manage(Arc::new(Engine::new(
            PlifHome::at(home.to_path_buf()),
            Box::new(store),
            recents.to_path_buf(),
            emitter(app.handle().clone()),
        )));
        let (sender, events) = channel();
        app.listen_any(EVENT_NAME, move |event| {
            let _ = sender.send(serde_json::from_str(event.payload()).unwrap());
        });
        let view = app.get_webview_window("main").unwrap_or_else(|| {
            WebviewWindowBuilder::new(&app, "main", Default::default())
                .build()
                .unwrap()
        });
        Self { app, view, events }
    }

    fn call_from(&self, origin: &str, command: &str, args: Value) -> Result<Value, Value> {
        get_ipc_response(
            &self.view,
            InvokeRequest {
                cmd: command.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: origin.parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    }

    fn call(&self, command: &str, args: Value) -> Result<Value, Value> {
        let origin = if cfg!(any(windows, target_os = "android")) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        self.call_from(origin, command, args)
    }

    fn until(&self, session: &str, kind: &str) -> Vec<Value> {
        let mut seen = Vec::new();
        loop {
            let envelope = self
                .events
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| panic!("no {kind} event after {seen:?}"));
            if envelope["session"] != session {
                continue;
            }
            seen.push(envelope["event"].clone());
            if envelope["event"]["type"] == kind {
                return seen;
            }
        }
    }

    fn say(&self, session: &str, text: &str) -> Result<Value, Value> {
        self.call(
            "send",
            json!({"session":session,"text":text,"paths":[],"skills":[],"images":[],"kind":"chat"}),
        )
    }
}

fn run<T>(future: impl Future<Output = T>) -> T {
    tauri::async_runtime::block_on(future)
}

fn sse(delta: Value, finish: &str) -> ResponseTemplate {
    let first = json!({"choices":[{"index":0,"delta":delta}]});
    let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],
        "usage":{"prompt_tokens":10,"completion_tokens":2}});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"))
}

fn text(content: &str) -> ResponseTemplate {
    sse(json!({ "content": content }), "stop")
}

fn tool(name: &str, arguments: Value) -> ResponseTemplate {
    sse(
        json!({"tool_calls":[{"index":0,"id":"call-1","type":"function",
            "function":{"name":name,"arguments":arguments.to_string()}}]}),
        "tool_calls",
    )
}

fn script(server: &MockServer, replies: Vec<ResponseTemplate>) {
    run(async {
        server.reset().await;
        for (priority, reply) in (1u8..).zip(replies) {
            Mock::given(method("POST"))
                .and(path("/chat/completions"))
                .respond_with(reply)
                .up_to_n_times(1)
                .with_priority(priority)
                .mount(server)
                .await;
        }
    });
}

fn kinds(events: &[Value]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| event["type"].as_str())
        .collect()
}

#[test]
fn drives_real_core_sessions_through_the_window_commands() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let project = root.path().join("project");
    let recents = root.path().join("desktop/recent.json");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    let project = dunce::canonicalize(project).unwrap();
    let folder = project.display().to_string();

    let server = run(MockServer::start());
    run(Mock::given(method("GET"))
        .and(path("/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":[{"id":"m2"}]})))
        .mount(&server));
    let window = Window::open(&home, &recents);

    let state = window.call("app_state", json!({})).unwrap();
    assert_eq!(state["needs_setup"], true);
    assert!(
        window
            .call("open_session", json!({"project":folder}))
            .is_err()
    );
    assert!(
        window
            .call_from("https://attacker.test", "app_state", json!({}))
            .is_err()
    );

    let state = window
        .call(
            "setup",
            json!({"provider":"openai-compatible","model":"m1","baseUrl":server.uri(),"apiKey":KEY}),
        )
        .unwrap();
    assert_eq!(state["needs_setup"], false);
    assert_eq!(state["key_saved"], true);
    let guide = window
        .call("help_topic", json!({"topic":"permissions"}))
        .unwrap();
    assert!(!guide.as_str().unwrap().is_empty());
    assert!(window.call("help_topic", json!({"topic":"nope"})).is_err());
    assert_eq!(state["models"], json!(["m1", "m2"]));
    assert!(!state.to_string().contains(KEY));
    let saved = std::fs::read_to_string(home.join("config.toml")).unwrap();
    assert!(!saved.contains(KEY));

    let files = PlifHome::at(home);
    let mut config = files.load_config().unwrap().unwrap();
    config.permissions.ask = vec!["write".into()];
    files.save_config(&config).unwrap();

    assert!(
        window
            .call("open_session", json!({"project":"project"}))
            .is_err()
    );
    let info = window
        .call("open_session", json!({"project":folder}))
        .unwrap();
    let session = info["id"].as_str().unwrap().to_owned();
    assert_eq!(info["permission"], "auto");
    assert_eq!(info["model"], "m1");
    assert_eq!(info["project"], folder.as_str());
    let state = window.call("app_state", json!({})).unwrap();
    assert_eq!(state["recent_projects"], json!([folder]));
    assert_eq!(
        window
            .call("search_files", json!({"session":session,"query":"main"}))
            .unwrap(),
        json!(["src/main.rs"])
    );
    assert!(
        window
            .call("search_files", json!({"session":"nope","query":""}))
            .is_err()
    );
    assert!(
        window
            .call(
                "send",
                json!({"session":session,"text":"x","paths":["../home/config.toml"],"skills":[],"images":[],"kind":"chat"}),
            )
            .is_err()
    );

    script(
        &server,
        vec![
            tool("write", json!({"path":"out.txt","content":"hi"})),
            text("done"),
        ],
    );
    window.say(&session, "write it").unwrap();
    let asked = window.until(&session, "approval_requested");
    let approval = asked.last().unwrap();
    assert_eq!(approval["name"], "write");
    assert!(window.say(&session, "again").is_err());
    let answer = json!({"session":session,"id":approval["id"],"allow":true});
    window.call("answer_approval", answer.clone()).unwrap();
    let rest = window.until(&session, "turn_ended");
    let finished = rest
        .iter()
        .find(|event| event["type"] == "tool_finished")
        .unwrap();
    assert_eq!(finished["is_error"], false);
    assert_eq!(finished["changes"][0]["path"], "out.txt");
    assert!(kinds(&rest).contains(&"text_delta"));
    assert_eq!(rest.last().unwrap()["outcome"]["type"], "completed");
    assert_eq!(
        std::fs::read_to_string(project.join("out.txt")).unwrap(),
        "hi"
    );
    assert!(window.call("answer_approval", answer).is_err());

    script(
        &server,
        vec![text("late").set_delay(Duration::from_secs(60))],
    );
    window.say(&session, "wait").unwrap();
    window.until(&session, "turn_started");
    window
        .call("interrupt", json!({"session":session}))
        .unwrap();
    let stopped = window.until(&session, "turn_ended");
    assert_eq!(stopped.last().unwrap()["outcome"]["type"], "interrupted");

    let changed = window
        .call("set_model", json!({"session":session,"model":"m2"}))
        .unwrap();
    assert_eq!(changed["model"], "m2");
    window
        .call("set_effort", json!({"session":session,"effort":"low"}))
        .unwrap();
    assert!(
        window
            .call("set_effort", json!({"session":session,"effort":"huge"}))
            .is_err()
    );
    window
        .call("set_sandbox", json!({"session":session,"enabled":false}))
        .unwrap();
    window
        .call(
            "set_permission",
            json!({"session":session,"permission":"plan"}),
        )
        .unwrap();
    script(&server, vec![text("- change main")]);
    window.say(&session, "plan it").unwrap();
    let planned = window.until(&session, "interaction");
    let plan = planned.last().unwrap();
    assert_eq!(plan["request"]["type"], "plan");
    window
        .call(
            "answer_interaction",
            json!({"session":session,"id":plan["id"],"reply":{"type":"cancel"}}),
        )
        .unwrap();
    window.until(&session, "turn_ended");
    let request = run(server.received_requests()).unwrap();
    let body: Value = request[0].body_json().unwrap();
    assert_eq!(body["model"], "m2");
    assert!(body.to_string().contains("write it"));

    #[cfg(target_os = "linux")]
    {
        let second = window
            .call("open_session", json!({"project":folder}))
            .unwrap();
        let second = second["id"].as_str().unwrap().to_owned();
        window
            .call(
                "set_permission",
                json!({"session":second,"permission":"bypass"}),
            )
            .unwrap();
        script(
            &server,
            vec![tool(
                "bash",
                json!({"command":"echo $$ > pid && exec sleep 60","timeout_ms":120000}),
            )],
        );
        window.say(&second, "sleep").unwrap();
        window.until(&second, "tool_running");
        let started = Instant::now();
        let pid = loop {
            let pid = std::fs::read_to_string(project.join("pid")).unwrap_or_default();
            if pid.ends_with('\n') {
                break pid.trim().to_owned();
            }
            assert!(started.elapsed() < WAIT);
            std::thread::sleep(Duration::from_millis(50));
        };
        let process = Path::new("/proc").join(pid);
        assert!(process.exists());
        window
            .call("close_session", json!({"session":second}))
            .unwrap();
        while process.exists() {
            assert!(started.elapsed() < WAIT);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(window.say(&second, "hello").is_err());
    }

    window
        .call("close_session", json!({"session":session}))
        .unwrap();
    let engine = Arc::clone(window.app.state::<Arc<Engine>>().inner());
    run(engine.shutdown());
    assert!(engine.is_drained());
    assert!(
        window
            .call("open_session", json!({"project":folder}))
            .is_err()
    );
}

fn git(dir: &Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=Person", "-c", "user.email=p@example.org"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "git {args:?}: {said}");
}

#[test]
fn the_branches_of_agents_are_read_through_the_window() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let project = root.path().join("project");
    std::fs::create_dir_all(project.join("src")).unwrap();
    let project = dunce::canonicalize(project).unwrap();
    let main = project.join("src/main.rs");
    std::fs::write(&main, "fn main() {}\n").unwrap();
    git(&project, &["init", "--quiet", "--initial-branch=main"]);
    git(&project, &["add", "--all"]);
    git(&project, &["commit", "--quiet", "-m", "first"]);
    git(&project, &["checkout", "--quiet", "-b", "plif/fix/a1"]);
    std::fs::write(&main, "fn main() { run(); }\n").unwrap();
    git(&project, &["commit", "--quiet", "-am", "Plif: work of a1"]);
    git(&project, &["checkout", "--quiet", "main"]);

    let server = run(MockServer::start());
    run(Mock::given(method("GET"))
        .and(path("/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":[{"id":"m1"}]})))
        .mount(&server));
    let window = Window::open(&home, &root.path().join("desktop/recent.json"));
    window
        .call(
            "setup",
            json!({"provider":"openai-compatible","model":"m1","baseUrl":server.uri(),"apiKey":KEY}),
        )
        .unwrap();
    let info = window
        .call(
            "open_session",
            json!({"project":project.display().to_string()}),
        )
        .unwrap();
    let session = info["id"].as_str().unwrap();

    assert_eq!(
        window
            .call("list_branches", json!({"session":session}))
            .unwrap(),
        json!([{"name":"plif/fix/a1","label":null,"worktree":false}])
    );
    let changes =
        |branch: &str| window.call("branch_changes", json!({"session":session,"branch":branch}));
    assert_eq!(
        changes("plif/fix/a1").unwrap(),
        json!([{"path":"src/main.rs","old":"fn main() {}\n","new":"fn main() { run(); }\n"}])
    );
    assert!(changes("main").is_err());
    assert!(
        window
            .call("list_branches", json!({"session":"nope"}))
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(&main).unwrap(), "fn main() {}\n");
}

#[test]
fn chats_and_choices_come_back_after_closing_the_app() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let project = root.path().join("project");
    let recents = root.path().join("desktop/recent.json");
    std::fs::create_dir_all(&project).unwrap();
    let folder = dunce::canonicalize(&project).unwrap().display().to_string();
    let server = run(MockServer::start());
    run(Mock::given(method("GET"))
        .and(path("/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":[{"id":"m2"}]})))
        .mount(&server));
    let store = Memory::default();
    let window = Window::open_with(&home, &recents, store.clone());
    window
        .call(
            "setup",
            json!({"provider":"openai-compatible","model":"m1","baseUrl":server.uri(),"apiKey":KEY}),
        )
        .unwrap();
    window
        .call("set_defaults", json!({"model":"m2","effort":"low"}))
        .unwrap();
    let mut preferences = window.call("get_preferences", json!({})).unwrap();
    preferences["palette"] = json!("night");
    preferences["sidebar_open"] = json!(true);
    preferences["permission"] = json!("read_only");
    window
        .call("set_preferences", json!({"preferences":preferences}))
        .unwrap();

    script(&server, vec![text("primeira resposta")]);
    let info = window
        .call("open_session", json!({"project":folder}))
        .unwrap();
    let session = info["id"].as_str().unwrap().to_owned();
    let chat = info["chat"].as_str().unwrap().to_owned();
    window
        .say(&session, &format!("Primeira pergunta {KEY}"))
        .unwrap();
    window.until(&session, "turn_ended");
    let posts = run(server.received_requests())
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == "/chat/completions")
        .count();
    assert_eq!(posts, 1);
    let engine = Arc::clone(window.app.state::<Arc<Engine>>().inner());
    run(engine.shutdown());
    drop(window);

    let window = Window::open_with(&home, &recents, store);
    let restored = window.call("get_preferences", json!({})).unwrap();
    assert_eq!(restored, preferences);
    let state = window.call("app_state", json!({})).unwrap();
    assert_eq!(state["needs_setup"], false);
    assert_eq!(state["model"], "m2");
    assert_eq!(state["effort"], "low");
    let projects = window.call("list_projects", json!({})).unwrap();
    assert_eq!(projects[0]["name"], "project");
    assert_eq!(projects[0]["chats"][0]["id"], chat.as_str());
    assert!(!projects.to_string().contains(KEY));

    let opened = window
        .call("open_chat", json!({"project":folder,"chat":chat}))
        .unwrap();
    assert_eq!(opened["session"]["chat"], chat.as_str());
    assert_eq!(opened["session"]["permission"], "read_only");
    let kinds: Vec<&str> = opened["history"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["type"].as_str())
        .collect();
    assert_eq!(
        kinds,
        ["user_message", "text_delta", "usage", "turn_ended"],
        "{opened}"
    );
    assert!(!opened.to_string().contains(KEY));
    assert!(
        window
            .call("open_chat", json!({"project":folder,"chat":chat}))
            .is_err()
    );

    script(&server, vec![text("segunda resposta")]);
    let session = opened["session"]["id"].as_str().unwrap().to_owned();
    window.say(&session, "E depois?").unwrap();
    window.until(&session, "turn_ended");
    let requests = run(server.received_requests()).unwrap();
    let body = String::from_utf8_lossy(&requests.last().unwrap().body).into_owned();
    assert!(body.contains("primeira resposta") && body.contains("E depois?"));

    window
        .call(
            "rename_chat",
            json!({"project":folder,"chat":chat,"title":"Renomeada"}),
        )
        .unwrap();
    let storage = window.call("chat_storage", json!({})).unwrap();
    assert_eq!(storage["count"], 1);
    assert!(
        storage["location"]
            .as_str()
            .unwrap()
            .ends_with("desktop-chats")
    );
    assert_eq!(
        window.call("list_projects", json!({})).unwrap()[0]["chats"][0]["title"],
        "Renomeada"
    );
    window
        .call("delete_chat", json!({"project":folder,"chat":chat}))
        .unwrap();
    assert!(window.say(&session, "ainda?").is_err());
    assert_eq!(
        window.call("list_projects", json!({})).unwrap()[0]["chats"],
        json!([])
    );
    window
        .call("remove_project", json!({"project":folder}))
        .unwrap();
    assert_eq!(window.call("list_projects", json!({})).unwrap(), json!([]));
    assert!(project.is_dir());
    window.call("delete_all_chats", json!({})).unwrap();
}
