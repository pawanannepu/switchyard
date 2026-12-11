//! One logging convention for every switchyard process (spec 0005).
//!
//! Default features hold what any crate may use: [`Redacted`] for secret
//! values, [`chain`] for logging an error with all its causes, [`scrub`] (the
//! last line filter every log line passes through) and [`secrets`] (the
//! registry of exact values `scrub` masks).
//!
//! Feature `init` adds the pipeline the binaries start with: [`init`], the
//! [`RotatingFile`] sink, the UTC timer, [`set_detailed`] and the
//! [`testing`] helpers.
//!
//! Never log: environment values, prompts or task input, agent output, process
//! argument lists, file contents, Keychain values, whole RPC params or
//! results, or a panic payload.

mod chain;
mod redacted;
mod scrub;

#[cfg(feature = "init")]
mod pipeline;
#[cfg(feature = "init")]
mod rotate;
#[cfg(feature = "init")]
pub mod testing;

pub use chain::{Chain, chain};
pub use redacted::Redacted;
pub use scrub::{
    EVENT_LIMIT, MaskCounts, Scrubbed, SecretRegistry, cap_event, is_secret_name, scrub, secrets,
    truncate_marked,
};

#[cfg(feature = "init")]
pub use pipeline::{
    Config, DETAILED_TARGETS, InitError, LogGuard, detailed, detailed_filter, format_utc, init,
    set_detailed,
};
#[cfg(feature = "init")]
pub use rotate::{LIMIT_BYTES, RotatingFile};
