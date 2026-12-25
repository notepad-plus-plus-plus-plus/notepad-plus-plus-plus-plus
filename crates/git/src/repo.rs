//! Repository discovery and the worktree handle.

use std::path::{Path, PathBuf};

use crate::error::{GitError, Result};

/// Walks up from `start_dir` to the enclosing Git worktree.
///
/// Returns the repository root — the directory that contains `.git`
/// (as a directory or as a worktree-link file) — or `None` when no
/// parent (including `start_dir` itself) is a worktree. Discovery stops
/// at the filesystem root and does not follow mounts beyond it; this
/// matches what `git rev-parse --show-toplevel` does for a normal
/// checkout.
pub fn discover(start_dir: &Path) -> Option<PathBuf> {
    let start = if start_dir.is_file() {
        start_dir.parent().unwrap_or(start_dir)
    } else {
        start_dir
    };
    let mut current = Some(start);
    while let Some(dir) = current {
        if is_worktree_root(dir) {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

fn is_worktree_root(dir: &Path) -> bool {
    let dot_git = dir.join(".git");
    // A worktree root has `.git` either as a real directory (a normal
    // checkout) or as a file pointing at the shared git dir (a linked
    // worktree). Anything else — a missing entry, a socket — does not
    // make the directory a root.
    dot_git.is_dir() || dot_git.is_file()
}

/// Head information for one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadInfo {
    /// The branch name when HEAD points at a branch (`main`), or `None`
    /// when HEAD is detached.
    pub branch: Option<String>,
    /// The abbreviated object id HEAD resolves to, when it resolves.
    pub commit: Option<String>,
    /// True when HEAD points at a commit directly instead of a branch.
    pub detached: bool,
    /// True when the repository exists but has no commits.
    pub unborn: bool,
}

/// A handle over one open Git worktree.
pub struct GitRepo {
    inner: git2::Repository,
    root: PathBuf,
}

impl std::fmt::Debug for GitRepo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GitRepo")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl GitRepo {
    /// Opens the worktree rooted at `root`. The path must be a
    /// repository (see [`discover`]).
    pub fn open(root: &Path) -> Result<Self> {
        let inner = git2::Repository::open(root)?;
        let workdir = inner
            .workdir()
            .ok_or_else(|| GitError::NotARepository(root.to_path_buf()))?
            .to_path_buf();
        Ok(Self {
            inner,
            root: workdir,
        })
    }

    /// The worktree root, as an absolute path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The wrapped libgit2 repository, for operations the crate does
    /// not surface yet. Callers stay inside this crate's types for
    /// everything the UI presents.
    pub(crate) fn inner(&self) -> &git2::Repository {
        &self.inner
    }

    /// Force-reloads the repository's shared index from disk.
    ///
    /// libgit2 caches one index per repository object; without this a
    /// handle opened before another process (or another handle of this
    /// crate) moved the index would stage, diff, and commit against a
    /// stale snapshot. Every index-touching operation starts here.
    pub(crate) fn refresh_index(&self) -> Result<()> {
        let mut index = self.inner.index()?;
        index.read(true)?;
        Ok(())
    }

    /// Resolves HEAD into [`HeadInfo`].
    pub fn head(&self) -> Result<HeadInfo> {
        let head = match self.inner.find_reference("HEAD") {
            Ok(head) => head,
            Err(_) => {
                return Ok(HeadInfo {
                    branch: None,
                    commit: None,
                    detached: false,
                    unborn: true,
                });
            }
        };
        // `resolve` on HEAD when the repository is unborn reports an
        // error or an unborn branch depending on libgit2's version; a
        // symbolic target of `refs/heads/<name>` with no commit behind
        // it is the unborn case either way.
        let symbolic = head.symbolic_target().map(str::to_string);
        match self.inner.head() {
            Ok(head) => {
                let branch = if head.is_branch() {
                    head.shorthand().map(str::to_string)
                } else {
                    None
                };
                let detached = !head.is_branch();
                let commit = head.peel_to_commit().ok().map(|c| short_id(&c));
                Ok(HeadInfo {
                    branch,
                    commit,
                    detached,
                    unborn: false,
                })
            }
            Err(_) => Ok(HeadInfo {
                branch: symbolic
                    .as_deref()
                    .and_then(|target| target.strip_prefix("refs/heads/"))
                    .map(str::to_string),
                commit: None,
                detached: false,
                unborn: true,
            }),
        }
    }

    /// The repository-relative path of `path`.
    ///
    /// An absolute path inside the worktree maps to its relative form;
    /// a relative path is already treated as worktree-relative (the
    /// application always passes absolute tab paths, the tests pass
    /// bare names). Absolute paths outside the worktree return `None`.
    pub fn relative_path(&self, path: &Path) -> Option<PathBuf> {
        if let Ok(relative) = path.strip_prefix(&self.root) {
            return Some(relative.to_path_buf());
        }
        if path.is_relative() {
            return Some(path.to_path_buf());
        }
        None
    }
}

/// Renders a path the way libgit2's index and diff APIs want it:
/// worktree-relative with forward slashes on every platform.
pub(crate) fn posix_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The first characters of a commit's id — the short form UIs display.
pub(crate) fn short_id(commit: &git2::Commit<'_>) -> String {
    commit
        .as_object()
        .short_id()
        .ok()
        .and_then(|buf| String::from_utf8(buf.to_vec()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn discovery_walks_up_to_the_worktree_root() {
        let repo = TempDir::new().expect("tempdir");
        let root = repo.path().join("project");
        std::fs::create_dir_all(root.join("deep/nested")).expect("dirs");
        git2::Repository::init(&root).expect("init");

        assert_eq!(discover(&root), Some(root.clone()));
        assert_eq!(
            discover(&root.join("deep/nested")),
            Some(root.clone()),
            "discovery walks up through nested directories"
        );
        assert_eq!(discover(repo.path()), None, "the tempdir root is outside");
    }

    #[test]
    fn discovery_treats_a_git_file_as_a_root() {
        let repo = TempDir::new().expect("tempdir");
        let root = repo.path().join("linked");
        std::fs::create_dir_all(&root).expect("dir");
        // A linked worktree links its `.git` as a file; discovery must
        // accept it without opening anything.
        std::fs::write(
            root.join(".git"),
            "gitdir: /elsewhere/notepadrust.git/worktrees/linked\n",
        )
        .expect("write");
        assert_eq!(discover(&root), Some(root));
    }

    #[test]
    fn discovery_accepts_a_file_start() {
        let repo = TempDir::new().expect("tempdir");
        let root = repo.path().join("project");
        std::fs::create_dir_all(&root).expect("dir");
        git2::Repository::init(&root).expect("init");
        let file = root.join("src.rs");
        std::fs::write(&file, "fn main() {}\n").expect("write");
        assert_eq!(discover(&file), Some(root), "a file start uses its parent");
    }

    #[test]
    fn an_open_repo_reports_head_state() {
        let repo = TempDir::new().expect("tempdir");
        let git = git2::Repository::init(repo.path()).expect("init");
        let handle = GitRepo::open(repo.path()).expect("open");

        let head = handle.head().expect("head");
        assert!(head.unborn, "a fresh repository has no commits");
        assert!(
            head.branch.is_some(),
            "HEAD still names a branch (libgit2's default), got {head:?}"
        );
        assert!(!head.detached);

        // Create one commit: HEAD resolves and stops being unborn.
        let mut index = git.index().expect("index");
        let tree_id = index.write_tree().expect("tree");
        let tree = git.find_tree(tree_id).expect("tree object");
        let signature = git2::Signature::now("Test", "test@example.invalid").expect("signature");
        let oid = git
            .commit(Some("HEAD"), &signature, &signature, "initial", &tree, &[])
            .expect("commit");
        drop(index);

        let head = handle.head().expect("head");
        assert!(!head.unborn);
        assert!(head.branch.is_some());
        assert_eq!(
            head.commit.as_deref(),
            Some(&oid.to_string()[..7.min(oid.to_string().len())]),
            "the commit id is the abbreviated head id"
        );
        assert!(!head.detached);
    }

    #[test]
    fn relative_paths_map_inside_the_worktree() {
        let repo = TempDir::new().expect("tempdir");
        git2::Repository::init(repo.path()).expect("init");
        let handle = GitRepo::open(repo.path()).expect("open");
        let inside = repo.path().join("src/main.rs");
        assert_eq!(
            handle.relative_path(&inside),
            Some(PathBuf::from("src/main.rs"))
        );
        let outside = TempDir::new().expect("tempdir");
        assert!(handle.relative_path(outside.path()).is_none());
    }
}
