use std::time::Duration;

const MIN_RATE: f64 = 60.0;
const MAX_RATE: f64 = 500.0;
const TARGET_LAG_SECS: f64 = 0.25;
const MAX_LAG_SECS: f64 = 3.0;
const MAX_STEP: Duration = Duration::from_millis(50);

#[derive(Debug, Default)]
pub(crate) struct Pacer {
    carry: f64,
    catch_up: f64,
}

impl Pacer {
    pub(crate) fn step(&mut self, backlog: usize, elapsed: Duration) -> usize {
        if backlog == 0 {
            self.carry = 0.0;
            self.catch_up = 0.0;
            return 0;
        }
        let pending = backlog as f64;
        if pending > MAX_RATE * MAX_LAG_SECS {
            self.catch_up = self.catch_up.max(pending / MAX_LAG_SECS);
        } else if pending < MAX_RATE * TARGET_LAG_SECS {
            self.catch_up = 0.0;
        }
        let rate = (pending / TARGET_LAG_SECS)
            .clamp(MIN_RATE, MAX_RATE)
            .max(self.catch_up);
        self.carry += rate * elapsed.min(MAX_STEP).as_secs_f64();
        let whole = self.carry.floor();
        self.carry -= whole;
        (whole as usize).min(backlog)
    }
}

#[cfg(test)]
#[path = "pacer_tests.rs"]
mod tests;
