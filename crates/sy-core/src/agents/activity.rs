//! What each live run is doing (spec 0032, AC-1): its phase, one line about
//! it, and since when. The run's driver is the only writer; the board, the
//! inbox and notifications read it. Kept in memory, because it only means
//! something while the run is live.

pub use sy_adapter_api::Progress;
use sy_adapter_api::{LiveStatus, WaitReason};

use crate::ids::{RunId, WorkspaceId};
use crate::model::DisplayStatus;

/// What a live run is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Nothing heard from it yet.
    Starting,
    /// Working on a turn.
    Working,
    /// Waiting for your permission.
    Approval,
    /// Waiting for an answer only you can give.
    Question,
    /// Its last turn ended on an error.
    Error,
    /// It finished its turn.
    TurnDone,
    /// It waits, and nothing says why.
    Waiting,
}

impl Phase {
    /// The phase an adapter's status means, with nothing pending.
    pub const fn of(status: LiveStatus) -> Self {
        match status {
            LiveStatus::Running => Self::Working,
            LiveStatus::Waiting(WaitReason::TurnDone) => Self::TurnDone,
            LiveStatus::Waiting(WaitReason::Question) => Self::Question,
            LiveStatus::Waiting(WaitReason::Error) => Self::Error,
            LiveStatus::Waiting(WaitReason::Unknown) => Self::Waiting,
        }
    }
}

/// A live run's phase, with what there is to say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    /// What it is doing.
    pub phase: Phase,
    /// One line: what it runs, asks, is stuck on, or said last.
    pub detail: Option<String>,
    /// When the phase began, Unix ms.
    pub since: i64,
    /// Its approvals that wait for you, questions included.
    pub pending: u32,
    /// How far it is through its own task list.
    pub progress: Option<Progress>,
    /// You paused it.
    pub paused: bool,
}

impl Activity {
    /// A run that just started.
    pub const fn starting(now: i64) -> Self {
        Self {
            phase: Phase::Starting,
            detail: None,
            since: now,
            pending: 0,
            progress: None,
            paused: false,
        }
    }

    /// The status people see for a workspace whose agent does this.
    pub const fn display(&self) -> DisplayStatus {
        if self.paused {
            return DisplayStatus::Paused;
        }
        match self.phase {
            Phase::Starting => DisplayStatus::Starting,
            Phase::Working => DisplayStatus::Running,
            Phase::Approval => DisplayStatus::NeedsApproval,
            Phase::Question => DisplayStatus::NeedsAnswer,
            Phase::Error => DisplayStatus::AgentError,
            Phase::TurnDone => DisplayStatus::TurnDone,
            Phase::Waiting => DisplayStatus::WaitingInput,
        }
    }
}

/// A live run's activity changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityNotice {
    /// The run.
    pub run: RunId,
    /// Its workspace.
    pub workspace: WorkspaceId,
    /// The phase before.
    pub from: Phase,
    /// What it does now.
    pub activity: Activity,
}
