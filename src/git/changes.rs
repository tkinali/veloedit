//! The list behind "Show Git Changes": every changed file of a repository, or of one folder
//! in it, as VS Code's source control view shows them: staged and not staged apart, deleted
//! files included, every file of a new folder on its own line.
//!
//! The sidebar colors (see [`super::status`]) answer "what does this row look like"; this
//! answers "what changed". It runs its own `git status` on a worker, only when the list is
//! opened or has to be refreshed, never in the background.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use super::status::run;

/// How a file differs from `HEAD`, ordered by what a folder should show of the files below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Untracked,
    Added,
    Deleted,
    Modified,
    Conflict,
}

impl Kind {
    pub fn letter(self) -> &'static str {
        match self {
            Kind::Untracked => "U",
            Kind::Added => "A",
            Kind::Deleted => "D",
            Kind::Modified => "M",
            Kind::Conflict => "!",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Absolute, under the folder that was asked for.
    pub path: PathBuf,
    pub kind: Kind,
}

/// The changes below one folder of one repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repo {
    /// The folder that was asked for (the repository's own folder, or one inside it).
    pub dir: PathBuf,
    pub name: String,
    /// In the index (`git add`), waiting for a commit.
    pub staged: Vec<Item>,
    /// In the working folder only (a file changed in both places is in both lists).
    pub unstaged: Vec<Item>,
    /// Changes that were left out because there were more than [`MAX_ITEMS`].
    pub omitted: usize,
}

impl Repo {
    pub fn count(&self) -> usize {
        self.staged.len() + self.unstaged.len()
    }
}

/// More changed files than this are counted but not listed.
pub const MAX_ITEMS: usize = 5_000;
/// Longest the whole asking may take before nobody waits for it any more.
const DEADLINE: Duration = Duration::from_secs(30);

/// [`fetch`] for each folder, on a worker thread, with a deadline. A folder that is not in a
/// repository (or when git is missing, or too slow) is left out.
pub async fn fetch_bounded(dirs: Vec<PathBuf>) -> Vec<Repo> {
    let job = crate::fsx::off_thread(move || dirs.iter().filter_map(|d| fetch(d)).collect::<Vec<_>>());
    crate::fsx::timeout(DEADLINE, job).await.flatten().unwrap_or_default()
}

/// Blocking: spawns `git` twice. Call from a worker.
pub fn fetch(dir: &Path) -> Option<Repo> {
    let prefix = String::from_utf8(run(dir, &["rev-parse", "--show-prefix"])?).ok()?;
    // `-uall`: every file of a new folder, not the folder. `--no-renames`: a rename is a new file
    // plus a deleted one. The pathspec keeps it to what is below `dir`; the paths in the answer
    // are relative to the repository's top, hence the prefix.
    let out = run(
        dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--no-renames", "--ignore-submodules=dirty", "--", "."],
    )?;
    Some(parse(dir, prefix.trim_end_matches(['\r', '\n']), &out))
}

fn kind_of(code: u8) -> Option<Kind> {
    match code {
        b'M' | b'T' => Some(Kind::Modified),
        b'A' => Some(Kind::Added),
        b'D' => Some(Kind::Deleted),
        _ => None,
    }
}

/// Parses `git status --porcelain=v1 -z`: `XY path` records separated by NUL. `X` is the index,
/// `Y` the working folder.
fn parse(dir: &Path, prefix: &str, out: &[u8]) -> Repo {
    let mut repo = Repo {
        dir: dir.to_path_buf(),
        name: dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned()),
        ..Repo::default()
    };
    let mut records = out.split(|b| *b == 0).filter(|r| !r.is_empty());
    while let Some(rec) = records.next() {
        if rec.len() < 4 || rec[2] != b' ' {
            continue;
        }
        let (x, y) = (rec[0], rec[1]);
        if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            records.next(); // a rename or copy is followed by its old name
        }
        let Some(rel) = String::from_utf8(rec[3..].to_vec()).ok().and_then(|p| p.strip_prefix(prefix).map(str::to_owned)) else {
            continue;
        };
        let rel = rel.trim_end_matches('/');
        if rel.is_empty() {
            continue;
        }
        // One component at a time: git writes `/`, and on Windows the folder's own separators are `\`.
        let path = rel.split('/').fold(dir.to_path_buf(), |p, part| p.join(part));

        let mut found: Vec<(bool, Kind)> = Vec::new(); // (staged, kind)
        match (x, y) {
            (b'?', b'?') => found.push((false, Kind::Untracked)),
            (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => found.push((false, Kind::Conflict)),
            _ => {
                found.extend(kind_of(x).map(|k| (true, k)));
                found.extend(kind_of(y).map(|k| (false, k)));
            }
        }
        for (staged, kind) in found {
            if repo.count() >= MAX_ITEMS {
                repo.omitted += 1;
                continue;
            }
            let list = if staged { &mut repo.staged } else { &mut repo.unstaged };
            list.push(Item { path: path.clone(), kind });
        }
    }
    repo
}

// ------------------------------------------------------------------------------- the rows

/// What can be folded (closed) in the list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fold {
    /// One repository (shown only when there are several).
    Repo(PathBuf),
    /// Its "Staged Changes" (`true`) or "Changes" (`false`) group.
    Group(PathBuf, bool),
    /// A folder (the deepest one of a chain such as `public / assets / images`) in that group.
    Dir(PathBuf, bool, PathBuf),
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Repo { fold: Fold, name: String, count: usize, open: bool },
    Group { fold: Fold, label: &'static str, count: usize, open: bool },
    /// A folder; `label` joins a chain of single-child folders with " / ". `tint` is the
    /// strongest change below it.
    Dir { fold: Fold, depth: usize, label: String, tint: Kind, open: bool },
    File { depth: usize, path: PathBuf, name: String, kind: Kind, staged: bool },
    /// "N more changes are not listed".
    More(usize),
}

#[derive(Default)]
struct Node {
    dirs: BTreeMap<String, Node>,
    files: Vec<(String, PathBuf, Kind)>,
    top: Option<Kind>,
}

/// What a folder shows of the file below it: a deleted file is not in the tree, so the folder
/// only says that something changed in it, as the sidebar does.
fn dir_kind(kind: Kind) -> Kind {
    if kind == Kind::Deleted { Kind::Modified } else { kind }
}

fn build(base: &Path, items: &[Item]) -> Node {
    let mut root = Node::default();
    for item in items {
        let shown = dir_kind(item.kind);
        let rel = item.path.strip_prefix(base).unwrap_or(&item.path);
        let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        let Some((name, dirs)) = parts.split_last() else { continue };
        let mut node = &mut root;
        node.top = node.top.max(Some(shown));
        for d in dirs {
            node = node.dirs.entry(d.clone()).or_default();
            node.top = node.top.max(Some(shown));
        }
        node.files.push((name.clone(), item.path.clone(), item.kind));
    }
    root
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

struct Walk<'a> {
    repo: &'a Path,
    staged: bool,
    folded: &'a HashSet<Fold>,
}

impl Walk<'_> {
    fn node(&self, node: &Node, at: &Path, depth: usize, out: &mut Vec<Row>) {
        let mut dirs: Vec<(&String, &Node)> = node.dirs.iter().collect();
        dirs.sort_by_key(|(n, _)| lower(n));
        for (name, child) in dirs {
            // A chain of folders with nothing else in them is one line.
            let (mut label, mut path, mut cur) = (name.clone(), at.join(name), child);
            while cur.files.is_empty() && cur.dirs.len() == 1 {
                let (n, c) = cur.dirs.iter().next().expect("one entry");
                label = format!("{label} / {n}");
                path = path.join(n);
                cur = c;
            }
            let fold = Fold::Dir(self.repo.to_path_buf(), self.staged, path.clone());
            let open = !self.folded.contains(&fold);
            out.push(Row::Dir { fold, depth, label, tint: cur.top.unwrap_or(Kind::Modified), open });
            if open {
                self.node(cur, &path, depth + 1, out);
            }
        }
        let mut files: Vec<&(String, PathBuf, Kind)> = node.files.iter().collect();
        files.sort_by_key(|(n, _, _)| lower(n));
        for (name, path, kind) in files {
            out.push(Row::File { depth, path: path.clone(), name: name.clone(), kind: *kind, staged: self.staged });
        }
    }
}

/// The lines of the list, top to bottom, with the folded parts left out.
pub fn rows(repos: &[Repo], folded: &HashSet<Fold>) -> Vec<Row> {
    let mut out = Vec::new();
    let several = repos.len() > 1;
    for repo in repos {
        if several && repo.count() == 0 {
            continue; // of a folder of sites, the clean ones are not worth a line
        }
        let mut depth = 0;
        if several {
            let fold = Fold::Repo(repo.dir.clone());
            let open = !folded.contains(&fold);
            out.push(Row::Repo { fold, name: repo.name.clone(), count: repo.count(), open });
            if !open {
                continue;
            }
            depth = 1;
        }
        // "Staged Changes" and "Changes" only when something is staged; else the list is plain.
        let grouped = !repo.staged.is_empty();
        let groups: [(bool, &'static str, &[Item]); 2] = [(true, "Staged Changes", &repo.staged), (false, "Changes", &repo.unstaged)];
        for (staged, label, items) in groups {
            if items.is_empty() {
                continue;
            }
            let mut inner = depth;
            if grouped {
                let fold = Fold::Group(repo.dir.clone(), staged);
                let open = !folded.contains(&fold);
                out.push(Row::Group { fold, label, count: items.len(), open });
                if !open {
                    continue;
                }
                inner += 1;
            }
            let walk = Walk { repo: &repo.dir, staged, folded };
            walk.node(&build(&repo.dir, items), &repo.dir, inner, &mut out);
        }
    }
    let omitted: usize = repos.iter().map(|r| r.omitted).sum();
    if omitted > 0 {
        out.push(Row::More(omitted));
    }
    out
}

/// Everything in `repos` that can be folded: "collapse all" folds them all.
pub fn folds(repos: &[Repo]) -> Vec<Fold> {
    let mut out = Vec::new();
    let nothing = HashSet::new();
    for row in rows(repos, &nothing) {
        match row {
            Row::Repo { fold, .. } | Row::Group { fold, .. } | Row::Dir { fold, .. } => out.push(fold),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(p: &str, kind: Kind) -> Item {
        Item { path: PathBuf::from(p), kind }
    }

    fn repo(dir: &str, staged: Vec<Item>, unstaged: Vec<Item>) -> Repo {
        Repo { dir: PathBuf::from(dir), name: dir.rsplit('/').next().unwrap().into(), staged, unstaged, omitted: 0 }
    }

    /// The list of the VS Code screenshot this was made after.
    fn site() -> Repo {
        repo(
            "/w/site",
            vec![],
            vec![
                item("/w/site/templates/admin/mail_signatures.html.twig", Kind::Untracked),
                item("/w/site/config/admin_routes.yaml", Kind::Modified),
                item("/w/site/public/assets/images/signature-banner.jpg", Kind::Untracked),
                item("/w/site/src/Controller/AdminController.php", Kind::Modified),
                item("/w/site/templates/admin/base.html.twig", Kind::Modified),
            ],
        )
    }

    fn shape(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                Row::Repo { name, count, .. } => format!("repo {name} ({count})"),
                Row::Group { label, count, .. } => format!("group {label} ({count})"),
                Row::Dir { depth, label, tint, open, .. } => format!("{}{}{label} [{}]", "  ".repeat(*depth), if *open { "v " } else { "> " }, tint.letter()),
                Row::File { depth, name, kind, .. } => format!("{}{name} {}", "  ".repeat(*depth), kind.letter()),
                Row::More(n) => format!("+{n} more"),
            })
            .collect()
    }

    #[test]
    fn folders_with_one_folder_in_them_share_a_line_and_everything_is_sorted() {
        let rows = rows(&[site()], &HashSet::new());
        assert_eq!(
            shape(&rows),
            vec![
                "v config [M]",
                "  admin_routes.yaml M",
                "v public / assets / images [U]",
                "  signature-banner.jpg U",
                "v src / Controller [M]",
                "  AdminController.php M",
                "v templates / admin [M]",
                "  base.html.twig M",
                "  mail_signatures.html.twig U",
            ],
            "no group header when nothing is staged; a folder shows its strongest change"
        );
    }

    #[test]
    fn a_folded_folder_hides_what_is_inside_and_collapse_all_folds_every_header() {
        let repos = [site()];
        let all = folds(&repos);
        assert_eq!(all.len(), 4, "one per folder line");

        let one = Fold::Dir(PathBuf::from("/w/site"), false, PathBuf::from("/w/site/public/assets/images"));
        let shown = shape(&rows(&repos, &HashSet::from([one])));
        assert!(shown.contains(&"> public / assets / images [U]".to_owned()));
        assert!(!shown.iter().any(|l| l.contains("signature-banner")));
        assert_eq!(shown.len(), 8);

        let folded: HashSet<Fold> = all.into_iter().collect();
        assert_eq!(rows(&repos, &folded).len(), 4, "only the folders are left");
    }

    #[test]
    fn staged_changes_get_a_group_of_their_own_and_a_file_in_both_places_is_listed_twice() {
        let r = repo(
            "/w/site",
            vec![item("/w/site/a.txt", Kind::Added), item("/w/site/src/b.rs", Kind::Modified)],
            vec![item("/w/site/src/b.rs", Kind::Modified), item("/w/site/gone.txt", Kind::Deleted)],
        );
        assert_eq!(
            shape(&rows(&[r.clone()], &HashSet::new())),
            vec![
                "group Staged Changes (2)",
                "  v src [M]",
                "    b.rs M",
                "  a.txt A",
                "group Changes (2)",
                "  v src [M]",
                "    b.rs M",
                "  gone.txt D",
            ]
        );
        let closed = HashSet::from([Fold::Group(PathBuf::from("/w/site"), true)]);
        assert_eq!(shape(&rows(&[r], &closed))[0], "group Staged Changes (2)");
    }

    #[test]
    fn a_folder_with_only_a_deleted_file_in_it_is_modified_like_in_the_sidebar() {
        let r = repo("/w/s", vec![], vec![item("/w/s/old/gone.txt", Kind::Deleted), item("/w/s/new/x.txt", Kind::Untracked)]);
        assert_eq!(shape(&rows(&[r], &HashSet::new())), vec!["v new [U]", "  x.txt U", "v old [M]", "  gone.txt D"]);
    }

    #[test]
    fn several_repositories_are_headed_by_their_names_and_omitted_changes_are_counted() {
        let mut a = repo("/w/a.loc", vec![], vec![item("/w/a.loc/x.php", Kind::Modified)]);
        a.omitted = 7;
        let b = repo("/w/b.loc", vec![], vec![item("/w/b.loc/y.php", Kind::Untracked)]);
        let clean = repo("/w/c.loc", vec![], vec![]);
        let rows = rows(&[a, b, clean], &HashSet::new());
        assert_eq!(
            shape(&rows),
            vec!["repo a.loc (1)", "  x.php M", "repo b.loc (1)", "  y.php U", "+7 more"],
            "a site without changes has no line"
        );
    }

    #[test]
    fn the_parser_reads_staged_unstaged_deleted_untracked_and_conflicts() {
        let out = b"M  staged.rs\0 M work.rs\0MM both.rs\0A  new.rs\0 D gone.rs\0D  rm.rs\0?? fresh/a.txt\0UU clash.rs\0";
        let r = parse(Path::new("/r"), "", out);
        let names = |l: &[Item]| l.iter().map(|i| format!("{}{}", i.path.file_name().unwrap().to_string_lossy(), i.kind.letter())).collect::<Vec<_>>();
        assert_eq!(names(&r.staged), vec!["staged.rsM", "both.rsM", "new.rsA", "rm.rsD"]);
        assert_eq!(names(&r.unstaged), vec!["work.rsM", "both.rsM", "gone.rsD", "a.txtU", "clash.rs!"]);
        assert_eq!(r.omitted, 0);
    }

    #[test]
    fn paths_are_built_one_component_at_a_time() {
        let r = parse(Path::new("/r/src"), "src/", b" M src/deep/b.rs\0");
        let expected: PathBuf = ["/r/src", "deep", "b.rs"].iter().collect();
        assert_eq!(r.unstaged[0].path, expected);
        assert_eq!(r.unstaged[0].path.components().count(), expected.components().count());
    }

    #[test]
    fn a_folder_inside_a_repository_lists_only_what_is_below_it() {
        let out = b" M src/a.rs\0 M src/deep/b.rs\0";
        let r = parse(Path::new("/r/src"), "src/", out);
        assert_eq!(r.unstaged.iter().map(|i| i.path.clone()).collect::<Vec<_>>(), vec![PathBuf::from("/r/src/a.rs"), PathBuf::from("/r/src/deep/b.rs")]);
        assert_eq!(r.name, "src");
    }

    #[test]
    fn the_real_git_lists_what_the_parser_expects() {
        if std::process::Command::new("git").arg("--version").output().map_or(true, |o| !o.status.success()) {
            return; // no git here
        }
        let root = std::env::temp_dir().join(format!("veloedit-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        let sh = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        sh(&["init", "-q"]);
        for f in ["src/a.rs", "src/deep/b.rs", "keep.txt", "gone.txt"] {
            std::fs::write(root.join(f), "1\n").unwrap();
        }
        sh(&["add", "."]);
        sh(&["commit", "-q", "-m", "first"]);
        assert_eq!(fetch(&root).unwrap().count(), 0, "a clean checkout has no changes");

        std::fs::write(root.join("src/a.rs"), "2\n").unwrap(); // modified
        std::fs::remove_file(root.join("gone.txt")).unwrap(); // deleted
        std::fs::create_dir_all(root.join("new/inner")).unwrap();
        std::fs::write(root.join("new/inner/x.txt"), "x").unwrap(); // a new folder: its file is listed
        std::fs::write(root.join("new/y.txt"), "y").unwrap();
        std::fs::write(root.join("staged.txt"), "s\n").unwrap();
        sh(&["add", "staged.txt"]);
        std::fs::write(root.join("src/deep/b.rs"), "2\n").unwrap();
        sh(&["add", "src/deep/b.rs"]);
        std::fs::write(root.join("src/deep/b.rs"), "3\n").unwrap(); // staged and changed again

        let got = fetch(&root).unwrap();
        // The path below the repository, written with `/` whatever the system's separator is.
        let rel = |l: &[Item]| {
            l.iter()
                .map(|i| {
                    let below: Vec<_> = i.path.strip_prefix(&root).unwrap().components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                    format!("{}{}", below.join("/"), i.kind.letter())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(rel(&got.staged), vec!["src/deep/b.rsM", "staged.txtA"]);
        assert_eq!(rel(&got.unstaged), vec!["gone.txtD", "src/a.rsM", "src/deep/b.rsM", "new/inner/x.txtU", "new/y.txtU"]);

        // Asked for one folder: only what is below it, with paths under that folder.
        let sub = fetch(&root.join("src")).unwrap();
        assert_eq!(sub.name, "src");
        assert_eq!(rel(&sub.unstaged), vec!["src/a.rsM", "src/deep/b.rsM"]);
        assert!(fetch(&std::env::temp_dir().join("definitely-not-a-repo-veloedit")).is_none());
        std::fs::remove_dir_all(root).ok();
    }
}
