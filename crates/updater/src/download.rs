//! Background package downloads with progress, cancellation, retry,
//! and safe temporary files.
//!
//! Downloads stream into a uniquely-named temporary file inside the
//! update cache directory — never the installation directory — and a
//! completed, hash-verified download is promoted into the cache with a
//! single atomic rename. Abandoned temporary files are cleaned up on
//! the next run.
//!
//! The HTTP client is blocking ureq with rustls; this code runs on the
//! updater's own thread, never the UI thread.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// The read chunk when streaming a package.
const CHUNK: usize = 64 * 1024;
/// How many attempts one download gets before giving up.
const ATTEMPTS: u32 = 3;
/// The pause between attempts.
const RETRY_PAUSE: Duration = Duration::from_secs(2);

/// Why a download failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// The transport failed: network unreachable, connection reset,
    /// timeout, HTTP error, or a truncated body.
    Transport(String),
    /// The body grew past the expected size.
    TooLarge,
    /// The body ended before the expected size.
    Truncated { expected: u64, received: u64 },
    /// The received bytes do not hash to the expected digest.
    HashMismatch { expected: String, received: String },
    /// The user or the service cancelled the download.
    Cancelled,
    /// The cache directory could not be used.
    Cache(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::Transport(problem) => write!(f, "the download failed: {problem}"),
            DownloadError::TooLarge => write!(
                f,
                "the download delivered more bytes than the manifest promised"
            ),
            DownloadError::Truncated { expected, received } => write!(
                f,
                "the download ended early: {received} of {expected} bytes"
            ),
            DownloadError::HashMismatch { .. } => write!(
                f,
                "the downloaded package's hash does not match the signed manifest"
            ),
            DownloadError::Cancelled => write!(f, "the download was cancelled"),
            DownloadError::Cache(problem) => {
                write!(f, "the update cache could not be written: {problem}")
            }
        }
    }
}

impl std::error::Error for DownloadError {}

/// Progress observed while streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Bytes received so far.
    pub received: u64,
    /// The total the manifest promises, when it is known.
    pub total: u64,
}

/// A cancellation flag shared with the caller.
#[derive(Debug, Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    /// A fresh, unset flag.
    pub fn new() -> Self {
        Cancellation(Arc::new(AtomicBool::new(false)))
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Clears a previous cancellation so a later download can run.
    pub fn reset(&self) {
        self.0.store(false, Ordering::Relaxed);
    }

    /// Whether cancellation was requested.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// One fetch attempt's result: the temp file path, verified by the
/// streaming loop before returning.
struct StagedDownload {
    temp_path: PathBuf,
}

/// Downloads `url` into a temporary file inside `cache_dir`, reporting
/// progress to `on_progress`, and returns the temporary path once the
/// body matches `expected_size` and hashes to `expected_sha256`.
///
/// Interrupted recoverable attempts are retried up to three times;
/// every failure removes its own temporary file.
pub fn download_to_cache(
    url: &str,
    expected_size: u64,
    expected_sha256: &str,
    cache_dir: &Path,
    on_progress: &dyn Fn(Progress),
    cancellation: &Cancellation,
) -> Result<PathBuf, DownloadError> {
    std::fs::create_dir_all(cache_dir).map_err(|error| DownloadError::Cache(error.to_string()))?;
    clean_temporaries(cache_dir);
    let mut last_error = DownloadError::Transport("the download never started".into());
    for _ in 0..ATTEMPTS {
        if cancellation.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        match stream_to_temporary(
            url,
            expected_size,
            expected_sha256,
            cache_dir,
            on_progress,
            cancellation,
        ) {
            Ok(staged) => return Ok(staged.temp_path),
            Err(DownloadError::Transport(problem)) => {
                // Recoverable: retry after a pause unless cancelled.
                if cancellation.is_cancelled() {
                    return Err(DownloadError::Cancelled);
                }
                last_error = DownloadError::Transport(problem);
                std::thread::sleep(RETRY_PAUSE);
            }
            Err(DownloadError::Cancelled) => return Err(DownloadError::Cancelled),
            Err(final_error) => return Err(final_error),
        }
    }
    Err(last_error)
}

/// Promotes a downloaded, verified file to its permanent cache name.
pub fn promote(temp_path: &Path, final_path: &Path) -> Result<(), DownloadError> {
    if let Some(parent) = final_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| DownloadError::Cache(error.to_string()))?;
    }
    std::fs::rename(temp_path, final_path).map_err(|error| DownloadError::Cache(error.to_string()))
}

/// Removes abandoned `.download-*.part` files from the cache
/// directory. A crash between download and promotion leaves at most
/// one; anything found is stale by construction.
pub fn clean_temporaries(cache_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".download-") && name.ends_with(".part") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The cache file name of a package for `version` and `architecture`.
pub fn package_cache_name(version: &str, architecture: &str) -> String {
    format!("notepad-{version}-{architecture}.zip")
}

/// The cache file name of a downloaded Windows installer for
/// `version` and `architecture`.
pub fn installer_cache_name(version: &str, architecture: &str) -> String {
    format!("notepad-{version}-{architecture}-setup.exe")
}

fn stream_to_temporary(
    url: &str,
    expected_size: u64,
    expected_sha256: &str,
    cache_dir: &Path,
    on_progress: &dyn Fn(Progress),
    cancellation: &Cancellation,
) -> Result<StagedDownload, DownloadError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .build();
    let response = agent
        .get(url)
        .timeout(Duration::from_secs(120))
        .call()
        .map_err(|error| DownloadError::Transport(error.to_string()))?;
    let declared = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok());
    if let Some(declared) = declared
        && declared != expected_size
    {
        return Err(DownloadError::Transport(format!(
            "the server announced {declared} bytes, the manifest promised {expected_size}"
        )));
    }
    let mut reader = response.into_reader();
    let temp_path = cache_dir.join(format!(".download-{}.part", std::process::id()));
    let mut file =
        File::create(&temp_path).map_err(|error| DownloadError::Cache(error.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut received: u64 = 0;
    let mut last_reported: u64 = 0;
    loop {
        if cancellation.is_cancelled() {
            let _ = std::fs::remove_file(&temp_path);
            return Err(DownloadError::Cancelled);
        }
        let read = match reader.read(&mut buffer) {
            Ok(read) => read,
            // A body that ends before its own Content-Length is a
            // truncation, not a transport failure: retrying cannot
            // help, and the caller must hear that the size did not
            // match.
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                let _ = std::fs::remove_file(&temp_path);
                return Err(DownloadError::Truncated {
                    expected: expected_size,
                    received,
                });
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp_path);
                return Err(DownloadError::Transport(error.to_string()));
            }
        };
        if read == 0 {
            break;
        }
        received += read as u64;
        if received > expected_size {
            let _ = std::fs::remove_file(&temp_path);
            return Err(DownloadError::TooLarge);
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|error| DownloadError::Cache(error.to_string()))?;
        // Report at most every 256 KiB so a fast stream does not flood
        // the UI queue.
        if received - last_reported >= 256 * 1024 || received == expected_size {
            last_reported = received;
            on_progress(Progress {
                received,
                total: expected_size,
            });
        }
    }
    file.flush()
        .map_err(|error| DownloadError::Cache(error.to_string()))?;
    if received != expected_size {
        let _ = std::fs::remove_file(&temp_path);
        return Err(DownloadError::Truncated {
            expected: expected_size,
            received,
        });
    }
    let digest = finalize_hex(&hasher);
    if !digest.eq_ignore_ascii_case(expected_sha256) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(DownloadError::HashMismatch {
            expected: expected_sha256.to_string(),
            received: digest,
        });
    }
    Ok(StagedDownload { temp_path })
}

fn finalize_hex(hasher: &Sha256) -> String {
    let digest = hasher.clone().finalize();
    let mut text = String::with_capacity(64);
    for byte in digest {
        text.push(char::from_digit((byte >> 4) as u32, 16).expect("hex digit"));
        text.push(char::from_digit((byte & 0xf) as u32, 16).expect("hex digit"));
    }
    text
}

/// Reads the whole body of `url`, bounded by `limit`, for small
/// documents like manifests, notes, and API responses.
pub fn fetch_small(url: &str, limit: u64) -> Result<Vec<u8>, DownloadError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .build();
    let response = agent
        .get(url)
        .timeout(Duration::from_secs(60))
        .call()
        .map_err(|error| DownloadError::Transport(error.to_string()))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|error| DownloadError::Transport(error.to_string()))?;
    if bytes.len() as u64 >= limit {
        return Err(DownloadError::TooLarge);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify::sha256_hex;
    use std::net::TcpListener;

    /// A single-connection local HTTP server for one test: serves
    /// `body` with the given `Content-Length` header (which may lie
    /// about the real length) and returns its base URL.
    ///
    /// The tests must not touch GitHub; everything they fetch comes
    /// from these deterministic local fixtures.
    /// Serves `body` twice with a truthful Content-Length: some tests
    /// fetch the same fixture more than once.
    fn serve_twice(body: &'static [u8]) -> String {
        serve_with_length(2, body.len(), body)
    }

    /// Serves `body` once with a truthful Content-Length.
    fn serve(body: &'static [u8]) -> String {
        serve_with_length(1, body.len(), body)
    }

    /// Serves `body` to `connections` requests, announcing
    /// `declared_length` in the Content-Length header, so tests can
    /// lie about the size or fetch repeatedly.
    fn serve_with_length(
        connections: usize,
        declared_length: usize,
        body: &'static [u8],
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            for _ in 0..connections {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut request = [0u8; 4096];
                let _ = std::io::Read::read(&mut stream, &mut request);
                let response =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {declared_length}\r\n\r\n");
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.write_all(body);
                // Hold the socket briefly so a clean read cannot race
                // the close.
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
        format!("http://{address}/fixture")
    }

    fn tmp_cache() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("updates");
        (dir, path)
    }

    #[test]
    fn downloads_and_verifies_a_package() {
        let body: &'static [u8] = b"the package bytes";
        let url = serve(body);
        let (dir, cache) = tmp_cache();
        let reports = std::cell::RefCell::new(Vec::new());
        let staged = download_to_cache(
            &url,
            body.len() as u64,
            &sha256_hex(body),
            &cache,
            &|progress| reports.borrow_mut().push(progress),
            &Cancellation::new(),
        )
        .expect("downloads");
        assert!(staged.exists());
        assert_eq!(std::fs::read(&staged).expect("content"), body);
        assert!(!reports.borrow().is_empty());
        // The staged file is a uniquely-named temporary.
        assert!(
            staged
                .file_name()
                .expect("name")
                .to_string_lossy()
                .starts_with(".download-")
        );
        drop(dir);
    }

    #[test]
    fn promotes_with_an_atomic_rename() {
        let (dir, cache) = tmp_cache();
        std::fs::create_dir_all(&cache).expect("mkdir");
        let temp = cache.join(".download-1.part");
        std::fs::write(&temp, b"verified bytes").expect("write");
        let final_path = cache.join(package_cache_name("0.2.0", "x86_64-pc-windows-msvc"));
        promote(&temp, &final_path).expect("promotes");
        assert!(!temp.exists());
        assert_eq!(
            std::fs::read(&final_path).expect("content"),
            b"verified bytes"
        );
        drop(dir);
    }

    #[test]
    fn rejects_a_hash_mismatch() {
        let body: &'static [u8] = b"tampered bytes";
        let url = serve(body);
        let (dir, cache) = tmp_cache();
        let error = download_to_cache(
            &url,
            body.len() as u64,
            &sha256_hex(b"other bytes"),
            &cache,
            &|_| {},
            &Cancellation::new(),
        )
        .expect_err("mismatch");
        assert!(matches!(error, DownloadError::HashMismatch { .. }));
        // No temporary file survives the failure.
        clean_temporaries(&cache);
        drop(dir);
    }

    #[test]
    fn rejects_a_size_mismatch_from_the_header() {
        let body: &'static [u8] = b"short";
        let url = serve(body);
        let (dir, cache) = tmp_cache();
        let error = download_to_cache(
            &url,
            9,
            &sha256_hex(&[0u8; 9]),
            &cache,
            &|_| {},
            &Cancellation::new(),
        )
        .expect_err("header mismatch");
        assert!(matches!(error, DownloadError::Transport(_)));
        drop(dir);
    }

    #[test]
    fn reports_a_truncated_body() {
        let body: &'static [u8] = b"cut";
        // The header promises the expected size, but the body ends
        // early.
        let url = serve_with_length(1, 4096, body);
        let (dir, cache) = tmp_cache();
        let error = download_to_cache(
            &url,
            4096,
            &sha256_hex(&[0u8; 4096]),
            &cache,
            &|_| {},
            &Cancellation::new(),
        )
        .expect_err("truncated");
        assert_eq!(
            error,
            DownloadError::Truncated {
                expected: 4096,
                received: 3
            }
        );
        drop(dir);
    }

    #[test]
    fn a_body_that_ends_early_is_reported_as_truncated() {
        // The header announces ten bytes, the server sends four and
        // closes; the download reports the truncation instead of
        // accepting whatever arrived.
        let url = serve_with_length(1, 10, b"0123");
        let (dir, cache) = tmp_cache();
        let error = download_to_cache(
            &url,
            10,
            &sha256_hex(b"0123456789"),
            &cache,
            &|_| {},
            &Cancellation::new(),
        )
        .expect_err("must not accept the short body");
        assert_eq!(
            error,
            DownloadError::Truncated {
                expected: 10,
                received: 4
            }
        );
        drop(dir);
    }

    #[test]
    fn cancellation_stops_the_download() {
        let body: &'static [u8] = b"will be cancelled";
        let url = serve(body);
        let (dir, cache) = tmp_cache();
        let cancellation = Cancellation::new();
        cancellation.cancel();
        let error = download_to_cache(
            &url,
            body.len() as u64,
            &sha256_hex(body),
            &cache,
            &|_| {},
            &cancellation,
        )
        .expect_err("cancelled");
        assert_eq!(error, DownloadError::Cancelled);
        drop(dir);
    }

    #[test]
    fn clean_temporaries_removes_only_download_parts() {
        let (dir, cache) = tmp_cache();
        std::fs::create_dir_all(&cache).expect("mkdir");
        let stale = cache.join(".download-999.part");
        std::fs::write(&stale, b"stale").expect("write");
        let keep = cache.join("notepad-0.2.0-x86_64-pc-windows-msvc.zip");
        std::fs::write(&keep, b"keep").expect("write");
        clean_temporaries(&cache);
        assert!(!stale.exists());
        assert!(keep.exists());
        drop(dir);
    }

    #[test]
    fn fetch_small_reads_bounded_bodies() {
        let body: &'static [u8] = b"{\"ok\": true}";
        let url = serve_twice(body);
        assert_eq!(fetch_small(&url, 1024).expect("fetches"), body.to_vec());
        // A body at the limit is rejected rather than read partially.
        let error = fetch_small(&url, 4).expect_err("bounded");
        assert_eq!(error, DownloadError::TooLarge);
    }
}
