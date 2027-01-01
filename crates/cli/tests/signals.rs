#![cfg(unix)]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const LATE_MARKER: &str = "(sleep 3; echo late > marker.txt) & sleep 60";

fn stream(delta: Value, reason: &str) -> ResponseTemplate {
    let event = json!({"choices":[{"index":0,"delta":delta}]});
    let finish = json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!(
            "data: {event}\n\ndata: {finish}\n\ndata: [DONE]\n\n"
        ))
}

async fn provider_with_a_background_task() -> MockServer {
    let server = MockServer::start().await;
    let arguments = json!({"command":LATE_MARKER,"run_in_background":true}).to_string();
    let call = json!({"tool_calls":[{"index":0,"id":"1","type":"function",
        "function":{"name":"bash","arguments":arguments}}]});
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(stream(call, "tool_calls"))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(stream(json!({"content":"late"}), "stop").set_delay(Duration::from_secs(60)))
        .mount(&server)
        .await;
    server
}

#[cfg(test)]
fn plif(home: &Path, server: &MockServer) -> Command {
    let config = plif_config::Config {
        base_url: Some(server.uri()),
        api_key_env: Some("PLIF_SIGNAL_TEST_KEY".to_owned()),
        ..Default::default()
    };
    plif_config::PlifHome::at(home.join(".plif"))
        .save_config(&config)
        .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_plif"));
    command
        .env("HOME", home)
        .env("PLIF_SIGNAL_TEST_KEY", "mock-key")
        .env_remove("DEEPSEEK_API_KEY")
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

#[cfg(test)]
fn terminate(child: &Child) {
    let sent = std::process::Command::new("kill")
        .args(["-TERM", &child.id().unwrap().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
}

#[tokio::test]
async fn terminating_exec_also_ends_its_background_tasks() {
    let home = tempfile::tempdir().unwrap();
    let server = provider_with_a_background_task().await;
    let mut child = plif(home.path(), &server)
        .args(["exec", "--permission-mode", "bypass", "start it"])
        .spawn()
        .unwrap();
    while server.received_requests().await.unwrap().len() < 2 {
        assert!(child.try_wait().unwrap().is_none());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    terminate(&child);
    assert_eq!(exit_code(&mut child).await, Some(143));
    tokio::time::sleep(Duration::from_secs(4)).await;

    assert!(!home.path().join("marker.txt").exists());
}

const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}"#;

#[cfg(test)]
async fn first_reply(child: &mut Child) -> String {
    let mut reply = String::new();
    BufReader::new(child.stdout.as_mut().unwrap())
        .read_line(&mut reply)
        .await
        .unwrap();
    reply
}

#[cfg(test)]
async fn exit_code(child: &mut Child) -> Option<i32> {
    tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .unwrap()
        .unwrap()
        .code()
}

#[tokio::test]
async fn terminating_acp_does_not_wait_for_the_editor_to_close_stdin() {
    let home = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    let mut child = plif(home.path(), &server)
        .arg("acp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut editor = child.stdin.take().unwrap();
    editor
        .write_all(format!("{INITIALIZE}\n").as_bytes())
        .await
        .unwrap();
    assert!(first_reply(&mut child).await.contains("protocolVersion"));

    terminate(&child);
    assert_eq!(exit_code(&mut child).await, Some(0));
    drop(editor);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_keeps_answering_while_the_keychain_waits_for_the_user() {
    let home = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    let bus = home.path().join("bus");
    let _silent = std::os::unix::net::UnixListener::bind(&bus).unwrap();
    let mut child = plif(home.path(), &server)
        .arg("acp")
        .env_remove("PLIF_SIGNAL_TEST_KEY")
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}", bus.display()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut editor = child.stdin.take().unwrap();
    let session = json!({"jsonrpc":"2.0","id":2,"method":"session/new",
        "params":{"cwd":home.path(),"mcpServers":[]}});
    editor
        .write_all(format!("{INITIALIZE}\n{session}\n").as_bytes())
        .await
        .unwrap();

    let reply = tokio::time::timeout(Duration::from_secs(20), first_reply(&mut child)).await;
    assert!(reply.unwrap().contains("protocolVersion"));
    terminate(&child);
    assert_eq!(exit_code(&mut child).await, Some(0));
}
