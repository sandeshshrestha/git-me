use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::graph::{self, Row};
use crate::settings::Hidden;

const DATE_FORMAT: &str = "--date=format-local:%Y-%m-%d %H:%M";
const LOG_FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ad%x1f%s%x1f%b%x1e";
const REF_FORMAT: &str = "--format=%(refname)%1f%(objectname)%1f%(*objectname)%1f%(upstream:short)%1f%(upstream:track)";

pub fn run<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(["-c", "core.quotepath=false", "-c", "color.ui=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("Could not run git: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if err.is_empty() {
        Err(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(err)
    }
}

pub fn version() -> Option<String> {
    run(Path::new("."), &["--version"]).ok().map(|v| v.trim().to_string())
}

pub fn locate(path: &Path) -> Result<(PathBuf, PathBuf), String> {
    let out = run(path, &["rev-parse", "--show-toplevel", "--absolute-git-dir"])
        .map_err(|_| format!("{} is not a Git repository", path.display()))?;
    let mut lines = out.lines();
    match (lines.next(), lines.next()) {
        (Some(top), Some(dir)) => Ok((PathBuf::from(top), PathBuf::from(dir))),
        _ => Err(format!("{} is not a Git repository", path.display())),
    }
}

pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    Local,
    Remote,
    Tag,
}

pub struct Ref {
    pub kind: RefKind,
    pub name: String,
    pub target: String,
    pub upstream: Option<String>,
    pub track: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct FileChange {
    pub code: char,
    pub path: String,
    pub old_path: Option<String>,
}

#[derive(Default)]
pub struct Status {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
}

impl Status {
    pub fn is_empty(&self) -> bool {
        self.staged.is_empty() && self.unstaged.is_empty()
    }
}

pub struct Stash {
    pub name: String,
    pub hash: String,
    pub subject: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum RepoState {
    #[default]
    Clean,
    Merging,
    Rebasing,
    CherryPicking,
    Reverting,
}

#[derive(Default)]
pub struct Snapshot {
    pub head: Option<String>,
    pub branch: Option<String>,
    pub refs: Vec<Ref>,
    pub remotes: Vec<String>,
    pub stashes: Vec<Stash>,
    pub status: Status,
    pub state: RepoState,
    pub commits: Vec<Commit>,
    pub graph: Vec<Row>,
    pub lanes: usize,
    pub more: bool,
}

pub fn load(repo: &Path, git_dir: &Path, limit: usize, hidden: &Hidden) -> Result<Snapshot, String> {
    let (head, branch, status) = parse_status(&run(
        repo,
        &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"],
    )?);
    let refs = parse_refs(&run(
        repo,
        &["for-each-ref", REF_FORMAT, "refs/heads", "refs/remotes", "refs/tags"],
    )?);
    let remotes = run(repo, &["remote"])?.lines().map(String::from).collect();
    let stashes = run(repo, &["stash", "list", "--format=%gd%x1f%H%x1f%s"])
        .map(|out| parse_stashes(&out))
        .unwrap_or_default();

    let commits = if head.is_none() && refs.is_empty() {
        Vec::new()
    } else {
        let mut args = vec![
            "log".to_string(),
            "--date-order".into(),
            DATE_FORMAT.into(),
            LOG_FORMAT.into(),
            format!("-n{limit}"),
        ];
        args.extend(hidden.local.iter().map(|b| format!("--exclude={b}")));
        args.push("--branches".into());
        args.extend(hidden.remote.iter().map(|b| format!("--exclude={b}")));
        args.push("--remotes".into());
        if !hidden.hides_tag("*") {
            args.extend(hidden.tags.iter().map(|t| format!("--exclude={t}")));
            args.push("--tags".into());
        }
        if head.is_some() {
            args.push("HEAD".into());
        }
        let shown: Vec<&Stash> = stashes.iter().filter(|s| !hidden.hides_stash(&s.hash)).collect();
        args.extend(shown.iter().map(|s| s.hash.clone()));
        let mut commits = parse_log(&run(repo, &args)?);
        if !shown.is_empty() {
            let mut helpers = Vec::new();
            for commit in commits.iter_mut().filter(|c| shown.iter().any(|s| s.hash == c.hash)) {
                helpers.extend(commit.parents.drain(1..));
            }
            commits.retain(|c| !helpers.contains(&c.hash));
        }
        commits
    };
    let (graph, lanes) = graph::layout(&commits);

    Ok(Snapshot {
        head,
        branch,
        refs,
        remotes,
        stashes,
        status,
        state: repo_state(git_dir),
        more: commits.len() >= limit,
        commits,
        graph,
        lanes,
    })
}

fn repo_state(git_dir: &Path) -> RepoState {
    if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        RepoState::Rebasing
    } else if git_dir.join("MERGE_HEAD").exists() {
        RepoState::Merging
    } else if git_dir.join("CHERRY_PICK_HEAD").exists() {
        RepoState::CherryPicking
    } else if git_dir.join("REVERT_HEAD").exists() {
        RepoState::Reverting
    } else {
        RepoState::Clean
    }
}

fn parse_status(out: &str) -> (Option<String>, Option<String>, Status) {
    let mut head = None;
    let mut branch = None;
    let mut status = Status::default();
    let mut entries = out.split('\0');
    while let Some(entry) = entries.next() {
        if let Some(oid) = entry.strip_prefix("# branch.oid ") {
            if oid != "(initial)" {
                head = Some(oid.to_string());
            }
        } else if let Some(name) = entry.strip_prefix("# branch.head ") {
            if name != "(detached)" {
                branch = Some(name.to_string());
            }
        } else if let Some(rest) = entry.strip_prefix("1 ") {
            let fields: Vec<&str> = rest.splitn(8, ' ').collect();
            if fields.len() == 8 {
                add_change(&mut status, fields[0], fields[7], None);
            }
        } else if let Some(rest) = entry.strip_prefix("2 ") {
            let fields: Vec<&str> = rest.splitn(9, ' ').collect();
            let old = entries.next();
            if fields.len() == 9 {
                add_change(&mut status, fields[0], fields[8], old);
            }
        } else if let Some(rest) = entry.strip_prefix("u ") {
            if let Some(path) = rest.splitn(10, ' ').nth(9) {
                status.unstaged.push(FileChange {
                    code: 'U',
                    path: path.to_string(),
                    old_path: None,
                });
            }
        } else if let Some(path) = entry.strip_prefix("? ") {
            status.unstaged.push(FileChange {
                code: '?',
                path: path.to_string(),
                old_path: None,
            });
        }
    }
    (head, branch, status)
}

fn add_change(status: &mut Status, xy: &str, path: &str, old: Option<&str>) {
    let mut codes = xy.chars();
    let (x, y) = (codes.next().unwrap_or('.'), codes.next().unwrap_or('.'));
    if x != '.' {
        status.staged.push(FileChange {
            code: x,
            path: path.to_string(),
            old_path: old.map(String::from),
        });
    }
    if y != '.' {
        status.unstaged.push(FileChange {
            code: y,
            path: path.to_string(),
            old_path: None,
        });
    }
}

fn parse_refs(out: &str) -> Vec<Ref> {
    let mut refs = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split('\x1f').collect();
        if f.len() < 5 {
            continue;
        }
        let (kind, name) = if let Some(n) = f[0].strip_prefix("refs/heads/") {
            (RefKind::Local, n)
        } else if let Some(n) = f[0].strip_prefix("refs/remotes/") {
            if n.ends_with("/HEAD") {
                continue;
            }
            (RefKind::Remote, n)
        } else if let Some(n) = f[0].strip_prefix("refs/tags/") {
            (RefKind::Tag, n)
        } else {
            continue;
        };
        refs.push(Ref {
            kind,
            name: name.to_string(),
            target: if f[2].is_empty() { f[1] } else { f[2] }.to_string(),
            upstream: Some(f[3]).filter(|u| !u.is_empty()).map(String::from),
            track: f[4].to_string(),
        });
    }
    refs
}

fn parse_stashes(out: &str) -> Vec<Stash> {
    out.lines()
        .filter_map(|line| {
            let mut f = line.splitn(3, '\x1f');
            Some(Stash {
                name: f.next()?.to_string(),
                hash: f.next()?.to_string(),
                subject: f.next()?.to_string(),
            })
        })
        .collect()
}

fn parse_log(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .filter_map(|record| {
            let mut f = record.trim_start_matches('\n').splitn(6, '\x1f');
            let hash = f.next().filter(|h| !h.is_empty())?.to_string();
            Some(Commit {
                hash,
                parents: f.next()?.split_whitespace().map(String::from).collect(),
                author: f.next()?.to_string(),
                date: f.next()?.to_string(),
                subject: f.next()?.to_string(),
                body: f
                    .next()?
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or_default()
                    .to_string(),
            })
        })
        .collect()
}

pub struct CommitDetail {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub message: String,
    pub files: Vec<FileChange>,
}

pub fn detail(repo: &Path, rev: &str) -> Result<CommitDetail, String> {
    let meta = run(
        repo,
        &[
            "show",
            "-s",
            DATE_FORMAT,
            "--format=%H%x1f%P%x1f%an <%ae>%x1f%ad%x1f%B",
            rev,
        ],
    )?;
    let mut f = meta.splitn(5, '\x1f');
    let mut field = || f.next().unwrap_or_default().to_string();
    let (hash, parents, author, date, message) = (field(), field(), field(), field(), field());
    let files = run(
        repo,
        &[
            "show",
            "--format=",
            "--name-status",
            "-z",
            "--diff-merges=first-parent",
            &hash,
        ],
    )?;
    Ok(CommitDetail {
        parents: parents.split_whitespace().map(String::from).collect(),
        files: parse_name_status(&files),
        message: message.trim_end().to_string(),
        hash,
        author,
        date,
    })
}

fn parse_name_status(out: &str) -> Vec<FileChange> {
    let mut items = out.split('\0');
    let mut files = Vec::new();
    while let Some(code) = items.next() {
        let Some(code) = code.trim_start_matches('\n').chars().next() else {
            continue;
        };
        if code == 'R' || code == 'C' {
            if let (Some(old), Some(new)) = (items.next(), items.next()) {
                files.push(FileChange {
                    code,
                    path: new.to_string(),
                    old_path: Some(old.to_string()),
                });
            }
        } else if let Some(path) = items.next() {
            files.push(FileChange {
                code,
                path: path.to_string(),
                old_path: None,
            });
        }
    }
    files
}

#[derive(Clone, PartialEq, Eq)]
pub enum DiffTarget {
    Commit { hash: String, file: FileChange },
    Staged(FileChange),
    Unstaged(FileChange),
}

impl DiffTarget {
    pub fn file(&self) -> &FileChange {
        match self {
            DiffTarget::Commit { file, .. } | DiffTarget::Staged(file) | DiffTarget::Unstaged(file) => file,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Hunk,
    Context,
    Add,
    Del,
    Note,
    Ours,
    Theirs,
    Marker,
}

pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

#[derive(Default)]
pub struct Diff {
    pub lines: Vec<DiffLine>,
    pub width: usize,
    pub note: Option<String>,
}

impl Diff {
    fn push(&mut self, kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) {
        let text = text.replace('\t', "    ");
        self.width = self.width.max(text.chars().count());
        self.lines.push(DiffLine { kind, old, new, text });
    }
}

pub fn diff(repo: &Path, target: &DiffTarget) -> Result<Diff, String> {
    let file = target.file();
    let mut args: Vec<&str> = match target {
        DiffTarget::Commit { hash, .. } => vec![
            "show",
            "--no-ext-diff",
            "--no-textconv",
            "--format=",
            "--diff-merges=first-parent",
            hash,
        ],
        DiffTarget::Staged(_) => vec!["diff", "--no-ext-diff", "--no-textconv", "--cached"],
        DiffTarget::Unstaged(f) if f.code == '?' => return Ok(untracked(&repo.join(&f.path))),
        DiffTarget::Unstaged(_) => vec!["diff", "--no-ext-diff", "--no-textconv"],
    };
    args.push("--");
    args.extend(file.old_path.as_deref());
    args.push(&file.path);
    Ok(parse_diff(&run(repo, &args)?))
}

fn untracked(path: &Path) -> Diff {
    let mut diff = Diff::default();
    match std::fs::read(path) {
        Err(e) => diff.note = Some(e.to_string()),
        Ok(bytes) if bytes.len() > 8 << 20 => diff.note = Some("File is too large to show".into()),
        Ok(bytes) if bytes.iter().take(8000).any(|&b| b == 0) => diff.note = Some("Binary file".into()),
        Ok(bytes) => {
            for (i, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
                diff.push(LineKind::Add, None, Some(i as u32 + 1), line);
            }
        }
    }
    diff
}

fn parse_diff(text: &str) -> Diff {
    let mut diff = Diff::default();
    let (mut old, mut new) = (0, 0);
    let mut in_hunk = false;
    let mut combined = false;
    let mut side = None;
    for line in text.lines() {
        if line.starts_with("@@") {
            in_hunk = true;
            combined = line.starts_with("@@@");
            if !combined {
                (old, new) = hunk_start(line);
            }
            diff.push(LineKind::Hunk, None, None, line);
            continue;
        }
        if !in_hunk {
            if line.starts_with("Binary files") {
                diff.note = Some("Binary file changed".into());
            }
            continue;
        }
        if combined {
            let marks: String = line.chars().take(2).collect();
            let text = line.get(2..).unwrap_or_default();
            let kind = if text.starts_with("<<<<<<<") {
                side = Some(LineKind::Ours);
                LineKind::Marker
            } else if text.starts_with("|||||||") {
                side = Some(LineKind::Context);
                LineKind::Marker
            } else if text.starts_with("=======") && side.is_some() {
                side = Some(LineKind::Theirs);
                LineKind::Marker
            } else if text.starts_with(">>>>>>>") {
                side = None;
                LineKind::Marker
            } else if let Some(kind) = side {
                kind
            } else if marks.contains('+') {
                LineKind::Add
            } else if marks.contains('-') {
                LineKind::Del
            } else {
                LineKind::Context
            };
            diff.push(kind, None, None, text);
            continue;
        }
        let rest = line.get(1..).unwrap_or_default();
        match line.as_bytes().first() {
            Some(b'+') => {
                diff.push(LineKind::Add, None, Some(new), rest);
                new += 1;
            }
            Some(b'-') => {
                diff.push(LineKind::Del, Some(old), None, rest);
                old += 1;
            }
            Some(b' ') => {
                diff.push(LineKind::Context, Some(old), Some(new), rest);
                old += 1;
                new += 1;
            }
            Some(b'\\') => diff.push(LineKind::Note, None, None, line),
            _ => in_hunk = false,
        }
    }
    if diff.lines.is_empty() && diff.note.is_none() {
        diff.note = Some("No content changes".into());
    }
    diff
}

fn hunk_start(line: &str) -> (u32, u32) {
    let mut parts = line.split_whitespace().skip(1);
    let mut number = |prefix: char| -> u32 {
        parts
            .next()
            .and_then(|p| p.strip_prefix(prefix))
            .and_then(|p| p.split(',').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    let old = number('-');
    (old, number('+'))
}
