use plif_protocol::{Event, Message, Part};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

fn sse(chunks: &[&str]) -> String {
    chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .collect()
}

fn stream_response(body: String) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

fn client(server: &MockServer) -> Client {
    Client::new(ProviderConfig {
        base_url: server.uri(),
        api_key: "secret".to_owned(),
        model: "deepseek-flash".to_owned(),
        reasoning_effort: None,
        strongest_effort: None,
        max_output_tokens: None,
    })
    .unwrap()
}

async fn run(
    client: &Client,
    cancel: &CancellationToken,
) -> (Result<Response, ProviderError>, Vec<Event>) {
    let messages = vec![Message::User(vec![Part::text("hi")])];
    let request = Request {
        system: "system",
        messages: &messages,
        tools: &[],
    };
    let (sender, mut receiver) = mpsc::channel(64);
    let result = client.complete(&request, &sender, cancel).await;
    drop(sender);
    let mut events = Vec::new();
    while let Some(event) = receiver.recv().await {
        events.push(event);
    }
    (result, events)
}

const DONE_STREAM: &[&str] = &[
    r#"{"choices":[{"index":0,"delta":{"role":"assistant","reasoning_content":"hmm"}}]}"#,
    r#"{"choices":[{"index":0,"delta":{"content":"Hello"}}]}"#,
    r#"{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":12,"completion_tokens":3,"prompt_cache_hit_tokens":10}}"#,
    "[DONE]",
];

#[tokio::test]
async fn streams_deltas_and_returns_the_final_message() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer secret"))
        .respond_with(stream_response(format!(
            ": keep-alive\n\n{}",
            sse(DONE_STREAM)
        )))
        .mount(&server)
        .await;

    let (result, events) = run(&client(&server), &CancellationToken::new()).await;

    let response = result.unwrap();
    assert_eq!(response.finish, Finish::Stop);
    assert_eq!(response.message.text, "Hello");
    assert_eq!(response.message.reasoning, "hmm");
    assert_eq!(response.usage.cached_input_tokens, 10);
    assert_eq!(events, vec![Event::TextDelta("Hello".to_owned())]);
}

#[tokio::test]
async fn retries_overloaded_responses() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(503)
                .insert_header("retry-after", "0")
                .set_body_string(r#"{"error":{"message":"Server Overloaded"}}"#),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(stream_response(sse(DONE_STREAM)))
        .mount(&server)
        .await;

    let (result, events) = run(&client(&server), &CancellationToken::new()).await;

    assert_eq!(result.unwrap().message.text, "Hello");
    assert!(matches!(
        &events[0],
        Event::Retrying { attempt: 2, reason, .. } if reason.contains("503") && reason.contains("Server Overloaded")
    ));
}

#[tokio::test]
async fn rejected_key_fails_without_retrying() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_string(r#"{"error":{"message":"Authentication Fails"}}"#),
        )
        .expect(1)
        .mount(&server)
        .await;

    let (result, events) = run(&client(&server), &CancellationToken::new()).await;

    assert!(
        matches!(result, Err(ProviderError::Unauthorized(message)) if message == "Authentication Fails")
    );
    assert!(events.is_empty());
}

#[tokio::test]
async fn retries_when_the_stream_carries_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(stream_response(sse(&[
            r#"{"choices":[{"index":0,"delta":{"content":"Hel"}}]}"#,
            r#"{"choices":[],"error":{"message":"generation failed"}}"#,
        ])))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(stream_response(sse(DONE_STREAM)))
        .mount(&server)
        .await;

    let (result, events) = run(&client(&server), &CancellationToken::new()).await;

    assert_eq!(result.unwrap().message.text, "Hello");
    assert!(events.iter().any(|event| matches!(event, Event::Retrying { reason, .. } if reason.contains("generation failed"))));
}

#[tokio::test]
async fn cancelling_returns_the_partial_message() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            stream_response(sse(DONE_STREAM)).set_delay(std::time::Duration::from_secs(30)),
        )
        .mount(&server)
        .await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        trigger.cancel();
    });

    let (result, _) = run(&client(&server), &cancel).await;

    assert!(matches!(result, Err(ProviderError::Cancelled(partial)) if partial.is_empty()));
}

#[tokio::test]
async fn a_zero_retry_after_still_waits_before_the_next_attempt() {
    let server = MockServer::start().await;
    let times = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = times.clone();
    Mock::given(method("POST"))
        .respond_with(move |_: &wiremock::Request| {
            let mut times = seen.lock().unwrap();
            times.push(std::time::Instant::now());
            if times.len() == 1 {
                ResponseTemplate::new(429)
                    .insert_header("retry-after", "0")
                    .set_body_string(r#"{"error":{"message":"Rate limit"}}"#)
            } else {
                stream_response(sse(DONE_STREAM))
            }
        })
        .mount(&server)
        .await;

    let (result, _) = run(&client(&server), &CancellationToken::new()).await;

    assert_eq!(result.unwrap().message.text, "Hello");
    let times = times.lock().unwrap().clone();
    assert_eq!(times.len(), 2);
    assert!(times[1] - times[0] >= Duration::from_millis(700));
}

#[tokio::test]
async fn a_single_attempt_gives_up_on_the_first_rate_limit() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429).set_body_string(r#"{"error":{"message":"Rate limit"}}"#),
        )
        .expect(1)
        .mount(&server)
        .await;
    let messages = vec![Message::User(vec![Part::text("hi")])];
    let request = Request {
        system: "system",
        messages: &messages,
        tools: &[],
    };
    let (sender, _receiver) = mpsc::channel(64);

    let result = client(&server)
        .complete_once(&request, &sender, &CancellationToken::new())
        .await;

    assert!(matches!(
        result,
        Err(ProviderError::RetriesExhausted { attempts: 1, .. })
    ));
}

#[test]
fn retry_delay_is_never_immediate_and_honours_retry_after() {
    assert!(retry_delay(1, Some(Duration::ZERO)) >= Duration::from_millis(700));
    assert_eq!(
        retry_delay(1, Some(Duration::from_secs(5))),
        Duration::from_secs(5)
    );
    assert_eq!(
        retry_delay(1, Some(Duration::from_secs(900))),
        Duration::from_secs(120)
    );
    assert!(retry_delay(3, None) >= Duration::from_secs(3));
    assert!(retry_delay(9, None) <= Duration::from_secs(30));
}

fn plif(server: &MockServer) -> Client {
    let mut client = client(server);
    client.set_effort(Some(crate::PLIF_EFFORT.to_owned()));
    client
}

async fn efforts_sent(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| {
            assert!(!String::from_utf8_lossy(&request.body).contains("plif"));
            let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
            body["reasoning_effort"]
                .as_str()
                .unwrap_or("none")
                .to_owned()
        })
        .collect()
}

#[tokio::test]
async fn effort_plif_asks_for_the_most_and_steps_down_when_it_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(move |request: &wiremock::Request| {
            let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
            if body["reasoning_effort"] == "high" {
                stream_response(sse(DONE_STREAM))
            } else {
                ResponseTemplate::new(400).set_body_string(
                    r#"{"error":{"message":"reasoning_effort: expected one of low, medium, high"}}"#,
                )
            }
        })
        .mount(&server)
        .await;
    let client = plif(&server);
    let agent = client.for_agent();

    for client in [&client, &agent] {
        let (result, events) = run(client, &CancellationToken::new()).await;
        assert_eq!(result.unwrap().message.text, "Hello");
        assert_eq!(events, vec![Event::TextDelta("Hello".to_owned())]);
    }

    assert_eq!(
        efforts_sent(&server).await,
        ["max", "xhigh", "high", "high"]
    );
}

#[tokio::test]
async fn a_rate_limit_costs_no_attempt_at_effort_plif() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_string("slow down"))
        .up_to_n_times(2)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(stream_response(sse(DONE_STREAM)))
        .mount(&server)
        .await;
    let client = plif(&server).for_agent();
    let held = client.held();

    let (result, events) = run(&client, &CancellationToken::new()).await;

    assert_eq!(result.unwrap().message.text, "Hello");
    let attempts: Vec<u32> = events
        .iter()
        .filter_map(|event| match event {
            Event::Retrying { attempt, .. } => Some(*attempt),
            _ => None,
        })
        .collect();
    assert_eq!(attempts, [1, 1]);
    assert!(!held.by_the_limit());
}

#[tokio::test]
async fn a_limit_that_opens_hours_from_now_is_reported_at_once() {
    let server = MockServer::start().await;
    let tomorrow = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        + 7 * 60 * 60 * 1_000;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("X-RateLimit-Reset", tomorrow.to_string())
                .set_body_string(r#"{"error":{"message":"free-models-per-day"}}"#),
        )
        .expect(1)
        .mount(&server)
        .await;

    let (result, events) = run(&plif(&server), &CancellationToken::new()).await;

    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("free-models-per-day") && error.contains("opens again in about 7 hours"),
        "{error}"
    );
    assert!(events.is_empty());
}

#[tokio::test]
async fn a_rate_limit_inside_the_stream_slows_every_request_down() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(stream_response(sse(&[
            r#"{"choices":[],"error":{"code":429,"message":"upstream is busy"}}"#,
        ])))
        .mount(&server)
        .await;
    let client = plif(&server);
    let messages = vec![Message::User(vec![Part::text("hi")])];
    let request = Request {
        system: "system",
        messages: &messages,
        tools: &[],
    };
    let (sender, _receiver) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let refused = client.complete_once(&request, &sender, &cancel).await;
    assert!(matches!(
        refused,
        Err(ProviderError::RetriesExhausted { attempts: 1, .. })
    ));

    let other = CancellationToken::new();
    let agent = client.for_agent();
    let held = agent.held();
    let waiting = tokio::spawn({
        let other = other.clone();
        async move { run(&agent, &other).await.0 }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(held.by_the_limit());
    other.cancel();
    assert!(matches!(
        waiting.await.unwrap(),
        Err(ProviderError::Cancelled(_))
    ));
    assert_eq!(efforts_sent(&server).await, ["max"]);
}

#[test]
fn the_reset_time_is_read_in_each_way_providers_write_it() {
    let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let read = |status: StatusCode, headers: &[(&'static str, &str)]| {
        let headers: HeaderMap = headers
            .iter()
            .map(|(name, value)| {
                (
                    reqwest::header::HeaderName::from_static(name),
                    value.parse().unwrap(),
                )
            })
            .collect();
        retry_after(status, &headers, now).map(|wait| wait.as_secs())
    };
    let limited = StatusCode::TOO_MANY_REQUESTS;
    for (reset, expected) in [
        ("20", 20),
        ("1800000020", 20),
        ("1800000020000", 20),
        ("1700000000000", 0),
    ] {
        assert_eq!(read(limited, &[(RATE_LIMIT_RESET, reset)]), Some(expected));
    }
    let both = [("retry-after", "5"), (RATE_LIMIT_RESET, "20")];
    assert_eq!(read(limited, &both), Some(5));
    assert_eq!(read(limited, &[(RATE_LIMIT_RESET, "soon")]), None);
    assert_eq!(
        read(StatusCode::BAD_GATEWAY, &[(RATE_LIMIT_RESET, "20")]),
        None
    );
}
