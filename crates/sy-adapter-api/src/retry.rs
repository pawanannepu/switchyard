//! Telling that an agent tries a failed request again.

use crate::{LiveStatus, Report, WaitReason, one_line};

/// Between two attempts the notice is off the screen for a moment (ms).
const GAP_MS: i64 = 1500;

/// One more attempt at a failed request, as an agent's screen tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    detail: String,
    /// Trying again is no use: only you can fix what is wrong.
    stuck: bool,
}

impl Attempt {
    /// The `nth` attempt of at most `of`, after the request failed for `why`.
    pub fn new(why: &str, nth: u32, of: u32) -> Self {
        Self {
            detail: format!("{} · trying again ({nth} of {of})", one_line(why, 160)),
            stuck: only_you_can_fix(why),
        }
    }
}

/// A key that is no longer valid, or an account that can't pay or may not do
/// this: HTTP 401, 402 and 403. Everything else may pass by itself.
fn only_you_can_fix(why: &str) -> bool {
    why.split(|c: char| !c.is_alphanumeric())
        .any(|word| matches!(word, "401" | "402" | "403"))
}

/// An agent can try a failed request again for minutes, and some say so only
/// on their screen. This turns what is on it into news: once per attempt, and
/// once when it is over. Where trying again is no use, you hear of it at the
/// first attempt and not after the last one.
#[derive(Debug, Default)]
pub struct Retries {
    told: Option<Attempt>,
    gone_since: Option<i64>,
}

impl Retries {
    /// None told yet.
    pub const fn new() -> Self {
        Self {
            told: None,
            gone_since: None,
        }
    }

    /// The agent tries something again that only you can fix.
    pub fn stuck(&self) -> bool {
        self.told.as_ref().is_some_and(|a| a.stuck)
    }

    /// What the screen says now. Returns what to report, if it is news.
    pub fn see(&mut self, attempt: Option<Attempt>, now_ms: i64) -> Vec<Report> {
        let was_stuck = self.stuck();
        let Some(attempt) = attempt else {
            if self.told.is_none() {
                return Vec::new();
            }
            let since = *self.gone_since.get_or_insert(now_ms);
            if now_ms - since < GAP_MS {
                return Vec::new();
            }
            self.over();
            let goes_on = was_stuck.then_some(Report::Status(LiveStatus::Running));
            return goes_on
                .into_iter()
                .chain([Report::Detail(String::new())])
                .collect();
        };
        self.gone_since = None;
        if self.told.as_ref() == Some(&attempt) {
            return Vec::new();
        }
        let status = (attempt.stuck != was_stuck).then_some(if attempt.stuck {
            LiveStatus::Waiting(WaitReason::Error)
        } else {
            LiveStatus::Running
        });
        let detail = Report::Detail(attempt.detail.clone());
        self.told = Some(attempt);
        status
            .map(Report::Status)
            .into_iter()
            .chain([detail])
            .collect()
    }

    /// Something newer was reported, so there is nothing left to take back.
    pub fn over(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNNING: Report = Report::Status(LiveStatus::Running);
    const STUCK: Report = Report::Status(LiveStatus::Waiting(WaitReason::Error));

    fn told(text: &str) -> Report {
        Report::Detail(text.to_owned())
    }

    #[test]
    fn each_attempt_should_be_told_once_and_a_short_gap_not_at_all() {
        let mut r = Retries::new();
        let attempt = |n| Some(Attempt::new("529 Overloaded", n, 10));
        assert_eq!(r.see(None, 0), []);
        assert_eq!(
            r.see(attempt(1), 0),
            [told("529 Overloaded · trying again (1 of 10)")]
        );
        assert_eq!(r.see(attempt(1), 500), []);
        assert_eq!(r.see(None, 600), [], "the next attempt is on its way");
        assert_eq!(
            r.see(attempt(2), 900),
            [told("529 Overloaded · trying again (2 of 10)")]
        );
        assert_eq!(r.see(None, 1_000), []);
        assert_eq!(r.see(None, 1_000 + GAP_MS), [told("")]);
        assert_eq!(r.see(None, 9_000), []);
    }

    #[test]
    fn what_only_you_can_fix_should_need_you_at_once_and_stop_when_it_works_again() {
        let mut r = Retries::new();
        // Claude names the reason only from its third attempt on.
        assert_eq!(
            r.see(Some(Attempt::new("API error", 1, 10)), 0),
            [told("API error · trying again (1 of 10)")]
        );
        assert!(!r.stuck());
        let attempt = |n| Some(Attempt::new("401 Invalid key", n, 10));
        assert_eq!(
            r.see(attempt(3), 100),
            [STUCK, told("401 Invalid key · trying again (3 of 10)")]
        );
        assert_eq!(
            r.see(attempt(4), 200),
            [told("401 Invalid key · trying again (4 of 10)")]
        );
        assert!(r.stuck());
        assert_eq!(r.see(None, 300), []);
        assert_eq!(r.see(None, 300 + GAP_MS), [RUNNING, told("")]);
        assert!(!r.stuck());
    }

    #[test]
    fn only_a_refusal_should_count_as_yours_to_fix() {
        for why in [
            "401 Unauthorized: Key expired.",
            "API Error: 403 Forbidden",
            "Unexpected status 402",
        ] {
            assert!(only_you_can_fix(why), "{why}");
        }
        for why in [
            "Connection lost",
            "429 Too many requests",
            "503",
            "port 14010",
        ] {
            assert!(!only_you_can_fix(why), "{why}");
        }
    }
}
