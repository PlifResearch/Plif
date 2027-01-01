use plif_protocol::{
    AssistantMessage, Image, Message, Part, ToolCall, ToolResult, ToolSpec, Usage,
};
use serde_json::json;

use super::*;

fn config() -> ProviderConfig {
    ProviderConfig {
        base_url: "https://api.deepseek.com".to_owned(),
        api_key: "key".to_owned(),
        model: "deepseek-flash".to_owned(),
        reasoning_effort: None,
        strongest_effort: None,
        max_output_tokens: None,
    }
}

fn chunk(value: serde_json::Value) -> Chunk {
    serde_json::from_value(value).unwrap()
}

#[test]
fn request_body_passes_the_assistant_turn_back_verbatim() {
    let messages = vec![
        Message::User(vec![Part::text("fix the bug")]),
        Message::Assistant(AssistantMessage {
            reasoning: "need to read main.rs".to_owned(),
            text: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_1".to_owned(),
                name: "read".to_owned(),
                arguments: "{\"path\": \"src/main.rs\"}".to_owned(),
            }],
        }),
        Message::Tool(ToolResult {
            call_id: "call_1".to_owned(),
            content: vec![Part::text("1\tfn main() {}")],
        }),
        Message::Notice("<notice>task done</notice>".to_owned()),
    ];
    let tools = vec![ToolSpec {
        name: "read".to_owned(),
        description: "Read a file".to_owned(),
        parameters: json!({ "type": "object" }),
    }];

    let body = request_body(&config(), Some("high"), "system prompt", &messages, &tools);

    assert_eq!(
        body,
        json!({
            "model": "deepseek-flash",
            "messages": [
                { "role": "system", "content": "system prompt" },
                { "role": "user", "content": "fix the bug" },
                {
                    "role": "assistant",
                    "content": null,
                    "reasoning_content": "need to read main.rs",
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": "read", "arguments": "{\"path\": \"src/main.rs\"}" }
                    }]
                },
                { "role": "tool", "tool_call_id": "call_1", "content": "1\tfn main() {}" },
                { "role": "user", "content": "<notice>task done</notice>" }
            ],
            "stream": true,
            "stream_options": { "include_usage": true },
            "tools": [{
                "type": "function",
                "function": { "name": "read", "description": "Read a file", "parameters": { "type": "object" } }
            }],
            "reasoning_effort": "high"
        })
    );
}

#[test]
fn images_become_data_url_parts() {
    let messages = vec![Message::Tool(ToolResult {
        call_id: "call_1".to_owned(),
        content: vec![
            Part::text("Image: shot.png"),
            Part::Image(Image {
                media_type: "image/png".to_owned(),
                data: "aGVsbG8=".to_owned(),
            }),
        ],
    })];

    let body = request_body(&config(), None, "s", &messages, &[]);

    assert_eq!(
        body["messages"][1]["content"],
        json!([
            { "type": "text", "text": "Image: shot.png" },
            { "type": "image_url", "image_url": { "url": "data:image/png;base64,aGVsbG8=" } }
        ])
    );
    assert!(body.get("tools").is_none());
}

#[test]
fn consecutive_user_role_messages_are_merged() {
    let messages = vec![
        Message::User(vec![Part::text("first")]),
        Message::Notice("<notice>done</notice>".to_owned()),
        Message::User(vec![
            Part::text("look"),
            Part::Image(Image {
                media_type: "image/png".to_owned(),
                data: "AA==".to_owned(),
            }),
        ]),
    ];

    let body = request_body(&config(), None, "s", &messages, &[]);

    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    assert_eq!(
        body["messages"][1]["content"],
        json!([
            { "type": "text", "text": "first\n\n<notice>done</notice>" },
            { "type": "text", "text": "look" },
            { "type": "image_url", "image_url": { "url": "data:image/png;base64,AA==" } }
        ])
    );
}

#[test]
fn accumulator_assembles_streamed_reasoning_text_and_tool_calls() {
    let mut accumulator = Accumulator::default();
    let mut deltas = Vec::new();
    deltas.extend(accumulator.apply(chunk(json!({
        "choices": [{ "index": 0, "delta": { "role": "assistant", "reasoning_content": "think" } }]
    }))));
    deltas.extend(accumulator.apply(chunk(json!({
        "choices": [{ "index": 0, "delta": { "content": "Reading." } }]
    }))));
    deltas.extend(accumulator.apply(chunk(json!({
        "choices": [{ "index": 0, "delta": { "tool_calls": [
            { "index": 0, "id": "call_a", "type": "function", "function": { "name": "read", "arguments": "" } }
        ] } }]
    }))));
    deltas.extend(accumulator.apply(chunk(json!({
        "choices": [{ "index": 0, "delta": { "tool_calls": [
            { "index": 0, "function": { "arguments": "{\"path\":" } },
            { "index": 1, "function": { "name": "bash", "arguments": "{}" } }
        ] } }]
    }))));
    deltas.extend(accumulator.apply(chunk(json!({
        "choices": [{ "index": 0, "delta": { "tool_calls": [
            { "index": 0, "function": { "arguments": "\"a.rs\"}" } }
        ] } }]
    }))));
    deltas.extend(accumulator.apply(chunk(json!({
        "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }],
        "usage": {
            "prompt_tokens": 1000,
            "completion_tokens": 50,
            "prompt_cache_hit_tokens": 900,
            "prompt_cache_miss_tokens": 100,
            "completion_tokens_details": { "reasoning_tokens": 20 }
        }
    }))));

    assert_eq!(deltas, vec!["Reading.".to_owned()]);
    assert_eq!(accumulator.finish_reason(), Some("tool_calls"));
    let (message, usage) = accumulator.into_parts();
    assert_eq!(message.reasoning, "think");
    assert_eq!(message.text, "Reading.");
    assert_eq!(
        message.tool_calls,
        vec![
            ToolCall {
                id: "call_a".to_owned(),
                name: "read".to_owned(),
                arguments: "{\"path\":\"a.rs\"}".to_owned(),
            },
            ToolCall {
                id: "call_1".to_owned(),
                name: "bash".to_owned(),
                arguments: "{}".to_owned(),
            },
        ]
    );
    assert_eq!(
        usage,
        Usage {
            input_tokens: 1000,
            cached_input_tokens: 900,
            output_tokens: 50,
            reasoning_tokens: 20,
        }
    );
}

#[test]
fn usage_falls_back_to_openai_cached_tokens() {
    let mut accumulator = Accumulator::default();
    accumulator.apply(chunk(json!({
        "choices": [],
        "usage": { "prompt_tokens": 10, "completion_tokens": 2, "prompt_tokens_details": { "cached_tokens": 8 } }
    })));
    assert_eq!(accumulator.into_parts().1.cached_input_tokens, 8);
}

#[test]
fn error_message_reads_the_json_error_or_falls_back_to_the_body() {
    assert_eq!(
        error_message(r#"{"error":{"message":"Insufficient Balance","type":"x"}}"#),
        "Insufficient Balance"
    );
    assert_eq!(error_message("gateway exploded"), "gateway exploded");
}
