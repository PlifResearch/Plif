use std::fmt::Write;

use plif_protocol::{Event, Message, Part, TurnOutcome};
use plif_provider::{Client, Finish, ProviderError, Request};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::notice::{SKILL_OPENING, WORKFLOWS_OPENING, as_data};
use crate::state;

const SUMMARY: &str = include_str!("compact.md");
const HANDOFF: &str = include_str!("handoff.md");
const KEPT_BYTES: usize = 32_000;
const KEPT_MESSAGE_BYTES: usize = 8_000;
const KEPT_PLAN_BYTES: usize = 24_000;
pub(crate) const APPROVED_PLAN: &str = "<approved_plan>";
pub(crate) const ATTACHMENT: &str = "[Attachment ";

pub(super) fn threshold(model: &str, configured: Option<u64>) -> u64 {
    configured.unwrap_or_else(|| {
        let model = model.to_ascii_lowercase();
        if model.contains("deepseek") && (model.contains("flash") || model.contains("v4")) {
            600_000
        } else {
            96_000
        }
    })
}

pub(super) fn estimate(parts: &[Part]) -> u64 {
    parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => (t.len() as u64).div_ceil(3),
            Part::Image(_) => 1_024,
        })
        .sum()
}

fn excerpt(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let half = limit / 2;
    format!(
        "{}\n[… omitted …]\n{}",
        &text[..text.floor_char_boundary(half)],
        &text[text.ceil_char_boundary(text.len() - half)..]
    )
}

fn transcript(history: &[Message]) -> String {
    let mut text = String::new();
    for message in history {
        match message {
            Message::Notice(note)
                if note.starts_with(state::OPENING) || note.starts_with(WORKFLOWS_OPENING) => {}
            Message::Notice(note) if note.starts_with(SKILL_OPENING) => {
                let header = note.lines().next().unwrap_or_default();
                let _ = writeln!(text, "\nSession note: the user attached {header}");
            }
            Message::Notice(note) => {
                let _ = writeln!(text, "\nSession note: {note}");
            }
            Message::Assistant(reply) => {
                let _ = writeln!(text, "\nAssistant: {}", excerpt(&reply.text, 32_000));
                for call in &reply.tool_calls {
                    let _ = writeln!(
                        text,
                        "Call {} {} {}",
                        call.id,
                        call.name,
                        excerpt(&call.arguments, 4_096)
                    );
                }
            }
            Message::User(parts) => {
                text.push_str("\nUser:\n");
                push_parts(&mut text, parts, 64_000);
            }
            Message::Tool(result) => {
                let _ = writeln!(text, "\nResult {}:", result.call_id);
                push_parts(&mut text, &result.content, 8_192);
            }
        }
    }
    text
}

fn push_parts(text: &mut String, parts: &[Part], limit: usize) {
    for part in parts {
        match part {
            Part::Text(value) => text.push_str(&excerpt(value, limit)),
            Part::Image(_) => text.push_str("[image omitted]"),
        }
        text.push('\n');
    }
}

fn own_words(history: &[Message]) -> Vec<Message> {
    let mut said: Vec<String> = history
        .iter()
        .filter_map(|message| match message {
            Message::User(parts) => typed_text(parts),
            _ => None,
        })
        .collect();
    let first = (!said.is_empty()).then(|| said.remove(0));
    let mut room = KEPT_BYTES.saturating_sub(first.as_ref().map_or(0, String::len));
    let recent: Vec<String> = said
        .into_iter()
        .rev()
        .take_while(|text| {
            let fits = text.len() <= room;
            room = room.saturating_sub(text.len());
            fits
        })
        .collect();
    first
        .into_iter()
        .chain(recent.into_iter().rev())
        .map(|text| Message::User(vec![Part::text(text)]))
        .collect()
}

fn typed_text(parts: &[Part]) -> Option<String> {
    let typed = parts
        .iter()
        .filter_map(|part| match part {
            Part::Text(text) if !text.trim_start().starts_with(ATTACHMENT) => Some(text.trim()),
            _ => None,
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let limit = if typed.starts_with(APPROVED_PLAN) {
        KEPT_PLAN_BYTES
    } else {
        KEPT_MESSAGE_BYTES
    };
    (!typed.is_empty()).then(|| excerpt(&typed, limit))
}

pub(super) async fn compact(
    client: &Client,
    history: &mut Vec<Message>,
    events: &mpsc::Sender<Event>,
    cancel: &CancellationToken,
    automatic: bool,
) -> Result<u64, TurnOutcome> {
    let label = if automatic {
        "Auto-compacting context…"
    } else {
        "Compacting context…"
    };
    let _ = events.send(Event::Notice(label.to_owned())).await;
    let messages = [Message::User(vec![Part::text(transcript(history))])];
    let request = Request {
        system: SUMMARY,
        messages: &messages,
        tools: &[],
    };
    let (discarded_deltas, _) = mpsc::channel(1);
    let response = client
        .complete(&request, &discarded_deltas, cancel)
        .await
        .map_err(|e| match e {
            ProviderError::Cancelled(_) => TurnOutcome::Interrupted,
            other => TurnOutcome::Failed(format!("Compaction failed. History kept. {other}")),
        })?;
    if cancel.is_cancelled() {
        return Err(TurnOutcome::Interrupted);
    }
    let summary = response.message.text.trim();
    if response.finish != Finish::Stop
        || summary.is_empty()
        || !response.message.tool_calls.is_empty()
    {
        return Err(TurnOutcome::Failed(
            "Incomplete summary. History kept.".to_owned(),
        ));
    }
    let mut kept = own_words(history);
    kept.push(Message::Notice(format!(
        "<notice>\n{}\n\n{}\n</notice>",
        HANDOFF.trim(),
        as_data(summary)
    )));
    let estimated_tokens: u64 = kept.iter().map(size).sum();
    *history = kept;
    let _ = events
        .send(Event::Compacted {
            usage: response.usage,
            estimated_tokens,
        })
        .await;
    Ok(estimated_tokens)
}

fn size(message: &Message) -> u64 {
    match message {
        Message::User(parts) => estimate(parts),
        Message::Notice(note) => (note.len() as u64).div_ceil(3),
        Message::Assistant(_) | Message::Tool(_) => 0,
    }
}

#[cfg(test)]
#[path = "compact_tests.rs"]
mod tests;
