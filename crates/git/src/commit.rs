//! Commit creation and identity resolution.

use crate::error::{GitError, Result};
use crate::repo::GitRepo;

/// Writes the current index as one commit and returns its abbreviated
/// id.
///
/// The author and committer come from the repository's config, falling
/// back to the global Git config; a missing identity is a specific
/// error so the application can prompt. An index that matches HEAD
/// commits nothing and reports [`GitError::NothingToCommit`]; on an
/// unborn HEAD the index becomes the repository's first commit.
pub fn commit(repo: &GitRepo, message: &str) -> Result<String> {
    let message = message.trim();
    if message.is_empty() {
        return Err(GitError::NothingToCommit);
    }
    let (name, email) = commit_identity(repo)?;
    let signature = git2::Signature::now(&name, &email)?;

    // The index on disk is the commit's content — a handle that predates
    // someone else's staging must not write a stale tree.
    repo.refresh_index()?;
    let mut index = repo.inner().index()?;
    let tree_id = index.write_tree()?;
    index.write()?;
    let tree = repo.inner().find_tree(tree_id)?;

    // The parent list: HEAD's commit when HEAD resolves, nothing on an
    // unborn branch (a first commit).
    let parent_commit = match repo.inner().head() {
        Ok(head) => Some(head.peel_to_commit()?),
        Err(error) if error.code() == git2::ErrorCode::UnbornBranch => None,
        Err(error) if error.code() == git2::ErrorCode::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    if parent_commit
        .as_ref()
        .is_some_and(|parent| parent.tree_id() == tree.id())
    {
        return Err(GitError::NothingToCommit);
    }
    if parent_commit.is_none() && tree.is_empty() {
        // Unborn HEAD with an empty index would represent the same
        // empty state as never having committed.
        return Err(GitError::NothingToCommit);
    }
    let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();

    let oid = repo.inner().commit(
        Some("HEAD"),
        &signature,
        &signature,
        message,
        &tree,
        &parents,
    )?;
    Ok(oid.to_string()[..7.min(oid.to_string().len())].to_string())
}

/// Resolves the commit identity: repository config first, then the
/// global config.
pub fn commit_identity(repo: &GitRepo) -> Result<(String, String)> {
    let config = repo.inner().config()?;
    let name = config
        .get_string("user.name")
        .map_err(|_| GitError::NoIdentity("user.name".to_string()))?;
    let email = config
        .get_string("user.email")
        .map_err(|_| GitError::NoIdentity("user.email".to_string()))?;
    Ok((name, email))
}
