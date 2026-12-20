//! Replace in Files: batched, atomic, cancellation-safe file rewriting.
//!
//! This engine mirrors the Find in Files engine ([`crate::spawn_search`]) but
//! rewrites every file that contains at least one match, the way the
//! reference's Replace in Files does.
//!
//! # Matching semantics
//!
//! Identical to Find in Files for the same flags: [`SearchMode::Literal`]
//! escapes the pattern so every metacharacter matches itself, Regex mode
//! compiles the pattern with the Rust `regex` syntax, whole-word matching
//! wraps the pattern in `\b(?:...)\b`, and case handling uses the same
//! builder flag. Matches never span line breaks: like the Find in Files
//! engine and the in-buffer search, files are processed line by line, so a
//! pattern can never match across a line boundary. Replacement text follows
//! the in-buffer convention: verbatim in literal mode, `$0`/`$1`/... and
//! `${name}` capture-group expansion (with `$$` for a literal `$`) in regex
//! mode.
//!
//! # Encoding safety
//!
//! A file is only rewritten when its content can be decoded **exactly** and
//! re-encoded byte-identically outside the replaced spans. The engine
//! accepts UTF-8 (with or without a BOM) and UTF-16 LE/BE with a BOM.
//! Anything else — invalid UTF-8, BOM-less UTF-16, legacy code pages — is
//! skipped and counted, never lossily transcoded: a failed replace must not
//! corrupt the original file. Line terminators (LF, CRLF, CR, mixed, and a
//! missing final terminator) are preserved byte for byte.
//!
//! # Filesystem safety
//!
//! Every rewrite is atomic: the new content is written to a temporary file
//! in the destination directory, flushed to disk, then persisted over the
//! original name. On Unix the original file's permissions are copied to the
//! replacement. Files without matches are never touched at all. The engine
//! refuses to read files above [`MAX_REPLACE_FILE_BYTES`] and skips them
//! (counted in the summary) instead of buffering unbounded memory.
//!
//! # Events and cancellation
//!
//! Like Find in Files, events stream through a bounded channel that never
//! blocks the worker indefinitely: an abandoned consumer cannot pin the
//! thread. Per-file [`ReplaceEvent::File`] events are only emitted for
//! files that were actually rewritten or failed — files without matches and
//! silently skipped files only contribute to the final
//! [`ReplaceSummary`]. [`SearchHandle::cancel`] (shared with Find in Files)
//! stops the run between files; a cancelled run reports
//! `ReplaceSummary::cancelled` and no further writes.
//!
//! # Example
//!
//! ```no_run
//! use npp_search::{ReplaceEvent, ReplaceInFilesOptions, SearchMode, spawn_replace_in_files};
//! use std::path::PathBuf;
//!
//! let options = ReplaceInFilesOptions {
//!     pattern: "TODO(".to_owned(),
//!     replacement: "FIXME(".to_owned(),
//!     mode: SearchMode::Literal,
//!     ..ReplaceInFilesOptions::default()
//! };
//! let (rx, handle) = spawn_replace_in_files(PathBuf::from("src"), options).expect("valid run");
//! for event in rx {
//!     match event {
//!         ReplaceEvent::File(result) => {
//!             println!("{}: {:?}", result.path.display(), result.outcome);
//!         }
//!         ReplaceEvent::Done(summary) => {
//!             println!(
//!                 "{} files rewritten, {} replacements",
//!                 summary.files_replaced, summary.replacements
//!             );
//!         }
//!     }
//! }
//! ```

use std::fs::{self};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use grep_matcher::{Captures, Matcher};
use grep_regex::RegexMatcher;
use tempfile::NamedTempFile;

use crate::engine::{
    FinishGuard, build_overrides, build_walk_builder, compile_pattern, file_is_binary,
};
use crate::error::SearchError;
use crate::model::{CHANNEL_BOUND, CHANNEL_FULL_TIMEOUT, SearchMode};

/// Files above this size are skipped instead of buffered for replacement.
///
/// The engine reads and rewrites candidate files in memory to keep the
/// rewrite atomic; this bound keeps that memory finite even for enormous
/// files. 256 MiB comfortably covers text files; a truly huge log file that
/// exceeds it is reported in the summary instead of silently growing the
/// process.
pub const MAX_REPLACE_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Sleep between `try_send` retries while the channel is full.
const SEND_RETRY_SLEEP: Duration = Duration::from_millis(2);

/// Configuration for one Replace in Files run.
///
/// Defaults: literal mode, case-insensitive matching, no whole-word
/// requirement, every non-hidden file of the tree (ignore files honoured),
/// and an empty replacement (which deletes the matches).
#[derive(Clone, Debug)]
pub struct ReplaceInFilesOptions {
    /// Pattern to search for, interpreted according to [`Self::mode`].
    pub pattern: String,
    /// Text inserted in place of each match. In [`SearchMode::Regex`] mode
    /// capture groups expand (`$1`, `${name}`, `$$`); in literal mode the
    /// text is used verbatim. May be empty (deletion).
    pub replacement: String,
    /// How the pattern is interpreted. Default: [`SearchMode::Literal`].
    pub mode: SearchMode,
    /// Match case exactly when `true`. Default: `false`.
    pub case_sensitive: bool,
    /// Require matches at word boundaries (`\b` on both sides). Default: `false`.
    pub whole_word: bool,
    /// Whitelist globs (gitignore syntax), e.g. `["*.rs"]`. When non-empty,
    /// only files matching at least one glob are considered.
    pub include_globs: Vec<String>,
    /// Exclusion globs (gitignore syntax). Matching files are always skipped.
    pub exclude_globs: Vec<String>,
    /// Honour `.gitignore`, `.ignore` and `.git/info/exclude`, including
    /// parent-directory ignore files. Default: `true`.
    pub respect_ignore_files: bool,
    /// Include hidden files and directories (dot-prefixed). Default: `false`.
    pub include_hidden: bool,
}

impl Default for ReplaceInFilesOptions {
    fn default() -> Self {
        ReplaceInFilesOptions {
            pattern: String::new(),
            replacement: String::new(),
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
            include_globs: Vec::new(),
            exclude_globs: Vec::new(),
            respect_ignore_files: true,
            include_hidden: false,
        }
    }
}

/// What happened to one file during a Replace in Files run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplaceOutcome {
    /// The file was atomically rewritten with this many replacements.
    Replaced {
        /// Number of matches replaced in the file.
        replacements: u64,
    },
    /// The file was searched, contained no match, and was left untouched.
    NoMatches,
    /// The file was not searched; it is reported with the reason.
    Skipped(ReplaceSkip),
    /// The file could not be processed (read, write, or persist error);
    /// its original content is preserved. The message describes the error.
    Failed(String),
}

/// Why a file was not searched at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplaceSkip {
    /// The file contains NUL bytes (binary content).
    Binary,
    /// The file is neither valid UTF-8 nor UTF-16 with a BOM, so it cannot
    /// be rewritten safely without transcoding losses.
    Undecodable,
    /// The file exceeds [`MAX_REPLACE_FILE_BYTES`].
    TooLarge,
}

/// One per-file result, streamed for every rewritten or failed file.
#[derive(Clone, Debug)]
pub struct ReplaceFileResult {
    /// Path of the file this result describes.
    pub path: PathBuf,
    /// What happened to the file.
    pub outcome: ReplaceOutcome,
}

/// An event streamed from a Replace in Files run.
#[derive(Clone, Debug)]
pub enum ReplaceEvent {
    /// A file was rewritten ([`ReplaceOutcome::Replaced`]) or failed
    /// ([`ReplaceOutcome::Failed`]). Files without matches and silently
    /// skipped files are not streamed; they only count in the summary.
    File(ReplaceFileResult),
    /// The run has finished. Exactly one `Done` event is delivered per run
    /// unless the run was abandoned because no consumer kept receiving
    /// events.
    Done(ReplaceSummary),
}

/// Final statistics for a Replace in Files run, delivered as the last event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ReplaceSummary {
    /// Number of files the run attempted to search (every regular file it
    /// visited), including skipped and failed ones. Directories are not
    /// counted.
    pub files_visited: u64,
    /// Number of files atomically rewritten.
    pub files_replaced: u64,
    /// Number of files searched without a match, left untouched.
    pub files_no_matches: u64,
    /// Number of files skipped as binary, undecodable, or too large.
    pub files_skipped: u64,
    /// Number of files that failed to be read or written; their originals
    /// are preserved.
    pub files_failed: u64,
    /// Total number of replacements across all rewritten files.
    pub replacements: u64,
    /// `true` when cancellation was requested via [`crate::SearchHandle::cancel`].
    pub cancelled: bool,
}

/// Validates the inputs and starts the Replace in Files worker thread.
///
/// Like [`crate::spawn_search`], pattern and glob validation happen
/// synchronously; traversal and rewriting start on the worker thread only.
pub fn spawn_replace_in_files(
    root: PathBuf,
    options: ReplaceInFilesOptions,
) -> Result<(Receiver<ReplaceEvent>, crate::SearchHandle), SearchError> {
    if options.pattern.is_empty() {
        return Err(SearchError::EmptyPattern);
    }
    match std::fs::metadata(&root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(SearchError::RootMissing { root });
        }
        Err(e) => return Err(SearchError::Io(e)),
        Ok(_) => {}
    }

    let matcher = compile_pattern(
        &options.pattern,
        options.mode,
        options.whole_word,
        options.case_sensitive,
    )?;
    let overrides = build_overrides(&root, &options.include_globs, &options.exclude_globs)?;

    let (tx, rx) = sync_channel::<ReplaceEvent>(CHANNEL_BOUND);
    let cancelled = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let handle = crate::SearchHandle::with_flags(cancelled.clone(), finished.clone());
    let run = ReplaceRun {
        tx,
        cancelled: cancelled.clone(),
        finished: finished.clone(),
        summary: ReplaceSummary::default(),
        aborted: false,
    };

    thread::Builder::new()
        .name("replace-in-files".to_owned())
        .spawn(move || {
            let _finish = FinishGuard {
                finished: run.finished.clone(),
            };
            run_replace(run, root, options, matcher, overrides);
        })
        .map(|_| (rx, handle))
        .map_err(SearchError::Io)
}

/// Shared mutable state of one replace run.
struct ReplaceRun {
    tx: SyncSender<ReplaceEvent>,
    cancelled: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    summary: ReplaceSummary,
    /// Set when the consumer is gone or the channel is stuck, so the worker
    /// stops delivering (but still finishes the current file).
    aborted: bool,
}

impl ReplaceRun {
    fn stop_requested(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

/// Executes the replace run on the worker thread.
fn run_replace(
    mut run: ReplaceRun,
    root: PathBuf,
    options: ReplaceInFilesOptions,
    matcher: RegexMatcher,
    overrides: Option<ignore::overrides::Override>,
) {
    let mut walk_builder =
        build_walk_builder(&root, options.respect_ignore_files, options.include_hidden);
    if let Some(overrides) = overrides {
        walk_builder.overrides(overrides);
    }

    for entry in walk_builder.build() {
        if run.stop_requested() || run.aborted {
            break;
        }
        let Ok(entry) = entry else {
            continue; // traversal errors (unreadable directories) are skipped
        };
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }

        run.summary.files_visited += 1;
        let path = entry.path().to_path_buf();
        let outcome = replace_file(&path, &options, &matcher, &run.cancelled);

        match outcome {
            ReplaceOutcome::Replaced { replacements } => {
                run.summary.files_replaced += 1;
                run.summary.replacements += replacements;
                send_event(
                    &mut run,
                    ReplaceEvent::File(ReplaceFileResult { path, outcome }),
                );
            }
            ReplaceOutcome::NoMatches => run.summary.files_no_matches += 1,
            ReplaceOutcome::Skipped(_) => run.summary.files_skipped += 1,
            ReplaceOutcome::Failed(message) => {
                run.summary.files_failed += 1;
                send_event(
                    &mut run,
                    ReplaceEvent::File(ReplaceFileResult {
                        path,
                        outcome: ReplaceOutcome::Failed(message),
                    }),
                );
            }
        }
    }

    run.summary.cancelled = run.cancelled.load(Ordering::SeqCst);
    let summary = run.summary;
    if !run.aborted {
        send_event(&mut run, ReplaceEvent::Done(summary));
    }
}

/// Searches one file and rewrites it atomically when it contains matches.
///
/// Never panics; every failure mode returns an outcome instead, and a failed
/// file keeps its original content.
fn replace_file(
    path: &Path,
    options: &ReplaceInFilesOptions,
    matcher: &RegexMatcher,
    cancelled: &AtomicBool,
) -> ReplaceOutcome {
    // Binary pre-scan, exactly like Find in Files so the two engines agree
    // on which files are candidates.
    match file_is_binary(path, cancelled) {
        Ok(false) => {}
        Ok(true) => return ReplaceOutcome::Skipped(ReplaceSkip::Binary),
        // Unreadable files (permissions, vanished): reported, not lost.
        Err(e) => return ReplaceOutcome::Failed(e.to_string()),
    }

    let Ok(metadata) = fs::metadata(path) else {
        return ReplaceOutcome::Failed("file metadata is unreadable".to_owned());
    };
    if metadata.len() > MAX_REPLACE_FILE_BYTES {
        return ReplaceOutcome::Skipped(ReplaceSkip::TooLarge);
    }
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(e) => return ReplaceOutcome::Failed(e.to_string()),
    };
    let Some(decoded) = decode_for_replace(&raw) else {
        return ReplaceOutcome::Skipped(ReplaceSkip::Undecodable);
    };

    let mut replacements: u64 = 0;
    let mut replaced = String::with_capacity(decoded.text.len());
    for (content, terminator) in line_spans(&decoded.text) {
        let mut dst: Vec<u8> = Vec::with_capacity(content.len() + options.replacement.len());
        let bytes = content.as_bytes();
        let mut last = 0usize;

        // Splice each match into `dst` ourselves, mirroring the in-buffer
        // replace: scanning always walks the original line, so a
        // replacement that would match its own output cannot loop.
        let mut caps = match matcher.new_captures() {
            Ok(caps) => caps,
            Err(e) => return ReplaceOutcome::Failed(e.to_string()),
        };
        let mut scan_failed: Option<String> = None;
        matcher
            .captures_iter(bytes, &mut caps, |caps| {
                let Some(m0) = caps.get(0) else { return false };
                dst.extend_from_slice(&bytes[last..m0.start()]);
                last = m0.end();
                match options.mode {
                    SearchMode::Literal => {
                        dst.extend_from_slice(options.replacement.as_bytes());
                    }
                    SearchMode::Regex => caps.interpolate(
                        |name| matcher.capture_index(name),
                        bytes,
                        options.replacement.as_bytes(),
                        &mut dst,
                    ),
                }
                replacements += 1;
                true
            })
            .map_err(|e| scan_failed.insert(e.to_string()))
            .ok();
        if let Some(message) = scan_failed {
            return ReplaceOutcome::Failed(message);
        }
        dst.extend_from_slice(&bytes[last..]);

        match String::from_utf8(dst) {
            Ok(line) => {
                replaced.push_str(&line);
                replaced.push_str(terminator);
            }
            Err(_) => {
                // The matcher plus replacement produced non-UTF-8 text,
                // which cannot happen for UTF-8 input; treat it as a
                // failure and keep the original file.
                return ReplaceOutcome::Failed("replacement produced non-UTF-8 text".to_owned());
            }
        }
    }

    if replacements == 0 {
        return ReplaceOutcome::NoMatches;
    }

    let encoded = encode_for_replace(&decoded, &replaced);
    if let Err(message) = write_atomic(path, &encoded) {
        return ReplaceOutcome::Failed(message);
    }
    ReplaceOutcome::Replaced { replacements }
}

/// The exact decode of a replaceable file.
struct DecodedFile {
    text: String,
    format: TextFormat,
}

#[derive(Clone, Copy)]
enum TextFormat {
    /// UTF-8 without a BOM.
    Utf8,
    /// UTF-8 with a three-byte BOM, re-emitted on write.
    Utf8Bom,
    /// UTF-16 little-endian with a two-byte BOM.
    Utf16Le,
    /// UTF-16 big-endian with a two-byte BOM.
    Utf16Be,
}

/// Decodes the raw bytes of a file exactly, or returns `None` when the
/// content cannot be re-encoded byte-identically (invalid UTF-8, BOM-less
/// UTF-16, or any legacy encoding).
fn decode_for_replace(raw: &[u8]) -> Option<DecodedFile> {
    let (format, payload): (TextFormat, &[u8]) = if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        (TextFormat::Utf8Bom, &raw[3..])
    } else if raw.starts_with(&[0xFF, 0xFE]) {
        (TextFormat::Utf16Le, &raw[2..])
    } else if raw.starts_with(&[0xFE, 0xFF]) {
        (TextFormat::Utf16Be, &raw[2..])
    } else {
        (TextFormat::Utf8, raw)
    };

    let text = match format {
        TextFormat::Utf8 | TextFormat::Utf8Bom => String::from_utf8(payload.to_vec()).ok()?,
        TextFormat::Utf16Le => decode_utf16_strict(payload, true)?,
        TextFormat::Utf16Be => decode_utf16_strict(payload, false)?,
    };
    Some(DecodedFile { text, format })
}

/// Decodes UTF-16 bytes strictly, rejecting lone surrogates and odd lengths.
fn decode_utf16_strict(bytes: &[u8], little_endian: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None; // a dangling byte is corruption, not text
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from(pair[0]) | (u16::from(pair[1]) << 8)
            } else {
                (u16::from(pair[0]) << 8) | u16::from(pair[1])
            }
        })
        .collect();
    let mut text = String::with_capacity(units.len());
    for unit in std::char::decode_utf16(units) {
        text.push(unit.ok()?);
    }
    Some(text)
}

/// Re-encodes the replaced text in the file's original format, including the
/// original BOM when the file had one.
fn encode_for_replace(decoded: &DecodedFile, text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 3);
    match decoded.format {
        TextFormat::Utf8 => out.extend_from_slice(text.as_bytes()),
        TextFormat::Utf8Bom => {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            out.extend_from_slice(text.as_bytes());
        }
        TextFormat::Utf16Le => {
            out.extend_from_slice(&[0xFF, 0xFE]);
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
        }
        TextFormat::Utf16Be => {
            out.extend_from_slice(&[0xFE, 0xFF]);
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
        }
    }
    out
}

/// Yields `(content, terminator)` pairs for every line of `text`.
///
/// Recognizes `\r\n`, `\n`, and `\r` terminators and preserves them
/// verbatim; the final line without a terminator is yielded with an empty
/// terminator. An empty input yields nothing.
fn line_spans(text: &str) -> LineSpans<'_> {
    LineSpans { text, pos: 0 }
}

struct LineSpans<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Iterator for LineSpans<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.text.len() {
            return None;
        }
        let rest = &self.text[self.pos..];
        let Some(break_at) = rest.find(['\r', '\n']) else {
            self.pos = self.text.len();
            return Some((rest, ""));
        };
        let (content, after) = rest.split_at(break_at);
        let terminator: &str = if after.starts_with("\r\n") {
            "\r\n"
        } else if after.starts_with('\r') {
            "\r"
        } else {
            "\n"
        };
        self.pos += content.len() + terminator.len();
        Some((content, terminator))
    }
}

/// Writes `bytes` to `path` atomically: a temporary file in the same
/// directory is written, flushed to disk, given the original file's
/// permissions (Unix), then renamed over the destination. A failure at any
/// point leaves the original file intact.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(dir)
        .map_err(|e| format!("could not create a temporary file: {e}"))?;
    if let Err(e) = temp.write_all(bytes) {
        return Err(format!("could not write the temporary file: {e}"));
    }
    if let Err(e) = temp.as_file().sync_all() {
        return Err(format!("could not flush the temporary file: {e}"));
    }

    #[cfg(unix)]
    if let Ok(original) = fs::metadata(path) {
        let permissions = original.permissions();
        if let Err(e) = fs::set_permissions(temp.path(), permissions) {
            return Err(format!("could not preserve file permissions: {e}"));
        }
    }

    temp.persist(path).map_err(|e| {
        format!(
            "could not replace {} with the new content: {}",
            path.display(),
            e.error
        )
    })?;

    // Make the directory entry durable too, so the rename survives a crash.
    #[cfg(unix)]
    if let Ok(dir_handle) = std::fs::File::open(dir) {
        let _ = dir_handle.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path; // keep the parameter used on all platforms
    Ok(())
}

/// Sends an event to the consumer without ever blocking indefinitely.
///
/// Mirrors the Find in Files sender: retries while the channel is full and
/// abandons the run when the receiver is dropped or stays full for
/// [`CHANNEL_FULL_TIMEOUT`].
fn send_event(run: &mut ReplaceRun, event: ReplaceEvent) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use tempfile::TempDir;

    /// Runs a replace synchronously and returns every event plus the handle.
    fn run_replace_sync(
        root: &Path,
        options: ReplaceInFilesOptions,
    ) -> (Vec<ReplaceEvent>, crate::SearchHandle, Result<(), String>) {
        let (rx, handle) = match spawn_replace_in_files(root.to_path_buf(), options) {
            Ok(pair) => pair,
            Err(e) => return (Vec::new(), handle_stub(), Err(e.to_string())),
        };
        let events = drain(rx);
        (events, handle, Ok(()))
    }

    fn handle_stub() -> crate::SearchHandle {
        let cancelled = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(true));
        crate::SearchHandle::with_flags(cancelled, finished)
    }

    fn drain(rx: Receiver<ReplaceEvent>) -> Vec<ReplaceEvent> {
        let mut events = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(30)) {
                Ok(event) => {
                    let done = matches!(event, ReplaceEvent::Done(_));
                    events.push(event);
                    if done {
                        return events;
                    }
                }
                Err(_) => return events,
            }
        }
    }

    fn write_file(path: &Path, contents: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, contents).expect("write test file");
    }

    fn summary_of(events: &[ReplaceEvent]) -> ReplaceSummary {
        events
            .iter()
            .find_map(|event| match event {
                ReplaceEvent::Done(summary) => Some(*summary),
                _ => None,
            })
            .expect("a Done event")
    }

    fn file_events(events: &[ReplaceEvent]) -> Vec<&ReplaceFileResult> {
        events
            .iter()
            .filter_map(|event| match event {
                ReplaceEvent::File(result) => Some(result),
                _ => None,
            })
            .collect()
    }

    fn literal(pattern: &str, replacement: &str) -> ReplaceInFilesOptions {
        ReplaceInFilesOptions {
            pattern: pattern.to_owned(),
            replacement: replacement.to_owned(),
            ..ReplaceInFilesOptions::default()
        }
    }

    #[test]
    fn replaces_literal_across_files() {
        let dir = TempDir::new().expect("tempdir");
        let a = dir.path().join("a.txt");
        let c = dir.path().join("sub/c.txt");
        write_file(&a, b"old new\nolder\n");
        write_file(&c, b"nothing here\n");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("old", "new"));
        result.expect("run ok");
        let summary = summary_of(&events);
        assert_eq!(summary.files_replaced, 1);
        assert_eq!(summary.files_no_matches, 1);
        assert_eq!(summary.replacements, 2);
        assert_eq!(fs::read(&a).unwrap(), b"new new\nnewer\n");
        assert_eq!(fs::read(&c).unwrap(), b"nothing here\n");
    }

    #[test]
    fn preserves_line_endings_and_final_line() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("mixed.txt");
        write_file(&file, b"alpha\r\nbeta\nlast line");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("beta", "gamma"));
        result.expect("run ok");
        assert_eq!(summary_of(&events).replacements, 1);
        assert_eq!(fs::read(&file).unwrap(), b"alpha\r\ngamma\nlast line");
    }

    #[test]
    fn regex_expands_captures() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("names.txt");
        write_file(&file, b"name: alice\nname: bob\n");

        let options = ReplaceInFilesOptions {
            pattern: r"name: (\w+)".to_owned(),
            replacement: "$1!".to_owned(),
            mode: SearchMode::Regex,
            ..ReplaceInFilesOptions::default()
        };
        let (events, _handle, result) = run_replace_sync(dir.path(), options);
        result.expect("run ok");
        assert_eq!(summary_of(&events).replacements, 2);
        assert_eq!(fs::read(&file).unwrap(), b"alice!\nbob!\n");
    }

    #[test]
    fn literal_replacement_is_verbatim() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("verbatim.txt");
        write_file(&file, b"key = value\n");

        let (_events, _handle, result) = run_replace_sync(dir.path(), literal("value", "$1$$"));
        result.expect("run ok");
        assert_eq!(fs::read(&file).unwrap(), b"key = $1$$\n");
    }

    #[test]
    fn whole_word_respected() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("words.txt");
        write_file(&file, b"cat catalog cat\n");

        let options = ReplaceInFilesOptions {
            whole_word: true,
            ..literal("cat", "dog")
        };
        let (events, _handle, result) = run_replace_sync(dir.path(), options);
        result.expect("run ok");
        assert_eq!(summary_of(&events).replacements, 2);
        assert_eq!(fs::read(&file).unwrap(), b"dog catalog dog\n");
    }

    #[test]
    fn case_sensitivity_follows_flag() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("case.txt");
        write_file(&file, b"Old old\n");

        let options = ReplaceInFilesOptions {
            case_sensitive: true,
            ..literal("Old", "New")
        };
        let (events, _handle, result) = run_replace_sync(dir.path(), options);
        result.expect("run ok");
        assert_eq!(summary_of(&events).replacements, 1);
        assert_eq!(fs::read(&file).unwrap(), b"New old\n");
    }

    #[test]
    fn include_globs_whitelist_files() {
        let dir = TempDir::new().expect("tempdir");
        let txt = dir.path().join("keep.txt");
        let rs = dir.path().join("skip.rs");
        write_file(&txt, b"old\n");
        write_file(&rs, b"old\n");

        let options = ReplaceInFilesOptions {
            include_globs: vec!["*.txt".to_owned()],
            ..literal("old", "new")
        };
        let (events, _handle, result) = run_replace_sync(dir.path(), options);
        result.expect("run ok");
        let summary = summary_of(&events);
        assert_eq!(summary.files_replaced, 1);
        assert_eq!(summary.files_no_matches, 0);
        // The .rs file is filtered out before being counted as visited.
        assert_eq!(summary.files_visited, 1);
        assert_eq!(fs::read(&txt).unwrap(), b"new\n");
        assert_eq!(fs::read(&rs).unwrap(), b"old\n");
    }

    #[test]
    fn exclude_globs_always_skip() {
        let dir = TempDir::new().expect("tempdir");
        let src = dir.path().join("main.rs");
        let target = dir.path().join("target/out.txt");
        write_file(&src, b"old\n");
        write_file(&target, b"old\n");

        let options = ReplaceInFilesOptions {
            exclude_globs: vec!["target/**".to_owned()],
            ..literal("old", "new")
        };
        let (events, _handle, result) = run_replace_sync(dir.path(), options);
        result.expect("run ok");
        assert_eq!(summary_of(&events).files_replaced, 1);
        assert_eq!(fs::read(&src).unwrap(), b"new\n");
        assert_eq!(fs::read(&target).unwrap(), b"old\n");
    }

    #[test]
    fn binary_files_are_skipped_untouched() {
        let dir = TempDir::new().expect("tempdir");
        let bin = dir.path().join("blob.bin");
        let text = dir.path().join("text.txt");
        write_file(&bin, b"old\x00old\n");
        write_file(&text, b"old\n");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("old", "new"));
        result.expect("run ok");
        let summary = summary_of(&events);
        assert_eq!(summary.files_skipped, 1);
        assert_eq!(summary.files_replaced, 1);
        assert_eq!(fs::read(&bin).unwrap(), b"old\x00old\n");
        assert_eq!(fs::read(&text).unwrap(), b"new\n");
    }

    #[test]
    fn invalid_utf8_is_skipped_untouched() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("legacy.dat");
        let original: &[u8] = b"old \xC3\x28 old\n";
        write_file(&file, original);

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("old", "new"));
        result.expect("run ok");
        let summary = summary_of(&events);
        assert_eq!(summary.files_skipped, 1);
        assert_eq!(summary.files_replaced, 0);
        assert_eq!(fs::read(&file).unwrap(), original);
    }

    #[test]
    fn utf16_le_with_bom_is_replaced_and_round_trips() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("utf16.txt");
        let mut original: Vec<u8> = vec![0xFF, 0xFE];
        for unit in "alpha\r\nbeta".encode_utf16() {
            original.extend_from_slice(&unit.to_le_bytes());
        }
        write_file(&file, &original);

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("beta", "gamma"));
        result.expect("run ok");
        assert_eq!(summary_of(&events).replacements, 1);

        let mut expected: Vec<u8> = vec![0xFF, 0xFE];
        for unit in "alpha\r\ngamma".encode_utf16() {
            expected.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(fs::read(&file).unwrap(), expected);
    }

    #[test]
    fn utf16_be_with_bom_is_replaced_and_round_trips() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("utf16be.txt");
        let mut original: Vec<u8> = vec![0xFE, 0xFF];
        for unit in "a\nb".encode_utf16() {
            original.extend_from_slice(&unit.to_be_bytes());
        }
        write_file(&file, &original);

        let (_events, _handle, result) = run_replace_sync(dir.path(), literal("b", "c"));
        result.expect("run ok");
        let mut expected: Vec<u8> = vec![0xFE, 0xFF];
        for unit in "a\nc".encode_utf16() {
            expected.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(fs::read(&file).unwrap(), expected);
    }

    #[test]
    fn utf8_bom_is_preserved() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("bom.txt");
        write_file(&file, b"\xEF\xBB\xBFx=old\n");

        let (_events, _handle, result) = run_replace_sync(dir.path(), literal("old", "new"));
        result.expect("run ok");
        assert_eq!(fs::read(&file).unwrap(), b"\xEF\xBB\xBFx=new\n");
    }

    #[test]
    fn files_without_matches_are_never_touched() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("plain.txt");
        write_file(&file, b"no target here\n");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("absent", "new"));
        result.expect("run ok");
        let summary = summary_of(&events);
        assert_eq!(summary.files_no_matches, 1);
        assert_eq!(summary.files_replaced, 0);
        assert_eq!(fs::read(&file).unwrap(), b"no target here\n");
        // No per-file event for untouched files.
        assert!(file_events(&events).is_empty());
    }

    #[test]
    fn empty_replacement_deletes_matches() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("delete.txt");
        write_file(&file, b"aaa bbb aaa\n");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("aaa", ""));
        result.expect("run ok");
        assert_eq!(summary_of(&events).replacements, 2);
        assert_eq!(fs::read(&file).unwrap(), b" bbb \n");
    }

    #[test]
    fn empty_pattern_is_rejected() {
        let dir = TempDir::new().expect("tempdir");
        let (events, _handle, result) = run_replace_sync(dir.path(), literal("", "x"));
        assert!(result.is_err());
        assert!(events.is_empty());
    }

    #[test]
    fn invalid_regex_is_rejected() {
        let dir = TempDir::new().expect("tempdir");
        let options = ReplaceInFilesOptions {
            mode: SearchMode::Regex,
            ..literal("(", "x")
        };
        let (events, _handle, result) = run_replace_sync(dir.path(), options);
        assert!(result.is_err());
        assert!(events.is_empty());
    }

    #[test]
    fn missing_root_is_rejected() {
        let missing = std::env::temp_dir().join("nppp-replace-missing-root");
        let options = literal("x", "y");
        assert!(spawn_replace_in_files(missing, options).is_err());
    }

    #[test]
    fn cancelled_run_reports_cancellation() {
        let dir = TempDir::new().expect("tempdir");
        // Enough files that the worker is still busy when cancel lands.
        for index in 0..500 {
            write_file(&dir.path().join(format!("f{index:03}.txt")), b"old body\n");
        }
        let (rx, handle) = spawn_replace_in_files(dir.path().to_path_buf(), literal("old", "new"))
            .expect("valid run");
        handle.cancel();
        let events = drain(rx);
        let summary = summary_of(&events);
        assert!(summary.cancelled);
        assert!(summary.files_replaced < 500);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_file_fails_without_losing_content() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("tempdir");
        let locked = dir.path().join("locked.txt");
        let other = dir.path().join("other.txt");
        write_file(&locked, b"old locked\n");
        write_file(&other, b"old other\n");
        // An unreadable file must fail the run for that file only; on Unix
        // the atomic rename would happily replace a merely read-only file,
        // so 0o000 (no read permission) is the failure case here.
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("old", "new"));
        result.expect("run ok");
        let summary = summary_of(&events);
        assert_eq!(summary.files_failed, 1);
        assert_eq!(summary.files_replaced, 1);

        let file_events = file_events(&events);
        assert_eq!(file_events.len(), 2);
        assert!(
            file_events
                .iter()
                .any(|r| r.path == locked && matches!(r.outcome, ReplaceOutcome::Failed(_)))
        );

        // Restore access and verify the original content survived.
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).expect("restore chmod");
        assert_eq!(fs::read(&locked).unwrap(), b"old locked\n");
        assert_eq!(fs::read(&other).unwrap(), b"new other\n");
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_preserved_on_rewrite() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("mode.txt");
        write_file(&file, b"old\n");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).expect("chmod");

        let (events, _handle, result) = run_replace_sync(dir.path(), literal("old", "new"));
        result.expect("run ok");
        assert_eq!(summary_of(&events).files_replaced, 1);
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("restore chmod");
    }

    #[test]
    fn line_spans_handle_every_terminator() {
        let spans: Vec<(&str, &str)> = line_spans("a\r\nb\nc\rd").collect();
        assert_eq!(
            spans,
            vec![("a", "\r\n"), ("b", "\n"), ("c", "\r"), ("d", "")]
        );
        let empty: Vec<(&str, &str)> = line_spans("").collect();
        assert!(empty.is_empty());
        let only_breaks: Vec<(&str, &str)> = line_spans("\n\n").collect();
        assert_eq!(only_breaks, vec![("", "\n"), ("", "\n")]);
    }

    #[test]
    fn decode_rejects_bomless_utf16_and_accepts_bom() {
        assert!(decode_for_replace(b"plain").is_some());
        assert!(decode_for_replace(b"\xEF\xBB\xBFplain").is_some());
        // Odd number of UTF-16 units: undecodable.
        assert!(decode_for_replace(&[0xFF, 0xFE, 0x41]).is_none());
        // Lone surrogate: undecodable.
        let lone: Vec<u8> = vec![0xFF, 0xFE, 0x00, 0xD8];
        assert!(decode_for_replace(&lone).is_none());
    }
}
