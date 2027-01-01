use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use plif_protocol::{Event, Interaction, Reply};
use tokio::sync::{Mutex, mpsc, watch};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub(crate) struct Desk {
    events: mpsc::Sender<Event>,
    approvals: watch::Receiver<(u64, bool)>,
    replies: watch::Receiver<(u64, Reply)>,
    ids: Arc<AtomicU64>,
    one_at_a_time: Arc<Mutex<()>>,
}

pub(crate) struct Request {
    pub(crate) call_id: Option<String>,
    pub(crate) name: String,
    pub(crate) arguments: String,
    pub(crate) reason: Option<String>,
}

impl Desk {
    pub(crate) fn new(
        events: mpsc::Sender<Event>,
        approvals: watch::Receiver<(u64, bool)>,
        replies: watch::Receiver<(u64, Reply)>,
    ) -> Self {
        Self {
            events,
            approvals,
            replies,
            ids: Arc::new(AtomicU64::new(1)),
            one_at_a_time: Arc::default(),
        }
    }

    pub(crate) async fn tell(&self, event: Event) {
        let _ = self.events.send(event).await;
    }

    pub(crate) async fn approve(&self, request: Request, cancel: &CancellationToken) -> bool {
        let ask = async {
            let _turn = self.one_at_a_time.lock().await;
            let id = self.ids.fetch_add(1, Ordering::Relaxed);
            let mut approvals = self.approvals.clone();
            self.tell(Event::ApprovalRequested {
                id,
                call_id: request.call_id,
                name: request.name,
                arguments: request.arguments,
                reason: request.reason,
            })
            .await;
            approvals
                .wait_for(|(key, _)| *key == id)
                .await
                .is_ok_and(|answer| answer.1)
        };
        tokio::select! {
            () = cancel.cancelled() => false,
            approved = ask => approved,
        }
    }

    pub(crate) async fn interact(&self, request: Interaction, cancel: &CancellationToken) -> Reply {
        let ask = async {
            let _turn = self.one_at_a_time.lock().await;
            let id = self.ids.fetch_add(1, Ordering::Relaxed);
            let mut replies = self.replies.clone();
            self.tell(Event::Interaction { id, request }).await;
            replies
                .wait_for(|(key, _)| *key == id)
                .await
                .map_or(Reply::Cancel, |reply| reply.1.clone())
        };
        tokio::select! {
            () = cancel.cancelled() => Reply::Cancel,
            reply = ask => reply,
        }
    }
}
