use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use plif_protocol::{AssistantMessage, Event, Message, ToolSpec, Usage};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_TYPE, HeaderMap, RETRY_AFTER};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::effort::{Strongest, is_plif_effort};
use crate::error::ProviderError;
use crate::limiter::Limiter;
use crate::wire::{self, Accumulator, Chunk};

const MAX_ATTEMPTS: u32 = 6;
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const MAX_RETRY_AFTER: Duration = Duration::from_secs(120);
const RATE_LIMIT_PATIENCE: Duration = Duration::from_secs(15 * 60);
const RATE_LIMIT_RESET: &str = "x-ratelimit-reset";

#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub reasoning_effort: Option<String>,
    pub strongest_effort: Option<String>,
    pub max_output_tokens: Option<u32>,
}

pub struct Request<'a> {
    pub system: &'a str,
    pub messages: &'a [Message],
    pub tools: &'a [ToolSpec],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Stop,
    ToolCalls,
    Length,
    ContentFilter,
}

#[derive(Debug)]
pub struct Response {
    pub message: AssistantMessage,
    pub usage: Usage,
    pub finish: Finish,
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    config: ProviderConfig,
    url: String,
    limiter: Arc<Limiter>,
    strongest: Arc<Strongest>,
    background: bool,
    held: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
pub struct Held(Arc<AtomicBool>);

impl Held {
    pub fn by_the_limit(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

enum AttemptError {
    Retry {
        reason: String,
        after: Option<Duration>,
        limited: bool,
    },
    Fatal(ProviderError),
    Cancelled(AssistantMessage),
}

impl Client {
    pub fn new(config: ProviderConfig) -> Result<Self, ProviderError> {
        let http = http_client(Duration::from_secs(300))?;
        let url = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
        Ok(Self {
            http,
            url,
            limiter: Limiter::shared(&config.base_url, &config.api_key),
            strongest: Arc::default(),
            background: false,
            held: Arc::default(),
            config,
        })
    }

    pub fn for_agent(&self) -> Self {
        Self {
            background: true,
            held: Arc::default(),
            ..self.clone()
        }
    }

    pub fn held(&self) -> Held {
        Held(Arc::clone(&self.held))
    }

    pub fn model(&self) -> &str {
        &self.config.model
    }

    pub fn effort(&self) -> Option<&str> {
        self.config.reasoning_effort.as_deref()
    }

    pub fn wants_workflows(&self) -> bool {
        self.effort().is_some_and(is_plif_effort)
    }

    pub fn set_effort(&mut self, effort: Option<String>) {
        self.config.reasoning_effort = effort;
    }

    pub async fn complete(
        &self,
        request: &Request<'_>,
        events: &mpsc::Sender<Event>,
        cancel: &CancellationToken,
    ) -> Result<Response, ProviderError> {
        self.complete_with(MAX_ATTEMPTS, request, events, cancel)
            .await
    }

    pub async fn complete_once(
        &self,
        request: &Request<'_>,
        events: &mpsc::Sender<Event>,
        cancel: &CancellationToken,
    ) -> Result<Response, ProviderError> {
        self.complete_with(1, request, events, cancel).await
    }

    async fn complete_with(
        &self,
        max_attempts: u32,
        request: &Request<'_>,
        events: &mpsc::Sender<Event>,
        cancel: &CancellationToken,
    ) -> Result<Response, ProviderError> {
        let patient = max_attempts > 1 && self.wants_workflows();
        let cancelled = || ProviderError::Cancelled(AssistantMessage::default());
        let mut effort = self.strongest.effort(&self.config);
        let mut body = self.body(effort, request)?;
        let mut attempt = 1;
        let mut spared = 0;
        let mut waited = Duration::ZERO;
        loop {
            let mut accumulator = Accumulator::default();
            let pass = self
                .limiter
                .enter(self.background, &self.held, cancel)
                .await
                .ok_or_else(cancelled)?;
            let failure = match self.attempt(&body, &mut accumulator, events, cancel).await {
                Ok(finish) => {
                    pass.accepted();
                    let (message, usage) = accumulator.into_parts();
                    return Ok(Response {
                        message,
                        usage,
                        finish,
                    });
                }
                Err(failure) => failure,
            };
            let (reason, after, limited) = match failure {
                AttemptError::Retry {
                    reason,
                    after,
                    limited,
                } => (reason, after, limited),
                AttemptError::Fatal(error) => {
                    if !self.strongest.steps_down(&self.config, effort, &error) {
                        return Err(error);
                    }
                    effort = self.strongest.effort(&self.config);
                    body = self.body(effort, request)?;
                    continue;
                }
                AttemptError::Cancelled(partial) => return Err(ProviderError::Cancelled(partial)),
            };
            if limited && let Some(opens) = after.filter(|after| *after > RATE_LIMIT_PATIENCE) {
                return Err(ProviderError::RetriesExhausted {
                    attempts: attempt,
                    last: format!("{reason}. The limit opens again in {}", about(opens)),
                });
            }
            let delay = retry_delay(attempt + spared, after);
            if limited {
                pass.refused(delay);
            }
            drop(pass);
            if limited && patient && waited + delay <= RATE_LIMIT_PATIENCE {
                spared += 1;
                waited += delay;
            } else if attempt >= max_attempts {
                return Err(ProviderError::RetriesExhausted {
                    attempts: attempt,
                    last: reason,
                });
            } else {
                attempt += 1;
            }
            let _ = events
                .send(Event::Retrying {
                    attempt,
                    max_attempts,
                    delay,
                    reason,
                })
                .await;
            self.held.store(limited, Ordering::Relaxed);
            tokio::select! {
                () = tokio::time::sleep(delay) => {}
                () = cancel.cancelled() => {
                    self.held.store(false, Ordering::Relaxed);
                    return Err(cancelled());
                }
            }
        }
    }

    fn body(&self, effort: Option<&str>, request: &Request<'_>) -> Result<Vec<u8>, ProviderError> {
        let body = wire::request_body(
            &self.config,
            effort,
            request.system,
            request.messages,
            request.tools,
        );
        serde_json::to_vec(&body).map_err(|error| ProviderError::Protocol(error.to_string()))
    }

    async fn attempt(
        &self,
        body: &[u8],
        accumulator: &mut Accumulator,
        events: &mpsc::Sender<Event>,
        cancel: &CancellationToken,
    ) -> Result<Finish, AttemptError> {
        let send = self
            .http
            .post(&self.url)
            .bearer_auth(&self.config.api_key)
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_vec())
            .send();
        let response = tokio::select! {
            response = send => response.map_err(|error| broken(format!("network error: {error}")))?,
            () = cancel.cancelled() => return Err(AttemptError::Cancelled(AssistantMessage::default())),
        };
        let status = response.status();
        if !status.is_success() {
            let after = retry_after(status, response.headers(), SystemTime::now());
            let body = response.text().await.unwrap_or_default();
            return Err(classify_status(status, &wire::error_message(&body), after));
        }
        let mut stream = response.bytes_stream().eventsource();
        loop {
            let next = tokio::select! {
                next = stream.next() => next,
                () = cancel.cancelled() => return Err(AttemptError::Cancelled(accumulator.partial())),
            };
            let event = match next {
                Some(Ok(event)) => event,
                Some(Err(error)) => return Err(broken(format!("stream interrupted: {error}"))),
                None => return finish_of(accumulator),
            };
            if event.data.trim() == "[DONE]" {
                return finish_of(accumulator);
            }
            let chunk: Chunk = serde_json::from_str(&event.data).map_err(|error| {
                AttemptError::Fatal(ProviderError::Protocol(format!("{error}: {}", event.data)))
            })?;
            if let Some(error) = chunk.error() {
                return Err(AttemptError::Retry {
                    reason: format!("provider error mid-stream: {}", error.message),
                    after: None,
                    limited: error.is_a_rate_limit(),
                });
            }
            for text in accumulator.apply(chunk) {
                let _ = events.send(Event::TextDelta(text)).await;
            }
        }
    }
}

pub(crate) fn http_client(read_timeout: Duration) -> Result<reqwest::Client, ProviderError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(read_timeout)
        .user_agent(concat!("plif/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| ProviderError::Setup(error.to_string()))
}

pub(crate) fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

fn finish_of(accumulator: &Accumulator) -> Result<Finish, AttemptError> {
    match accumulator.finish_reason() {
        Some("stop") => Ok(Finish::Stop),
        Some("tool_calls") => Ok(Finish::ToolCalls),
        Some("length") => Ok(Finish::Length),
        Some("content_filter") => Ok(Finish::ContentFilter),
        Some(reason @ ("insufficient_system_resource" | "aborted")) => Err(broken(format!(
            "the provider ended the response early ({reason})"
        ))),
        Some(_) => Ok(Finish::Stop),
        None => Err(broken(
            "the stream ended before the response finished".to_owned(),
        )),
    }
}

fn broken(reason: String) -> AttemptError {
    AttemptError::Retry {
        reason,
        after: None,
        limited: false,
    }
}

fn classify_status(status: StatusCode, message: &str, after: Option<Duration>) -> AttemptError {
    let message = message.to_owned();
    match status.as_u16() {
        401 => AttemptError::Fatal(ProviderError::Unauthorized(message)),
        402 => AttemptError::Fatal(ProviderError::InsufficientBalance(message)),
        408 | 409 | 425 | 429 | 500..=599 => AttemptError::Retry {
            reason: format!("HTTP {}: {message}", status.as_u16()),
            after,
            limited: status == StatusCode::TOO_MANY_REQUESTS,
        },
        code => AttemptError::Fatal(ProviderError::Rejected {
            status: code,
            message,
        }),
    }
}

fn retry_after(status: StatusCode, headers: &HeaderMap, now: SystemTime) -> Option<Duration> {
    let number = |name: &str| {
        let value = headers.get(name)?.to_str().ok()?.trim();
        value.parse::<f64>().ok().filter(|number| *number >= 0.0)
    };
    if let Some(seconds) = number(RETRY_AFTER.as_str()) {
        return Duration::try_from_secs_f64(seconds).ok();
    }
    if status != StatusCode::TOO_MANY_REQUESTS {
        return None;
    }
    let reset = number(RATE_LIMIT_RESET)?;
    let now = now.duration_since(UNIX_EPOCH).ok()?.as_secs_f64();
    let seconds = if reset < 1e9 {
        reset
    } else if reset < 1e11 {
        reset - now
    } else {
        reset / 1_000.0 - now
    };
    Duration::try_from_secs_f64(seconds.max(0.0)).ok()
}

fn about(wait: Duration) -> String {
    let minutes = wait.as_secs().div_ceil(60);
    if minutes < 120 {
        format!("about {minutes} minutes")
    } else {
        format!("about {} hours", minutes.div_ceil(60))
    }
}

fn retry_delay(attempt: u32, after: Option<Duration>) -> Duration {
    let wait = backoff(attempt);
    match after {
        Some(after) => after.min(MAX_RETRY_AFTER).max(wait),
        None => wait,
    }
}

fn backoff(attempt: u32) -> Duration {
    let base = Duration::from_secs(1) * 2u32.saturating_pow(attempt.saturating_sub(1));
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(0);
    let jitter = f64::from(nanos % 500) / 1000.0 + 0.75;
    base.mul_f64(jitter).min(MAX_BACKOFF)
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
