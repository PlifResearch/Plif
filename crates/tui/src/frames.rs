use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::Notify;

const COST_SMOOTHING: f64 = 0.2;
const SLOW_FRAME_SHARE: f64 = 0.6;
const FAST_FRAME_SHARE: f64 = 0.3;

pub(crate) struct FrameClock {
    requests: mpsc::Sender<Instant>,
    ticks: Arc<Notify>,
    waiting: bool,
}

impl FrameClock {
    pub(crate) fn start() -> std::io::Result<Self> {
        let (requests, deadlines) = mpsc::channel::<Instant>();
        let ticks = Arc::new(Notify::new());
        let notify = Arc::clone(&ticks);
        thread::Builder::new()
            .name("plif-frames".to_owned())
            .spawn(move || {
                while let Ok(deadline) = deadlines.recv() {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if !remaining.is_zero() {
                        thread::sleep(remaining);
                    }
                    notify.notify_one();
                }
            })?;
        Ok(Self {
            requests,
            ticks,
            waiting: false,
        })
    }

    pub(crate) fn wake_at(&mut self, deadline: Instant) {
        if !self.waiting {
            self.waiting = self.requests.send(deadline).is_ok();
        }
    }

    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting
    }

    pub(crate) async fn tick(&mut self) {
        self.ticks.notified().await;
        self.waiting = false;
    }
}

#[derive(Debug, Default)]
pub(crate) struct Cadence {
    slot: Option<Instant>,
    cost: Option<Duration>,
    halved: bool,
}

impl Cadence {
    pub(crate) fn interval(&self, period: Duration) -> Duration {
        if self.halved { period * 2 } else { period }
    }

    pub(crate) fn next_slot(&self, period: Duration) -> Option<Instant> {
        self.slot.map(|slot| slot + self.interval(period))
    }

    pub(crate) fn record(&mut self, started: Instant, cost: Duration, period: Duration) {
        let interval = self.interval(period);
        self.slot = Some(match self.slot {
            Some(slot) if started.saturating_duration_since(slot) < interval * 2 => slot + interval,
            _ => started,
        });
        let smoothed = match self.cost {
            Some(previous) => previous.mul_f64(1.0 - COST_SMOOTHING) + cost.mul_f64(COST_SMOOTHING),
            None => cost,
        };
        self.cost = Some(smoothed);
        if smoothed > period.mul_f64(SLOW_FRAME_SHARE) {
            self.halved = true;
        } else if smoothed < period.mul_f64(FAST_FRAME_SHARE) {
            self.halved = false;
        }
    }
}

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
