//! Adding up usage per model answer (spec 0023).

use std::collections::HashMap;

use crate::UsageReport;

/// The tokens of each answer of a run. Agents write an answer's record
/// several times while it comes in; only the last one counts.
#[derive(Debug, Clone, Default)]
pub struct Tally {
    answers: HashMap<String, Tokens>,
}

/// The tokens of one answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    /// Input that didn't come from a cache.
    pub input: u64,
    /// Output, what it thought included.
    pub output: u64,
    /// Read from a cache.
    pub cache_read: u64,
    /// Written to a cache.
    pub cache_write: u64,
}

impl Tally {
    /// The answer `id` took these tokens.
    pub fn set(&mut self, id: &str, tokens: Tokens) {
        self.answers.insert(id.to_owned(), tokens);
    }

    /// All answers together.
    pub fn total(&self) -> Tokens {
        self.answers
            .values()
            .copied()
            .fold(Tokens::default(), Tokens::plus)
    }
}

impl Tokens {
    /// Both together.
    #[must_use]
    pub const fn plus(self, more: Self) -> Self {
        Self {
            input: self.input.saturating_add(more.input),
            output: self.output.saturating_add(more.output),
            cache_read: self.cache_read.saturating_add(more.cache_read),
            cache_write: self.cache_write.saturating_add(more.cache_write),
        }
    }

    /// What was added since `before`. A count that went down began again.
    #[must_use]
    pub const fn since(self, before: Self) -> Self {
        if self.input < before.input
            || self.output < before.output
            || self.cache_read < before.cache_read
            || self.cache_write < before.cache_write
        {
            return self;
        }
        Self {
            input: self.input - before.input,
            output: self.output - before.output,
            cache_read: self.cache_read - before.cache_read,
            cache_write: self.cache_write - before.cache_write,
        }
    }
}

impl From<Tokens> for UsageReport {
    /// Every token count known, no cost.
    fn from(t: Tokens) -> Self {
        Self {
            input_tokens: Some(t.input),
            output_tokens: Some(t.output),
            cache_read_tokens: Some(t.cache_read),
            cache_write_tokens: Some(t.cache_write),
            ..Self::default()
        }
    }
}
