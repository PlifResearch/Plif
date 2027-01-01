use super::*;
use crate::workflow::{self, News};

pub(crate) const INSTRUCTIONS: &str = include_str!("../workflow/effort.md");
const NO_LONGER: &str = "The user left the effort Plif. Workflows and agents are not available now, and the workflows instructions above no longer apply. Do the work yourself.";

impl Session {
    pub(super) fn leads_workflows(&self) -> bool {
        self.crew.is_some() && self.client.wants_workflows()
    }

    pub(super) fn may_use_editing_agents(&self) -> bool {
        !task::restricted(self.permission) && self.kind != TaskKind::UltraReview
    }

    pub(super) fn policy(&self) -> Policy {
        Policy {
            permission: self.permission,
            sandbox: self.auto.settings.sandbox,
        }
    }

    pub(super) fn share_policy(&self) {
        if let Some(crew) = &self.crew {
            crew.follow(self.policy());
        }
    }

    pub(super) fn was_briefed(history: &[Message]) -> bool {
        history
            .iter()
            .rev()
            .find_map(|message| match message {
                Message::Notice(text) if text.starts_with(notice::WORKFLOWS_OPENING) => Some(true),
                Message::Notice(text) if text.contains(NO_LONGER) => Some(false),
                _ => None,
            })
            .unwrap_or(false)
    }

    pub(super) fn brief_on_workflows(&mut self) {
        let wanted = self.leads_workflows();
        if wanted == self.briefed {
            return;
        }
        self.briefed = wanted;
        if !wanted {
            self.history.push(notice(NO_LONGER));
            return;
        }
        self.history.push(Message::Notice(format!(
            "{}\n{}\n</workflows>",
            notice::WORKFLOWS_OPENING,
            INSTRUCTIONS.trim()
        )));
        if let Some(picture) = self.crew.as_ref().and_then(Crew::picture) {
            self.history.push(notice(&format!(
                "The workflow you opened is still there:\n{picture}"
            )));
        }
    }

    pub(super) async fn hear_from_the_crew(&mut self) {
        let news = self.crew.as_ref().and_then(Crew::take_news);
        if let Some(News { headline, text, .. }) = news {
            for line in headline.lines() {
                self.emit(Event::Notice(line.to_owned())).await;
            }
            self.history.push(notice(&text));
        }
    }

    pub(super) fn waits_for_the_crew(&self) -> bool {
        (self.kind != TaskKind::Chat || self.permission == Permission::Plan)
            && self.crew.as_ref().is_some_and(Crew::is_working)
    }

    pub(super) async fn wait_for_the_crew(
        &self,
        inbox: &mut Inbox,
        cancel: &CancellationToken,
    ) -> bool {
        tokio::select! {
            () = cancel.cancelled() => false,
            () = inbox.arrived() => true,
            () = news_of(self.crew.as_ref()) => true,
        }
    }

    pub(super) async fn run_crew_tool(
        &self,
        call: &ToolCall,
        cancel: &CancellationToken,
    ) -> ToolOutput {
        let Some(crew) = &self.crew else {
            return refusal::unavailable(self.place(), &call.name, &self.specs, false);
        };
        let output = crew
            .call(&call.name, &call.arguments, self.place(), cancel)
            .await;
        if call.name == "agent_merge" {
            self.toolset.note_outside_changes(output).await
        } else {
            output
        }
    }

    pub(super) async fn leave_the_effort(&mut self) {
        let Some(crew) = self.crew.clone().filter(Crew::is_open) else {
            return;
        };
        let kept = crew.close(plif_protocol::WorkflowStatus::Stopped).await;
        self.hear_from_the_crew().await;
        let mut text = "The workflow was closed because the effort changed.".to_owned();
        if !kept.is_empty() {
            text.push_str(&format!(
                " Work that was not merged is kept:\n- {}",
                kept.join("\n- ")
            ));
        }
        self.emit(Event::Warning(text.clone())).await;
        self.history.push(notice(&text));
    }

    pub(super) async fn tell_what_was_kept(&mut self) {
        let kept = match &self.crew {
            Some(crew) => crew.recover().await,
            None => return,
        };
        if kept.is_empty() {
            return;
        }
        let text = kept_work(&kept);
        self.emit(Event::Notice(text.clone())).await;
        let known = self.history.iter().any(
            |message| matches!(message, Message::Notice(said) if kept.iter().all(|line| said.contains(line))),
        );
        if !known && self.leads_workflows() {
            self.history.push(notice(&text));
        }
    }
}

pub(super) fn kept_work(kept: &[String]) -> String {
    format!(
        "Agents of an earlier session left work that was not merged. It is kept:\n- {}",
        kept.join("\n- ")
    )
}

pub(super) async fn news_of(crew: Option<&Crew>) {
    match crew {
        Some(crew) => crew.news().await,
        None => std::future::pending().await,
    }
}

pub(super) fn tools(edits: bool) -> Vec<ToolSpec> {
    workflow::specs(edits)
}
