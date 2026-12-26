//! Shared helpers for the integration tests: real temporary
//! repositories built through libgit2 itself, no mocks anywhere.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use tempfile::TempDir;

/// One temporary repository with a configured identity.
#[allow(dead_code)]
pub struct TempRepo {
    pub dir: TempDir,
    pub repo: git2::Repository,
}

#[allow(dead_code)]
impl TempRepo {
    /// Creates and initializes the repository with `user.name` and
    /// `user.email` in its local config (so commits resolve an identity
    /// without touching any global state).
    pub fn new() -> Self {
        let dir = TempDir::new().expect("temp dir");
        let repo = git2::Repository::init(dir.path()).expect("init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Test Author").expect("name");
        config
            .set_str("user.email", "author@example.invalid")
            .expect("email");
        Self { dir, repo }
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    /// Writes one file and commits it. Returns the abbreviated commit
    /// id through `npp_git::commit` (the same path the application
    /// uses).
    pub fn commit_file(&self, path: &str, content: &str, message: &str) -> String {
        let full = self.root().join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("parent dirs");
        }
        std::fs::write(&full, content).expect("write file");
        let handle = npp_git::GitRepo::open(&self.root()).expect("open");
        npp_git::stage_paths(&handle, &[Path::new(path)]).expect("stage");
        npp_git::commit(&handle, message).expect("commit")
    }

    /// Overwrites an existing tracked file (no commit).
    pub fn modify_file(&self, path: &str, content: &str) {
        std::fs::write(self.root().join(path), content).expect("modify file");
    }

    /// Removes an existing tracked file (no commit).
    pub fn remove_file(&self, path: &str) {
        std::fs::remove_file(self.root().join(path)).expect("remove file");
    }

    pub fn handle(&self) -> npp_git::GitRepo {
        npp_git::GitRepo::open(&self.root()).expect("open")
    }
}

/// A cancellation flag wired so tests can cancel a clone mid-flight.
#[allow(dead_code)]
pub fn cancel_flag() -> (Arc<AtomicBool>, Arc<AtomicBool>) {
    let flag = Arc::new(AtomicBool::new(false));
    (flag.clone(), flag)
}

/// A no-op progress reporter for clones.
#[allow(dead_code)]
pub fn silent_progress() -> impl FnMut(npp_git::CloneProgress) -> bool {
    |_| true
}
