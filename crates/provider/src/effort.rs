use std::sync::atomic::{AtomicUsize, Ordering};

use crate::client::ProviderConfig;
use crate::error::ProviderError;

pub const PLIF_EFFORT: &str = "plif";
const LADDER: [&str; 3] = ["max", "xhigh", "high"];

pub fn is_plif_effort(effort: &str) -> bool {
    effort.trim().eq_ignore_ascii_case(PLIF_EFFORT)
}

#[derive(Debug, Default)]
pub(crate) struct Strongest {
    refused: AtomicUsize,
}

impl Strongest {
    pub(crate) fn effort<'a>(&self, config: &'a ProviderConfig) -> Option<&'a str> {
        let chosen = config.reasoning_effort.as_deref()?;
        if !is_plif_effort(chosen) {
            return Some(chosen);
        }
        configured(config).or_else(|| LADDER.get(self.refused.load(Ordering::Relaxed)).copied())
    }

    pub(crate) fn steps_down(
        &self,
        config: &ProviderConfig,
        sent: Option<&str>,
        error: &ProviderError,
    ) -> bool {
        let ProviderError::Rejected {
            status: 400 | 422,
            message,
        } = error
        else {
            return false;
        };
        let asked_for_most = config
            .reasoning_effort
            .as_deref()
            .is_some_and(is_plif_effort);
        if !asked_for_most || configured(config).is_some() {
            return false;
        }
        let message = message.to_ascii_lowercase();
        if !message.contains("effort") && !message.contains("reasoning") {
            return false;
        }
        let Some(at) = sent.and_then(|sent| LADDER.iter().position(|level| *level == sent)) else {
            return false;
        };
        self.refused.fetch_max(at + 1, Ordering::Relaxed);
        true
    }
}

fn configured(config: &ProviderConfig) -> Option<&str> {
    config
        .strongest_effort
        .as_deref()
        .map(str::trim)
        .filter(|effort| !effort.is_empty() && !is_plif_effort(effort))
}

#[cfg(test)]
#[path = "effort_tests.rs"]
mod tests;
