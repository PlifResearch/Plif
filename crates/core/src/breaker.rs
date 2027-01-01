use plif_protocol::{ErrorCode, Part, ToolCall, ToolOutput};
use serde_json::Value;

const TRIP_AFTER: u32 = 4;
const STOP_AFTER: u32 = 6;

#[derive(Debug, Default)]
pub(crate) struct Breaker {
    streak: Option<Streak>,
}

#[derive(Debug)]
struct Streak {
    name: String,
    signature: String,
    failures: u32,
}

impl Breaker {
    pub(crate) fn blocks(&self, call: &ToolCall) -> bool {
        self.streak.as_ref().is_some_and(|streak| {
            streak.failures >= TRIP_AFTER && streak.signature == signature(call)
        })
    }

    pub(crate) fn blocked_output() -> ToolOutput {
        ToolOutput::failure(
            ErrorCode::RepeatedFailure,
            format!("Not run: this exact call already failed {TRIP_AFTER} times in a row."),
            format!(
                "Read the first error again and change the approach, or tell the user what blocks you. After {STOP_AFTER} failures in a row Plif ends the turn."
            ),
        )
    }

    pub(crate) fn record(&mut self, call: &ToolCall, mut output: ToolOutput) -> ToolOutput {
        if !output.is_error {
            self.streak = None;
            return output;
        }
        let signature = signature(call);
        let failures = match self.streak.as_mut() {
            Some(streak) if streak.signature == signature => {
                streak.failures += 1;
                streak.failures
            }
            _ => {
                self.streak = Some(Streak {
                    name: call.name.clone(),
                    signature,
                    failures: 1,
                });
                1
            }
        };
        if failures == TRIP_AFTER {
            output.content.push(Part::text(format!(
                "note[{}]: this exact call has now failed {TRIP_AFTER} times in a row. Plif will not run it again. Change the approach, or tell the user what blocks you.",
                ErrorCode::RepeatedFailure
            )));
        }
        output
    }

    pub(crate) fn stuck_on(&self) -> Option<&str> {
        self.streak
            .as_ref()
            .filter(|streak| streak.failures >= STOP_AFTER)
            .map(|streak| streak.name.as_str())
    }
}

fn signature(call: &ToolCall) -> String {
    let arguments = serde_json::from_str::<Value>(&call.arguments)
        .map(|value| value.to_string())
        .unwrap_or_else(|_| call.arguments.trim().to_owned());
    format!("{}\u{0}{arguments}", call.name)
}

#[cfg(test)]
#[path = "breaker_tests.rs"]
mod tests;
