use std::collections::HashMap;
use std::num::NonZeroU16;
use std::sync::Mutex;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use plif_config::{KeySource, ProviderKind};
use tokio::task::JoinHandle;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::view::elapsed_label;
use super::*;

#[path = "app_tests/agents.rs"]
mod agents;

const COLUMNS: u16 = 80;
const ROWS: u16 = 30;
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn location(&self) -> &'static str {
        "the test store"
    }
}

#[derive(Default)]
struct FakeClipboard {
    content: Mutex<String>,
    refuses: bool,
}

impl Clipboard for FakeClipboard {
    fn read(&self, _images_only: bool) -> Result<Clip> {
        Ok(Clip::Text(self.content.lock().unwrap().clone()))
    }

    fn write(&self, text: &str) -> Result<()> {
        if self.refuses {
            anyhow::bail!("no display");
        }
        *self.content.lock().unwrap() = text.to_owned();
        Ok(())
    }
}

struct Rig {
    screen: vt100::Parser,
    output: Shared,
    inputs: UnboundedSender<Vec<Input>>,
    task: JoinHandle<Result<Option<String>>>,
    store: Arc<MemoryStore>,
    clipboard: Arc<FakeClipboard>,
    folder: tempfile::TempDir,
}

impl Rig {
    fn start(startup: Startup) -> Self {
        Self::with_clipboard(startup, FakeClipboard::default())
    }

    fn with_clipboard(startup: Startup, clipboard: FakeClipboard) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let output = Shared::default();
        let store = Arc::new(MemoryStore::default());
        let clipboard = Arc::new(clipboard);
        let (inputs, receiver) = unbounded_channel();
        let parts = Parts {
            renderer: Renderer::new(output.clone(), COLUMNS, ROWS),
            inputs: receiver,
            home: PlifHome::at(folder.path().join("home")),
            store: store.clone(),
            clipboard: clipboard.clone(),
            pastes: Pastes::open(folder.path().join("pastes")),
            cwd: folder.path().to_owned(),
            model: None,
            startup,
        };
        let task = tokio::spawn(async move {
            let mut app = App::new(parts)?;
            app.run().await?;
            app.shutdown().await;
            Ok(app.farewell())
        });
        Self {
            screen: vt100::Parser::new(
                NonZeroU16::new(ROWS).unwrap(),
                NonZeroU16::new(COLUMNS).unwrap(),
                1_000,
            ),
            output,
            inputs,
            task,
            store,
            clipboard,
            folder,
        }
    }

    fn ready(server: &MockServer) -> Self {
        Self::start(configured(server))
    }

    fn rows(&mut self) -> Vec<String> {
        let bytes = std::mem::take(&mut *self.output.0.lock().unwrap());
        self.screen.process(&bytes);
        let (_, columns) = self.screen.screen().size();
        self.screen
            .screen()
            .rows(0, columns.get())
            .map(|row| row.trim_end().to_owned())
            .collect()
    }

    fn view(&mut self) -> String {
        self.rows().join("\n")
    }

    fn resize(&mut self, columns: u16, rows: u16) {
        self.view();
        self.screen.screen_mut().set_size(
            NonZeroU16::new(rows).unwrap(),
            NonZeroU16::new(columns).unwrap(),
        );
        self.send(Input::Resize(columns, rows));
    }

    fn row_of(&mut self, text: &str) -> u16 {
        let rows = self.rows();
        let row = rows.iter().position(|row| row.contains(text));
        u16::try_from(row.unwrap_or_else(|| panic!("{text:?} is not in {rows:#?}"))).unwrap()
    }

    fn mouse(&self, kind: MouseEventKind, row: u16, column: u16) {
        self.send(Input::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }));
    }

    async fn wait_for(&mut self, text: &str) -> String {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let view = self.view();
            if view.contains(text) {
                return view;
            }
            assert!(Instant::now() < deadline, "never saw {text:?} in:\n{view}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    fn send(&self, input: Input) {
        self.inputs.send(vec![input]).unwrap();
    }

    fn press(&self, code: KeyCode, modifiers: KeyModifiers) {
        self.send(Input::Key(KeyEvent::new(code, modifiers)));
    }

    fn type_line(&self, text: &str) {
        for character in text.chars() {
            self.press(KeyCode::Char(character), KeyModifiers::NONE);
        }
        self.press(KeyCode::Enter, KeyModifiers::NONE);
    }

    async fn finish(self) -> Option<String> {
        tokio::time::timeout(PATIENCE, self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
    }

    async fn quit(self) -> Option<String> {
        self.press(KeyCode::Char('d'), KeyModifiers::CONTROL);
        self.finish().await
    }
}

fn configured(server: &MockServer) -> Startup {
    Startup::Ready {
        config: Config {
            provider: ProviderKind::OpenaiCompatible,
            model: "test-model".to_owned(),
            base_url: Some(server.uri()),
            ..Config::default()
        },
        key: ApiKey {
            value: "secret".to_owned(),
            source: KeySource::Keychain,
        },
    }
}

fn answer(text: &str) -> ResponseTemplate {
    let words: String = text
        .split_inclusive(' ')
        .map(|word| {
            let delta = serde_json::json!({"choices": [{"index": 0, "delta": {"content": word}}]});
            format!("data: {delta}\n\n")
        })
        .collect();
    let done = r#"data: {"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":1200,"completion_tokens":34}}"#;
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("{words}{done}\n\ndata: [DONE]\n\n"))
}

async fn answering(server: &MockServer, prompt: &str, reply: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(body_string_contains(prompt))
        .respond_with(reply)
        .up_to_n_times(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_message_streams_its_answer_above_the_fixed_prompt() {
    let server = MockServer::start().await;
    answering(
        &server,
        "hello there",
        answer("Hi from the **model**, nice to see you."),
    )
    .await;
    let mut rig = Rig::ready(&server);

    let home = rig.wait_for("Ask Plif").await;
    assert!(home.contains("test-model"), "{home}");
    rig.type_line("hello there");
    let view = rig.wait_for("nice to see you.").await;
    assert!(view.contains("› hello there"), "{view}");
    assert!(view.contains("Hi from the model,"), "{view}");
    assert!(!view.contains("**"), "{view}");
    rig.wait_for("1.2k tokens").await;
    assert_eq!(rig.row_of("› hello there"), 1);
    assert_eq!(rig.row_of("Ask Plif"), ROWS - 3);
    assert_eq!(rig.row_of("1.2k tokens"), ROWS - 1);

    let farewell = rig.quit().await.unwrap();
    assert!(farewell.starts_with("tokens: 1.2k in"), "{farewell}");
}

#[tokio::test]
async fn escape_interrupts_and_returns_the_queued_message() {
    let server = MockServer::start().await;
    answering(
        &server,
        "slow question",
        answer("late").set_delay(Duration::from_secs(60)),
    )
    .await;
    let mut rig = Rig::ready(&server);
    rig.type_line("slow question");
    rig.wait_for("Working").await;
    rig.type_line("next one");
    rig.wait_for("→ next one").await;

    rig.press(KeyCode::Esc, KeyModifiers::NONE);
    let view = rig.wait_for("Interrupted.").await;
    assert!(!view.contains("Working"), "{view}");
    assert!(view.contains("› next one"), "{view}");
    rig.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    rig.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    rig.wait_for("Press Ctrl+C again to quit.").await;
    rig.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    rig.finish().await;
}

#[tokio::test]
async fn queued_messages_are_sent_one_by_one_after_each_turn() {
    let server = MockServer::start().await;
    answering(
        &server,
        "first question",
        answer("answer one").set_delay(Duration::from_millis(300)),
    )
    .await;
    answering(&server, "second question", answer("answer two")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("first question");
    rig.wait_for("Working").await;
    rig.type_line("second question");
    rig.wait_for("→ second question").await;
    let view = rig.wait_for("answer two").await;
    let first = view.find("answer one").unwrap();
    let second = view.find("› second question").unwrap();
    assert!(first < second, "{view}");
    rig.quit().await;
}

#[tokio::test]
async fn the_setup_asks_for_provider_key_and_model_and_saves_them() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer sk-secret-key-1234"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(r#"{"data":[{"id":"beta"},{"id":"alpha"}]}"#),
        )
        .mount(&server)
        .await;
    let mut rig = Rig::start(Startup::Setup {
        existing: None,
        note: None,
    });
    rig.wait_for("Which provider").await;
    rig.press(KeyCode::Down, KeyModifiers::NONE);
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("Which base URL").await;
    rig.type_line(&format!("{}/v1/", server.uri()));
    rig.wait_for("Paste your OpenAI-compatible API key").await;
    rig.send(Input::Paste("sk-secret-key-1234".to_owned()));
    let masked = rig.wait_for("•1234").await;
    assert!(!masked.contains("sk-secret"), "{masked}");
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("Which model").await;
    rig.press(KeyCode::Down, KeyModifiers::NONE);
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    let home = rig.wait_for("Ask Plif").await;
    assert!(home.contains("beta"), "{home}");

    let account = format!("openai-compatible@{}", server.address());
    assert_eq!(
        rig.store.get(&account).unwrap().as_deref(),
        Some("sk-secret-key-1234")
    );
    let saved =
        std::fs::read_to_string(rig.folder.path().join("home").join("config.toml")).unwrap();
    assert!(saved.contains("model = \"beta\""), "{saved}");
    assert!(!saved.contains("sk-secret"), "{saved}");
    rig.quit().await;
}

#[tokio::test]
async fn tab_attaches_a_project_file_and_sends_its_preview() {
    let server = MockServer::start().await;
    answering(&server, "preview from file", answer("received")).await;
    let mut rig = Rig::ready(&server);
    std::fs::write(rig.folder.path().join("read me.txt"), "preview from file").unwrap();
    rig.send(Input::Paste("inspect @rea".to_owned()));
    rig.wait_for("› @read me.txt").await;
    rig.press(KeyCode::Tab, KeyModifiers::NONE);
    rig.wait_for("inspect @read me.txt").await;
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("received").await;
    rig.quit().await;
}

#[tokio::test]
async fn menu_choices_reach_the_next_request_without_resetting_chat() {
    let server = MockServer::start().await;
    answering(&server, "first turn", answer("hello")).await;
    answering(&server, "second turn", answer("configured")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("first turn");
    rig.wait_for("1.2k tokens").await;
    rig.type_line("/permissions");
    rig.wait_for("› Auto Mode").await;
    rig.press(KeyCode::Up, KeyModifiers::NONE);
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("Selected Plan Mode").await;
    rig.type_line("/effort");
    rig.wait_for("› default").await;
    rig.press(KeyCode::Up, KeyModifiers::NONE);
    rig.press(KeyCode::Up, KeyModifiers::NONE);
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("Selected max").await;
    rig.type_line("second turn");
    rig.wait_for("Review plan").await;
    rig.press(KeyCode::Esc, KeyModifiers::NONE);
    rig.wait_for("configured").await;
    let requests = server.received_requests().await.unwrap();
    let last: serde_json::Value = requests.last().unwrap().body_json().unwrap();
    assert_eq!(last["reasoning_effort"], "max");
    let first = last["messages"][1]["content"].as_str().unwrap();
    assert!(first.ends_with("</session_state>\n\nfirst turn"), "{first}");
    let tools: Vec<_> = last["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        tools,
        ["read", "find", "grep", "ls", "plif_help", "AskUserQuestion"]
    );
    rig.quit().await;
}

#[tokio::test]
async fn plan_with_a_request_changes_the_mode_before_it_is_sent() {
    let server = MockServer::start().await;
    answering(&server, "add a login page", answer("Step one.")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("/plan add a login page");
    rig.wait_for("Review plan").await;
    rig.press(KeyCode::Esc, KeyModifiers::NONE);
    rig.wait_for("Plan Mode").await;
    let requests = server.received_requests().await.unwrap();
    let sent: serde_json::Value = requests[0].body_json().unwrap();
    let asked = sent["messages"][1]["content"].as_str().unwrap();
    assert!(asked.contains("# Mode: Plan\n"), "{asked}");
    assert!(asked.ends_with("/plan add a login page"), "{asked}");
    rig.quit().await;
}

#[tokio::test]
async fn slash_commands_open_from_the_popup() {
    let server = MockServer::start().await;
    let mut rig = Rig::ready(&server);
    rig.wait_for("Ask Plif").await;
    rig.press(KeyCode::Char('/'), KeyModifiers::NONE);
    rig.wait_for("change provider or API key").await;
    rig.press(KeyCode::Char('h'), KeyModifiers::NONE);
    rig.press(KeyCode::Enter, KeyModifiers::NONE);
    rig.wait_for("interrupt the model").await;
    rig.press(KeyCode::Home, KeyModifiers::CONTROL);
    rig.wait_for("Commands").await;
    rig.press(KeyCode::End, KeyModifiers::CONTROL);
    rig.type_line("/nope");
    rig.wait_for("Unknown command /nope").await;
    rig.type_line("/model");
    rig.wait_for("Which model").await;
    rig.press(KeyCode::Esc, KeyModifiers::NONE);
    rig.wait_for("Ask Plif").await;
    rig.type_line("/provider");
    let setup = rig.wait_for("Set up Plif").await;
    assert!(setup.contains("› OpenAI-compatible"), "{setup}");
    rig.press(KeyCode::Esc, KeyModifiers::NONE);
    rig.wait_for("Ask Plif").await;
    rig.type_line("/exit");
    rig.finish().await;
}

#[tokio::test]
async fn the_popup_covers_the_conversation_without_moving_the_prompt() {
    let server = MockServer::start().await;
    let mut rig = Rig::ready(&server);
    rig.wait_for("Ask Plif").await;
    rig.resize(80, 24);
    let deadline = Instant::now() + PATIENCE;
    let home = loop {
        let rows = rig.rows();
        if rows[21].starts_with("│ › Ask Plif") && rows[23].contains("test-model") {
            break rows;
        }
        assert!(Instant::now() < deadline, "resize did not finish: {rows:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(home.iter().filter(|l| l.contains('█')).count(), 5);
    let prompt = rig.row_of("Ask Plif");
    rig.press(KeyCode::Char('/'), KeyModifiers::NONE);
    let menu = rig.wait_for("quit Plif").await;
    assert!(!menu.contains('█'), "{menu}");
    assert!(rig.rows()[usize::from(prompt)].starts_with("│ › /"));
    assert_eq!(rig.row_of("quit Plif"), prompt - 2);
    rig.press(KeyCode::Esc, KeyModifiers::NONE);
    rig.press(KeyCode::Backspace, KeyModifiers::NONE);
    rig.wait_for("Ask Plif").await;
    assert!(!rig.view().contains("quit Plif"));
    rig.quit().await;
}

#[tokio::test]
async fn help_topics_are_local_and_never_sent_to_the_model() {
    let server = MockServer::start().await;
    let mut rig = Rig::ready(&server);
    rig.type_line("/help memory");
    let page = rig.wait_for("What Plif remembers").await;
    assert!(page.contains("Plif keeps no memory of its own"), "{page}");
    rig.press(KeyCode::End, KeyModifiers::CONTROL);
    rig.wait_for("long-term fact database").await;
    rig.type_line("/help config");
    rig.wait_for("Plif settings").await;
    rig.wait_for("Which way to change what").await;
    rig.type_line("/help missing");
    rig.wait_for("There is no guide or error code called missing")
        .await;
    rig.type_line("/help text_not_found");
    rig.wait_for("old_string is not in the file").await;
    assert!(server.received_requests().await.unwrap().is_empty());
    rig.quit().await;
}

#[tokio::test]
async fn every_size_keeps_the_prompt_on_the_last_rows() {
    let server = MockServer::start().await;
    let long = "A sentence with enough words to wrap on a narrow terminal. ".repeat(6);
    answering(&server, "tell me", answer(long.trim())).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("tell me");
    rig.wait_for("1.2k tokens").await;
    for (columns, rows) in [(200, 60), (40, 16), (24, 10), (120, 40)] {
        rig.resize(columns, rows);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let visible = rig.rows();
            if visible[usize::from(rows - 3)].starts_with("│ › Ask Plif")
                && visible[usize::from(rows - 1)].contains("test-model")
                && rig.screen.screen().cursor_position() == (rows - 3, 4)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "missing composer after resize to {columns}x{rows}: {visible:?}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(rig.row_of("test-model"), rows - 1, "{columns}x{rows}");
        let (cursor, _) = rig.screen.screen().cursor_position();
        assert_eq!(cursor, rows - 3, "{columns}x{rows}");
    }
    for (columns, rows) in [(12, 5), (5, 3), (2, 2), (1, 1), (80, 30)] {
        rig.resize(columns, rows);
        tokio::time::sleep(Duration::from_millis(60)).await;
        let (cursor, _) = rig.screen.screen().cursor_position();
        assert!(cursor < rows);
    }
    rig.wait_for("› tell me").await;
    rig.quit().await;
}

#[tokio::test]
async fn a_narrow_footer_prioritizes_the_mode_and_wraps_the_alerts() {
    let server = MockServer::start().await;
    answering(&server, "hi", answer("hello")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("hi");
    rig.wait_for("1.2k tokens").await;
    rig.resize(40, 20);
    let view = rig.wait_for("  test-model · Auto Mode").await;
    assert!(view.contains("1.2k tokens"), "{view}");
    rig.resize(27, 20);
    let view = rig.wait_for("  test-model  1.2k tokens").await;
    assert!(!view.contains("·"), "{view}");
    rig.type_line("/nope");
    let view = rig.wait_for("list.").await;
    assert!(view.contains("  Unknown command /nope.\n"), "{view}");
    rig.quit().await;
}

#[tokio::test]
async fn the_wheel_scrolls_and_a_new_message_returns_to_the_end() {
    let server = MockServer::start().await;
    let long: String = (0..60).map(|index| format!("- item {index}\n")).collect();
    answering(&server, "list", answer(&long)).await;
    answering(&server, "again", answer("done now")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("list");
    rig.wait_for("item 59").await;
    rig.send(Input::Scroll(-6));
    let scrolled = rig.wait_for("more below").await;
    assert!(!scrolled.contains("item 59"), "{scrolled}");
    rig.press(KeyCode::Home, KeyModifiers::CONTROL);
    let top = rig.wait_for("› list").await;
    assert!(top.contains("item 0"), "{top}");
    assert!(top.contains("Ask Plif"), "{top}");
    rig.press(KeyCode::PageDown, KeyModifiers::NONE);
    rig.wait_for("item 30").await;
    rig.type_line("again");
    let end = rig.wait_for("done now").await;
    assert!(!end.contains("more below"), "{end}");
    rig.quit().await;
}

#[tokio::test]
async fn dragging_copies_and_a_right_click_pastes() {
    let server = MockServer::start().await;
    answering(&server, "hi", answer("Copy these words please.")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("hi");
    rig.wait_for("words please.").await;
    let row = rig.row_of("Copy these words");
    rig.mouse(MouseEventKind::Down(MouseButton::Left), row, 7);
    rig.mouse(MouseEventKind::Drag(MouseButton::Left), row, 17);
    rig.mouse(MouseEventKind::Up(MouseButton::Left), row, 17);
    rig.wait_for("Copied.").await;
    assert_eq!(*rig.clipboard.content.lock().unwrap(), "these words");

    rig.mouse(MouseEventKind::Down(MouseButton::Right), row, 0);
    assert!(!rig.wait_for("Copied.").await.contains("› these words"));
    rig.mouse(MouseEventKind::Down(MouseButton::Right), row, 0);
    rig.wait_for("› these words").await;
    rig.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    rig.wait_for("Ask Plif").await;
    rig.quit().await;
}

#[tokio::test]
async fn without_a_clipboard_the_terminal_is_asked_to_copy() {
    let server = MockServer::start().await;
    answering(&server, "hi", answer("word")).await;
    let refusing = FakeClipboard {
        refuses: true,
        ..FakeClipboard::default()
    };
    let mut rig = Rig::with_clipboard(configured(&server), refusing);
    rig.type_line("hi");
    rig.wait_for("• word").await;
    let row = rig.row_of("• word");
    rig.output.0.lock().unwrap().clear();
    for _ in 0..2 {
        rig.mouse(MouseEventKind::Down(MouseButton::Left), row, 3);
        rig.mouse(MouseEventKind::Up(MouseButton::Left), row, 3);
    }
    let deadline = Instant::now() + PATIENCE;
    let request = b"\x1b]52;c;d29yZA==\x07";
    while !rig
        .output
        .0
        .lock()
        .unwrap()
        .windows(request.len())
        .any(|bytes| bytes == request)
    {
        assert!(Instant::now() < deadline, "the terminal was never asked");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    rig.quit().await;
}

#[test]
fn labels_are_compact() {
    assert_eq!(compact_count(999), "999");
    assert_eq!(compact_count(12_345), "12.3k");
    assert_eq!(compact_count(1_234_567), "1.2M");
    assert_eq!(elapsed_label(Duration::from_secs(59)), "59s");
    assert_eq!(elapsed_label(Duration::from_secs(125)), "2m 05s");
    let home = Path::new("/home/ana");
    assert_eq!(
        short_path(&home.join("project"), Some(home)),
        format!("~{}project", std::path::MAIN_SEPARATOR)
    );
    assert_eq!(short_path(home, Some(home)), "~");
}

#[derive(Clone, Default)]
struct Stopwatch(Arc<Mutex<Vec<Instant>>>);

impl Write for Stopwatch {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().unwrap().push(Instant::now());
        Ok(())
    }
}

#[tokio::test]
async fn streaming_frames_keep_the_monitor_cadence() {
    let server = MockServer::start().await;
    let long: String = (0..60)
        .map(|index| format!("Paragraph {index} has **bold**, `code` and enough words to wrap around the line.\n\n"))
        .collect();
    answering(&server, "tell me everything", answer(&long)).await;
    let frames = Stopwatch::default();
    let (inputs, receiver) = unbounded_channel();
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::new(Parts {
        renderer: Renderer::new(frames.clone(), 120, 40),
        inputs: receiver,
        home: PlifHome::at(folder.path().join("home")),
        store: Arc::new(MemoryStore::default()),
        clipboard: Arc::new(FakeClipboard::default()),
        pastes: Pastes::open(folder.path().join("pastes")),
        cwd: folder.path().to_owned(),
        model: None,
        startup: configured(&server),
    })
    .unwrap();
    for character in "tell me everything".chars() {
        inputs
            .send(vec![Input::Key(KeyEvent::new(
                KeyCode::Char(character),
                KeyModifiers::NONE,
            ))])
            .unwrap();
    }
    inputs
        .send(vec![Input::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        ))])
        .unwrap();
    let display = app.display.clone();
    let _ = tokio::time::timeout(Duration::from_secs(3), app.run()).await;
    app.shutdown().await;

    let period = display.period();
    let stamps = frames.0.lock().unwrap().clone();
    let mut intervals: Vec<Duration> = stamps.windows(2).map(|pair| pair[1] - pair[0]).collect();
    intervals.sort();
    let median = intervals[intervals.len() / 2];
    let steady = intervals
        .iter()
        .filter(|interval| **interval < period * 3 / 2)
        .count();
    println!(
        "monitor {:.2} Hz, {} frames, median {:.2} ms, {}% within 1.5 periods",
        1.0 / period.as_secs_f64(),
        stamps.len(),
        median.as_secs_f64() * 1_000.0,
        steady * 100 / intervals.len()
    );
    assert!(
        median >= period.mul_f64(0.9) && median <= period.mul_f64(2.2),
        "{median:?} vs {period:?}"
    );
}

fn tool_call(name: &str, arguments: &serde_json::Value) -> ResponseTemplate {
    let call = serde_json::json!({"choices":[{"index":0,"delta":{"tool_calls":[{
        "index":0,"id":"call","type":"function",
        "function":{"name":name,"arguments":arguments.to_string()}}]}}]});
    let done = serde_json::json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("data: {call}\n\ndata: {done}\n\ndata: [DONE]\n\n"))
}

fn command_call(command: &str) -> ResponseTemplate {
    tool_call(
        "bash",
        &serde_json::json!({"command":command,"timeout_ms":5_000}),
    )
}

#[tokio::test]
async fn keys_typed_while_an_approval_opens_do_not_answer_it() {
    let server = MockServer::start().await;
    answering(
        &server,
        "run it",
        command_call("rm -f old.txt; echo approved > marker.txt"),
    )
    .await;
    answering(&server, "run it", answer("finished")).await;
    let mut rig = Rig::ready(&server);
    rig.type_line("run it");
    rig.wait_for("Allow once?").await;
    rig.press(KeyCode::Char('y'), KeyModifiers::NONE);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.view().contains("Allow once?"));
    assert!(!rig.folder.path().join("marker.txt").exists());

    tokio::time::sleep(Duration::from_millis(700)).await;
    rig.press(KeyCode::Char('y'), KeyModifiers::NONE);
    rig.wait_for("finished").await;
    assert!(rig.folder.path().join("marker.txt").exists());
    rig.quit().await;
}
