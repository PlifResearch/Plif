use std::io;

use super::*;
use crate::auto::Enclosure;
use crate::workflow::rewritten;

impl Session {
    pub(crate) fn of_an_agent(
        kit: &Kit,
        client: Client,
        seat: Seat,
        cwd: PathBuf,
        servers: &[String],
    ) -> (Self, mpsc::Receiver<Event>, mpsc::Receiver<TaskNotice>) {
        let (events, receiver) = mpsc::channel(EVENT_QUEUE);
        let (mut session, tasks) = Self::assemble(Parts {
            interface: Interface::Agent,
            client,
            instructions: kit.instructions.as_deref(),
            vision: kit.vision,
            hidden_env: kit.hidden_env.clone(),
            home: kit.home.clone(),
            permission: seat.permission(),
            servers: kit
                .servers
                .iter()
                .filter(|(name, _)| servers.contains(name))
                .map(|(name, server)| (name.clone(), server.clone()))
                .collect(),
            auto_compact_tokens: kit.auto_compact_tokens,
            permissions: kit.permissions.clone(),
            interactive: kit.interactive,
            events,
            desk: kit.desk.clone(),
            conversation: Conversation::default(),
            session_dir: plif_tools::scratch_dir("agent"),
            cwd,
        });
        session.auto.settings.sandbox = seat.sandbox();
        session.auto.keep_agent_to(seat.enclosure.clone());
        session.toolset.set_territory(seat.territory.clone());
        session.seat = Some(seat);
        (session, receiver, tasks)
    }

    pub(super) fn follow_the_main(&mut self) {
        if let Some(seat) = &self.seat {
            self.permission = seat.permission();
            self.auto.settings.sandbox = seat.sandbox();
        }
    }

    fn enclosure(&self) -> Option<&Enclosure> {
        self.seat.as_ref()?.enclosure.as_ref()
    }

    pub(crate) fn in_the_copy(&self, text: &str) -> String {
        self.enclosure()
            .map_or_else(|| text.to_owned(), |enclosure| rewritten(text, enclosure))
    }

    pub(super) fn out_of_bounds(&self, call: &ToolCall) -> Option<ToolOutput> {
        self.seat.as_ref()?;
        if let Some(reason) = self.auto.out_of_bounds(call) {
            return Some(refusal::out_of_bounds(reason));
        }
        let (name, arguments) = (call.name.as_str(), call.arguments.as_str());
        let kept = !Toolset::is_file_tool(name)
            || self.toolset.in_project(name, arguments)
            || self.toolset.inspects_session_files(name, arguments);
        if kept || self.permission == Permission::ReadOnly {
            return None;
        }
        let outside: Vec<String> = Toolset::call_paths(name, arguments)
            .into_iter()
            .filter(|path| {
                !self
                    .toolset
                    .in_project("read", &json!({ "path": path }).to_string())
            })
            .collect();
        (!outside.is_empty()).then(|| refusal::outside_the_copy(&outside))
    }

    pub(crate) fn keep(&self, name: &str, text: &str) -> io::Result<PathBuf> {
        plif_tools::create_private_dir(&self.session_dir)?;
        let path = self.session_dir.join(name);
        std::fs::write(&path, text)?;
        Ok(path)
    }

    pub(crate) fn forget_reads(&self) {
        self.toolset.forget_reads();
    }

    pub(crate) fn watched_tasks(&self) -> usize {
        self.toolset.armed_monitors()
    }

    pub(crate) fn last_words(&mut self) -> String {
        std::mem::take(&mut self.last_reply).trim().to_owned()
    }

    pub(crate) fn mend(&mut self, stopped: bool) {
        if let Some(Message::Assistant(last)) = self.history.last_mut() {
            last.tool_calls.clear();
            if last.text.is_empty() {
                self.history.pop();
            }
        }
        if stopped {
            self.history.push(notice(notice::AGENT_STOPPED));
        }
    }

    pub(crate) async fn end_round(&self) {
        self.toolset.shutdown().await;
    }

    pub(crate) async fn close(mut self) {
        self.toolset.shutdown().await;
        self.mcp.shutdown().await;
        let _ = tokio::fs::remove_dir_all(&self.session_dir).await;
    }
}
