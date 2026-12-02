//! Directory listing for the sidebar tree (one level at a time).

use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    /// Left out by `.gitignore`/`.ignore` (a build folder, `.env`, logs, ...). The sidebar shows
    /// it, dimmed: it is there on disk, and often it is the very file one has to edit. Ctrl+P and
    /// the project search still skip it.
    pub ignored: bool,
}

/// Lists the direct children of `dir`: directories first, then files, each group sorted
/// case-insensitively. Everything is listed except `.git`; what `.gitignore`/`.ignore` (even
/// outside a git repo) would leave out is marked [`Entry::ignored`]. Blocking: call from a
/// worker task.
pub fn read_dir(dir: &Path) -> Vec<Entry> {
    // Everything that is in the folder, listed first: a file created while this runs is then
    // either in this list and known to the rules below, or not in it (and found by the next
    // listing), never listed and wrongly marked as ignored. (See the filter below for the
    // opposite case, a file that vanishes while this runs.)
    let Ok(all) = std::fs::read_dir(dir) else { return Vec::new() };
    let all: Vec<std::fs::DirEntry> = all.filter_map(Result::ok).filter(|e| e.file_name() != ".git").collect();

    // What the ignore rules let through.
    let walker = ignore::WalkBuilder::new(dir)
        .max_depth(Some(1))
        .hidden(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|e| e.file_name() != ".git")
        .build();
    let shown: HashSet<OsString> = walker
        .filter_map(Result::ok)
        .filter(|e| e.depth() == 1)
        .map(|e| e.file_name().to_os_string())
        .collect();

    let mut out: Vec<Entry> = all
        .into_iter()
        // An entry the rules did not let through, and that is gone by now, was a file that came
        // and went while this ran (a save writes a temporary file first): not an ignored one.
        .filter(|e| shown.contains(&e.file_name()) || std::fs::symlink_metadata(e.path()).is_ok())
        .map(|e| {
            let path = e.path();
            // `is_dir()` on the path follows symlinks (symlinked dirs are dirs).
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir()) || path.is_dir();
            Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                ignored: !shown.contains(&e.file_name()),
                path,
                is_dir,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("veloedit-scan-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ignored_files_are_listed_and_marked_and_git_itself_is_not() {
        let d = folder("ignored");
        fs::create_dir_all(d.join(".git")).unwrap();
        fs::create_dir_all(d.join("build")).unwrap();
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join(".gitignore"), "build/\n*.log\n.env\n").unwrap();
        for f in ["a.txt", "debug.log", ".env", "build/out.o", "src/main.rs"] {
            fs::write(d.join(f), "x").unwrap();
        }

        let list = read_dir(&d);
        let seen: Vec<(&str, bool, bool)> = list.iter().map(|e| (e.name.as_str(), e.is_dir, e.ignored)).collect();
        assert_eq!(
            seen,
            vec![
                ("build", true, true),
                ("src", true, false),
                (".env", false, true),
                (".gitignore", false, false),
                ("a.txt", false, false),
                ("debug.log", false, true),
            ],
            "directories first, nothing is dropped but .git"
        );

        // A listing inside a folder the rules skip shows its contents.
        assert_eq!(read_dir(&d.join("build")).len(), 1);
        fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_plain_ignore_file_counts_outside_a_git_repository_too() {
        let d = folder("dotignore");
        fs::write(d.join(".ignore"), "secret.txt\n").unwrap();
        fs::write(d.join("secret.txt"), "x").unwrap();
        fs::write(d.join("open.txt"), "x").unwrap();
        let marks: Vec<(String, bool)> = read_dir(&d).into_iter().map(|e| (e.name, e.ignored)).collect();
        assert_eq!(marks, vec![(".ignore".into(), false), ("open.txt".into(), false), ("secret.txt".into(), true)]);
        fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_folder_that_cannot_be_read_lists_nothing() {
        assert!(read_dir(Path::new("/definitely/not/here")).is_empty());
    }
}
