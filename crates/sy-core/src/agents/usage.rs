//! What a run used (spec 0023), added up from the record its agent keeps of
//! the session. The record is read again from its start each time: agents
//! rewrite entries, and a session may go back to before the run.

use std::sync::Arc;

use sy_adapter_api::{AgentAdapter, SessionRecord, UsageReport};

use super::ports::SessionRecords;

/// Most session files of one run that count: an agent that starts a new
/// session (`/clear`) also starts a new file.
const MAX_RECORDS: usize = 50;
/// How long (ms) after a turn's end the record has its last answer.
const WRITTEN_MS: i64 = 1000;
/// How often (ms) a working agent's record is read.
const EVERY_MS: i64 = 30_000;

/// Counts one run.
pub(super) struct Counter {
    adapter: Arc<dyn AgentAdapter>,
    records: Arc<dyn SessionRecords>,
    files: Vec<SessionRecord>,
    /// The run's start, Unix ms.
    since: i64,
    /// When to read next, Unix ms.
    due: Option<i64>,
}

impl Counter {
    pub(super) fn new(
        adapter: Arc<dyn AgentAdapter>,
        records: Arc<dyn SessionRecords>,
        since: i64,
    ) -> Self {
        Self {
            adapter,
            records,
            files: Vec::new(),
            since,
            due: None,
        }
    }

    /// The agent named its record.
    pub(super) fn add(&mut self, record: SessionRecord, now_ms: i64) {
        if self.files.contains(&record) || self.files.len() >= MAX_RECORDS {
            return;
        }
        self.files.push(record);
        self.soon(now_ms);
    }

    /// Something worth counting happened.
    pub(super) fn soon(&mut self, now_ms: i64) {
        let at = now_ms.saturating_add(WRITTEN_MS);
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
    }

    /// Whether to count now. While the agent `works`, it comes due again.
    pub(super) fn take_due(&mut self, now_ms: i64, works: bool) -> bool {
        let due = self.due.is_some_and(|at| now_ms >= at);
        if due {
            self.due = None;
        }
        if works && self.due.is_none() {
            self.due = Some(now_ms.saturating_add(EVERY_MS));
        }
        due
    }

    /// Reads the record on a blocking thread. `None` when there is none yet.
    pub(super) fn count(&self) -> impl Future<Output = Option<UsageReport>> + Send + 'static {
        let reader = (!self.files.is_empty())
            .then(|| self.adapter.record_reader(self.since))
            .flatten();
        let (files, records) = (self.files.clone(), Arc::clone(&self.records));
        async move {
            let mut reader = reader?;
            let read = tokio::task::spawn_blocking(move || {
                let mut found = false;
                for file in &files {
                    match records.read(file, &mut |line| reader.line(line)) {
                        Ok(()) => found = true,
                        Err(err) => {
                            tracing::debug!(err = %sy_log::chain(&err), "could not read a session's record");
                        }
                    }
                }
                found.then(|| reader.usage())
            });
            read.await.ok().flatten()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoRecords;

    impl SessionRecords for NoRecords {
        fn read(&self, _: &SessionRecord, _: &mut dyn FnMut(&str)) -> std::io::Result<()> {
            Err(std::io::ErrorKind::NotFound.into())
        }
    }

    struct NoAgent;

    impl AgentAdapter for NoAgent {
        fn id(&self) -> &str {
            "none"
        }
        fn display_name(&self) -> &str {
            "None"
        }
        fn capabilities(&self) -> sy_adapter_api::Capabilities {
            sy_adapter_api::Capabilities {
                launch: false,
                approvals: false,
                resume: false,
                events: false,
                status_source: sy_adapter_api::StatusSource::ExitOnly,
            }
        }
        fn programs(&self) -> Vec<String> {
            Vec::new()
        }
        fn detection_probes(&self) -> Vec<sy_adapter_api::Probe> {
            Vec::new()
        }
        fn interpret_detection(
            &self,
            _: &[sy_adapter_api::ProbeResult],
        ) -> sy_adapter_api::Detection {
            sy_adapter_api::Detection {
                installed: false,
                signed_in: sy_adapter_api::SignedIn::Unknown,
                version: None,
                hint: None,
            }
        }
        fn launch(
            &self,
            _: &sy_adapter_api::LaunchRequest,
        ) -> Result<sy_adapter_api::Launch, sy_adapter_api::AdapterError> {
            Err(sy_adapter_api::AdapterError::Unsupported("none".into()))
        }
    }

    #[test]
    fn it_should_count_soon_after_news_and_now_and_then_while_the_agent_works() {
        let mut counter = Counter::new(Arc::new(NoAgent), Arc::new(NoRecords), 0);
        assert!(!counter.take_due(0, false), "nothing happened yet");
        counter.soon(0);
        counter.soon(500);
        let due: Vec<i64> = (0..80)
            .map(|s| s * 1000)
            .filter(|now| counter.take_due(*now, *now < 60_000))
            .collect();
        // At the news, every 30 s of work, and once more for the work after that.
        assert_eq!(due, [1000, 31_000, 61_000]);
    }
}
