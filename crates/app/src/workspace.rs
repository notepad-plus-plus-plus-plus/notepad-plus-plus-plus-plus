//! The Folder as Workspace panel's document model.
//!
//! Ported from the reference's `fileBrowser.cpp` semantics:
//!
//! - the panel holds a list of *root* folders; a root is added by absolute
//!   path, duplicates are refused, a root inside an existing root is
//!   revealed in the tree instead of being added, and a root *containing*
//!   an existing root is refused with the reference's message;
//! - one recursive scan materializes each root into a [`WorkspaceNode`]
//!   tree: folders first (case-insensitive alphabetical), then files;
//! - the flattened [`tree_items`] output feeds the component tree; every
//!   item's stable id is its full path, and the remembered
//!   expanded-folder set re-derives the expansion state, so rescans and
//!   restarts keep the tree looking the way the user left it;
//! - a polling signature watcher (see [`crate::watch`]) refreshes roots
//!   whose content changed outside the editor, like the reference's
//!   ReadDirectoryChangesW-based `FolderUpdater` threads, but portable.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui_kit::component::tree::TreeItem;

/// Hard cap on the directory entries one scan materializes per folder. The
/// reference lists every entry; the bound only protects the UI thread from
/// pathological folders, and a folder at the cap still shows its prefix.
const ENTRIES_PER_FOLDER_MAX: usize = 10_000;

/// One folder's snapshot: nested folders and plain file names, both sorted
/// case-insensitively, folders before files like the reference's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceNode {
    /// The folder's own name (or the full path label for roots).
    pub name: String,
    /// Nested folders, alphabetical, case-insensitive.
    pub dirs: Vec<WorkspaceNode>,
    /// Plain file names, alphabetical, case-insensitive.
    pub files: Vec<String>,
}

impl WorkspaceNode {
    /// An empty folder snapshot.
    pub fn empty(name: impl Into<String>) -> Self {
        WorkspaceNode {
            name: name.into(),
            dirs: Vec::new(),
            files: Vec::new(),
        }
    }
}

/// One scanned workspace root: the absolute path plus its content tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRoot {
    /// The root folder's absolute path.
    pub path: PathBuf,
    /// The root's scanned content.
    pub node: WorkspaceNode,
}

impl WorkspaceRoot {
    /// Scans `path` into a workspace root. The label is the path's last
    /// component, like the reference's root tree label; an unparseable tail
    /// falls back to the whole path spelled out.
    pub fn scan(path: impl Into<PathBuf>) -> WorkspaceRoot {
        let path = path.into();
        let label = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        WorkspaceRoot {
            node: scan_folder(&path, &label),
            path,
        }
    }
}

/// What the panel should do with a root the user asked to add, decided by
/// [`evaluate_new_root`] the way the reference's `addRootFolder` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootAdd {
    /// The folder is already a root: nothing changes.
    Duplicate,
    /// A sub-folder of an existing root: the reference selects the folder
    /// inside the tree instead of adding a second root. The payload is the
    /// root that already contains it.
    InsideExisting(PathBuf),
    /// The folder contains an existing root: the reference refuses with
    /// "A sub-folder of the folder you want to add exists". The payload is
    /// the contained root.
    ContainsExisting(PathBuf),
    /// The folder can become a new root.
    Ready,
}

/// The decision the panel makes for a candidate root against the existing
/// roots, matching the reference's `addRootFolder` checks.
pub fn evaluate_new_root(existing: &[PathBuf], candidate: &Path) -> RootAdd {
    for root in existing {
        if root == candidate {
            return RootAdd::Duplicate;
        }
        if root.starts_with(candidate) {
            return RootAdd::ContainsExisting(root.clone());
        }
        if candidate.starts_with(root) {
            return RootAdd::InsideExisting(root.clone());
        }
    }
    RootAdd::Ready
}

/// Reads `dir` into one node. Sub-folders recurse; a missing or unreadable
/// folder yields an empty node rather than an error, exactly like the
/// reference's tree, which simply shows nothing for a folder it cannot list.
pub fn scan_folder(dir: &Path, label: &str) -> WorkspaceNode {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return WorkspaceNode::empty(label),
    };
    let mut files: Vec<String> = Vec::new();
    let mut dirs: Vec<WorkspaceNode> = Vec::new();
    for entry in entries.flatten() {
        if files.len() + dirs.len() >= ENTRIES_PER_FOLDER_MAX {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir {
            dirs.push(scan_folder(&dir.join(&name), &name));
        } else {
            files.push(name);
        }
    }
    sort_names(&mut dirs, &mut files);
    WorkspaceNode {
        name: label.to_owned(),
        dirs,
        files,
    }
}

/// Sorts folders and files case-insensitively, folders first, in place.
fn sort_names(dirs: &mut [WorkspaceNode], files: &mut [String]) {
    dirs.sort_by_key(|dir| dir.name.to_lowercase());
    files.sort_by_key(|file| file.to_lowercase());
}

/// Builds the component tree items from the scanned roots.
///
/// Every item's id is its full path, so the panel can open, reveal, or
/// copy any row from its id alone. Roots expand when the remembered set
/// says the folder was expanded; plain folders keep the component's own
/// collapse state while the scan is fresh because [`WorkspaceRoot`]s are
/// rebuilt only when a change is reported.
pub fn tree_items(roots: &[WorkspaceRoot], expanded: &BTreeSet<PathBuf>) -> Vec<TreeItem> {
    let mut items = Vec::with_capacity(roots.len());
    for root in roots {
        items.push(build_item(
            &root.path,
            &root.node.name,
            expanded,
            &root.node,
        ));
    }
    items
}

/// Builds one tree item: a folder (root or nested) with children, or a file.
fn build_item(
    path: &Path,
    label: &str,
    expanded: &BTreeSet<PathBuf>,
    node: &WorkspaceNode,
) -> TreeItem {
    // The item is always a folder here: even an empty folder renders with a
    // folder identity, and the remembered expansion set still applies.
    let mut item = TreeItem::new(path.to_string_lossy().into_owned(), label).folder(true);
    if expanded.contains(path) {
        item = item.expanded(true);
    }
    for dir in &node.dirs {
        let child_path = path.join(&dir.name);
        item = item.child(build_item(&child_path, &dir.name, expanded, dir));
    }
    for file in &node.files {
        let child_path = path.join(file);
        item = item.child(TreeItem::new(
            child_path.to_string_lossy().into_owned(),
            file,
        ));
    }
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_and_nested_roots_are_classified() {
        let project = PathBuf::from("/work/project");
        let docs = PathBuf::from("/work/docs");
        let existing = vec![project.clone(), docs.clone()];

        assert_eq!(
            evaluate_new_root(&existing, &project),
            RootAdd::Duplicate,
            "the same folder again is a duplicate"
        );
        assert_eq!(
            evaluate_new_root(&existing, Path::new("/work/project/src")),
            RootAdd::InsideExisting(project.clone()),
            "a sub-folder of a root is revealed inside the tree"
        );
        assert_eq!(
            evaluate_new_root(&existing, Path::new("/work")),
            RootAdd::ContainsExisting(project.clone()),
            "a parent of a root is refused"
        );
        assert_eq!(
            evaluate_new_root(&existing, Path::new("/work/other")),
            RootAdd::Ready,
            "an unrelated folder becomes a root"
        );
    }

    #[test]
    fn scan_sorts_folders_before_files_case_insensitively() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        std::fs::write(dir.path().join("Zebra.txt"), "").expect("write");
        std::fs::write(dir.path().join("alpha.txt"), "").expect("write");
        std::fs::write(dir.path().join("Beta.md"), "").expect("write");
        std::fs::create_dir(dir.path().join("Zed")).expect("mkdir");
        std::fs::create_dir(dir.path().join("source")).expect("mkdir");

        let node = scan_folder(dir.path(), "root");
        let dir_names: Vec<&str> = node.dirs.iter().map(|d| d.name.as_str()).collect();
        let file_names: Vec<&str> = node.files.iter().map(String::as_str).collect();
        assert_eq!(dir_names, vec!["source", "Zed"], "folders sort first");
        assert_eq!(
            file_names,
            vec!["alpha.txt", "Beta.md", "Zebra.txt"],
            "files sort after folders, case-insensitively"
        );
    }

    #[test]
    fn a_missing_root_scans_empty_without_panicking() {
        let node = scan_folder(Path::new("/definitely/not/here"), "gone");
        assert_eq!(node, WorkspaceNode::empty("gone"));
    }

    #[test]
    fn tree_items_use_full_paths_as_ids_and_honor_expansion() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        std::fs::create_dir(dir.path().join("src")).expect("mkdir");
        std::fs::write(dir.path().join("src").join("main.rs"), "").expect("write");
        std::fs::write(dir.path().join("Cargo.toml"), "").expect("write");

        let root = WorkspaceRoot::scan(dir.path());
        let items = tree_items(std::slice::from_ref(&root), &BTreeSet::new());

        assert_eq!(items.len(), 1, "one root, one top-level item");
        let top = &items[0];
        assert_eq!(
            top.id,
            dir.path().to_string_lossy().into_owned(),
            "the root id is the full path"
        );
        assert!(top.is_folder(), "the root is a folder");
        assert!(!top.is_expanded(), "collapsed when nothing was remembered");
        let child_ids: Vec<String> = top
            .children
            .iter()
            .map(|child| child.id.to_string())
            .collect();
        assert!(child_ids.contains(&dir.path().join("src").to_string_lossy().into_owned()));
        assert!(
            child_ids.contains(&dir.path().join("Cargo.toml").to_string_lossy().into_owned()),
            "file rows are children of the root"
        );

        // The remembered expansion set expands exactly those folders.
        let expanded: BTreeSet<PathBuf> = [dir.path().join("src")].into_iter().collect();
        let items = tree_items(std::slice::from_ref(&root), &expanded);
        let src = items[0]
            .children
            .iter()
            .find(|child| child.id.ends_with("src"))
            .expect("the src folder is present");
        assert!(src.is_expanded());
    }

    #[test]
    fn root_labels_and_children_match_disk_layout() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        std::fs::create_dir(dir.path().join("src")).expect("mkdir");
        std::fs::write(dir.path().join("src").join("main.rs"), "").expect("write");
        std::fs::write(dir.path().join("top.txt"), "").expect("write");

        let root = WorkspaceRoot::scan(dir.path());
        assert_eq!(
            root.node.name,
            dir.path()
                .file_name()
                .expect("temp dirs have names")
                .to_string_lossy()
                .into_owned()
        );
        let names: Vec<&str> = root.node.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["src"]);
        // The nested walk reaches every file under the nested folder.
        fn walk_files(node: &WorkspaceNode, out: &mut Vec<String>) {
            out.extend(node.files.iter().cloned());
            for dir in &node.dirs {
                walk_files(dir, out);
            }
        }
        let mut walked = Vec::new();
        walk_files(&root.node, &mut walked);
        // The walk visits a folder's own files before descending.
        assert_eq!(walked, vec!["top.txt", "main.rs"]);
    }

    #[test]
    fn deep_nests_scan_recursively() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("src").join("deep")).expect("mkdirs");
        std::fs::write(dir.path().join("src").join("deep").join("x.rs"), "").expect("write");

        let root = WorkspaceRoot::scan(dir.path());
        assert!(root.node.dirs.iter().any(|d| d.name == "src"));
        let src = root
            .node
            .dirs
            .iter()
            .find(|d| d.name == "src")
            .expect("src scanned");
        assert!(src.dirs.iter().any(|d| d.name == "deep"));
        let deep = src
            .dirs
            .iter()
            .find(|d| d.name == "deep")
            .expect("deep scanned");
        assert_eq!(deep.files, vec!["x.rs".to_string()]);
    }
}
