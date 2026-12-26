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
    /// The worktree's canonical spelling, when it resolves on disk.
    /// Windows hands the same directory to libgit2 and to the standard
    /// library in different forms (an 8.3 alias such as `RUNNER~1`
    /// against the full `runneradmin`), so this second spelling lets
    /// [`GitRepo::relative_path`] compare both sides.
    canonical_root: Option<PathBuf>,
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
        let canonical_root = std::fs::canonicalize(&workdir).ok();
        Ok(Self {
            inner,
            root: workdir,
            canonical_root,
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
    ///
    /// One physical worktree reaches the codebase under several
    /// spellings: Windows reports its temp directory to libgit2 in full
    /// while the standard library receives an 8.3 alias, and
    /// `canonicalize` adds a `\\?\` verbatim prefix. A failed textual
    /// strip therefore falls back to normalized comparison, and then
    /// to the input's resolved spelling, before declaring the path
    /// outside the worktree.
    pub fn relative_path(&self, path: &Path) -> Option<PathBuf> {
        if let Ok(relative) = path.strip_prefix(&self.root) {
            return Some(relative.to_path_buf());
        }
        if path.is_relative() {
            return Some(path.to_path_buf());
        }
        let roots = [Some(self.root.as_path()), self.canonical_root.as_deref()];
        for root in roots.iter().flatten() {
            if let Some(relative) = strip_normalized(path, root) {
                return Some(relative);
            }
        }
        let resolved = resolve_existing(path)?;
        for root in roots.iter().flatten() {
            if let Some(relative) = strip_normalized(&resolved, root) {
                return Some(relative);
            }
        }
        None
    }
}

/// Strips `root` from `path` after normalizing both spellings.
///
/// Windows accepts several spellings of one physical path: `\` and `/`
/// separators, `\\?\`-verbatim prefixes from `canonicalize`, and —
/// with `fold`, which the caller enables on Windows only, where the
/// default filesystem matches case-insensitively — different ASCII
/// case.
fn strip_normalized(path: &Path, root: &Path) -> Option<PathBuf> {
    strip_normalized_with(path, root, cfg!(windows))
}

fn strip_normalized_with(path: &Path, root: &Path, fold: bool) -> Option<PathBuf> {
    let path_text = comparable(path, fold);
    let root_text = comparable(root, fold);
    let rest = path_text.strip_prefix(&root_text)?;
    if rest.is_empty() {
        return Some(PathBuf::new());
    }
    // `C:\foo` is not inside `C:\fo`: without a trailing separator on
    // the root, the remainder must open with one.
    if !root_text.ends_with('\\') && !rest.starts_with('\\') {
        return None;
    }
    Some(PathBuf::from(rest.trim_start_matches('\\')))
}

/// One spelling of `path` that separator, verbatim-prefix, and (when
/// `fold`) case differences cannot tell apart.
fn comparable(path: &Path, fold: bool) -> String {
    let mut text = path.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{stripped}");
    } else if let Some(stripped) = text.strip_prefix(r"\\?\") {
        text = stripped.to_string();
    }
    while text.len() > 3 && text.ends_with('\\') {
        text.truncate(text.len() - 1);
    }
    if fold { text.to_lowercase() } else { text }
}

/// Resolves the real spelling of `path` as far as it exists on disk.
///
/// `canonicalize` needs every component to exist, and a buffer's file
/// may be deleted or never written. The alias information lives in
/// the directory part — the temp directory, not the file — so
/// resolving the deepest existing ancestor and appending the rest
/// restores a spelling that compares equal to the worktree's.
fn resolve_existing(path: &Path) -> Option<PathBuf> {
    let mut existing = path;
    let mut suffix = PathBuf::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            if suffix.as_os_str().is_empty() {
                return Some(real);
            }
            return Some(real.join(&suffix));
        }
        match existing.parent().zip(existing.file_name()) {
            Some((parent, name)) => {
                suffix = PathBuf::from(name).join(&suffix);
                existing = parent;
            }
            None => return None,
        }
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

    #[test]
    fn normalized_stripping_accepts_aliased_spellings() {
        let root = Path::new(r"C:\repo");
        let portable = |relative: Option<PathBuf>| {
            relative.map(|path| path.to_string_lossy().replace('\\', "/"))
        };
        // The same directory under different spellings — separators,
        // case, a canonicalize verbatim prefix — strips to the same
        // relative path.
        assert_eq!(
            portable(strip_normalized_with(
                Path::new(r"C:\repo\src\main.rs"),
                root,
                true
            )),
            Some("src/main.rs".to_string())
        );
        assert_eq!(
            portable(strip_normalized_with(
                Path::new(r"c:\REPO\src\main.rs"),
                root,
                true
            )),
            Some("src/main.rs".to_string())
        );
        assert_eq!(
            portable(strip_normalized_with(
                Path::new(r"\\?\C:\repo\src\main.rs"),
                root,
                true
            )),
            Some("src/main.rs".to_string())
        );
        assert_eq!(
            portable(strip_normalized_with(
                Path::new("C:/repo/src/main.rs"),
                root,
                true
            )),
            Some("src/main.rs".to_string())
        );
        // `C:\repo2` is a different directory, not a substring.
        assert_eq!(
            strip_normalized_with(Path::new(r"C:\repo2\main.rs"), root, true),
            None
        );
        // Outside Windows the filesystem matches case-sensitively, so
        // an aliased case must not strip there.
        assert_eq!(
            strip_normalized_with(Path::new(r"c:\REPO\src\main.rs"), root, false),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn relative_paths_resolve_aliased_inputs() {
        use std::os::unix::fs::symlink;
        let repo = TempDir::new().expect("tempdir");
        git2::Repository::init(repo.path()).expect("init");
        let handle = GitRepo::open(repo.path()).expect("open");

        // One worktree, two spellings: the input arrives through a
        // symlink while the handle was opened on the real directory,
        // and the target file does not even exist. This is the Windows
        // runner's situation (`RUNNER~1` beside `runneradmin`) made
        // portable.
        let alias_home = TempDir::new().expect("tempdir");
        let alias = alias_home.path().join("alias");
        symlink(repo.path(), &alias).expect("symlink");
        // The comparison goes through a portable form: `relative_path`
        // keeps the input's separators, and a Windows-spelled input on
        // another platform would carry them into the relative path.
        let portable = |relative: Option<PathBuf>| {
            relative.map(|path| path.to_string_lossy().replace('\\', "/"))
        };
        let through_alias = alias.join("src/main.rs");
        assert_eq!(
            portable(handle.relative_path(&through_alias)),
            Some("src/main.rs".to_string()),
            "an aliased input resolves against the real worktree"
        );

        // The mirror image: the handle opened through the alias, the
        // input in the real spelling.
        let aliased = GitRepo::open(&alias).expect("open");
        let real = repo.path().join("src/main.rs");
        assert_eq!(
            portable(aliased.relative_path(&real)),
            Some("src/main.rs".to_string()),
            "a real input resolves against an aliased worktree"
        );
    }
}
