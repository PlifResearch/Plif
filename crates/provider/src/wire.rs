use std::collections::BTreeMap;

use plif_protocol::{AssistantMessage, Message, Part, ToolCall, ToolSpec, Usage};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::ProviderConfig;

pub(crate) fn request_body(
    config: &ProviderConfig,
    effort: Option<&str>,
    system: &str,
    messages: &[Message],
    tools: &[ToolSpec],
) -> Value {
    let mut wire: Vec<Value> = Vec::with_capacity(messages.len() + 1);
    wire.push(json!({ "role": "system", "content": system }));
    for message in messages {
        let value = message_json(message);
        match wire.last_mut() {
            Some(last) if last["role"] == "user" && value["role"] == "user" => {
                merge_user(last, &value)
            }
            _ => wire.push(value),
        }
    }
    let mut body = json!({
        "model": config.model,
        "messages": wire,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if !tools.is_empty() {
        body["tools"] = tools.iter().map(tool_json).collect();
    }
    if let Some(effort) = effort {
        body["reasoning_effort"] = json!(effort);
    }
    if let Some(max_tokens) = config.max_output_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
    body
}

fn tool_json(tool: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": tool.name,
            "description": tool.description,
            "parameters": tool.parameters,
        }
    })
}

fn message_json(message: &Message) -> Value {
    match message {
        Message::User(parts) => json!({ "role": "user", "content": content_json(parts) }),
        Message::Notice(text) => json!({ "role": "user", "content": text }),
        Message::Assistant(assistant) => assistant_json(assistant),
        Message::Tool(result) => json!({
            "role": "tool",
            "tool_call_id": result.call_id,
            "content": content_json(&result.content),
        }),
    }
}

fn merge_user(target: &mut Value, next: &Value) {
    let merged = match (&target["content"], &next["content"]) {
        (Value::String(first), Value::String(second)) => json!(format!("{first}\n\n{second}")),
        (first, second) => Value::Array(
            content_parts(first)
                .into_iter()
                .chain(content_parts(second))
                .collect(),
        ),
    };
    target["content"] = merged;
}

fn content_parts(content: &Value) -> Vec<Value> {
    match content {
        Value::String(text) => vec![json!({ "type": "text", "text": text })],
        Value::Array(parts) => parts.clone(),
        _ => Vec::new(),
    }
}

fn content_json(parts: &[Part]) -> Value {
    match parts {
        [] => json!(""),
        [Part::Text(text)] => json!(text),
        parts => parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => json!({ "type": "text", "text": text }),
                Part::Image(image) => json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:{};base64,{}", image.media_type, image.data) },
                }),
            })
            .collect(),
    }
}

fn assistant_json(message: &AssistantMessage) -> Value {
    let content = if message.text.is_empty() {
        Value::Null
    } else {
        json!(message.text)
    };
    let mut value = json!({ "role": "assistant", "content": content });
    if !message.reasoning.is_empty() {
        value["reasoning_content"] = json!(message.reasoning);
    }
    if !message.tool_calls.is_empty() {
        value["tool_calls"] = message
            .tool_calls
            .iter()
            .map(|call| {
                json!({
                    "id": call.id,
                    "type": "function",
                    "function": { "name": call.name, "arguments": call.arguments },
                })
            })
            .collect();
    }
    value
}

#[derive(Debug, Deserialize)]
pub(crate) struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<WireUsage>,
    error: Option<WireError>,
}

impl Chunk {
    pub(crate) fn error(&self) -> Option<&WireError> {
        self.error.as_ref()
    }
}

#[derive(Debug, Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Delta {
    content: Option<String>,
    #[serde(alias = "reasoning")]
    reasoning_content: Option<String>,
    tool_calls: Option<Vec<ToolCallDelta>>,
}

#[derive(Debug, Deserialize)]
struct ToolCallDelta {
    index: usize,
    id: Option<String>,
    function: Option<FunctionDelta>,
}

#[derive(Debug, Deserialize)]
struct FunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    prompt_cache_hit_tokens: Option<u64>,
    prompt_tokens_details: Option<PromptDetails>,
    completion_tokens_details: Option<CompletionDetails>,
}

#[derive(Debug, Deserialize)]
struct PromptDetails {
    cached_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct CompletionDetails {
    reasoning_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireError {
    pub(crate) message: String,
    #[serde(default)]
    code: Value,
}

impl WireError {
    pub(crate) fn is_a_rate_limit(&self) -> bool {
        self.code.as_u64() == Some(429)
            || matches!(self.code.as_str(), Some("429" | "rate_limit_exceeded"))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Accumulator {
    message: AssistantMessage,
    calls: BTreeMap<usize, ToolCall>,
    usage: Usage,
    finish_reason: Option<String>,
}

impl Accumulator {
    pub(crate) fn apply(&mut self, chunk: Chunk) -> Vec<String> {
        let mut deltas = Vec::new();
        if let Some(usage) = chunk.usage {
            self.usage = usage_from_wire(usage);
        }
        for choice in chunk.choices {
            if let Some(reasoning) = choice.delta.reasoning_content {
                self.message.reasoning.push_str(&reasoning);
            }
            if let Some(text) = choice.delta.content.filter(|text| !text.is_empty()) {
                self.message.text.push_str(&text);
                deltas.push(text);
            }
            for delta in choice.delta.tool_calls.unwrap_or_default() {
                self.apply_tool_call(delta);
            }
            if let Some(reason) = choice.finish_reason {
                self.finish_reason = Some(reason);
            }
        }
        deltas
    }

    fn apply_tool_call(&mut self, delta: ToolCallDelta) {
        let call = self.calls.entry(delta.index).or_insert_with(|| ToolCall {
            id: String::new(),
            name: String::new(),
            arguments: String::new(),
        });
        if let Some(id) = delta.id.filter(|id| !id.is_empty()) {
            call.id = id;
        }
        if let Some(function) = delta.function {
            if let Some(name) = function.name {
                call.name.push_str(&name);
            }
            if let Some(arguments) = function.arguments {
                call.arguments.push_str(&arguments);
            }
        }
    }

    pub(crate) fn finish_reason(&self) -> Option<&str> {
        self.finish_reason.as_deref()
    }

    pub(crate) fn partial(&self) -> AssistantMessage {
        AssistantMessage {
            reasoning: self.message.reasoning.clone(),
            text: self.message.text.clone(),
            tool_calls: Vec::new(),
        }
    }

    pub(crate) fn into_parts(self) -> (AssistantMessage, Usage) {
        let mut message = self.message;
        message.tool_calls = self
            .calls
            .into_iter()
            .map(|(index, mut call)| {
                if call.id.is_empty() {
                    call.id = format!("call_{index}");
                }
                call
            })
            .collect();
        (message, self.usage)
    }
}

fn usage_from_wire(usage: WireUsage) -> Usage {
    let cached = usage
        .prompt_cache_hit_tokens
        .or_else(|| {
            usage
                .prompt_tokens_details
                .and_then(|details| details.cached_tokens)
        })
        .unwrap_or(0);
    Usage {
        input_tokens: usage.prompt_tokens,
        cached_input_tokens: cached,
        output_tokens: usage.completion_tokens,
        reasoning_tokens: usage
            .completion_tokens_details
            .and_then(|details| details.reasoning_tokens)
            .unwrap_or(0),
    }
}

pub(crate) fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(500).collect())
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
