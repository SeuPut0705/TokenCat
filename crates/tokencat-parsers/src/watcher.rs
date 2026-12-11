//! Native directory notifications wake the tailer. A fresh walk on each rescan
//! recovers missed events, watch limits, and agent homes created after startup.
//!
//! Only what is happening now is read ([`ScanLimits`]): files modified within `max_file_age`, at most
//! `max_recent_files` of them (newest first), and of a large file only its last `tail_bytes` (plus its
//! header line, which carries the session id). Agent homes hold months of history; reading all of it on
//! startup floods the hub and the UI.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use chrono::Utc;
use file_id::{FileId, get_file_id};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokencat_core::{
    AgentParser, Collector, CollectorContext, CollectorError, FileParser, IngestEvent, ParserEnv,
    SourceKind,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use walkdir::WalkDir;

use crate::common::heartbeat;
use crate::default_parsers;

/// Bounds on what the watcher reads; see the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanLimits {
    /// Files not modified for longer than this are not read.
    pub max_file_age: Duration,
    /// At most this many files (the most recently modified, across all roots) are tailed at once.
    pub max_recent_files: usize,
    /// A file first seen larger than this is read from its last `tail_bytes` only.
    pub tail_threshold: u64,
    pub tail_bytes: u64,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_file_age: Duration::from_secs(24 * 60 * 60),
            max_recent_files: 32,
            tail_threshold: 4 * 1024 * 1024,
            tail_bytes: 2 * 1024 * 1024,
        }
    }
}

/// Longest header line fed to a parser before skipping to a large file's tail.
const HEADER_LIMIT: u64 = 1024 * 1024;
/// Remembered read positions of files dropped from the recent set.
const PARKED_CAPACITY: usize = 4096;

pub struct FileWatcherCollector {
    env: ParserEnv,
    parsers: Arc<Vec<Box<dyn AgentParser>>>,
    interval: Duration,
    limits: ScanLimits,
}

impl Default for FileWatcherCollector {
    fn default() -> Self {
        let env = ParserEnv {
            home_dir: std::env::home_dir(),
            vars: std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect(),
            ..ParserEnv::default()
        };
        Self::new(env, default_parsers())
    }
}

impl FileWatcherCollector {
    pub fn new(env: ParserEnv, parsers: Vec<Box<dyn AgentParser>>) -> Self {
        Self {
            env,
            parsers: Arc::new(parsers),
            interval: Duration::from_secs(30),
            limits: ScanLimits::default(),
        }
    }

    pub fn with_limits(mut self, limits: ScanLimits) -> Self {
        self.limits = ScanLimits {
            max_recent_files: limits.max_recent_files.max(1),
            tail_bytes: limits.tail_bytes.min(limits.tail_threshold),
            ..limits
        };
        self
    }

    pub fn with_rescan_interval(mut self, interval: Duration) -> Self {
        self.interval = interval.max(Duration::from_millis(1));
        self
    }
}

#[async_trait]
impl Collector for FileWatcherCollector {
    fn name(&self) -> &str {
        "file-watcher"
    }
    fn source_kind(&self) -> SourceKind {
        SourceKind::LogParser
    }

    async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
        let mut env = self.env.clone();
        env.vars.extend(ctx.config.env_overrides.clone());
        let parsers = Arc::clone(&self.parsers);
        let interval = self.interval;
        let limits = self.limits;
        // Directory walks, file ID lookups and JSON decoding run off the async executor.
        tokio::task::spawn_blocking(move || run(ctx, &env, &parsers, interval, limits))
            .await
            .map_err(|_| CollectorError::Other("file watcher task failed".into()))?
    }
}

struct Output<'a> {
    ctx: &'a CollectorContext,
    runtime: Handle,
    count: u64,
}

impl Output<'_> {
    fn send(&mut self, event: IngestEvent) -> Result<(), CollectorError> {
        let session_event = !matches!(event, IngestEvent::CollectorHeartbeat(_));
        self.runtime.block_on(async {
            tokio::select! { biased;
                _ = self.ctx.shutdown.cancelled() => Ok(()),
                result = self.ctx.emit(event) => result,
            }
        })?;
        if session_event {
            self.count = self.count.saturating_add(1);
        }
        Ok(())
    }
}

// A root can disappear and return at the same path with a different file ID.
#[derive(Default)]
struct RootSnapshot {
    roots: BTreeSet<(usize, PathBuf)>,
    watched: BTreeMap<PathBuf, FileId>,
}

impl RootSnapshot {
    fn refresh(
        &mut self,
        parsers: &[Box<dyn AgentParser>],
        env: &ParserEnv,
        watcher: &mut Option<RecommendedWatcher>,
    ) {
        self.roots = parsers
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                p.log_roots(env)
                    .into_iter()
                    .filter_map(|path| fs::canonicalize(path).ok())
                    .map(move |root| (i, root))
            })
            .collect();
        let identities: BTreeMap<_, _> = self
            .roots
            .iter()
            .filter_map(|(_, root)| Some((root.clone(), get_file_id(root).ok()?)))
            .collect();
        if let Some(w) = watcher {
            self.watched.retain(|root, id| {
                if identities.get(root) == Some(id) {
                    return true;
                }
                let _ = w.unwatch(root);
                false
            });
            for (root, id) in identities {
                if !self.watched.contains_key(&root)
                    && w.watch(&root, RecursiveMode::Recursive).is_ok()
                {
                    self.watched.insert(root, id);
                }
            }
        }
    }
}

type FileKey = (usize, PathBuf);

/// A log file eligible for reading.
struct Candidate {
    modified: SystemTime,
    parser: usize,
    path: PathBuf,
}

/// Where reading stopped in a file that left the recent set, so it resumes there if it comes back.
struct Parked {
    id: FileId,
    offset: u64,
    anchor: Anchor,
}

struct Files<'a> {
    parsers: &'a [Box<dyn AgentParser>],
    env: &'a ParserEnv,
    limits: ScanLimits,
    tails: HashMap<FileKey, Tail>,
    parked: HashMap<FileKey, Parked>,
}

impl Files<'_> {
    /// Recently modified files under `path` that `parser` reads.
    fn collect(
        &self,
        parser: usize,
        path: &Path,
        now: SystemTime,
        ctx: &CollectorContext,
        found: &mut Vec<Candidate>,
    ) {
        for entry in WalkDir::new(path)
            .follow_root_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if ctx.shutdown.is_cancelled() {
                break;
            }
            let path = entry.path();
            if !entry.file_type().is_file() || !self.parsers[parser].matches_path(path) {
                continue;
            }
            let Some(modified) = entry.metadata().ok().and_then(|m| m.modified().ok()) else {
                continue;
            };
            // A clock skewed into the future counts as fresh.
            if now
                .duration_since(modified)
                .is_ok_and(|age| age > self.limits.max_file_age)
            {
                continue;
            }
            found.push(Candidate {
                modified,
                parser,
                path: path.to_owned(),
            });
        }
    }

    /// Tails `found`, newest first, then keeps only the newest `max_recent_files` tails open.
    fn read(
        &mut self,
        mut found: Vec<Candidate>,
        output: &mut Output<'_>,
    ) -> Result<(), CollectorError> {
        found.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.path.cmp(&b.path))
        });
        found.truncate(self.limits.max_recent_files);
        for candidate in found {
            if output.ctx.shutdown.is_cancelled() {
                break;
            }
            // Permission errors and mid-rename races affect only this file. Its last
            // complete offset survives and the next notification or scan retries it.
            if let Err(error) = self.tail(
                candidate.parser,
                &candidate.path,
                candidate.modified,
                output,
            ) && !matches!(error, CollectorError::Io(_))
            {
                return Err(error);
            }
        }
        self.enforce_cap();
        Ok(())
    }

    /// Parks the least recently modified tails beyond `max_recent_files`.
    fn enforce_cap(&mut self) {
        while self.tails.len() > self.limits.max_recent_files {
            let Some(oldest) = self
                .tails
                .iter()
                .min_by(|a, b| a.1.modified.cmp(&b.1.modified).then_with(|| b.0.cmp(a.0)))
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.park(oldest);
        }
    }

    fn park(&mut self, key: FileKey) {
        let Some(tail) = self.tails.remove(&key) else {
            return;
        };
        if self.parked.len() >= PARKED_CAPACITY
            && let Some(any) = self.parked.keys().next().cloned()
        {
            self.parked.remove(&any);
        }
        self.parked.insert(
            key,
            Parked {
                id: tail.id,
                offset: tail.offset,
                anchor: tail.anchor,
            },
        );
    }

    fn tail(
        &mut self,
        parser: usize,
        path: &Path,
        modified: SystemTime,
        output: &mut Output<'_>,
    ) -> Result<(), CollectorError> {
        let id = get_file_id(path)?;
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let key = (parser, path.to_owned());
        let reset = match self.tails.get(&key) {
            Some(tail) => {
                tail.id != id
                    || len < tail.offset
                    || !tail.anchor.matches(&mut file, tail.offset)?
            }
            None => true,
        };
        if reset {
            let resumed = match self.tails.remove(&key) {
                Some(mut old) => {
                    for event in old.parser.finish(Utc::now()) {
                        output.send(event)?;
                    }
                    None
                }
                None => self.parked.remove(&key),
            };
            let resumed = match resumed {
                Some(parked)
                    if parked.id == id
                        && len >= parked.offset
                        && parked.anchor.matches(&mut file, parked.offset)? =>
                {
                    Some((parked.offset, parked.anchor))
                }
                _ => None,
            };
            let (offset, anchor) = match resumed {
                Some(position) => position,
                None if len > self.limits.tail_threshold => {
                    line_start_after(&mut file, len - self.limits.tail_bytes, len)?
                }
                None => (0, Anchor::default()),
            };
            let mut tail = Tail {
                id,
                offset,
                anchor,
                modified,
                parser: self.parsers[parser].open(path, self.env),
            };
            if offset > 0 {
                tail.feed_header(&mut file, output)?;
            }
            self.tails.insert(key.clone(), tail);
        }
        let tail = self.tails.get_mut(&key).expect("tail was opened");
        tail.modified = tail.modified.max(modified);
        if len > tail.offset {
            tail.read(file, len, output)?;
        }
        Ok(())
    }

    fn prune(
        &mut self,
        roots: &RootSnapshot,
        output: &mut Output<'_>,
    ) -> Result<(), CollectorError> {
        let gone = |(i, path): &FileKey| {
            !roots
                .roots
                .iter()
                .any(|(p, root)| p == i && path.starts_with(root))
                || path.try_exists().is_ok_and(|exists| !exists)
        };
        self.parked.retain(|key, _| !gone(key));
        let removed: Vec<_> = self.tails.keys().filter(|key| gone(key)).cloned().collect();
        for key in removed {
            if let Some(mut tail) = self.tails.remove(&key) {
                for event in tail.parser.finish(Utc::now()) {
                    output.send(event)?;
                }
            }
        }
        Ok(())
    }
}

/// The first line start at or after `from` and an anchor for the bytes just before it. With no line break
/// after `from`, the end of the file (an incomplete record is read once it is complete).
fn line_start_after(file: &mut File, from: u64, len: u64) -> io::Result<(u64, Anchor)> {
    if from == 0 {
        return Ok((0, Anchor::default()));
    }
    // Starting one byte early finds `from` itself when a line ends right before it.
    file.seek(SeekFrom::Start(from - 1))?;
    let mut skipped = Vec::new();
    BufReader::new(file.take(len - (from - 1))).read_until(b'\n', &mut skipped)?;
    if skipped.last() != Some(&b'\n') {
        return Ok((len, Anchor::default()));
    }
    Ok((from - 1 + skipped.len() as u64, Anchor::from_line(&skipped)))
}

// A copy-truncate followed by rapid regrowth may preserve both file ID and length.
// Compare a short digest at the committed cursor without retaining any log bytes.
fn digest(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    hash.finish()
}

#[derive(Default)]
struct Anchor {
    count: usize,
    digest: u64,
}

impl Anchor {
    fn from_line(line: &[u8]) -> Self {
        let count = line.len().min(256);
        Self {
            count,
            digest: digest(&line[line.len() - count..]),
        }
    }

    fn matches(&self, file: &mut File, offset: u64) -> io::Result<bool> {
        if self.count == 0 {
            return Ok(true);
        }
        let mut bytes = [0; 256];
        file.seek(SeekFrom::Start(offset - self.count as u64))?;
        file.read_exact(&mut bytes[..self.count])?;
        Ok(digest(&bytes[..self.count]) == self.digest)
    }
}

struct Tail {
    id: FileId,
    offset: u64,
    anchor: Anchor,
    /// Latest modification time seen; the least recent tails are parked first.
    modified: SystemTime,
    parser: Box<dyn FileParser>,
}

impl Tail {
    /// Feeds the first line (session id, model, start time) to a parser that starts mid-file.
    fn feed_header(
        &mut self,
        file: &mut File,
        output: &mut Output<'_>,
    ) -> Result<(), CollectorError> {
        file.seek(SeekFrom::Start(0))?;
        let mut line = Vec::new();
        BufReader::new(file.take(HEADER_LIMIT.min(self.offset))).read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            return Ok(());
        }
        if let Ok(line) = std::str::from_utf8(&line)
            && let Ok(events) = self
                .parser
                .feed_line(line.trim_end_matches(['\r', '\n']), Utc::now())
        {
            for event in events {
                output.send(event)?;
            }
        }
        Ok(())
    }

    fn read(
        &mut self,
        mut file: File,
        len: u64,
        output: &mut Output<'_>,
    ) -> Result<(), CollectorError> {
        file.seek(SeekFrom::Start(self.offset))?;
        let mut reader = BufReader::new(file.take(len - self.offset));
        let mut line = Vec::new();
        let read_at = Utc::now();
        while !output.ctx.shutdown.is_cancelled() {
            line.clear();
            let size = reader.read_until(b'\n', &mut line)?;
            if line.last() != Some(&b'\n') {
                break; // Retry an incomplete record from its start after append.
            }
            if let Ok(line) = std::str::from_utf8(&line)
                && let Ok(events) = self
                    .parser
                    .feed_line(line.trim_end_matches(['\r', '\n']), read_at)
            {
                for event in events {
                    output.send(event)?;
                }
            }
            self.offset += size as u64;
            self.anchor = Anchor::from_line(&line);
        }
        Ok(())
    }
}

fn run(
    ctx: CollectorContext,
    env: &ParserEnv,
    parsers: &[Box<dyn AgentParser>],
    interval: Duration,
    limits: ScanLimits,
) -> Result<(), CollectorError> {
    let (tx, mut rx) = mpsc::channel(256);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if let Ok(event) = event
            && !matches!(event.kind, EventKind::Access(_))
        {
            // A full queue coalesces bursts. The periodic rescan covers dropped notifications.
            let _ = tx.try_send(event.paths);
        }
    })
    .ok();
    let mut roots = RootSnapshot::default();
    let mut files = Files {
        parsers,
        env,
        limits,
        tails: HashMap::new(),
        parked: HashMap::new(),
    };
    let mut output = Output {
        ctx: &ctx,
        runtime: Handle::current(),
        count: 0,
    };
    let runtime = Handle::current();
    let mut timer = tokio::time::interval(interval);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let paths = runtime.block_on(async {
            tokio::select! { biased;
                _ = ctx.shutdown.cancelled() => None,
                _ = timer.tick() => Some(None),
                Some(paths) = rx.recv(), if watcher.is_some() => Some(Some(paths)),
            }
        });
        match paths {
            None => return Ok(()),
            Some(None) => {
                roots.refresh(parsers, env, &mut watcher);
                let now = SystemTime::now();
                let mut found = Vec::new();
                for (i, path) in &roots.roots {
                    files.collect(*i, path, now, &ctx, &mut found);
                }
                files.read(found, &mut output)?;
                files.prune(&roots, &mut output)?;
                output.send(heartbeat("file-watcher", output.count, true, None))?;
            }
            Some(Some(paths)) => {
                let mut changed: BTreeSet<_> = paths.into_iter().collect();
                for _ in 0..rx.len() {
                    if let Ok(more) = rx.try_recv() {
                        changed.extend(more);
                    }
                }
                let now = SystemTime::now();
                let mut found = Vec::new();
                for path in changed {
                    // notify backends can spell paths differently from canonical roots on Windows.
                    let Ok(path) = fs::canonicalize(path) else {
                        continue;
                    };
                    for (i, root) in &roots.roots {
                        if path.starts_with(root) {
                            files.collect(*i, &path, now, &ctx, &mut found);
                        }
                    }
                }
                files.read(found, &mut output)?;
            }
        }
    }
}
