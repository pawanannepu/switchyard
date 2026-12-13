//! The one interface every agent plugs into (spec 0003).
//!
//! An adapter is a pure translator. [`AgentAdapter`] describes an agent
//! (its programs, its detection probes) and turns a [`LaunchRequest`] into a
//! [`LaunchPlan`] plus a per run [`RunDecoder`]. The decoder turns what the
//! engine saw (terminal output, hook calls, ticks, the exit) into
//! [`Report`]s. The engine does every bit of I/O: it spawns the processes,
//! writes the files and owns the sockets. Nothing in this crate, or in any
//! adapter, opens a file, starts a process, reads the environment or touches
//! the network, which is what makes "an adapter never reads login tokens"
//! true by construction (and checked by `pnpm boundaries:check`).
//!
//! Adding an agent touches `crates/sy-adapters/<name>/` plus one
//! registration line in `sy-daemon`, and nothing in `sy-core`.

mod b64;
mod contract;
mod hook;
mod models;
mod retry;
mod scanner;
mod tally;
mod text;

pub use contract::*;
pub use hook::{HookCommand, hook_command, shell_quote};
pub use models::{model_answer, unique_models};
pub use retry::{Attempt, Retries};
pub use scanner::OutputScanner;
/// The JSON library the contract's types use (`LaunchRequest::options`,
/// `ApprovalRequest::raw`), re-exported so callers build those values with
/// the same version.
pub use serde_json;
pub use tally::{Tally, Tokens};
pub use text::{
    clean_diff, cut_text, one_line, relative_to, replacement_diff, str_at, type_message, utc_ms,
};

/// The contract version this crate defines. Bumped on any breaking change to
/// the traits or types below.
pub const CONTRACT_VERSION: u32 = 3;

/// Placeholder for the engine socket in agent options (spec 0028).
pub const SIGNAL_SOCKET_PLACEHOLDER: &str = "{{switchyard.signal_socket}}";
/// Placeholder for the run's signal token in agent options (spec 0028).
pub const SIGNAL_TOKEN_PLACEHOLDER: &str = "{{switchyard.signal_token}}";

/// The options with the signal placeholders filled in for this run, so an
/// MCP server switchyard adds can reach the engine as this run.
pub fn with_signal(options: &serde_json::Value, endpoint: &SignalEndpoint) -> serde_json::Value {
    use serde_json::Value;
    match options {
        Value::String(s) if s == SIGNAL_SOCKET_PLACEHOLDER => {
            Value::String(endpoint.socket.clone())
        }
        Value::String(s) if s == SIGNAL_TOKEN_PLACEHOLDER => Value::String(endpoint.token.clone()),
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| with_signal(v, endpoint)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), with_signal(v, endpoint)))
                .collect(),
        ),
        other => other.clone(),
    }
}
