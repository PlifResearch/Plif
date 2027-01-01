use agent_client_protocol::v1::schema as acp;
use plif_protocol::{Question, Reply};
use tokio_util::sync::CancellationToken;

use crate::Connection;

pub async fn approve(
    cx: &Connection,
    session: &acp::SessionId,
    call: acp::ToolCallUpdate,
    cancel: &CancellationToken,
) -> bool {
    use acp::{PermissionOption as Option, PermissionOptionKind as Kind};
    let request = acp::RequestPermissionRequest::new(
        session.clone(),
        call,
        vec![
            Option::new("allow", "Allow once", Kind::AllowOnce),
            Option::new("reject", "Reject once", Kind::RejectOnce),
        ],
    );
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => return false,
        result = cx.send_request(request).block_task() => result,
    };
    matches!(response.map(|r| r.outcome),
        Ok(acp::RequestPermissionOutcome::Selected(choice)) if choice.option_id.0.as_ref() == "allow")
}

pub async fn questions(
    cx: &Connection,
    session: &acp::SessionId,
    questions: Vec<Question>,
    cancel: &CancellationToken,
) -> Reply {
    let mut schema = acp::ElicitationSchema::new();
    for (index, q) in questions.iter().enumerate() {
        let labels = q.options.iter().map(|opt| opt.label.clone()).collect();
        let field = format!("answer{index}");
        let description = q
            .options
            .iter()
            .filter(|o| !o.description.is_empty())
            .map(|o| format!("{} — {}", o.label, o.description))
            .collect::<Vec<_>>()
            .join("\n");
        schema = if q.multi_select {
            schema.property(
                field,
                acp::MultiSelectPropertySchema::new(labels)
                    .min_items(1u64)
                    .title(q.question.clone())
                    .description(description),
                true,
            )
        } else {
            schema.property(
                field,
                acp::StringPropertySchema::new()
                    .enum_values(labels)
                    .title(q.question.clone())
                    .description(description),
                true,
            )
        };
    }
    let scope = acp::ElicitationScope::Session(acp::ElicitationSessionScope::new(session.clone()));
    let form = acp::ElicitationMode::Form(acp::ElicitationFormMode::new(scope, schema));
    let request = acp::CreateElicitationRequest::new(form, "Plif needs your input");
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Reply::Cancel,
        result = cx.send_request(request).block_task() => result,
    };
    let Ok(acp::ElicitationAction::Accept(accept)) = response.map(|r| r.action) else {
        return Reply::Cancel;
    };
    let Some(mut answers) = accept.content else {
        return Reply::Cancel;
    };
    let mut result = Vec::new();
    for (index, question) in questions.into_iter().enumerate() {
        let selected = match answers.remove(&format!("answer{index}")) {
            Some(acp::ElicitationContentValue::String(s)) if !question.multi_select => vec![s],
            Some(acp::ElicitationContentValue::StringArray(v)) if question.multi_select => v,
            _ => return Reply::Cancel,
        };
        if selected.is_empty()
            || selected
                .iter()
                .any(|s| !question.options.iter().any(|opt| opt.label == *s))
        {
            return Reply::Cancel;
        }
        result.push(selected);
    }
    Reply::Answers(result)
}
