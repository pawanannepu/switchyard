//! The run hub: each run's terminal output, saved to its run log, then fanned
//! out to attached clients and drawn on the engine's own terminal model.
//!
//! **Persist before broadcast** (spec 0002, AC-5). A producer's `write` only
//! appends to the run's pending batch. The flusher takes the batch, appends it
//! to the [`RunLog`] at its exact offset, and only then delivers it and draws
//! it on the run's [`TerminalScreen`]. So every byte a client receives is
//! already in `runs/<run_id>.log` at the same offset. Each run has its own
//! flush lock, held across take, append, deliver and draw, so the flusher
//! thread and [`RunHub::remove`] can't interleave one run's chunks.
//!
//! Delivering and drawing a chunk are one step for everyone else (the run's
//! state lock), so a client that attaches gets a drawing that holds exactly
//! the chunks it won't be sent. Delivery comes first: clients see output
//! without waiting for the drawing.
//!
//! Offsets count bytes in a run's whole output (per run, not per client).
//! `attach` returns what draws the terminal as it is now (spec 0032, AC-8)
//! plus `end_offset`, the bytes flushed so far; live chunks then arrive with
//! their starting offset, and a client drops any byte below `end_offset`. That
//! gives no gap and no duplicate even when a chunk straddles the attach point.
//!
//! The producer never waits on a client: `write` takes a short lock, and the
//! blocking append happens on the flusher's own OS thread. A sink that can't
//! keep up answers [`Delivery::Dropped`] and is unsubscribed from that run.
//! Only a program that prints faster than its output can be saved and drawn
//! waits, as it would for any terminal ([`RunWriter::wait_for_room`]).
//!
//! If an append fails (disk full), the run's log is cut back to its last good
//! byte and never appended to again, while its output keeps streaming from
//! memory (AC-13). [`RemovedRun::log_complete`] reports it, and so does
//! [`RunHub::log_failures`], at the moment it happens.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sy_adapter_api::{PtySize, ScreenView};
use tokio::sync::{mpsc, watch};

pub use crate::ids::RunId;
use crate::ports::{RunLog, RunLogError};
use crate::terminal::{Frame, TerminalScreen, Terminals};

/// How often pending output is saved and batched out to subscribers.
pub const FLUSH_INTERVAL: Duration = Duration::from_millis(16);

/// Output a run may have waiting before [`RunWriter::wait_for_room`] waits.
const MAX_PENDING: usize = 1024 * 1024;
/// The longest one such wait.
const ROOM_WAIT: Duration = Duration::from_secs(1);
/// The largest piece delivered at once, so that one burst never fills a
/// client's queue.
const PIECE: usize = 256 * 1024;

/// Control messages a run's producer can be sent.
const CONTROL_QUEUE: usize = 256;

/// What a sink did with a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The sink took the chunk.
    Accepted,
    /// The sink fell behind (or went away); unsubscribe it from this run.
    Dropped,
}

/// Receives live output. Must not block, nor call back into the hub. Called
/// from the flusher thread, and for a resize from whoever resized.
pub trait RunSink: Send + Sync {
    /// Hand over `data`, which starts at byte `offset` of `run`'s whole output.
    fn deliver(&self, run: &RunId, offset: u64, data: &[u8]) -> Delivery;

    /// `run`'s terminal changed size (someone resized it).
    fn resized(&self, run: &RunId, size: PtySize) {
        let _ = (run, size);
    }
}

/// What [`RunHub::attach`] hands a new subscriber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    /// Bytes that draw the run's terminal on an empty one of `size`.
    pub redraw: Vec<u8>,
    /// Bytes of output already drawn; drop any live byte below it.
    pub end_offset: u64,
    /// The terminal's size.
    pub size: PtySize,
}

/// Identifies one subscriber (one client connection) across runs.
pub type SubscriberId = u64;

/// Sent to a run's producer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunControl {
    /// Bytes to write to the run's terminal.
    Input(Vec<u8>),
    /// A new terminal size.
    Resize {
        /// Width, in character cells.
        cols: u16,
        /// Height, in character cells.
        rows: u16,
    },
}

/// Why an operation on a run failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// No live run has that id.
    #[error("run not found")]
    NotFound,
    /// The producer's control queue is full.
    #[error("run input queue is full")]
    Busy,
    /// A live run already has that id.
    #[error("a run with this id is already live")]
    Exists,
}

/// What [`RunHub::remove`] reports about a run it stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedRun {
    /// Bytes in the run's log file after the final flush (its `log_bytes`).
    pub log_bytes: u64,
    /// False when an append failed, so the file holds only a prefix (`incomplete`).
    pub log_complete: bool,
    /// What its terminal showed last.
    pub frame: Frame,
    /// The last line it printed, unless a full screen program drew it.
    pub last_line: Option<String>,
}

struct RunState {
    /// The run's terminal, drawn up to `flushed`.
    screen: Box<dyn TerminalScreen>,
    /// When it last changed.
    drawn_at: Instant,
    /// Bytes the producer wrote.
    total: u64,
    /// Bytes flushed (drawn and delivered).
    flushed: u64,
    pending: Vec<u8>,
    /// Removed from the hub: nothing is flushed any more.
    closed: bool,
    subscribers: Vec<(SubscriberId, Arc<dyn RunSink>)>,
}

struct FlushState {
    /// Bytes in the log file.
    log_len: u64,
    /// Cleared for good after the first failed append.
    log_ok: bool,
}

struct RunEntry {
    id: RunId,
    state: Mutex<RunState>,
    /// Signalled when `pending` was taken, or the run removed.
    room: Condvar,
    flush: Mutex<FlushState>,
    control: Mutex<Option<mpsc::Sender<RunControl>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // No invariant spans a panic inside these short critical sections.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl RunEntry {
    fn write(&self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let mut s = lock(&self.state);
        s.pending.extend_from_slice(data);
        s.total += data.len() as u64;
    }

    /// Save, draw and deliver what is pending. Returns the log's length and
    /// whether it is whole.
    fn flush(&self, log: &dyn RunLog, failures: &FailureSink) -> (u64, bool) {
        let mut f = lock(&self.flush);
        let (offset, data) = {
            let mut s = lock(&self.state);
            (s.flushed, std::mem::take(&mut s.pending))
        };
        if !data.is_empty() {
            self.room.notify_all();
            self.persist(&mut f, log, failures, offset, &data);
            let mut at = offset;
            for piece in data.chunks(PIECE) {
                self.deliver(at, piece);
                at += piece.len() as u64;
            }
        }
        (f.log_len, f.log_ok)
    }

    fn persist(
        &self,
        f: &mut FlushState,
        log: &dyn RunLog,
        failures: &FailureSink,
        offset: u64,
        data: &[u8],
    ) {
        if !f.log_ok {
            return;
        }
        match log.append(&self.id, offset, data) {
            Ok(()) => f.log_len = offset + data.len() as u64,
            Err(err) => {
                f.log_ok = false;
                tracing::error!(run_id = %self.id, err = %sy_log::chain(&err), "run log append failed; output now streams from memory only");
                if let Err(err) = log.truncate(&self.id, f.log_len) {
                    tracing::error!(run_id = %self.id, err = %sy_log::chain(&err), "could not cut the run log back to its last good byte");
                }
                if let Some(sink) = lock(failures).as_ref() {
                    let _ = sink.send((self.id.clone(), err));
                }
            }
        }
    }

    fn deliver(&self, offset: u64, data: &[u8]) {
        let mut s = lock(&self.state);
        s.subscribers
            .retain(|(_, sink)| sink.deliver(&self.id, offset, data) == Delivery::Accepted);
        s.screen.feed(data);
        s.drawn_at = Instant::now();
        s.flushed = offset + data.len() as u64;
    }
}

/// Handed to a run's producer to write output.
pub struct RunWriter {
    entry: Arc<RunEntry>,
}

impl RunWriter {
    /// The run this writer belongs to.
    pub fn id(&self) -> &RunId {
        &self.entry.id
    }

    /// Append output. Never waits.
    pub fn write(&self, data: &[u8]) {
        self.entry.write(data);
    }

    /// Wait while too much output is waiting to be saved and drawn, so that a
    /// program that prints without end can't fill the memory. For the thread
    /// that reads the program's terminal: the program then waits in turn.
    pub fn wait_for_room(&self) {
        let state = lock(&self.entry.state);
        let full = |s: &mut RunState| s.pending.len() > MAX_PENDING && !s.closed;
        // Never for good: output has to go on even if nothing flushes it.
        drop(
            self.entry
                .room
                .wait_timeout_while(state, ROOM_WAIT, full)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    /// Total bytes written so far.
    pub fn total(&self) -> u64 {
        lock(&self.entry.state).total
    }
}

/// Where a run's first failed append is reported.
type FailureSink = Mutex<Option<mpsc::UnboundedSender<(RunId, RunLogError)>>>;

/// Every live run in the engine.
pub struct RunHub {
    runs: Mutex<HashMap<RunId, Arc<RunEntry>>>,
    log: Arc<dyn RunLog>,
    terminals: Arc<dyn Terminals>,
    count: watch::Sender<usize>,
    failures: FailureSink,
    /// The size someone last looked at a terminal in.
    viewed: Mutex<Option<PtySize>>,
}

/// Smaller than this, a terminal was only glanced at: no agent should start
/// that narrow.
const VIEWED_MIN: PtySize = PtySize { cols: 80, rows: 20 };

impl RunHub {
    /// An empty hub that saves output through `log` and draws it on
    /// `terminals`.
    pub fn new(log: Arc<dyn RunLog>, terminals: Arc<dyn Terminals>) -> Arc<Self> {
        Arc::new(Self {
            runs: Mutex::new(HashMap::new()),
            log,
            terminals,
            count: watch::Sender::new(0),
            failures: Mutex::new(None),
            viewed: Mutex::new(None),
        })
    }

    /// Receive each run's first failed append (its log is `incomplete` from
    /// then on), as it happens. A later call replaces the earlier receiver.
    pub fn log_failures(&self) -> mpsc::UnboundedReceiver<(RunId, RunLogError)> {
        let (tx, rx) = mpsc::unbounded_channel();
        *lock(&self.failures) = Some(tx);
        rx
    }

    /// Add a live run with the id the store created it with. The producer
    /// writes through the [`RunWriter`] and reads [`RunControl`] messages until
    /// the receiver closes (the run was removed).
    pub fn create_run(
        &self,
        id: RunId,
        size: PtySize,
    ) -> Result<(RunWriter, mpsc::Receiver<RunControl>), RunError> {
        let (tx, rx) = mpsc::channel(CONTROL_QUEUE);
        let entry = Arc::new(RunEntry {
            id: id.clone(),
            state: Mutex::new(RunState {
                screen: self.terminals.open(size),
                drawn_at: Instant::now(),
                total: 0,
                flushed: 0,
                pending: Vec::new(),
                closed: false,
                subscribers: Vec::new(),
            }),
            room: Condvar::new(),
            flush: Mutex::new(FlushState {
                log_len: 0,
                log_ok: true,
            }),
            control: Mutex::new(Some(tx)),
        });
        let len = {
            let mut runs = lock(&self.runs);
            if runs.contains_key(&id) {
                return Err(RunError::Exists);
            }
            runs.insert(id, Arc::clone(&entry));
            runs.len()
        };
        self.count.send_replace(len);
        Ok((RunWriter { entry }, rx))
    }

    fn entry(&self, run: &RunId) -> Result<Arc<RunEntry>, RunError> {
        lock(&self.runs).get(run).cloned().ok_or(RunError::NotFound)
    }

    /// Subscribe `sink` to a run. Returns what draws its terminal as it is
    /// now. Attaching again with the same subscriber replaces the old
    /// subscription.
    pub fn attach(
        &self,
        run: &RunId,
        subscriber: SubscriberId,
        sink: Arc<dyn RunSink>,
    ) -> Result<Attached, RunError> {
        let entry = self.entry(run)?;
        let mut s = lock(&entry.state);
        s.subscribers.retain(|(id, _)| *id != subscriber);
        s.subscribers.push((subscriber, sink));
        Ok(Attached {
            redraw: s.screen.redraw(),
            end_offset: s.flushed,
            size: s.screen.size(),
        })
    }

    /// What a live run's terminal shows as text.
    pub fn view(&self, run: &RunId) -> Option<ScreenView> {
        let entry = self.entry(run).ok()?;
        let s = lock(&entry.state);
        let quiet = i64::try_from(s.drawn_at.elapsed().as_millis()).unwrap_or(i64::MAX);
        // Output not drawn yet is output all the same.
        Some(s.screen.view(if s.pending.is_empty() { quiet } else { 0 }))
    }

    /// What a live run's terminal shows, to draw elsewhere.
    pub fn frame(&self, run: &RunId) -> Option<Frame> {
        let entry = self.entry(run).ok()?;
        let frame = lock(&entry.state).screen.last_frame();
        Some(frame)
    }

    /// Stop sending a run's output to `subscriber`. Nothing happens when it
    /// wasn't attached, or the run ended.
    pub fn detach(&self, run: &RunId, subscriber: SubscriberId) {
        if let Ok(entry) = self.entry(run) {
            lock(&entry.state)
                .subscribers
                .retain(|(id, _)| *id != subscriber);
        }
    }

    /// The size terminals are looked at in, so a new run can start in it and
    /// doesn't have to draw everything again when you open it.
    pub fn viewed_size(&self) -> Option<PtySize> {
        *lock(&self.viewed)
    }

    /// Remove a subscriber from every run (its connection closed).
    pub fn detach_all(&self, subscriber: SubscriberId) {
        let entries: Vec<_> = lock(&self.runs).values().cloned().collect();
        for entry in entries {
            lock(&entry.state)
                .subscribers
                .retain(|(id, _)| *id != subscriber);
        }
    }

    /// Send input or a resize to a run's producer. Never waits. A new size
    /// goes to the engine's own terminal and every subscriber as well.
    pub fn control(&self, run: &RunId, message: RunControl) -> Result<(), RunError> {
        let entry = self.entry(run)?;
        let sender = lock(&entry.control).clone().ok_or(RunError::NotFound)?;
        let size = match &message {
            RunControl::Resize { cols, rows } if *cols > 0 && *rows > 0 => Some(PtySize {
                cols: *cols,
                rows: *rows,
            }),
            RunControl::Resize { .. } => return Ok(()),
            RunControl::Input(_) => None,
        };
        sender.try_send(message).map_err(|err| match err {
            mpsc::error::TrySendError::Full(_) => RunError::Busy,
            mpsc::error::TrySendError::Closed(_) => RunError::NotFound,
        })?;
        if let Some(size) = size {
            if size.cols >= VIEWED_MIN.cols && size.rows >= VIEWED_MIN.rows {
                *lock(&self.viewed) = Some(size);
            }
            let mut s = lock(&entry.state);
            if s.screen.size() != size {
                s.screen.resize(size);
                s.drawn_at = Instant::now();
                for (_, sink) in &s.subscribers {
                    sink.resized(run, size);
                }
            }
        }
        Ok(())
    }

    /// Stop a run: save and deliver what it wrote (the final flush), then close
    /// its producer's control channel. Blocks on the run log, so async callers
    /// use `spawn_blocking`. `None` when no live run has that id.
    pub fn remove(&self, run: &RunId) -> Option<RemovedRun> {
        let (entry, len) = {
            let mut runs = lock(&self.runs);
            let entry = runs.remove(run);
            (entry, runs.len())
        };
        let entry = entry?;
        let (log_bytes, log_complete) = entry.flush(self.log.as_ref(), &self.failures);
        let (frame, last_line) = {
            let mut s = lock(&entry.state);
            s.closed = true;
            (s.screen.last_frame(), s.screen.last_line())
        };
        entry.room.notify_all();
        let removed = RemovedRun {
            log_bytes,
            log_complete,
            frame,
            last_line,
        };
        lock(&entry.control).take();
        self.count.send_replace(len);
        Some(removed)
    }

    /// Bytes appended to a live run's log file so far (its last good byte
    /// after a failed append), or `None` when the run isn't live. Waits for an
    /// append in progress on that run, so async callers use `spawn_blocking`.
    pub fn log_len(&self, run: &RunId) -> Option<u64> {
        let entry = self.entry(run).ok()?;
        let len = lock(&entry.flush).log_len;
        Some(len)
    }

    /// The bytes appended so far across every live run's log, the live part
    /// of the log cap's total (AC-10). Blocks like [`RunHub::log_len`].
    pub fn live_log_bytes(&self) -> u64 {
        self.run_ids()
            .iter()
            .filter_map(|run| self.log_len(run))
            .fold(0, u64::saturating_add)
    }

    /// The ids of every live run.
    pub fn run_ids(&self) -> Vec<RunId> {
        lock(&self.runs).keys().cloned().collect()
    }

    /// How many runs are live.
    pub fn len(&self) -> usize {
        lock(&self.runs).len()
    }

    /// True when no run is live.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What opens its runs' terminals.
    pub fn terminals(&self) -> &Arc<dyn Terminals> {
        &self.terminals
    }

    /// Watch the number of live runs.
    pub fn watch_count(&self) -> watch::Receiver<usize> {
        self.count.subscribe()
    }

    /// Save and deliver every run's pending output once. Blocks on the run log.
    pub fn flush(&self) {
        let entries: Vec<_> = lock(&self.runs).values().cloned().collect();
        for entry in entries {
            entry.flush(self.log.as_ref(), &self.failures);
        }
    }

    /// Flush every [`FLUSH_INTERVAL`] on a dedicated OS thread (appends are
    /// blocking writes) until the hub is dropped.
    pub fn spawn_flusher(self: &Arc<Self>) -> std::io::Result<std::thread::JoinHandle<()>> {
        let hub = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("run-flusher".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(FLUSH_INTERVAL);
                    let Some(hub) = hub.upgrade() else { break };
                    hub.flush();
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::PlainTerminals;

    /// A run log in memory that records every append and can be told to fail.
    #[derive(Default)]
    struct MemLog {
        files: Mutex<HashMap<RunId, Vec<u8>>>,
        appends: Mutex<Vec<(u64, usize)>>,
        fail_after: Mutex<Option<usize>>,
    }

    impl MemLog {
        fn len_of(&self, run: &RunId) -> u64 {
            lock(&self.files).get(run).map_or(0, |f| f.len() as u64)
        }
    }

    impl RunLog for MemLog {
        fn append(&self, run: &RunId, offset: u64, bytes: &[u8]) -> Result<(), RunLogError> {
            {
                let mut fail = lock(&self.fail_after);
                if let Some(n) = fail.as_mut() {
                    if *n == 0 {
                        // A partial write, which the hub must cut back.
                        lock(&self.files).entry(run.clone()).or_default().push(b'!');
                        return Err(RunLogError::Full);
                    }
                    *n -= 1;
                }
            }
            lock(&self.appends).push((offset, bytes.len()));
            let mut files = lock(&self.files);
            let file = files.entry(run.clone()).or_default();
            let start = usize::try_from(offset).unwrap();
            file.resize(start.max(file.len()), 0);
            file.splice(
                start..(start + bytes.len()).min(file.len()),
                bytes.iter().copied(),
            );
            Ok(())
        }
        fn truncate(&self, run: &RunId, len: u64) -> Result<(), RunLogError> {
            if let Some(f) = lock(&self.files).get_mut(run) {
                f.truncate(usize::try_from(len).unwrap());
            }
            Ok(())
        }
        fn read(&self, run: &RunId, offset: u64, max: usize) -> Result<Vec<u8>, RunLogError> {
            let files = lock(&self.files);
            let f = files.get(run).ok_or(RunLogError::NotFound)?;
            let start = usize::try_from(offset).unwrap().min(f.len());
            Ok(f[start..(start + max).min(f.len())].to_vec())
        }
        fn len(&self, run: &RunId) -> Result<u64, RunLogError> {
            Ok(self.len_of(run))
        }
        fn delete(&self, run: &RunId) -> Result<(), RunLogError> {
            lock(&self.files).remove(run);
            Ok(())
        }
        fn list(&self) -> Result<Vec<(RunId, u64)>, RunLogError> {
            Ok(lock(&self.files)
                .iter()
                .map(|(k, v)| (k.clone(), v.len() as u64))
                .collect())
        }
    }

    /// Records chunks and checks each was already in the log when delivered.
    struct Collect {
        log: Arc<MemLog>,
        chunks: Mutex<Vec<(u64, Vec<u8>)>>,
        early: Mutex<usize>,
        refuse: bool,
    }

    impl Collect {
        fn new(log: &Arc<MemLog>) -> Arc<Self> {
            Arc::new(Self {
                log: Arc::clone(log),
                chunks: Mutex::default(),
                early: Mutex::new(0),
                refuse: false,
            })
        }
    }

    impl RunSink for Collect {
        fn deliver(&self, run: &RunId, offset: u64, data: &[u8]) -> Delivery {
            if self.refuse {
                return Delivery::Dropped;
            }
            if self.log.len_of(run) < offset + data.len() as u64 {
                *lock(&self.early) += 1;
            }
            lock(&self.chunks).push((offset, data.to_vec()));
            Delivery::Accepted
        }
    }

    fn hub() -> (Arc<RunHub>, Arc<MemLog>) {
        let log = Arc::new(MemLog::default());
        let plain = Arc::new(PlainTerminals { keep: KEEP });
        (RunHub::new(log.clone(), plain), log)
    }

    const KEEP: usize = 64;
    const SIZE: PtySize = PtySize { cols: 80, rows: 24 };

    /// What a client shows after attach plus live chunks, trimming below end_offset.
    fn reassemble(replay: &[u8], end_offset: u64, chunks: &[(u64, Vec<u8>)]) -> Vec<u8> {
        let mut out = replay.to_vec();
        let mut cursor = end_offset;
        for (offset, data) in chunks {
            let end = offset + data.len() as u64;
            if end <= cursor {
                continue;
            }
            let skip = usize::try_from(cursor.saturating_sub(*offset)).unwrap();
            out.extend_from_slice(&data[skip..]);
            cursor = end;
        }
        out
    }

    #[test]
    fn a_reader_should_wait_for_a_flush_once_too_much_is_pending() {
        let (hub, _log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        writer.write(&vec![b'x'; MAX_PENDING]);
        let quick = Instant::now();
        writer.wait_for_room();
        assert!(quick.elapsed() < ROOM_WAIT / 2);
        writer.write(b"x");
        std::thread::scope(|s| {
            let waiting = s.spawn(|| writer.wait_for_room());
            std::thread::sleep(Duration::from_millis(50));
            assert!(!waiting.is_finished());
            hub.flush();
            waiting.join().unwrap();
        });
        // And never for a run that is gone.
        writer.write(&vec![b'x'; MAX_PENDING + 1]);
        hub.remove(writer.id());
        writer.write(&vec![b'x'; MAX_PENDING + 1]);
        let quick = Instant::now();
        writer.wait_for_room();
        assert!(quick.elapsed() < ROOM_WAIT / 2);
    }

    #[test]
    fn a_burst_should_arrive_in_pieces_with_no_gap() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        let sink = Collect::new(&log);
        hub.attach(writer.id(), 1, sink.clone()).unwrap();
        writer.write(&vec![b'x'; 2 * PIECE + 7]);
        hub.flush();
        let chunks: Vec<_> = lock(&sink.chunks)
            .iter()
            .map(|(at, data)| (*at, data.len()))
            .collect();
        let at = PIECE as u64;
        assert_eq!(chunks, [(0, PIECE), (at, PIECE), (2 * at, 7)]);
    }

    #[test]
    fn attach_mid_batch_should_show_no_gap_and_no_duplicate() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        writer.write(b"hello ");
        hub.flush();
        writer.write(b"wor");
        let sink = Collect::new(&log);
        let joined = hub.attach(writer.id(), 1, sink.clone()).unwrap();
        writer.write(b"ld");
        hub.flush();
        let chunks = lock(&sink.chunks).clone();
        assert_eq!(
            reassemble(&joined.redraw, joined.end_offset, &chunks),
            b"hello world"
        );
    }

    #[test]
    fn attach_should_never_replay_unsaved_bytes() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        writer.write(b"saved");
        hub.flush();
        writer.write(b" pending");
        let joined = hub.attach(writer.id(), 1, Collect::new(&log)).unwrap();
        assert_eq!(
            (
                joined.redraw.as_slice(),
                joined.end_offset,
                log.len_of(writer.id())
            ),
            (&b"saved"[..], 5, 5)
        );
    }

    #[test]
    fn every_delivered_byte_should_be_in_the_log_at_its_offset() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        let sink = Collect::new(&log);
        hub.attach(writer.id(), 1, sink.clone()).unwrap();
        for i in 0..50_u8 {
            writer.write(&[i; 100]);
            hub.flush();
        }
        let file = lock(&log.files).get(writer.id()).cloned().unwrap();
        let chunks = lock(&sink.chunks).clone();
        let all_match = chunks.iter().all(|(offset, data)| {
            let start = usize::try_from(*offset).unwrap();
            &file[start..start + data.len()] == data.as_slice()
        });
        assert!(all_match && *lock(&sink.early) == 0);
    }

    #[test]
    fn remove_racing_the_flusher_should_append_in_offset_order_and_never_deliver_early() {
        for _ in 0..20 {
            let (hub, log) = hub();
            let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
            let id = writer.id().clone();
            let sink = Collect::new(&log);
            hub.attach(&id, 1, sink.clone()).unwrap();
            let flusher = {
                let hub = Arc::clone(&hub);
                std::thread::spawn(move || {
                    for _ in 0..200 {
                        hub.flush();
                    }
                })
            };
            for i in 0..200_u32 {
                writer.write(&i.to_le_bytes());
            }
            let removed = hub.remove(&id).unwrap();
            flusher.join().unwrap();

            let appends = lock(&log.appends).clone();
            let contiguous = appends.windows(2).all(|w| w[0].0 + w[0].1 as u64 == w[1].0);
            assert!(contiguous, "appends out of order: {appends:?}");
            assert_eq!((removed.log_bytes, log.len_of(&id)), (800, 800));
            assert_eq!(*lock(&sink.early), 0);
        }
    }

    #[test]
    fn failed_append_should_cut_the_log_back_and_keep_streaming_from_memory() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        let sink = Collect::new(&log);
        hub.attach(writer.id(), 1, sink.clone()).unwrap();
        *lock(&log.fail_after) = Some(1);
        writer.write(b"good");
        hub.flush();
        writer.write(b"lost");
        hub.flush();
        writer.write(b"more");
        let removed = hub.remove(writer.id()).unwrap();
        let shown = reassemble(&[], 0, &lock(&sink.chunks));
        assert_eq!(
            (removed, log.len_of(writer.id()), shown.as_slice()),
            (
                RemovedRun {
                    log_bytes: 4,
                    log_complete: false,
                    frame: Frame {
                        size: SIZE,
                        full_screen: false,
                        data: b"goodlostmore".to_vec(),
                    },
                    last_line: Some("goodlostmore".to_owned()),
                },
                4,
                &b"goodlostmore"[..]
            )
        );
    }

    #[test]
    fn first_failed_append_should_be_reported_once() {
        let (hub, log) = hub();
        let mut failures = hub.log_failures();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        *lock(&log.fail_after) = Some(0);
        for _ in 0..3 {
            writer.write(b"lost");
            hub.flush();
        }
        let first = failures.try_recv().unwrap();
        assert_eq!(
            (first, failures.try_recv().is_err()),
            ((writer.id().clone(), RunLogError::Full), true)
        );
    }

    #[test]
    fn log_len_should_count_appended_bytes_only_and_stop_at_the_last_good_byte() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        writer.write(b"saved");
        let before_flush = hub.log_len(writer.id());
        hub.flush();
        let after_flush = hub.log_len(writer.id());
        *lock(&log.fail_after) = Some(0);
        writer.write(b"lost");
        hub.flush();
        let after_failure = hub.log_len(writer.id());
        hub.remove(writer.id());
        assert_eq!(
            (
                before_flush,
                after_flush,
                after_failure,
                hub.log_len(writer.id())
            ),
            (Some(0), Some(5), Some(5), None)
        );
    }

    #[test]
    fn a_resize_should_reach_the_producer_the_terminal_and_every_subscriber_once() {
        #[derive(Default)]
        struct Sizes(Mutex<Vec<PtySize>>);
        impl RunSink for Sizes {
            fn deliver(&self, _: &RunId, _: u64, _: &[u8]) -> Delivery {
                Delivery::Accepted
            }
            fn resized(&self, _: &RunId, size: PtySize) {
                lock(&self.0).push(size);
            }
        }
        let (hub, _log) = hub();
        let (writer, mut rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        let sink = Arc::new(Sizes::default());
        hub.attach(writer.id(), 1, sink.clone()).unwrap();
        let size = PtySize {
            cols: 100,
            rows: 30,
        };
        for (cols, rows) in [(100, 30), (100, 30), (0, 5)] {
            hub.control(writer.id(), RunControl::Resize { cols, rows })
                .unwrap();
        }
        let again = hub.attach(writer.id(), 2, Arc::new(Sizes::default()));
        assert_eq!(
            (lock(&sink.0).clone(), again.unwrap().size),
            (vec![size], size)
        );
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn the_size_you_look_at_should_be_remembered_unless_it_is_a_thumbnail() {
        let (hub, _log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        assert_eq!(hub.viewed_size(), None);
        for (cols, rows) in [(140, 44), (40, 44), (140, 9)] {
            hub.control(writer.id(), RunControl::Resize { cols, rows })
                .unwrap();
        }
        assert_eq!(
            hub.viewed_size(),
            Some(PtySize {
                cols: 140,
                rows: 44
            })
        );
    }

    #[test]
    fn a_detached_subscriber_should_hear_nothing_more() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        let (gone, stays) = (Collect::new(&log), Collect::new(&log));
        hub.attach(writer.id(), 1, gone.clone()).unwrap();
        hub.attach(writer.id(), 2, stays.clone()).unwrap();
        hub.detach(writer.id(), 1);
        hub.detach(&RunId::new(), 1);
        writer.write(b"x");
        hub.flush();
        assert!(lock(&gone.chunks).is_empty());
        assert_eq!(*lock(&stays.chunks), [(0, b"x".to_vec())]);
    }

    #[test]
    fn unsaved_output_should_never_read_as_quiet() {
        let (hub, _log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        assert!(hub.view(writer.id()).unwrap().quiet_ms >= 5);
        writer.write(b"x");
        assert_eq!(hub.view(writer.id()).unwrap().quiet_ms, 0);
    }

    #[test]
    fn dropped_sink_should_be_unsubscribed() {
        let (hub, log) = hub();
        let (writer, _rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        let slow = Arc::new(Collect {
            refuse: true,
            ..Arc::into_inner(Collect::new(&log)).unwrap()
        });
        hub.attach(writer.id(), 1, slow).unwrap();
        writer.write(b"x");
        hub.flush();
        let entry = hub.entry(writer.id()).unwrap();
        assert!(lock(&entry.state).subscribers.is_empty());
    }

    #[test]
    fn remove_should_close_the_producer_control_channel() {
        let (hub, _log) = hub();
        let (writer, mut rx) = hub.create_run(RunId::new(), SIZE).unwrap();
        hub.remove(writer.id());
        assert!(rx.try_recv().is_err() && rx.is_closed());
    }

    #[test]
    fn create_run_should_refuse_a_live_id() {
        let (hub, _log) = hub();
        let id = RunId::new();
        let _first = hub.create_run(id.clone(), SIZE).unwrap();
        assert!(matches!(hub.create_run(id, SIZE), Err(RunError::Exists)));
    }

    #[test]
    fn count_should_follow_create_and_remove() {
        let (hub, _log) = hub();
        let watch = hub.watch_count();
        let (a, _ra) = hub.create_run(RunId::new(), SIZE).unwrap();
        let (_b, _rb) = hub.create_run(RunId::new(), SIZE).unwrap();
        hub.remove(a.id());
        assert_eq!(*watch.borrow(), 1);
    }
}
