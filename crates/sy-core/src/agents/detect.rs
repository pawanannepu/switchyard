//! Detection (spec 0003, AC-2, AC-3): which agents are installed and signed
//! in, asked of each CLI through its adapter's probes, never by reading its
//! files. Results live in memory only.
//!
//! A pass runs every adapter's probes, in registration order. At most one
//! pass is in flight: [`Detector::detect`] joins a running pass instead of
//! starting another, and returns when it ends.
//!
//! [`Detector::models`] asks one agent which models it can use, the same
//! way: its own CLI answers, and nothing is remembered.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sy_adapter_api::{
    AgentAdapter, AgentModel, Capabilities, Detection, Probe, ProbeOutcome, ProbeResult,
};
use tokio::sync::watch;

use super::launch::{AllowedProgram, allowed_program};
use super::ports::{
    LoginEnv, LoginEnvSnapshot, MODEL_OUTPUT_BYTES, PROBE_OUTPUT_BYTES, ProbeRequest,
    ProcessRunner, RuntimeDir,
};
use crate::adapters::AdapterRegistry;
use crate::ports::Clock;

/// The longest a probe may run; an adapter may ask for less.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest a model query may run; an adapter may ask for less. Longer
/// than a probe's: an agent may refresh its list over the network first.
pub const MODELS_TIMEOUT: Duration = Duration::from_secs(30);

/// What one agent said about its models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelList {
    /// The models it can use now, in its own order.
    pub models: Vec<AgentModel>,
    /// Why there is no list, in one line for people.
    pub problem: Option<String>,
    /// Whether a launch passes a chosen model on.
    pub takes_model: bool,
}

/// How one command runs.
struct Limits<'a> {
    stdin: &'a [u8],
    longest: Duration,
    output_bytes: usize,
}

/// One adapter's last detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectionInfo {
    /// What the adapter made of its probes.
    pub detection: Detection,
    /// The first probe's resolved program path, when it resolved.
    pub path: Option<String>,
    /// When the pass ended, Unix ms UTC.
    pub checked_at: i64,
}

/// An adapter as `agent.list` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInfo {
    /// Its id.
    pub id: String,
    /// Its name for people.
    pub display_name: String,
    /// What it can do.
    pub capabilities: Capabilities,
    /// Its last detection; `None` until the first pass ends.
    pub detection: Option<DetectionInfo>,
}

/// What [`Detector`] is built from.
pub struct DetectorDeps {
    /// Every adapter.
    pub adapters: AdapterRegistry,
    /// Runs the probes.
    pub runner: Arc<dyn ProcessRunner>,
    /// The environment probes run with.
    pub login: Arc<dyn LoginEnv>,
    /// Gives the probes' working directory.
    pub runtime: Arc<dyn RuntimeDir>,
    /// The time source.
    pub clock: Arc<dyn Clock>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Detection passes and their last results.
pub struct Detector {
    deps: DetectorDeps,
    results: Mutex<HashMap<String, DetectionInfo>>,
    /// Set while a pass runs; it turns true when that pass ends.
    in_flight: Mutex<Option<watch::Receiver<bool>>>,
}

impl Detector {
    /// The detection use case.
    pub fn new(deps: DetectorDeps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            results: Mutex::new(HashMap::new()),
            in_flight: Mutex::new(None),
        })
    }

    /// Every adapter, in registration order, with its last detection.
    pub fn list(&self) -> Vec<AgentInfo> {
        let results = lock(&self.results);
        self.deps
            .adapters
            .all()
            .iter()
            .map(|a| AgentInfo {
                id: a.id().to_owned(),
                display_name: a.display_name().to_owned(),
                capabilities: a.capabilities(),
                detection: results.get(a.id()).cloned(),
            })
            .collect()
    }

    /// Run a pass, or join the one in flight, and return when it ends.
    pub async fn detect(self: &Arc<Self>) {
        let mut done = self.start();
        let _ = done.wait_for(|ended| *ended).await;
    }

    /// Start a pass in the background (or join the one in flight).
    pub fn spawn(self: &Arc<Self>) {
        drop(self.start());
    }

    fn start(self: &Arc<Self>) -> watch::Receiver<bool> {
        let mut in_flight = lock(&self.in_flight);
        if let Some(done) = in_flight.as_ref() {
            return done.clone();
        }
        let (tx, rx) = watch::channel(false);
        *in_flight = Some(rx.clone());
        let this = Arc::clone(self);
        tokio::spawn(async move {
            this.pass().await;
            *lock(&this.in_flight) = None;
            let _ = tx.send(true);
        });
        rx
    }

    /// Ask the agent's CLI which models it can use now. `extra_env` is set on
    /// top of the login environment (a project's variables, which its runs
    /// get too). `None` when no adapter has this id.
    pub async fn models(
        &self,
        agent_id: &str,
        extra_env: Vec<(String, String)>,
    ) -> Option<ModelList> {
        let adapter = self.deps.adapters.get(agent_id)?;
        let answer = |models, problem| ModelList {
            models,
            problem,
            takes_model: adapter.takes_model(),
        };
        let Some(query) = adapter.model_query(&self.deps.runtime.root()) else {
            let name = adapter.display_name();
            return Some(answer(
                Vec::new(),
                Some(format!("{name} has no command that lists its models")),
            ));
        };
        let env = self.deps.login.snapshot().await;
        let resolved = self
            .resolve(adapter.as_ref(), &env, &query.probe.program)
            .await;
        let mut vars = env.exposed();
        vars.retain(|(k, _)| !extra_env.iter().any(|(name, _)| name == k));
        vars.extend(extra_env);
        let result = self
            .run(
                query.probe,
                resolved,
                vars,
                Limits {
                    stdin: &query.stdin,
                    longest: MODELS_TIMEOUT,
                    output_bytes: MODEL_OUTPUT_BYTES,
                },
            )
            .await;
        Some(match adapter.interpret_models(&result) {
            Ok(models) if models.is_empty() => answer(
                models,
                Some(format!("{} listed no models", adapter.display_name())),
            ),
            Ok(models) => answer(models, None),
            Err(problem) => {
                // The reason is the agent's own text: shown to you, never logged.
                tracing::info!(agent = agent_id, "the agent gave no model list");
                answer(Vec::new(), Some(problem))
            }
        })
    }

    async fn pass(&self) {
        let env = self.deps.login.snapshot().await;
        let mut found = HashMap::new();
        for adapter in self.deps.adapters.all() {
            let (results, path) = self.probe(adapter.as_ref(), &env).await;
            found.insert(
                adapter.id().to_owned(),
                DetectionInfo {
                    detection: adapter.interpret_detection(&results),
                    path,
                    checked_at: 0,
                },
            );
        }
        let now = self.deps.clock.now_ms();
        let mut results = lock(&self.results);
        for (id, mut info) in found {
            info.checked_at = now;
            results.insert(id, info);
        }
    }

    /// Run an adapter's probes. Returns their results and the first one's path.
    async fn probe(
        &self,
        adapter: &dyn AgentAdapter,
        env: &Arc<LoginEnvSnapshot>,
    ) -> (Vec<ProbeResult>, Option<String>) {
        let mut results = Vec::new();
        let mut first_path = None;
        for (i, probe) in adapter.detection_probes().into_iter().enumerate() {
            let resolved = self.resolve(adapter, env, &probe.program).await;
            if i == 0 {
                first_path = resolved.as_ref().ok().cloned();
            }
            let limits = Limits {
                stdin: &[],
                longest: PROBE_TIMEOUT,
                output_bytes: PROBE_OUTPUT_BYTES,
            };
            let result = self.run(probe, resolved, env.exposed(), limits).await;
            if matches!(result.outcome, ProbeOutcome::TimedOut) {
                tracing::warn!(agent = adapter.id(), "a detection probe timed out");
            }
            results.push(result);
        }
        (results, first_path)
    }

    /// The path of a program the adapter may run, or why there is none.
    async fn resolve(
        &self,
        adapter: &dyn AgentAdapter,
        env: &Arc<LoginEnvSnapshot>,
        program: &str,
    ) -> Result<String, ProbeOutcome> {
        match allowed_program(&adapter.programs(), program) {
            None => {
                tracing::warn!(
                    agent = adapter.id(),
                    "refused a probe of a program the adapter did not list"
                );
                Err(ProbeOutcome::Refused)
            }
            Some(AllowedProgram::Absolute(path)) => Ok(path),
            Some(AllowedProgram::Bare(name)) => {
                let (login, env) = (Arc::clone(&self.deps.login), Arc::clone(env));
                tokio::task::spawn_blocking(move || login.resolve(&env, &name))
                    .await
                    .ok()
                    .flatten()
                    .ok_or(ProbeOutcome::NotFound)
            }
        }
    }

    /// Run `probe` at its resolved path, or report why it has none.
    async fn run(
        &self,
        probe: Probe,
        resolved: Result<String, ProbeOutcome>,
        mut vars: Vec<(String, String)>,
        limits: Limits<'_>,
    ) -> ProbeResult {
        let silent = |probe, outcome| ProbeResult {
            probe,
            outcome,
            stdout: Vec::new(),
            stderr: Vec::new(),
        };
        let program = match resolved {
            Ok(program) => program,
            Err(outcome) => return silent(probe, outcome),
        };
        vars.retain(|(k, _)| k != "NO_COLOR" && k != "TERM");
        vars.push(("NO_COLOR".into(), "1".into()));
        vars.push(("TERM".into(), "dumb".into()));
        let timeout = match probe.timeout_ms {
            0 => limits.longest,
            ms => Duration::from_millis(ms.into()).min(limits.longest),
        };
        let req = ProbeRequest {
            program,
            args: probe.args.clone(),
            cwd: self.deps.runtime.root(),
            env: vars,
            stdin: limits.stdin.to_vec(),
            timeout,
            output_bytes: limits.output_bytes,
        };
        let runner = Arc::clone(&self.deps.runner);
        match tokio::task::spawn_blocking(move || runner.run(req)).await {
            Ok(run) => ProbeResult {
                probe,
                outcome: run.outcome,
                stdout: run.stdout,
                stderr: run.stderr,
            },
            Err(e) => silent(probe, ProbeOutcome::SpawnError(e.to_string())),
        }
    }
}
