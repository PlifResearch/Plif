#[cfg(unix)]
use tokio::signal::unix::{SignalKind, signal};

#[cfg(unix)]
pub async fn terminated() {
    received(SignalKind::terminate()).await;
}

#[cfg(unix)]
pub async fn terminal_closed() {
    received(SignalKind::hangup()).await;
}

#[cfg(unix)]
async fn received(kind: SignalKind) {
    match signal(kind) {
        Ok(mut stream) => {
            stream.recv().await;
        }
        Err(_) => std::future::pending().await,
    }
}

#[cfg(not(unix))]
pub async fn terminated() {
    std::future::pending().await
}

#[cfg(not(unix))]
pub async fn terminal_closed() {
    std::future::pending().await
}
