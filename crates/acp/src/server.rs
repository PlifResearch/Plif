use std::collections::HashMap;
use std::sync::Arc;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::{Responder, schema as acp};
use agent_client_protocol::{Error, Result, UntypedMessage};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::history::Store;
use crate::session::Session;
use crate::settings::{self, Defaults, Engine};
use crate::{Connection, invalid, unknown, update};

struct Slot {
    info: acp::SessionInfo,
    session: Arc<Mutex<Session>>,
    cancel: CancellationToken,
}

impl Slot {
    fn idle(&self) -> Result<OwnedMutexGuard<Session>> {
        self.session
            .clone()
            .try_lock_owned()
            .map_err(|_| invalid("A turn is already running in this session"))
    }
}

pub(super) struct Server {
    defaults: Defaults,
    capabilities: Option<acp::ClientCapabilities>,
    sessions: HashMap<acp::SessionId, Slot>,
}

fn parse<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| invalid("Invalid ACP request parameters"))
}

impl Server {
    pub fn new(defaults: Defaults) -> Self {
        Self {
            defaults,
            capabilities: None,
            sessions: HashMap::new(),
        }
    }

    pub fn cancel(&self, id: &acp::SessionId) {
        if let Some(slot) = self.sessions.get(id) {
            slot.cancel.cancel();
        }
    }

    pub async fn shutdown(&mut self) {
        for slot in self.sessions.values() {
            slot.cancel.cancel();
        }
        for (_, slot) in self.sessions.drain() {
            let _ = slot.session.lock().await.close().await;
        }
    }

    pub async fn request(
        &mut self,
        request: UntypedMessage,
        responder: Responder,
        cx: Connection,
    ) -> Result<()> {
        let (method, params) = request.into_parts();
        if self.capabilities.is_none() && method != "initialize" {
            return responder.respond_with_error(Error::new(-32600, "Call initialize first"));
        }
        if method == "session/prompt" {
            let (prompt, mut session, token) = match self.begin(params) {
                Ok(turn) => turn,
                Err(error) => return responder.respond_with_error(error),
            };
            // the SDK delivers the next message only after this handler returns
            tokio::spawn(async move {
                let cancellation = responder.cancellation();
                let result = {
                    let turn = session.prompt(prompt, &cx, token.clone());
                    tokio::pin!(turn);
                    tokio::select! {
                        result = &mut turn => result,
                        _ = cancellation.cancelled() => {
                            token.cancel();
                            turn.await
                        }
                    }
                };
                drop(session);
                let _ = responder.respond_with_result(result.map(|v| json!(v)));
            });
            return Ok(());
        }
        let result = self.control(&method, params, &cx).await;
        let commands = match &result {
            Ok(response) if method == "session/new" => response
                .get("sessionId")
                .and_then(Value::as_str)
                .and_then(|id| self.sessions.get(&acp::SessionId::new(id)))
                .and_then(|slot| {
                    slot.idle()
                        .ok()
                        .map(|s| (slot.info.session_id.clone(), s.settings.commands()))
                }),
            _ => None,
        };
        responder.respond_with_result(result)?;
        if let Some((id, commands)) = commands {
            update(&cx, &id, commands)?;
        }
        Ok(())
    }

    fn begin(
        &mut self,
        params: Value,
    ) -> Result<(
        acp::PromptRequest,
        OwnedMutexGuard<Session>,
        CancellationToken,
    )> {
        let prompt: acp::PromptRequest = parse(params)?;
        let slot = self
            .sessions
            .get_mut(&prompt.session_id)
            .ok_or_else(unknown)?;
        let session = slot.idle()?;
        if !session.is_open() {
            return Err(unknown());
        }
        slot.cancel = CancellationToken::new();
        Ok((prompt, session, slot.cancel.clone()))
    }

    fn initialize(&mut self, params: Value) -> Result<Value> {
        if self.capabilities.is_some() {
            return Err(Error::new(-32600, "Connection already initialized"));
        }
        let init: acp::InitializeRequest = parse(params)?;
        let config = self.defaults.config()?;
        let vision = config.vision_for(self.defaults.model.as_deref().unwrap_or(&config.model));
        if let Some(store) = Store::new(&self.defaults) {
            for info in store.list()? {
                let session = Session::new(
                    info.session_id.clone(),
                    self.defaults.settings(&config),
                    init.client_capabilities.clone(),
                    Store::new(&self.defaults),
                );
                self.sessions.insert(
                    info.session_id.clone(),
                    Slot {
                        info,
                        session: Arc::new(Mutex::new(session)),
                        cancel: CancellationToken::new(),
                    },
                );
            }
        }
        self.capabilities = Some(init.client_capabilities);
        let sessions = acp::SessionCapabilities::new()
            .list(acp::SessionListCapabilities::new())
            .delete(acp::SessionDeleteCapabilities::new())
            .resume(acp::SessionResumeCapabilities::new())
            .close(acp::SessionCloseCapabilities::new())
            .title(acp::SessionTitleCapabilities::new())
            .options(acp::SessionOptionsCapabilities::new())
            .system_prompt(acp::SessionSystemPromptCapabilities::new());
        let caps = acp::AgentCapabilities::new()
            .load_session(true)
            .session_capabilities(sessions)
            .auth(acp::AgentAuthCapabilities::new().status(acp::AuthStatusCapabilities::new()))
            .prompt_capabilities(
                acp::PromptCapabilities::new()
                    .image(vision)
                    .embedded_context(true),
            )
            .mcp_capabilities(acp::McpCapabilities::new().http(true));
        Ok(json!(
            acp::InitializeResponse::new(ProtocolVersion::V1)
                .agent_info(
                    acp::Implementation::new("plif", env!("CARGO_PKG_VERSION")).title("Plif")
                )
                .agent_capabilities(caps)
                .auth_methods(vec![acp::AuthMethod::Agent(
                    acp::AuthMethodAgent::new("plif", "Plif credentials")
                        .description("Configure a provider with plif in a terminal, then retry.")
                )])
        ))
    }

    async fn control(&mut self, method: &str, params: Value, cx: &Connection) -> Result<Value> {
        match method {
            "initialize" => self.initialize(params),
            "authenticate" => {
                let auth: acp::AuthenticateRequest = parse(params)?;
                if auth.method_id.0.as_ref() != "plif" {
                    return Err(invalid("Unknown authentication method"));
                }
                settings::api_key(&self.defaults.config()?).await?;
                Ok(json!({}))
            }
            "auth/status" => {
                let state = match settings::find_key(&self.defaults.config()?).await {
                    Ok(Some(_)) => acp::AuthState::Authenticated,
                    Ok(None) => acp::AuthState::Unauthenticated,
                    Err(_) => acp::AuthState::Unknown,
                };
                Ok(json!(acp::AuthStatusResponse::new(state)))
            }
            "session/new" | "session/load" | "session/resume" => {
                self.setup(method, params, cx).await
            }
            "session/options" => {
                let req: acp::SessionOptionsRequest = parse(params)?;
                let cwd = settings::directory(&req.cwd, &req.additional_directories)?;
                let settings = if let Some(id) = req.session_id {
                    let slot = self.sessions.get(&id).ok_or_else(unknown)?;
                    if slot.info.cwd != cwd {
                        return Err(invalid("Project mismatch"));
                    }
                    slot.idle()?.settings.clone()
                } else {
                    self.defaults.settings(&self.defaults.config()?)
                };
                Ok(json!(
                    acp::SessionOptionsResponse::new()
                        .modes(settings.mode_state())
                        .config_options(settings.options())
                ))
            }
            "session/list" => {
                let req: acp::ListSessionsRequest =
                    parse(if params.is_null() { json!({}) } else { params })?;
                if req.cursor.is_some() {
                    return Err(invalid("Unknown cursor"));
                }
                let cwd = req.cwd.map(|p| settings::directory(&p, &[])).transpose()?;
                let sessions: Vec<_> = self
                    .sessions
                    .values()
                    .filter(|s| cwd.as_ref().is_none_or(|p| p == &s.info.cwd))
                    .map(|s| &s.info)
                    .collect();
                Ok(json!({"sessions":sessions}))
            }
            "session/set_title" => {
                let req: acp::SetSessionTitleRequest = parse(params)?;
                let slot = self.sessions.get_mut(&req.session_id).ok_or_else(unknown)?;
                let title = req.title.trim().to_string();
                if title.is_empty() {
                    return Err(invalid("Empty title"));
                }
                let info = slot.info.clone().title(title.clone());
                if let Some(store) = Store::new(&self.defaults) {
                    store.info(&info)?;
                }
                slot.info = info;
                Ok(json!({"title":title}))
            }
            "session/close" | "session/delete" => {
                let req: acp::CloseSessionRequest = parse(params)?;
                if let Some(slot) = self.sessions.get(&req.session_id) {
                    slot.cancel.cancel();
                    slot.session.lock().await.close().await?;
                }
                if method == "session/delete" && self.sessions.contains_key(&req.session_id) {
                    if let Some(store) = Store::new(&self.defaults) {
                        store.delete(&req.session_id)?;
                    }
                    self.sessions.remove(&req.session_id);
                }
                Ok(json!({}))
            }
            "session/set_mode" | "session/set_config_option" | "session/set_model" => {
                let (id, key, value) = match method {
                    "session/set_mode" => {
                        let req: acp::SetSessionModeRequest = parse(params)?;
                        (req.session_id, "mode".to_owned(), req.mode_id.to_string())
                    }
                    "session/set_model" => {
                        let model = params["modelId"]
                            .as_str()
                            .ok_or_else(|| invalid("Missing modelId"))?;
                        (
                            parse(params["sessionId"].clone())?,
                            "model".to_owned(),
                            model.to_owned(),
                        )
                    }
                    _ => {
                        let req: acp::SetSessionConfigOptionRequest = parse(params)?;
                        let acp::SessionConfigOptionValue::ValueId { value } = req.value else {
                            return Err(invalid("Expected a select option"));
                        };
                        (req.session_id, req.config_id.to_string(), value.to_string())
                    }
                };
                let mut session = self.sessions.get(&id).ok_or_else(unknown)?.idle()?;
                session.configure(cx, &key, &value).await?;
                if method == "session/set_config_option" {
                    Ok(json!({"configOptions":session.settings.options()}))
                } else {
                    Ok(json!({}))
                }
            }
            _ => Err(Error::method_not_found()),
        }
    }

    async fn setup(&mut self, method: &str, mut params: Value, cx: &Connection) -> Result<Value> {
        let is_new = method == "session/new";
        let id: acp::SessionId = if is_new {
            acp::SessionId::new(Uuid::new_v4().to_string())
        } else {
            parse(params["sessionId"].clone())?
        };
        // older ACP clients omit mcpServers
        if let Some(map) = params.as_object_mut() {
            map.entry("mcpServers").or_insert_with(|| json!([]));
        }
        let req: acp::NewSessionRequest = parse(params)?;
        let cwd = settings::directory(&req.cwd, &req.additional_directories)?;
        let mut config = self.defaults.config()?;
        for (name, server) in settings::servers(req.mcp_servers)? {
            if config.mcp_servers.insert(name, server).is_some() {
                return Err(invalid("MCP name conflicts with a configured server"));
            }
        }
        let engine = Engine {
            config,
            cwd: cwd.clone(),
            home: self.defaults.home.clone(),
            instructions: settings::instructions(req.system_prompt)?,
        };
        let session = if is_new {
            let settings = self.defaults.settings(&engine.config);
            let session = Session::new(
                id.clone(),
                settings,
                self.capabilities
                    .clone()
                    .ok_or_else(Error::invalid_request)?,
                Store::new(&self.defaults),
            );
            let slot = Slot {
                info: acp::SessionInfo::new(id.clone(), cwd),
                session: Arc::new(Mutex::new(session)),
                cancel: CancellationToken::new(),
            };
            let mut session = slot.idle()?;
            session.open(engine, req.config_options).await?;
            if let Some(store) = Store::new(&self.defaults) {
                store.info(&slot.info)?;
            }
            self.sessions.insert(id.clone(), slot);
            session
        } else {
            let slot = self.sessions.get(&id).ok_or_else(unknown)?;
            if slot.info.cwd != cwd {
                return Err(invalid("Project mismatch"));
            }
            let mut session = slot.idle()?;
            session.open(engine, req.config_options).await?;
            if method == "session/load" {
                session.replay(cx)?;
            }
            session
        };
        let mut response = json!({
            "modes":session.settings.mode_state(),
            "configOptions":session.settings.options(),
        });
        if is_new {
            response["sessionId"] = json!(id);
        }
        Ok(response)
    }
}
