//! Plugin tree discovery: finding candidate plugin DLLs on disk.
//!
//! The reference layout is `plugins/<FolderName>/<FolderName>.dll`,
//! one folder per plugin, with the folder name equal to the DLL base
//! name. The `Config` and `disabled` subfolders of `plugins` hold
//! settings and deactivated plugins and are never scanned (the
//! comparison is case-insensitive on Windows; this module matches
//! ASCII case-insensitively, which covers the real names). The scan
//! itself is pure I/O and fully portable.
//!
//! Order: candidates are returned sorted by folder name for
//! deterministic load order, mirroring the alphabetical order the
//! reference's directory enumeration produces on NTFS.

use std::path::{Path, PathBuf};

/// A discovered plugin candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCandidate {
    /// The DLL path (`plugins/<Folder>/<Folder>.dll`).
    pub dll_path: PathBuf,
    /// The folder name, which is also the registry key for
    /// plugin-to-plugin messaging and dock persistence.
    pub folder_name: String,
}

/// Subfolder names excluded from the scan: settings and deactivated
/// plugin storage, never plugin sources. Comparison is
/// case-insensitive.
const EXCLUDED: [&str; 2] = ["config", "disabled"];

/// Scans one `plugins` root and returns its candidates, sorted by
/// folder name.
///
/// A missing root is not an error: it yields no candidates (the
/// reference's `FindFirstFile` failing is the same outcome).
pub fn scan_root(root: &Path) -> Vec<PluginCandidate> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().into_owned();
        if folder_name.starts_with('.') {
            continue;
        }
        if EXCLUDED
            .iter()
            .any(|ex| folder_name.eq_ignore_ascii_case(ex))
        {
            continue;
        }
        let dll_path = entry.path().join(format!("{folder_name}.dll"));
        // The reference requires the <Folder>.dll file itself (a
        // directory with that name does not count).
        if let Ok(meta) = std::fs::metadata(&dll_path)
            && meta.is_file()
        {
            candidates.push(PluginCandidate {
                dll_path,
                folder_name,
            });
        }
    }
    candidates.sort_by(|a, b| a.folder_name.cmp(&b.folder_name));
    candidates
}

/// Scans every root in order and concatenates the candidates.
///
/// Duplicate folder names across roots (an installation tree and a
/// user tree both carrying `PluginX`) keep the first root's copy, like
/// the reference's `isInLoadedDlls` dedupe at load time; the later
/// copy is dropped.
pub fn scan_roots(roots: &[PathBuf]) -> Vec<PluginCandidate> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for root in roots {
        for candidate in scan_root(root) {
            if seen.insert(candidate.folder_name.clone()) {
                out.push(candidate);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        std::fs::write(path, b"stub").expect("write test file");
    }

    fn sample_tree(root: &Path) {
        let p = root.join("plugins");
        for name in ["Zeta", "Alpha", "mime"] {
            std::fs::create_dir_all(p.join(name)).expect("mkdir");
            touch(&p.join(name).join(format!("{name}.dll")));
        }
        std::fs::create_dir_all(p.join("Config")).expect("mkdir");
        touch(&p.join("Config").join("Config.dll"));
        std::fs::create_dir_all(p.join("disabled")).expect("mkdir");
        touch(&p.join("disabled").join("disabled.dll"));
        std::fs::create_dir_all(p.join("NoDll")).expect("mkdir");
        std::fs::create_dir_all(p.join("Mismatch")).expect("mkdir");
        touch(&p.join("Mismatch").join("Other.dll"));
    }

    #[test]
    fn finds_and_sorts_plugins() {
        let dir = tempfile::tempdir().expect("tempdir");
        sample_tree(dir.path());
        let found = scan_root(&dir.path().join("plugins"));
        let names: Vec<&str> = found.iter().map(|c| c.folder_name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Zeta", "mime"]);
        assert!(found[0].dll_path.ends_with("Alpha/Alpha.dll"));
    }

    #[test]
    fn missing_root_is_empty() {
        assert!(scan_root(Path::new("/nonexistent/plugins")).is_empty());
    }

    #[test]
    fn roots_dedupe_by_folder_name() {
        let a = tempfile::tempdir().expect("tempdir");
        let b = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(a.path().join("plugins/Dup")).expect("mkdir");
        touch(&a.path().join("plugins/Dup/Dup.dll"));
        std::fs::create_dir_all(b.path().join("plugins/Dup")).expect("mkdir");
        touch(&b.path().join("plugins/Dup/Dup.dll"));
        std::fs::create_dir_all(b.path().join("plugins/OnlyB")).expect("mkdir");
        touch(&b.path().join("plugins/OnlyB/OnlyB.dll"));

        let found = scan_roots(&[a.path().join("plugins"), b.path().join("plugins")]);
        let names: Vec<&str> = found.iter().map(|c| c.folder_name.as_str()).collect();
        assert_eq!(names, ["Dup", "OnlyB"]);
        // The first root's copy wins.
        assert!(found[0].dll_path.starts_with(a.path()));
    }
}
