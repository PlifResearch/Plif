use std::process::Stdio;
use std::time::Duration;

use agent_client_protocol::v1::schema as acp;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};
use tokio::time::timeout;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Client {
    home: tempfile::TempDir,
    server: MockServer,
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    updates: Vec<Value>,
}

fn tool(name: &str, input: Value) -> Value {
    json!({"tool_calls":[{"index":0, "id":"provider-call", "type":"function",
        "function":{"name":name, "arguments":input.to_string()}}]})
}

#[cfg(test)]
impl Client {
    async fn start(replies: Vec<Value>, mode: &str) -> Self {
        Self::start_with(replies, mode, tempfile::tempdir().unwrap(), false).await
    }

    async fn start_with(
        replies: Vec<Value>,
        mode: &str,
        home: tempfile::TempDir,
        persist: bool,
    ) -> Self {
        let capabilities = json!({"plan":{}, "elicitation":{"form":{}}});
        Self::start_as(replies, mode, home, persist, capabilities).await
    }

    async fn start_as(
        replies: Vec<Value>,
        mode: &str,
        home: tempfile::TempDir,
        persist: bool,
        capabilities: Value,
    ) -> Self {
        let server = MockServer::start().await;
        for (priority, delta) in (1u8..).zip(replies) {
            let reason = if delta.get("tool_calls").is_some() {
                "tool_calls"
            } else {
                "stop"
            };
            let event = json!({"choices":[{"index":0,"delta":delta}]});
            let finish = json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}],
                "usage":{"prompt_tokens":10,"completion_tokens":2}});
            Mock::given(method("POST"))
                .and(path("/chat/completions"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header("content-type", "text/event-stream")
                        .set_body_string(format!(
                            "data: {event}\n\ndata: {finish}\n\ndata: [DONE]\n\n"
                        )),
                )
                .up_to_n_times(1)
                .with_priority(priority)
                .mount(&server)
                .await;
        }
        let config = plif_config::Config {
            base_url: Some(server.uri()),
            api_key_env: Some("PLIF_ACP_TEST_KEY".to_string()),
            permissions: plif_config::Permissions {
                ask: vec!["write".into()],
                ..Default::default()
            },
            ..Default::default()
        };
        plif_config::PlifHome::at(home.path().join(".plif"))
            .save_config(&config)
            .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_plif"))
            .args(["acp", "--permission-mode", mode])
            .args(persist.then_some("--persist-sessions"))
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("PLIF_ACP_TEST_KEY", "mock-key")
            .env_remove("DEEPSEEK_API_KEY")
            .current_dir(home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut client = Self {
            home,
            child,
            server,
            lines,
            updates: Vec::new(),
        };
        let result = client
            .rpc(
                1,
                "initialize",
                json!({"protocolVersion":1, "clientCapabilities":capabilities}),
            )
            .await;
        let init: acp::InitializeResponse =
            serde_json::from_value(result["result"].clone()).unwrap();
        assert!(init.agent_capabilities.load_session);
        assert!(init.agent_capabilities.mcp_capabilities.http);
        client
    }

    async fn send(&mut self, message: Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin
            .write_all(format!("{message}\n").as_bytes())
            .await
            .unwrap();
        stdin.flush().await.unwrap();
    }

    async fn next(&mut self) -> Value {
        loop {
            let line = timeout(Duration::from_secs(20), self.lines.next_line())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(msg["jsonrpc"], "2.0");
            if msg["method"] != "session/update" {
                return msg;
            }
            let _: acp::SessionNotification =
                serde_json::from_value(msg["params"].clone()).unwrap();
            self.updates.push(msg["params"].clone());
        }
    }

    async fn rpc(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await;
        let message = self.next().await;
        assert_eq!(message["id"], id, "{message}");
        message
    }

    async fn open(&mut self, id: u64) -> Value {
        let result = self
            .rpc(
                id,
                "session/new",
                json!({"cwd":self.home.path(),"mcpServers":[]}),
            )
            .await;
        assert!(result["result"]["sessionId"].is_string(), "{result}");
        result["result"]["sessionId"].clone()
    }

    async fn prompt(&mut self, id: u64, session: &Value, text: &str) {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":"session/prompt",
            "params":{"sessionId":session,"prompt":[{"type":"text","text":text}]}}))
            .await;
    }

    async fn finish(mut self) -> tempfile::TempDir {
        drop(self.child.stdin.take());
        let exit = timeout(Duration::from_secs(10), self.child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(exit.success(), "{exit}");
        self.home
    }
}

#[tokio::test]
async fn denial_is_final_for_the_call_and_does_not_block_the_next_tool() {
    let mut c = Client::start(
        vec![
            tool(
                "write",
                json!({"path":"not-created.txt","content":"blocked"}),
            ),
            tool("read", json!({"path":"sample.txt","offset":1})),
            json!({"content":"Read only."}),
        ],
        "auto",
    )
    .await;
    std::fs::write(c.home.path().join("sample.txt"), "sample line").unwrap();
    let id = c.open(2).await;
    c.prompt(3, &id, "Read and write").await;
    let ask = c.next().await;
    assert_eq!(ask["method"], "session/request_permission");
    c.send(json!({"jsonrpc":"2.0","id":ask["id"],"result":{"outcome":{"outcome":"selected","optionId":"reject"}}})).await;
    let response = c.next().await;
    assert_eq!(response["result"]["stopReason"], "end_turn", "{response}");
    assert!(!c.home.path().join("not-created.txt").exists());
    let events: Vec<_> = c.updates.iter().map(|m| &m["update"]).collect();
    let failed = events.iter().find(|u| u["status"] == "failed").unwrap();
    let completed = events.iter().find(|u| u["status"] == "completed").unwrap();
    assert_ne!(failed["toolCallId"], completed["toolCallId"]);
    assert!(
        completed["content"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("sample line")
    );
    let read = events.iter().find(|u| u["kind"] == "read").unwrap();
    assert_eq!(read["locations"][0]["line"], 1);
    assert_eq!(read["toolCallId"], completed["toolCallId"]);
    c.finish().await;
}

#[tokio::test]
async fn persist_sessions_restores_after_restart_without_key_or_reasoning() {
    let mut c = Client::start_with(
        vec![json!({"content":"Saved answer","reasoning_content":"hidden-test-value"})],
        "auto",
        tempfile::tempdir().unwrap(),
        true,
    )
    .await;
    let id = c.open(2).await;
    c.prompt(3, &id, "first prompt").await;
    assert_eq!(c.next().await["result"]["stopReason"], "end_turn");
    let home = c.finish().await;
    let path = home
        .path()
        .join(".plif/acp")
        .join(format!("{}.json", id.as_str().unwrap()));
    let data = std::fs::read_to_string(&path).unwrap();
    assert!(data.contains("Saved answer"));
    assert!(!data.contains("mock-key") && !data.contains("hidden-test-value"));
    let mut c = Client::start_with(
        vec![json!({"content":"After restart"})],
        "read-only",
        home,
        true,
    )
    .await;
    let load = c
        .rpc(
            2,
            "session/load",
            json!({"sessionId":id, "cwd":c.home.path()}),
        )
        .await;
    assert_eq!(load["result"]["modes"]["currentModeId"], "read-only");
    assert!(
        c.updates
            .iter()
            .any(|u| u["update"]["content"]["text"] == "Saved answer")
    );
    c.prompt(3, &id, "follow up").await;
    assert_eq!(c.next().await["result"]["stopReason"], "end_turn");
    let requests = c.server.received_requests().await.unwrap();
    assert!(String::from_utf8_lossy(&requests[0].body).contains("Saved answer"));
    c.rpc(4, "session/delete", json!({"sessionId":id})).await;
    assert!(!path.exists());
    c.finish().await;
}

#[tokio::test]
async fn form_and_plan_rejection_do_not_escalate_permissions() {
    let mut c = Client::start(vec![
        tool("AskUserQuestion",json!({"questions":[{"question":"Language?","options":[{"label":"Rust"},{"label":"Go"}]}]})),
        json!({"content":"- Implement in Rust\n- Test it"}),
    ], "plan").await;
    let id = c.open(2).await;
    c.prompt(3, &id, "plan").await;
    let form = c.next().await;
    assert_eq!(form["method"], "elicitation/create", "{form}");
    assert_eq!(form["params"]["mode"], "form");
    c.send(json!({"jsonrpc":"2.0","id":form["id"],"result":{"action":"accept","content":{"answer0":"Rust"}}})).await;
    let ask = c.next().await;
    assert_eq!(ask["method"], "session/request_permission", "{ask}");
    assert_eq!(ask["params"]["toolCall"]["kind"], "switch_mode");
    assert!(
        c.updates
            .iter()
            .any(|u| u["update"]["sessionUpdate"] == "plan_update")
    );
    c.send(json!({"jsonrpc":"2.0","id":ask["id"],"result":{"outcome":{"outcome":"selected","optionId":"reject"}}})).await;
    assert_eq!(c.next().await["result"]["stopReason"], "end_turn");
    assert!(
        c.updates
            .iter()
            .any(|u| u["update"]["sessionUpdate"] == "plan_removed")
    );
    let settings = c
        .rpc(
            4,
            "session/options",
            json!({"sessionId":id,"cwd":c.home.path()}),
        )
        .await;
    assert_eq!(settings["result"]["modes"]["currentModeId"], "plan");
    assert!(!c.home.path().join(".plif/acp").exists());
    c.finish().await;
}

#[tokio::test]
async fn an_editor_without_forms_is_not_offered_the_question_tool() {
    let mut c = Client::start_as(
        vec![
            tool("AskUserQuestion", json!({"questions":[{"question":"Language?","options":[{"label":"Rust"},{"label":"Go"}]}]})),
            json!({"content":"Rust or Go? I recommend Rust."}),
        ],
        "auto",
        tempfile::tempdir().unwrap(),
        false,
        json!({"plan":{}}),
    )
    .await;
    let id = c.open(2).await;
    c.prompt(3, &id, "Start the project").await;
    assert_eq!(c.next().await["result"]["stopReason"], "end_turn");
    let requests = c.server.received_requests().await.unwrap();
    let first = String::from_utf8_lossy(&requests[0].body);
    assert!(!first.contains("\"name\":\"AskUserQuestion\""), "{first}");
    assert!(first.contains("cannot show a form with questions"));
    let second = String::from_utf8_lossy(&requests[1].body);
    assert!(second.contains("error[NO_ONE_TO_ASK]: This editor cannot show a form"));
    c.finish().await;
}

#[tokio::test]
async fn approved_write_emits_real_diff_and_replays_without_running_again() {
    let mut c = Client::start(
        vec![
            tool("write", json!({"path":"hello.txt","content":"Olá!"})),
            json!({"content":"Pronto."}),
            json!({"content":"Continuando."}),
        ],
        "auto",
    )
    .await;
    let id = c.open(2).await;
    c.prompt(3, &id, "Escreva hello.txt").await;
    let ask = c.next().await;
    assert_eq!(ask["method"], "session/request_permission", "{ask}");
    let _: acp::RequestPermissionRequest = serde_json::from_value(ask["params"].clone()).unwrap();
    let call = &ask["params"]["toolCall"]["toolCallId"];
    let file = c.home.path().join("hello.txt");
    assert!(!file.exists());
    c.send(json!({"jsonrpc":"2.0","id":ask["id"],"result":{"outcome":{"outcome":"selected","optionId":"allow"}}})).await;
    let reply = c.next().await;
    assert_eq!(reply["result"]["stopReason"], "end_turn", "{reply}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Olá!");
    let events: Vec<_> = c
        .updates
        .iter()
        .map(|u| &u["update"])
        .filter(|u| u["toolCallId"] == *call)
        .collect();
    // the SDK omits a status equal to the protocol default
    assert_eq!(events.len(), 3);
    let first: acp::SessionUpdate = serde_json::from_value(events[0].clone()).unwrap();
    assert!(
        matches!(first, acp::SessionUpdate::ToolCall(t) if t.status == acp::ToolCallStatus::Pending)
    );
    assert_eq!(events[1]["status"], "in_progress");
    assert_eq!(events[2]["status"], "completed");
    assert_eq!(events[2]["content"][1]["newText"], "Olá!");
    assert!(
        events[2]["rawOutput"]["text"]
            .as_str()
            .unwrap()
            .contains("hello.txt")
    );
    assert_eq!(
        c.updates
            .iter()
            .find(|m| m["update"]["sessionUpdate"] == "agent_message_chunk")
            .unwrap()["update"]["content"]["text"],
        "Pronto."
    );
    c.rpc(4, "session/close", json!({"sessionId":id})).await;
    c.updates.clear();
    let load = c
        .rpc(
            5,
            "session/load",
            json!({"sessionId":id,"cwd":c.home.path(),"mcpServers":[]}),
        )
        .await;
    assert!(load.get("result").is_some(), "{load}");
    assert_eq!(
        c.updates[0]["update"]["sessionUpdate"],
        "user_message_chunk"
    );
    assert!(
        c.updates
            .iter()
            .any(|u| u["update"]["status"] == "completed")
    );
    c.prompt(6, &id, "Continue").await;
    assert_eq!(c.next().await["result"]["stopReason"], "end_turn");
    let requests = c.server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert!(String::from_utf8_lossy(&requests[2].body).contains("Pronto."));
    c.finish().await;
}

#[tokio::test]
async fn cancelling_permission_preserves_other_sessions_and_rejects_overlap() {
    let mut c = Client::start(
        vec![
            tool("write", json!({"path":"blocked.txt","content":"no"})),
            json!({"content":"other session"}),
            json!({"content":"recovered"}),
        ],
        "auto",
    )
    .await;
    let a = c.open(2).await;
    let b = c.open(3).await;
    assert_ne!(a, b);
    c.prompt(4, &a, "write").await;
    let ask = c.next().await;
    assert_eq!(ask["method"], "session/request_permission");
    c.prompt(5, &a, "duplicate").await;
    assert_eq!(c.next().await["error"]["code"], -32602);
    c.prompt(6, &b, "hello").await;
    assert_eq!(c.next().await["id"], 6);
    assert!(
        c.updates
            .iter()
            .any(|u| u["sessionId"] == b && u["update"]["content"]["text"] == "other session")
    );
    c.send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":a}}))
        .await;
    let mut cancelled = c.next().await;
    if cancelled["method"] == "$/cancel_request" {
        assert_eq!(cancelled["params"]["requestId"], ask["id"]);
        cancelled = c.next().await;
    }
    assert_eq!(cancelled["id"], 4, "{cancelled}");
    assert_eq!(cancelled["result"]["stopReason"], "cancelled");
    c.send(json!({"jsonrpc":"2.0","id":ask["id"],"result":{"outcome":{"outcome":"selected","optionId":"allow"}}})).await;
    c.prompt(7, &a, "continue").await;
    assert_eq!(c.next().await["result"]["stopReason"], "end_turn");
    assert!(!c.home.path().join("blocked.txt").exists());
    c.finish().await;
}

#[tokio::test]
async fn validates_modes_resources_and_lifecycle() {
    let mut c = Client::start(vec![json!({"content":"ok"})], "read-only").await;
    let cwd = c.home.path().to_owned();
    let id = c.open(2).await;
    assert_eq!(
        c.rpc(
            3,
            "session/set_mode",
            json!({"sessionId":id,"modeId":"bypass"})
        )
        .await["error"]["code"],
        -32602
    );
    assert_eq!(
        c.rpc(
            4,
            "session/set_config_option",
            json!({"sessionId":id,"configId":"mode","value":"auto"})
        )
        .await["error"]["code"],
        -32602
    );
    assert_eq!(
        c.rpc(
            5,
            "session/set_title",
            json!({"sessionId":id,"title":"Testing"})
        )
        .await["result"]["title"],
        "Testing"
    );
    assert_eq!(
        c.rpc(6, "session/list", json!({"cwd":cwd})).await["result"]["sessions"][0]["title"],
        "Testing"
    );
    let response = c
        .rpc(
            7,
            "session/prompt",
            json!({"sessionId":id,"prompt":[
                {"type":"text","text":"inspect"},
                {"type":"resource_link","name":"doc","uri":"https://example.org/doc"},
                {"type":"resource","resource":{"uri":"file:///sample","text":"embedded data"}}
            ]}),
        )
        .await;
    assert_eq!(response["result"]["stopReason"], "end_turn", "{response}");
    let requests = c.server.received_requests().await.unwrap();
    let body = String::from_utf8_lossy(&requests[0].body);
    assert!(body.contains("embedded data") && body.contains("https://example.org/doc"));
    c.rpc(8, "session/close", json!({"sessionId":id})).await;
    c.updates.clear();
    assert!(
        c.rpc(9, "session/resume", json!({"sessionId":id,"cwd":cwd}))
            .await
            .get("result")
            .is_some()
    );
    assert!(c.updates.is_empty());
    c.rpc(10, "session/delete", json!({"sessionId":id})).await;
    assert_eq!(
        c.rpc(11, "session/list", json!({})).await["result"]["sessions"],
        json!([])
    );
    c.prompt(12, &id, "gone").await;
    assert_eq!(c.next().await["error"]["code"], -32002);
    assert_eq!(
        c.rpc(13, "x/unknown", json!({})).await["error"]["code"],
        -32601
    );
    c.finish().await;
}
