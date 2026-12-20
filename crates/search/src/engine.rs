//! Search engine internals: worker thread, traversal, and result delivery.
//!
//! # Streaming and bounded delivery
//!
//! Results are delivered through a bounded [`std::sync::mpsc::sync_channel`]
//! with a capacity of [`CHANNEL_BOUND`] events. The worker uses non-blocking
//! `try_send` and retries for a bounded time ([`CHANNEL_FULL_TIMEOUT`]); if
//! the channel stays full or the receiver is dropped, the worker stops
//! instead of blocking forever. This guarantees that an abandoned consumer
//! cannot pin a thread or accumulate unbounded memory.
//!
//! # Cancellation
//!
//! [`SearchHandle::cancel`] sets an atomic flag. The worker checks it between
//! files, between lines (in the sink callbacks), and between occurrences
//! within a line, and stops as soon as it is observed. A cancelled run still
//! delivers a final `Done` summary with `cancelled: true` when the consumer
//! is still connected.
//!
//! # Binary handling
//!
//! Every candidate file is streamed once and checked for NUL bytes before
//! being searched (UTF-16 with a BOM is exempt because the searcher
//! transcodes it). Files containing NUL are skipped entirely, so no matches
//! from binary files are ever reported. The searcher additionally runs with
//! `BinaryDetection::quit(b'\0')` as a second line of defence.
//!
//! # Ignore semantics
//!
//! With `respect_ignore_files = true`, the walker honours `.gitignore`,
//! `.ignore`, and `.git/info/exclude` files, including parent-directory
//! ignore files. `.gitignore` files are honoured even when the root is not
//! inside a git repository, and the machine-global gitignore is deliberately
//! ignored to keep results predictable. Hidden files and directories are
//! skipped unless `include_hidden = true`; that flag is independent of
//! `respect_ignore_files`. Glob filters (include whitelist / `!`-prefixed
//! exclusions) take precedence over ignore files, as implemented by
//! `ignore::overrides`.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{
    BinaryDetection, Searcher, SearcherBuilder, Sink, SinkContext, SinkContextKind, SinkFinish,
    SinkMatch,
};
use ignore::WalkBuilder;
use ignore::overrides::{Override, OverrideBuilder};

use crate::error::SearchError;
use crate::model::{
    CHANNEL_BOUND, CHANNEL_FULL_TIMEOUT, MAX_CONTEXT_LINES, MAX_LINE_BYTES, MAX_LINE_CHARS,
    MAX_SUBMATCHES_PER_LINE, SearchEvent, SearchHandle, SearchMatch, SearchMode, SearchOptions,
    SearchSummary,
};

/// Size of the streaming buffer used when scanning a file for NUL bytes.
const SCAN_BUFFER_SIZE: usize = 64 * 1024;

/// Sleep between `try_send` retries while the channel is full.
const SEND_RETRY_SLEEP: Duration = Duration::from_millis(2);

/// Shared mutable state of one search run.
struct SearchRun {
    /// Bounded channel to the consumer.
    tx: SyncSender<SearchEvent>,
    /// Cancellation flag shared with the `SearchHandle`.
    cancelled: Arc<AtomicBool>,
    /// Finished flag shared with the `SearchHandle`.
    finished: Arc<AtomicBool>,
    /// Hard cap on reported matches, if any.
    max_results: Option<u64>,
    /// Number of files the run attempted to search.
    files_visited: u64,
    /// Number of matches created (one per reported line).
    matches_counted: u64,
    /// Whether the run stopped early because the result cap was reached.
    truncated: bool,
    /// Whether the run was abandoned because no consumer kept receiving.
    aborted: bool,
}

impl SearchRun {
    fn stop_requested(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed) || self.aborted
    }

    fn cap_reached(&self) -> bool {
        self.max_results
            .is_some_and(|cap| self.matches_counted >= cap)
    }
}

/// Marks the run as finished on every exit path, including panics.
pub(crate) struct FinishGuard {
    pub(crate) finished: Arc<AtomicBool>,
}

impl Drop for FinishGuard {
    fn drop(&mut self) {
        self.finished.store(true, Ordering::SeqCst);
    }
}

/// Validates the root, compiles the pattern, and starts the worker thread.
///
/// Pattern and glob validation happen synchronously, so an invalid pattern or
/// filter is reported immediately. Traversal starts on the worker thread only;
/// this function never blocks on file I/O beyond the root existence check.
pub fn spawn_search(
    root: PathBuf,
    options: SearchOptions,
) -> Result<(Receiver<SearchEvent>, SearchHandle), SearchError> {
    match std::fs::metadata(&root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(SearchError::RootMissing { root });
        }
        Err(e) => return Err(SearchError::Io(e)),
        Ok(_) => {}
    }

    let matcher = build_matcher(&options)?;
    let overrides = build_overrides(&root, &options.include_globs, &options.exclude_globs)?;

    let (tx, rx) = sync_channel::<SearchEvent>(CHANNEL_BOUND);
    let cancelled = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let handle = SearchHandle::with_flags(cancelled.clone(), finished.clone());
    let run = SearchRun {
        tx,
        cancelled,
        finished,
        max_results: options.max_results,
        files_visited: 0,
        matches_counted: 0,
        truncated: false,
        aborted: false,
    };

    thread::Builder::new()
        .name("find-in-files".to_owned())
        .spawn(move || {
            let _finish = FinishGuard {
                finished: run.finished.clone(),
            };
            run_search(run, root, options, matcher, overrides);
        })
        .map(|_| (rx, handle))
        .map_err(SearchError::Io)
}

/// Builds the regex matcher according to the requested mode and flags.
///
/// Literal patterns are escaped so every metacharacter matches itself.
/// Whole-word matching wraps the pattern in `\b(?:...)\b`. Shared with the
/// Replace in Files engine, which must apply exactly the same matching
/// semantics as a search with the same flags.
pub(crate) fn compile_pattern(
    pattern: &str,
    mode: SearchMode,
    whole_word: bool,
    case_sensitive: bool,
) -> Result<RegexMatcher, SearchError> {
    let pattern = match mode {
        SearchMode::Literal => escape_regex_literal(pattern),
        SearchMode::Regex => pattern.to_owned(),
    };
    let pattern = if whole_word {
        format!("\\b(?:{pattern})\\b")
    } else {
        pattern
    };
    RegexMatcherBuilder::new()
        .case_insensitive(!case_sensitive)
        .build(&pattern)
        .map_err(|e| SearchError::InvalidPattern(e.to_string()))
}

fn build_matcher(options: &SearchOptions) -> Result<RegexMatcher, SearchError> {
    compile_pattern(
        &options.pattern,
        options.mode,
        options.whole_word,
        options.case_sensitive,
    )
}

/// Escapes every regular-expression metacharacter for literal matching.
///
/// Shared with the in-buffer search module, which applies the same literal
/// and whole-word conventions as `build_matcher`.
pub(crate) fn escape_regex_literal(pattern: &str) -> String {
    let mut escaped = String::with_capacity(pattern.len());
    for c in pattern.chars() {
        if matches!(
            c,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Builds the glob override matcher from include and exclude globs.
///
/// Include globs become whitelist entries: when any whitelist entry exists,
/// only files matching at least one of them are searched. Exclude globs
/// become `!`-prefixed entries and always exclude their matches. Shared with
/// the Replace in Files engine.
pub(crate) fn build_overrides(
    root: &Path,
    include_globs: &[String],
    exclude_globs: &[String],
) -> Result<Option<Override>, SearchError> {
    if include_globs.is_empty() && exclude_globs.is_empty() {
        return Ok(None);
    }
    let mut builder = OverrideBuilder::new(root);
    for glob in include_globs {
        builder
            .add(glob)
            .map_err(|e| SearchError::InvalidGlob(e.to_string()))?;
    }
    for glob in exclude_globs {
        let excluded = format!("!{glob}");
        builder
            .add(&excluded)
            .map_err(|e| SearchError::InvalidGlob(e.to_string()))?;
    }
    builder
        .build()
        .map(Some)
        .map_err(|e| SearchError::InvalidGlob(e.to_string()))
}

/// Configures the tree walker: ignore files, hidden entries, and the
/// deterministic sort order shared by Find in Files and Replace in Files.
pub(crate) fn build_walk_builder(
    root: &Path,
    respect_ignore_files: bool,
    include_hidden: bool,
) -> WalkBuilder {
    let mut walk_builder = WalkBuilder::new(root);
    if !respect_ignore_files {
        walk_builder.standard_filters(false);
    } else {
        // Honour .gitignore even outside a git repository; skip the
        // machine-global gitignore for predictable results.
        walk_builder.require_git(false);
        walk_builder.git_global(false);
    }
    // Hidden-file skipping is independent of ignore-file handling.
    walk_builder.hidden(!include_hidden);
    walk_builder.sort_by_file_path(|a, b| a.cmp(b));
    walk_builder
}

/// Executes the search on the worker thread: streams the tree, searches each
/// candidate file, and delivers events to the bounded channel.
fn run_search(
    mut run: SearchRun,
    root: PathBuf,
    options: SearchOptions,
    matcher: RegexMatcher,
    overrides: Option<Override>,
) {
    let context_lines =
        usize::try_from(options.context_lines.min(MAX_CONTEXT_LINES)).unwrap_or(usize::MAX);
    let mut searcher = SearcherBuilder::new()
        .line_number(true)
        .before_context(context_lines)
        .after_context(context_lines)
        .binary_detection(BinaryDetection::quit(b'\0'))
        .build();

    let mut walk_builder =
        build_walk_builder(&root, options.respect_ignore_files, options.include_hidden);
    if let Some(overrides) = overrides {
        walk_builder.overrides(overrides);
    }

    for entry in walk_builder.build() {
        if run.stop_requested() {
            break;
        }
        if run.cap_reached() {
            run.truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            continue; // traversal errors (for example unreadable directories) are skipped
        };
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue; // directories and symlinks are not searched
        }
        run.files_visited += 1;

        match file_is_binary(entry.path(), &run.cancelled) {
            Ok(false) => {}
            Ok(true) | Err(_) => continue, // binary or unreadable: skip
        }

        let mut sink = FileSink::new(
            &mut run,
            &matcher,
            entry.path().to_path_buf(),
            context_lines,
        );
        // Unreadable or malformed files are skipped; traversal continues.
        // The flush below still delivers matches reported before the error.
        let _ = searcher.search_path(&matcher, entry.path(), &mut sink);
        sink.flush_pending();

        if run.aborted {
            break;
        }
    }

    let summary = SearchSummary {
        files_visited: run.files_visited,
        matches: run.matches_counted,
        truncated: run.truncated,
        cancelled: run.cancelled.load(Ordering::SeqCst),
    };
    if !run.aborted {
        send_event(&mut run, SearchEvent::Done(summary));
    }
}

/// Sink implementation that turns grep-searcher events into `SearchEvent`s.
///
/// Matches are held back until their after-context is complete (or the file
/// ends) so each `SearchMatch` is delivered exactly once, fully populated.
struct FileSink<'a> {
    run: &'a mut SearchRun,
    matcher: &'a RegexMatcher,
    path: PathBuf,
    context_lines: usize,
    /// Ring buffer of the most recent before-context lines.
    before: VecDeque<(u64, String)>,
    /// The match currently waiting for its after-context.
    pending: Option<SearchMatch>,
}

impl<'a> FileSink<'a> {
    fn new(
        run: &'a mut SearchRun,
        matcher: &'a RegexMatcher,
        path: PathBuf,
        context_lines: usize,
    ) -> FileSink<'a> {
        FileSink {
            run,
            matcher,
            path,
            context_lines,
            before: VecDeque::new(),
            pending: None,
        }
    }

    /// Delivers the pending match, if one is waiting. Idempotent.
    fn flush_pending(&mut self) {
        if let Some(m) = self.pending.take() {
            send_event(self.run, SearchEvent::Match(m));
        }
    }

    /// Whether the sink should stop asking the searcher to continue.
    fn should_stop(&self) -> bool {
        self.run.stop_requested() || self.run.cap_reached()
    }
}

impl Sink for FileSink<'_> {
    type Error = io::Error;

    fn begin(&mut self, _searcher: &Searcher) -> Result<bool, Self::Error> {
        Ok(!self.should_stop())
    }

    fn matched(&mut self, _searcher: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        if self.should_stop() {
            self.run.truncated |= self.run.cap_reached();
            return Ok(false);
        }
        self.run.matches_counted += 1;
        self.flush_pending();

        let line_number = mat.line_number().unwrap_or(0);
        let line_text = decode_line(mat.bytes());
        let mut submatches = Vec::new();
        let find_result = self.matcher.find_iter(line_text.as_bytes(), |m| {
            if submatches.len() >= MAX_SUBMATCHES_PER_LINE || self.run.stop_requested() {
                return false;
            }
            submatches.push(m.start()..m.end());
            true
        });
        if let Err(e) = find_result {
            return Err(io::Error::other(e.to_string()));
        }

        let context_before = self.before.drain(..).collect();
        let m = SearchMatch {
            path: self.path.clone(),
            line_number,
            line_text,
            submatches,
            context_before,
            context_after: Vec::new(),
        };
        if self.context_lines > 0 {
            self.pending = Some(m);
        } else {
            send_event(self.run, SearchEvent::Match(m));
        }
        Ok(!self.should_stop())
    }

    fn context(
        &mut self,
        _searcher: &Searcher,
        ctx: &SinkContext<'_>,
    ) -> Result<bool, Self::Error> {
        if self.should_stop() {
            self.run.truncated |= self.run.cap_reached();
            return Ok(false);
        }
        let line = (ctx.line_number().unwrap_or(0), decode_line(ctx.bytes()));
        match ctx.kind() {
            SinkContextKind::Before => {
                self.before.push_back(line);
                while self.before.len() > self.context_lines {
                    self.before.pop_front();
                }
            }
            SinkContextKind::After => {
                if let Some(m) = self.pending.as_mut() {
                    m.context_after.push(line);
                    if m.context_after.len() >= self.context_lines {
                        self.flush_pending();
                    }
                }
            }
            SinkContextKind::Other => {} // passthru mode is never enabled
        }
        Ok(!self.should_stop())
    }

    fn context_break(&mut self, _searcher: &Searcher) -> Result<bool, Self::Error> {
        self.flush_pending();
        Ok(true)
    }

    fn binary_data(&mut self, _searcher: &Searcher, _offset: u64) -> Result<bool, Self::Error> {
        // The pre-scan should have skipped binary files; stop this file
        // defensively if one starts emitting binary data mid-search.
        Ok(false)
    }

    fn finish(&mut self, _searcher: &Searcher, _finish: &SinkFinish) -> Result<(), Self::Error> {
        self.flush_pending();
        Ok(())
    }
}

/// Sends an event to the consumer without ever blocking indefinitely.
///
/// Retries while the channel is full; abandons the run (setting `aborted`)
/// when the receiver is dropped or the channel stays full for
/// [`CHANNEL_FULL_TIMEOUT`]. Returns whether the event was delivered.
fn send_event(run: &mut SearchRun, event: SearchEvent) -> bool {
    if run.aborted {
        return false;
    }
    let mut event = event;
    let mut full_since: Option<Instant> = None;
    loop {
        match run.tx.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => {
                run.aborted = true;
                return false;
            }
            Err(TrySendError::Full(undelivered)) => {
                event = undelivered;
                let since = *full_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= CHANNEL_FULL_TIMEOUT {
                    run.aborted = true;
                    return false;
                }
                thread::sleep(SEND_RETRY_SLEEP);
            }
        }
    }
}

/// Streams the file and reports whether it contains a NUL byte.
///
/// Files whose content starts with a UTF-16 byte-order mark are never treated
/// as binary: their NUL bytes are consumed by the searcher's BOM sniffing and
/// transcoding, and the file is searched as text.
pub(crate) fn file_is_binary(path: &Path, cancelled: &AtomicBool) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 2];
    let mut header_len = 0;
    while header_len < header.len() {
        match file.read(&mut header[header_len..]) {
            Ok(0) => break,
            Ok(n) => header_len += n,
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    if header_len == header.len() && (header == [0xFF, 0xFE] || header == [0xFE, 0xFF]) {
        return Ok(false); // UTF-16 with BOM: searched as text via BOM sniffing
    }
    if header[..header_len].contains(&0) {
        return Ok(true);
    }

    let mut buffer = vec![0u8; SCAN_BUFFER_SIZE];
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(false);
        }
        match file.read(&mut buffer) {
            Ok(0) => return Ok(false),
            Ok(n) => {
                if buffer[..n].contains(&0) {
                    return Ok(true);
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Decodes one raw line (with terminators) into bounded `line_text`.
///
/// Trailing `\n`/`\r\n` are stripped, invalid UTF-8 is replaced lossily, and
/// the result is truncated to [`MAX_LINE_CHARS`] characters. Truncation bounds
/// memory for files with pathological single-line content: the raw input is
/// capped at [`MAX_LINE_BYTES`] bytes at a UTF-8 boundary before decoding.
fn decode_line(raw: &[u8]) -> String {
    let mut end = raw.len();
    if raw[..end].ends_with(b"\n") {
        end -= 1;
    }
    if raw[..end].ends_with(b"\r") {
        end -= 1;
    }
    let capped = if end > MAX_LINE_BYTES {
        floor_char_boundary(raw, MAX_LINE_BYTES)
    } else {
        end
    };
    let mut text = String::from_utf8_lossy(&raw[..capped]).into_owned();
    truncate_chars(&mut text, MAX_LINE_CHARS);
    text
}

/// Returns the largest index `<= i` that is a UTF-8 character boundary.
fn floor_char_boundary(bytes: &[u8], mut i: usize) -> usize {
    if i >= bytes.len() {
        return bytes.len();
    }
    while i > 0 && (bytes[i] & 0b1100_0000) == 0b1000_0000 {
        i -= 1;
    }
    i
}

/// Truncates the string in place to at most `max_chars` characters.
fn truncate_chars(text: &mut String, max_chars: usize) {
    if text.chars().count() <= max_chars {
        return;
    }
    if let Some((cut, _)) = text.char_indices().nth(max_chars) {
        text.truncate(cut);
    }
}
