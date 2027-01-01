use std::collections::HashMap;
use std::sync::Mutex;

use plif_protocol::{AgentStatus, PhaseStatus, WorkflowAgent, WorkflowState, WorkflowStatus};
use wiremock::{Request as Asked, Respond};

use super::flow::several_calls;
use super::*;
use crate::workflow::testing::{Project, try_git};

#[path = "crew_tests/copies.rs"]
mod copies;
#[path = "crew_tests/limits.rs"]
mod limits;
#[path = "crew_tests/stopping.rs"]
mod stopping;

type Line = (Vec<&'static str>, ResponseTemplate);

#[derive(Default)]
struct Cast(Mutex<HashMap<String, VecDeque<Line>>>);

impl Cast {
    fn says(self, who: &str, after: &[&'static str], reply: ResponseTemplate) -> Self {
        self.0
            .lock()
            .unwrap()
            .entry(who.to_owned())
            .or_default()
            .push_back((after.to_vec(), reply));
        self
    }

    fn main(self, after: &[&'static str], reply: String) -> Self {
        self.says("main", after, stream(reply))
    }

    fn agent(self, id: &str, reply: String) -> Self {
        self.says(id, &[], stream(reply))
    }
}

impl Respond for Cast {
    fn respond(&self, asked: &Asked) -> ResponseTemplate {
        let request: Value = serde_json::from_slice(&asked.body).unwrap();
        let who = speaker(&request);
        let mut lines = self.0.lock().unwrap();
        let next = lines.get_mut(&who).and_then(|lines| {
            let text = request["messages"].to_string();
            let ready = lines
                .front()?
                .0
                .iter()
                .all(|condition| text.contains(condition));
            ready.then(|| lines.pop_front())?
        });
        match next {
            Some((_, reply)) => reply,
            None if who == "main" => stream(text_reply("Waiting.")),
            None => ResponseTemplate::new(400).set_body_string(format!("{who} has no line left")),
        }
    }
}

fn speaker(request: &Value) -> String {
    let text = request["messages"].to_string();
    text.split_once("# You are agent ")
        .and_then(|(_, rest)| rest.split_once(" ("))
        .map_or_else(|| "main".to_owned(), |(id, _)| id.to_owned())
}

fn call(id: &str, name: &str, arguments: &Value) -> String {
    tool_reply(id, name, &arguments.to_string())
}

fn calls(calls: &[(&str, &str, Value)]) -> String {
    let texts: Vec<String> = calls.iter().map(|call| call.2.to_string()).collect();
    let calls: Vec<(&str, &str, &str)> = calls
        .iter()
        .zip(&texts)
        .map(|(call, text)| (call.0, call.1, text.as_str()))
        .collect();
    several_calls(&calls)
}

fn plan(phases: &[&str]) -> Value {
    json!({ "name": "Two parts", "goal": "both parts are done", "phases": phases })
}

fn agent(label: &str, access: &str, task: &str) -> Value {
    json!({ "label": label, "phase": 1, "access": access, "task": task })
}

fn shell(command: &str) -> Value {
    json!({ "command": command, "timeout_ms": 20_000 })
}

struct Stage {
    project: Project,
    server: MockServer,
    handle: SessionHandle,
    events: Vec<Event>,
}

fn leading(server: &MockServer, project: &Project) -> SessionConfig {
    SessionConfig {
        home: PlifHome::at(project.home.clone()),
        client: Client::new(ProviderConfig {
            base_url: server.uri(),
            api_key: "key".to_owned(),
            model: "deepseek-flash".to_owned(),
            reasoning_effort: Some("plif".to_owned()),
            strongest_effort: None,
            max_output_tokens: None,
        })
        .unwrap(),
        ..settings(server, &project.root, true)
    }
}

impl Stage {
    async fn open(project: Project, cast: Cast) -> Self {
        Self::open_with(project, cast, |_| {}, Duration::from_secs(180)).await
    }

    async fn open_with(
        project: Project,
        cast: Cast,
        change: impl FnOnce(&mut SessionConfig),
        digest_every: Duration,
    ) -> Self {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(cast)
            .mount(&server)
            .await;
        let mut config = leading(&server, &project);
        change(&mut config);
        let handle = launch(
            Interface::Terminal,
            config,
            Conversation::default(),
            digest_every,
        );
        Self {
            project,
            server,
            handle,
            events: Vec::new(),
        }
    }

    async fn event(&mut self) -> Event {
        let event = tokio::time::timeout(Duration::from_secs(40), self.handle.events.recv())
            .await
            .unwrap_or_else(|_| {
                let start = self.events.len().saturating_sub(20);
                panic!("no event in time after {:#?}", &self.events[start..])
            })
            .expect("a live session");
        self.events.push(event.clone());
        event
    }

    async fn until(&mut self, wanted: impl Fn(&Event) -> bool) -> Event {
        loop {
            let event = self.event().await;
            if wanted(&event) {
                return event;
            }
        }
    }

    async fn until_the_picture(&mut self, wanted: impl Fn(&WorkflowState) -> bool) {
        if self.pictures().last().is_some_and(&wanted) {
            return;
        }
        self.until(|event| matches!(event, Event::Workflow(picture) if wanted(picture)))
            .await;
    }

    async fn until_everyone_rests(&mut self) -> TurnOutcome {
        loop {
            if let Event::TurnEnded {
                outcome,
                armed_monitors: 0,
            } = self.event().await
            {
                return outcome;
            }
        }
    }

    async fn run(&mut self, text: &str) -> TurnOutcome {
        say(&self.handle, text).await;
        self.until_everyone_rests().await
    }

    fn pictures(&self) -> impl Iterator<Item = &WorkflowState> {
        self.events.iter().filter_map(|event| match event {
            Event::Workflow(picture) => Some(picture),
            _ => None,
        })
    }

    fn last_picture(&self) -> &WorkflowState {
        self.pictures().last().expect("a picture")
    }

    async fn asked_by(&self, who: &str) -> Vec<Value> {
        bodies(&self.server)
            .await
            .into_iter()
            .filter(|request| speaker(request) == who)
            .collect()
    }

    async fn results(&self, who: &str) -> Vec<String> {
        let asked = self.asked_by(who).await;
        let Some(last) = asked.last() else {
            return Vec::new();
        };
        last["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|message| message["role"] == "tool")
            .map(|message| text_of(&message["content"]))
            .collect()
    }

    fn worktrees(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for project in std::fs::read_dir(self.project.home.join("worktrees"))
            .into_iter()
            .flatten()
            .flatten()
        {
            for workflow in std::fs::read_dir(project.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                found.push(workflow.path());
            }
        }
        found
    }

    fn agent_branches(&self) -> Vec<String> {
        self.project
            .git(&["branch", "--list", "plif/*", "--format=%(refname:short)"])
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn named<'a>(picture: &'a WorkflowState, id: &str) -> Option<&'a WorkflowAgent> {
    picture.agents.iter().find(|agent| agent.id == id)
}

fn is(picture: &WorkflowState, id: &str, status: AgentStatus) -> bool {
    named(picture, id).is_some_and(|agent| agent.status == status)
}

fn tool_names(request: &Value) -> Vec<String> {
    request["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap().to_owned())
        .collect()
}
