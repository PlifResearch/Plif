use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const STEADY_ANSWERS: usize = 5;
const FORGET_ABOVE: usize = 32;
const SMALLEST_GAP: Duration = Duration::from_millis(500);
const LARGEST_GAP: Duration = Duration::from_secs(20);
const NO_GAP: Duration = Duration::from_millis(100);

#[derive(Debug, PartialEq, Eq)]
enum Admission {
    Now,
    At(Instant),
    WhenFreed,
}

#[derive(Debug, Default)]
struct Pace {
    running: usize,
    waiting_in_front: usize,
    allowed: Option<usize>,
    steady: usize,
    gap: Duration,
    last_start: Option<Instant>,
    last_refusal: Option<Instant>,
    closed_until: Option<Instant>,
}

impl Pace {
    fn admit(&mut self, background: bool, now: Instant) -> Admission {
        let full = self.allowed.is_some_and(|allowed| self.running >= allowed);
        if full || (background && self.waiting_in_front > 0) {
            return Admission::WhenFreed;
        }
        let spaced = self.last_start.map(|start| start + self.gap);
        if let Some(opens) = spaced.max(self.closed_until).filter(|opens| *opens > now) {
            return Admission::At(opens);
        }
        self.running += 1;
        self.last_start = Some(now);
        Admission::Now
    }

    fn accepted(&mut self) {
        self.gap = self.gap.mul_f64(0.9);
        if self.gap < NO_GAP {
            self.gap = Duration::ZERO;
        }
        self.steady += 1;
        if self.steady >= STEADY_ANSWERS {
            self.steady = 0;
            self.allowed = self
                .allowed
                .map(|allowed| allowed + 1)
                .filter(|allowed| *allowed < FORGET_ABOVE);
        }
    }

    fn refused(&mut self, started: Instant, now: Instant, delay: Duration) {
        let others = self.running.saturating_sub(1);
        let allowed = self.allowed.unwrap_or(usize::MAX);
        self.allowed = Some(allowed.min(others).max(1));
        self.steady = 0;
        if self.last_refusal.is_none_or(|last| started >= last) {
            self.gap = (self.gap * 2).clamp(SMALLEST_GAP, LARGEST_GAP);
            self.last_refusal = Some(now);
        }
        self.closed_until = self.closed_until.max(Some(now + delay));
    }
}

#[derive(Debug, Default)]
pub(crate) struct Limiter {
    pace: Mutex<Pace>,
    changed: Notify,
}

impl Limiter {
    pub(crate) fn shared(base_url: &str, api_key: &str) -> Arc<Self> {
        static ALL: OnceLock<Mutex<HashMap<u64, Weak<Limiter>>>> = OnceLock::new();
        let mut hasher = DefaultHasher::new();
        (base_url.trim_end_matches('/'), api_key).hash(&mut hasher);
        let account = hasher.finish();
        let mut all = ALL
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(limiter) = all.get(&account).and_then(Weak::upgrade) {
            return limiter;
        }
        all.retain(|_, limiter| limiter.strong_count() > 0);
        let limiter = Arc::new(Self::default());
        all.insert(account, Arc::downgrade(&limiter));
        limiter
    }

    pub(crate) async fn enter(
        self: &Arc<Self>,
        background: bool,
        held: &AtomicBool,
        cancel: &CancellationToken,
    ) -> Option<Pass> {
        let _place = (!background).then(|| InFront::of(self));
        let pass = loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let now = Instant::now();
            let opens = match self.pace().admit(background, now) {
                Admission::Now => {
                    break Some(Pass {
                        limiter: Arc::clone(self),
                        started: now,
                    });
                }
                Admission::At(opens) => Some(opens),
                Admission::WhenFreed => None,
            };
            held.store(true, Ordering::Relaxed);
            tokio::select! {
                () = changed => {}
                () = opening(opens) => {}
                () = cancel.cancelled() => break None,
            }
        };
        held.store(false, Ordering::Relaxed);
        pass
    }

    fn pace(&self) -> MutexGuard<'_, Pace> {
        self.pace.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

async fn opening(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

struct InFront(Arc<Limiter>);

impl InFront {
    fn of(limiter: &Arc<Limiter>) -> Self {
        limiter.pace().waiting_in_front += 1;
        Self(Arc::clone(limiter))
    }
}

impl Drop for InFront {
    fn drop(&mut self) {
        self.0.pace().waiting_in_front -= 1;
        self.0.changed.notify_waiters();
    }
}

#[derive(Debug)]
pub(crate) struct Pass {
    limiter: Arc<Limiter>,
    started: Instant,
}

impl Pass {
    pub(crate) fn accepted(&self) {
        self.limiter.pace().accepted();
    }

    pub(crate) fn refused(&self, delay: Duration) {
        self.limiter
            .pace()
            .refused(self.started, Instant::now(), delay);
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        self.limiter.pace().running -= 1;
        self.limiter.changed.notify_waiters();
    }
}

#[cfg(test)]
#[path = "limiter_tests.rs"]
mod tests;
