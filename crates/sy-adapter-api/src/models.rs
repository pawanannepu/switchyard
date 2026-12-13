//! Reading what an agent's model command printed, shared by the adapters.

use std::collections::HashSet;

use crate::{AgentModel, ProbeOutcome, ProbeResult};

/// Longest failure text passed on, in characters.
const REASON_CHARS: usize = 300;

/// The command's stdout when it exited 0, else why there is none: in the
/// agent's own words when it printed some.
pub fn model_answer(result: &ProbeResult) -> Result<&[u8], String> {
    let program = &result.probe.program;
    match &result.outcome {
        ProbeOutcome::Exited(exit) if exit.code == Some(0) => Ok(&result.stdout),
        ProbeOutcome::Exited(_) => Err(reason(&result.stderr)
            .or_else(|| reason(&result.stdout))
            .unwrap_or_else(|| format!("{program} failed without saying why"))),
        ProbeOutcome::TimedOut => Err(format!("{program} took too long to answer")),
        ProbeOutcome::NotFound => Err(format!("{program} was not found on your PATH")),
        ProbeOutcome::Refused => Err(format!("{program} is not a program this agent may run")),
        ProbeOutcome::SpawnError(err) => Err(format!("{program} could not start: {err}")),
    }
}

/// The line that says what went wrong: the first one that mentions an error,
/// else the last one with text.
fn reason(output: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(output);
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .iter()
        .find(|l| l.to_lowercase().contains("error"))
        .or(lines.last())
        .map(|l| l.chars().take(REASON_CHARS).collect())
}

/// The models with repeated ids dropped (the first one stays), in order.
pub fn unique_models(models: impl IntoIterator<Item = AgentModel>) -> Vec<AgentModel> {
    let mut seen = HashSet::new();
    models
        .into_iter()
        .filter(|m| seen.insert(m.id.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExitInfo, Probe};

    fn result(outcome: ProbeOutcome, stdout: &str, stderr: &str) -> ProbeResult {
        ProbeResult {
            probe: Probe {
                program: "agent".into(),
                args: Vec::new(),
                timeout_ms: 0,
            },
            outcome,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    fn exited(code: i32) -> ProbeOutcome {
        ProbeOutcome::Exited(ExitInfo {
            code: Some(code),
            signal: None,
        })
    }

    #[test]
    fn a_failure_should_give_the_agents_own_words() {
        assert_eq!(
            [
                model_answer(&result(exited(0), "a\n", "warning")),
                model_answer(&result(
                    exited(1),
                    "",
                    "starting\nError: \u{7}sign in\n  at x.js:1\n"
                )),
                model_answer(&result(exited(1), "no such command\n\n", "")),
                model_answer(&result(exited(1), "", "")),
                model_answer(&result(ProbeOutcome::TimedOut, "a\n", "")),
                model_answer(&result(ProbeOutcome::NotFound, "", "")),
            ],
            [
                Ok(b"a\n".as_slice()),
                Err("Error: sign in".to_owned()),
                Err("no such command".to_owned()),
                Err("agent failed without saying why".to_owned()),
                Err("agent took too long to answer".to_owned()),
                Err("agent was not found on your PATH".to_owned()),
            ]
        );
    }
}
