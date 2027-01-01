mod content;
mod history;
mod interaction;
mod server;
mod session;
mod settings;
mod tools;
mod workflow;

use std::sync::Arc;

use agent_client_protocol::v1::{ConnectionTo, schema as acp};
use agent_client_protocol::{Agent, Client, Error, Result, Stdio, UntypedMessage};
use plif_config::PlifHome;
use plif_protocol::Permission;
use tokio::sync::Mutex;

use server::Server;
use settings::Defaults;

type Connection = ConnectionTo<Client>;

fn invalid(message: &str) -> Error {
    Error::new(-32602, message)
}

fn internal(error: impl std::fmt::Display) -> Error {
    Error::new(-32603, error.to_string())
}

fn unknown() -> Error {
    Error::new(-32002, "Session not found")
}

fn update(cx: &Connection, id: &acp::SessionId, event: acp::SessionUpdate) -> Result<()> {
    cx.send_notification(acp::SessionNotification::new(id.clone(), event))
}

pub async fn run(
    permission: Permission,
    model: Option<String>,
    persist_sessions: bool,
) -> anyhow::Result<()> {
    let defaults = Defaults {
        persist_sessions,
        home: PlifHome::locate()?,
        permission,
        model,
    };
    let state = Arc::new(Mutex::new(Server::new(defaults)));
    let requests = Arc::clone(&state);
    let notifications = Arc::clone(&state);
    let connection = Agent
        .v1()
        .name("plif")
        .on_receive_request(
            async move |request: UntypedMessage, responder, cx| {
                requests.lock().await.request(request, responder, cx).await
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |cancel: acp::CancelNotification, _cx| {
                notifications.lock().await.cancel(&cancel.session_id);
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .connect_to(Stdio::new());
    let result = tokio::select! {
        result = connection => result,
        _ = tokio::signal::ctrl_c() => Ok(()),
        () = plif_core::terminated() => Ok(()),
    };
    state.lock().await.shutdown().await;
    Ok(result?)
}
