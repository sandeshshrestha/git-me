use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::graph::{Layout, Row};
use crate::i18n::{tr, trf};
use crate::settings::Hidden;

const DATE_FORMAT: &str = "--date=format-local:%x %X";
const LOG_FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%ad%x1f%s%x1f%b%x1e";
const REF_FORMAT: &str = "--format=%(refname)%1f%(objectname)%1f%(*objectname)%1f%(upstream:short)%1f%(upstream:track)";

static SAFE: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());

fn command<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Command {
    let mut cmd = Command::new("git");
    if let Ok(safe) = SAFE.lock()
        && let Some((_, overrides)) = safe.iter().find(|(repo, _)| dir.starts_with(repo))
    {
        cmd.args(overrides);
    }
    cmd.current_dir(dir)
        .args(["-c", "core.quotepath=false", "-c", "color.ui=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_EDITOR", "true")
        .envs(crate::askpass::env());
    #[cfg(target_os = "macos")]
    if let Some(locale) = mac_locale() {
        cmd.env("LC_TIME", locale);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

#[cfg(target_os = "macos")]
fn mac_locale() -> Option<&'static str> {
    static LOCALE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    LOCALE
        .get_or_init(|| {
            if ["LC_ALL", "LC_TIME", "LANG"]
                .iter()
                .any(|v| std::env::var_os(v).is_some())
            {
                return None;
            }
            let out = Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
                .ok()?;
            let locale = String::from_utf8(out.stdout).ok()?;
            let locale = locale.trim().split('@').next()?;
            (!locale.is_empty()).then(|| format!("{locale}.UTF-8"))
        })
        .as_deref()
}

fn without_seconds(date: &str) -> String {
    if let Some((i, _)) = date.match_indices(':').nth(1)
        && date
            .get(i + 1..i + 3)
            .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return format!("{}{}", &date[..i], &date[i + 3..]);
    }
    date.to_string()
}

fn finish(out: std::process::Output) -> Result<String, String> {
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

pub fn run<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<String, String> {
    let out = command(dir, args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| trf("Could not run git: {error}", &[("error", &e.to_string())]))?;
    finish(out)
}

pub fn run_with_input<S: AsRef<OsStr>>(dir: &Path, args: &[S], input: &str) -> Result<String, String> {
    // An interactive rebase reads its todo list from our stdin.
    run_with_env(dir, args, input, &[("GIT_SEQUENCE_EDITOR", "cat >")])
}

fn run_with_env<S: AsRef<OsStr>>(dir: &Path, args: &[S], input: &str, env: &[(&str, &str)]) -> Result<String, String> {
    let mut child = command(dir, args)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf("Could not run git: {error}", &[("error", &e.to_string())]))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).map_err(|e| e.to_string())?;
    }
    finish(child.wait_with_output().map_err(|e| e.to_string())?)
}

pub fn run_with_progress<S: AsRef<OsStr>>(dir: &Path, args: &[S], report: impl Fn(&str)) -> Result<String, String> {
    let mut child = command(dir, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf("Could not run git: {error}", &[("error", &e.to_string())]))?;
    let stdout = child.stdout.take();
    let output = std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(mut stdout) = stdout {
            let _ = stdout.read_to_string(&mut out);
        }
        out
    });
    let mut errors = String::new();
    let mut line = Vec::new();
    let mut take = |line: &mut Vec<u8>| {
        let text = String::from_utf8_lossy(line);
        let text = text.trim();
        if is_progress(text) {
            report(text);
        } else if !text.is_empty() {
            errors.push_str(text);
            errors.push('\n');
        }
        line.clear();
    };
    if let Some(stderr) = child.stderr.take() {
        for byte in std::io::BufReader::new(stderr).bytes().map_while(Result::ok) {
            if byte == b'\r' || byte == b'\n' {
                take(&mut line);
            } else {
                line.push(byte);
            }
        }
    }
    take(&mut line);
    let status = child.wait().map_err(|e| e.to_string())?;
    let out = output.join().unwrap_or_default();
    if status.success() {
        Ok(out + &errors)
    } else if errors.trim().is_empty() {
        Err(out.trim().to_string())
    } else {
        Err(errors.trim().to_string())
    }
}

pub fn review_link(output: &str) -> Option<String> {
    let mut lines = output.lines().filter_map(|l| l.strip_prefix("remote:")).map(str::trim);
    while let Some(line) = lines.next() {
        let line = line.to_lowercase();
        if line.contains("merge request") || line.contains("pull request") {
            return lines
                .next()
                .filter(|url| url.starts_with("https://") && url.chars().all(|c| c.is_ascii_graphic()))
                .map(String::from);
        }
    }
    None
}

pub fn rejected_branch(error: &str) -> Option<String> {
    error.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("! [rejected]")?;
        if !rest.ends_with("(non-fast-forward)") && !rest.ends_with("(fetch first)") {
            return None;
        }
        let (local, _) = rest.split_once(" -> ")?;
        Some(local.trim().to_string())
    })
}

pub fn unmerged_branch(error: &str) -> Option<&str> {
    error.lines().find_map(|line| {
        line.strip_prefix("error: the branch '")?
            .strip_suffix("' is not fully merged")
    })
}

fn is_progress(line: &str) -> bool {
    let line = line.strip_prefix("remote: ").unwrap_or(line);
    line.contains("% (") || line.ends_with(", done.")
}

pub fn percent(line: &str) -> Option<f32> {
    let (before, _) = line.split_once('%')?;
    before.rsplit(' ').next()?.parse::<f32>().ok().map(|p| p / 100.0)
}

pub fn fetch_quietly(repo: &Path) -> Result<(), String> {
    let out = command(repo, &["fetch", "--all", "--prune", "--quiet"])
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| trf("Could not run git: {error}", &[("error", &e.to_string())]))?;
    finish(out).map(|_| ())
}

pub fn risky_settings(repo: &Path, git_dir: &Path) -> Vec<String> {
    let pattern = r"^(core\.fsmonitor|core\.hookspath|filter\..*\.(clean|smudge|process)|gpg\.(.*\.)?program|gpg\.ssh\.defaultkeycommand)$";
    let mut found = Vec::new();
    for line in run(repo, &["config", "--local", "--get-regexp", pattern])
        .unwrap_or_default()
        .lines()
    {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let builtin = ["true", "false", "yes", "no", "on", "off", "1", "0", ""];
        if key == "core.fsmonitor" && builtin.contains(&value.to_lowercase().as_str()) {
            continue;
        }
        found.push(format!("{key} = {value}"));
    }
    if let Ok(hooks) = std::fs::read_dir(git_dir.join("hooks")) {
        let mut names: Vec<String> = hooks
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with(".sample"))
            .collect();
        names.sort();
        found.extend(names.into_iter().map(|name| format!("hook {name}")));
    }
    found
}

pub fn open_safely(repo: &Path, risks: &[String]) {
    let empty = dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("gitme")
        .join("no-hooks");
    let _ = std::fs::create_dir_all(&empty);
    let mut overrides = vec![
        "-c".to_string(),
        "core.fsmonitor=false".to_string(),
        "-c".to_string(),
        format!("core.hooksPath={}", empty.display()),
    ];
    for risk in risks {
        if let Some((key, _)) = risk.split_once(" = ")
            && (key.starts_with("filter.") || key.starts_with("gpg."))
        {
            overrides.extend(["-c".to_string(), format!("{key}=")]);
        }
    }
    if let Ok(mut safe) = SAFE.lock() {
        safe.retain(|(path, _)| path != repo);
        safe.push((repo.to_path_buf(), overrides));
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Oid {
    len: u8,
    bytes: [u8; 32],
}

impl Oid {
    pub fn parse(hex: &str) -> Option<Self> {
        let hex = hex.as_bytes();
        if hex.is_empty() || hex.len() > 64 || !hex.len().is_multiple_of(2) {
            return None;
        }
        let mut bytes = [0; 32];
        for (byte, pair) in bytes.iter_mut().zip(hex.chunks(2)) {
            let digit = |c: u8| (c as char).to_digit(16);
            *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
        }
        Some(Self {
            len: (hex.len() / 2) as u8,
            bytes,
        })
    }
}

impl std::fmt::Display for Oid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut hex = [0; 64];
        for (i, b) in self.bytes[..usize::from(self.len)].iter().enumerate() {
            hex[2 * i] = HEX[usize::from(b >> 4)];
            hex[2 * i + 1] = HEX[usize::from(b & 15)];
        }
        f.pad(std::str::from_utf8(&hex[..2 * usize::from(self.len)]).unwrap_or_default())
    }
}

impl PartialEq<str> for Oid {
    fn eq(&self, hex: &str) -> bool {
        Oid::parse(hex) == Some(*self)
    }
}

impl PartialEq<String> for Oid {
    fn eq(&self, hex: &String) -> bool {
        *self == **hex
    }
}

pub struct Commit {
    pub hash: Oid,
    pub parents: Box<[Oid]>,
    pub author: Arc<str>,
    pub email: Arc<str>,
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
    pub moved_submodules: Vec<String>,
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

pub struct Submodule {
    pub path: String,
    pub ready: bool,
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
    pub submodules: Vec<Submodule>,
    pub status: Status,
    pub state: RepoState,
    pub progress: Option<Progress>,
    pub undo: Option<Undo>,
    pub commits: Vec<Commit>,
    pub graph: Vec<Row>,
    pub layout: Layout,
    pub history: History,
}

impl Snapshot {
    pub fn wip_parent(&self) -> Option<Oid> {
        if self.status.is_empty() {
            return None;
        }
        self.head.as_deref().and_then(Oid::parse)
    }

    pub fn lay_out(&mut self) {
        self.layout = Layout::new(self.wip_parent());
        self.graph.clear();
        self.layout.extend(&self.commits, &mut self.graph);
    }
}

#[derive(Clone, Default)]
pub struct History {
    revs: Vec<String>,
    stash_revs: Vec<String>,
    helpers: Vec<Oid>,
    pub loaded: usize,
    pub more: bool,
}

impl History {
    pub fn page(&mut self, repo: &Path, count: usize) -> Result<Vec<Commit>, String> {
        let mut args = vec![
            "log".to_string(),
            "--date-order".into(),
            DATE_FORMAT.into(),
            LOG_FORMAT.into(),
            format!("-n{count}"),
            format!("--skip={}", self.loaded),
        ];
        args.extend(self.revs.iter().cloned());
        let mut commits = parse_log(&run(repo, &args)?);
        self.loaded += commits.len();
        self.more = commits.len() >= count;
        for commit in commits
            .iter_mut()
            .filter(|c| self.stash_revs.iter().any(|s| c.hash == **s))
        {
            self.helpers.extend(commit.parents.iter().skip(1));
            commit.parents = commit.parents.iter().take(1).copied().collect();
        }
        commits.retain(|c| !self.helpers.contains(&c.hash));
        Ok(commits)
    }

    pub fn search(&self, repo: &Path, query: &str) -> HashSet<Oid> {
        let mut found = HashSet::new();
        let mut collect = |extra: &[String]| {
            let mut args = vec!["log".to_string(), "--format=%H".into(), "-i".into(), "-F".into()];
            args.extend(extra.iter().cloned());
            args.extend(self.revs.iter().cloned());
            if let Ok(out) = run(repo, &args) {
                found.extend(out.lines().filter_map(Oid::parse));
            }
        };
        collect(&[format!("--grep={query}")]);
        collect(&[format!("--author={query}")]);
        if query.chars().count() >= 3 && !query.contains(['*', '?', '[', '\\', ':']) {
            collect(&["--".into(), format!(":(icase,glob)**/*{query}*")]);
        }
        if query.len() >= 4
            && query.chars().all(|c| c.is_ascii_hexdigit())
            && let Ok(hash) = run(
                repo,
                &["rev-parse", "--verify", "--quiet", &format!("{query}^{{commit}}")],
            )
            && let Some(hash) = Oid::parse(hash.trim())
        {
            found.insert(hash);
        }
        found.retain(|hash| !self.helpers.contains(hash));
        found
    }
}

pub struct Undo {
    pub what: String,
    pub args: Vec<String>,
    pub blocked: Option<String>,
}

fn last_move(repo: &Path) -> Option<Undo> {
    run(repo, &["symbolic-ref", "-q", "HEAD"]).ok()?;
    let what = run(repo, &["reflog", "-n1", "--format=%gs", "HEAD"])
        .ok()?
        .trim()
        .to_string();
    let before = run(repo, &["rev-parse", "--verify", "--quiet", "HEAD@{1}"])
        .ok()?
        .trim()
        .to_string();
    if what.is_empty() || before.is_empty() || what.starts_with("checkout:") || what.starts_with("clone:") {
        return None;
    }
    let mode = if what.starts_with("commit") { "--soft" } else { "--keep" };
    let pushed = !run(repo, &["branch", "-r", "--contains", "HEAD"])
        .unwrap_or_default()
        .trim()
        .is_empty();
    let blocked = pushed.then(|| tr("Already pushed: undoing it would rewrite history others may have.").to_string());
    Some(Undo {
        what,
        args: vec!["reset".into(), mode.into(), before],
        blocked,
    })
}

pub struct StatusSnapshot {
    pub head: Option<String>,
    pub branch: Option<String>,
    pub status: Status,
    pub state: RepoState,
    pub progress: Option<Progress>,
}

pub fn load_status(repo: &Path, git_dir: &Path) -> Result<StatusSnapshot, String> {
    let (head, branch, status) = parse_status(&run(
        repo,
        &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"],
    )?);
    Ok(StatusSnapshot {
        head,
        branch,
        status,
        state: repo_state(git_dir),
        progress: progress(git_dir),
    })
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

    let mut revs = Vec::new();
    revs.extend(hidden.local.iter().map(|b| format!("--exclude={b}")));
    revs.push("--branches".into());
    revs.extend(hidden.remote.iter().map(|b| format!("--exclude={b}")));
    revs.push("--remotes".into());
    if !hidden.hides_tag("*") {
        revs.extend(hidden.tags.iter().map(|t| format!("--exclude={t}")));
        revs.push("--tags".into());
    }
    if head.is_some() {
        revs.push("HEAD".into());
    }
    let stash_revs: Vec<String> = stashes
        .iter()
        .filter(|s| !hidden.hides_stash(&s.hash))
        .map(|s| s.hash.clone())
        .collect();
    revs.extend(stash_revs.iter().cloned());
    let mut history = History {
        revs,
        stash_revs,
        helpers: Vec::new(),
        loaded: 0,
        more: false,
    };
    let commits = if head.is_none() && refs.is_empty() {
        Vec::new()
    } else {
        history.page(repo, limit)?
    };
    let submodules = if repo.join(".gitmodules").is_file() {
        run(
            repo,
            &[
                "config",
                "--file",
                ".gitmodules",
                "--get-regexp",
                r"^submodule\..*\.path$",
            ],
        )
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(_, path)| Submodule {
            path: path.to_string(),
            ready: repo.join(path).join(".git").exists(),
        })
        .collect()
    } else {
        Vec::new()
    };

    let mut snap = Snapshot {
        head,
        branch,
        refs,
        remotes,
        stashes,
        submodules,
        status,
        state: repo_state(git_dir),
        progress: progress(git_dir),
        undo: last_move(repo),
        commits,
        graph: Vec::new(),
        layout: Layout::default(),
        history,
    };
    snap.lay_out();
    Ok(snap)
}

pub struct Progress {
    pub step: Option<(usize, usize)>,
    pub left: Option<usize>,
    pub stopped_at: Option<String>,
}

pub fn progress(git_dir: &Path) -> Option<Progress> {
    let read = |name: &str| std::fs::read_to_string(git_dir.join(name)).ok();
    let number = |name: &str| read(name).and_then(|n| n.trim().parse().ok());
    let stopped_at = ["REBASE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"]
        .iter()
        .find_map(|name| read(name))
        .map(|hash| hash.trim().chars().take(7).collect());
    let step = number("rebase-merge/msgnum")
        .zip(number("rebase-merge/end"))
        .or_else(|| number("rebase-apply/next").zip(number("rebase-apply/last")));
    let left = read("sequencer/todo").map(|todo| {
        todo.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .count()
    });
    (step.is_some() || left.is_some() || stopped_at.is_some()).then_some(Progress { step, left, stopped_at })
}

pub fn repo_state(git_dir: &Path) -> RepoState {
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
                if fields[0].ends_with('M') && fields[1].starts_with("SC") {
                    status.moved_submodules.push(fields[7].to_string());
                }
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

fn shared(names: &mut HashMap<String, Arc<str>>, name: &str) -> Arc<str> {
    if let Some(known) = names.get(name) {
        return known.clone();
    }
    let new: Arc<str> = name.into();
    names.insert(name.to_string(), new.clone());
    new
}

fn parse_log(out: &str) -> Vec<Commit> {
    let mut names = HashMap::new();
    out.split('\x1e')
        .filter_map(|record| {
            let mut f = record.trim_start_matches('\n').splitn(7, '\x1f');
            let hash = Oid::parse(f.next()?)?;
            Some(Commit {
                hash,
                parents: f.next()?.split_whitespace().filter_map(Oid::parse).collect(),
                author: shared(&mut names, f.next()?),
                email: shared(&mut names, f.next()?),
                date: without_seconds(f.next()?),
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

pub struct FileCommit {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

pub fn compare(repo: &Path, from: &str, to: &str) -> Result<Vec<FileChange>, String> {
    let out = run(repo, &["diff", "--name-status", "-z", "-M", from, to, "--"])?;
    Ok(parse_name_status(&out))
}

pub fn file_history(repo: &Path, path: &str) -> Result<Vec<FileCommit>, String> {
    let format = "--format=%H%x1f%an%x1f%ad%x1f%s";
    let out = run(repo, &["log", "--follow", "-n1000", DATE_FORMAT, format, "--", path])?;
    Ok(out
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(4, '\x1f');
            Some(FileCommit {
                hash: f.next()?.into(),
                author: f.next()?.into(),
                date: without_seconds(f.next()?),
                subject: f.next()?.into(),
            })
        })
        .collect())
}

pub struct BlameLine {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub summary: String,
    pub text: String,
}

fn civil_date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn blame(repo: &Path, rev: Option<&str>, path: &str) -> Result<Vec<BlameLine>, String> {
    let mut args = vec!["blame", "--porcelain"];
    args.extend(rev);
    args.extend(["--", path]);
    let out = run(repo, &args)?;
    let mut known: HashMap<String, (String, String, String)> = HashMap::new();
    let mut lines = Vec::new();
    let mut hash = String::new();
    for line in out.lines() {
        if let Some(text) = line.strip_prefix('\t') {
            let (author, date, summary) = known.get(&hash).cloned().unwrap_or_default();
            lines.push(BlameLine {
                hash: hash.clone(),
                author,
                date,
                summary,
                text: text.to_string(),
            });
        } else if let Some(value) = line.strip_prefix("author ") {
            known.entry(hash.clone()).or_default().0 = value.to_string();
        } else if let Some(value) = line.strip_prefix("author-time ") {
            known.entry(hash.clone()).or_default().1 = civil_date(value.parse().unwrap_or(0));
        } else if let Some(value) = line.strip_prefix("summary ") {
            known.entry(hash.clone()).or_default().2 = value.to_string();
        } else if let Some(first) = line.split(' ').next()
            && first.len() >= 40
            && first.chars().all(|c| c.is_ascii_hexdigit())
        {
            hash = first.to_string();
        }
    }
    Ok(lines)
}

fn can_reword(repo: &Path, hash: &str) -> Result<Option<usize>, String> {
    if run(repo, &["symbolic-ref", "-q", "HEAD"]).is_err() {
        return Err(tr("Check out a branch to edit its commits.").into());
    }
    if run(repo, &["merge-base", "--is-ancestor", hash, "HEAD"]).is_err() {
        return Err(tr("Only commits on the current branch can be edited.").into());
    }
    if !run(repo, &["rev-list", "--merges", &format!("{hash}..HEAD")])?
        .trim()
        .is_empty()
    {
        return Err(tr("There are merge commits after this one, so it can't be edited here.").into());
    }
    if run(repo, &["branch", "-r", "--contains", hash])?.trim().is_empty() {
        return Ok(None);
    }
    let later = run(repo, &["rev-list", "--count", &format!("{hash}..HEAD")])?;
    Ok(Some(later.trim().parse().unwrap_or(0)))
}

fn recommit(repo: &Path, hash: &str, message: Option<&str>, parent: Option<&str>) -> Result<String, String> {
    let info = run(
        repo,
        &[
            "log",
            "-1",
            "--date=raw",
            "--format=%T%x1f%P%x1f%an%x1f%ae%x1f%ad",
            hash,
        ],
    )?;
    let f: Vec<&str> = info.trim_end().split('\x1f').collect();
    let [tree, parents, name, email, date] = f[..] else {
        return Err(tr("Could not read the commit.").into());
    };
    let original;
    let message = match message {
        Some(message) => message,
        None => {
            original = run(repo, &["log", "-1", "--format=%B", hash])?;
            &original
        }
    };
    let mut args = vec!["commit-tree", tree];
    for parent in parent.map_or_else(|| parents.split_whitespace().collect(), |p| vec![p]) {
        args.extend(["-p", parent]);
    }
    args.extend(["-F", "-"]);
    let env = [
        ("GIT_AUTHOR_NAME", name),
        ("GIT_AUTHOR_EMAIL", email),
        ("GIT_AUTHOR_DATE", date),
    ];
    Ok(run_with_env(repo, &args, message, &env)?.trim().to_string())
}

pub fn reword(repo: &Path, hash: &str, message: &str) -> Result<String, String> {
    can_reword(repo, hash)?;
    let branch = run(repo, &["symbolic-ref", "-q", "HEAD"])?.trim().to_string();
    let old_tip = run(repo, &["rev-parse", "HEAD"])?.trim().to_string();
    let reworded = recommit(repo, hash, Some(message), None)?;
    let mut tip = reworded.clone();
    for later in run(repo, &["rev-list", "--reverse", &format!("{hash}..HEAD")])?.lines() {
        tip = recommit(repo, later, None, Some(&tip))?;
    }
    run(
        repo,
        &[
            "update-ref",
            "-m",
            "GitMe: edit commit message",
            &branch,
            &tip,
            &old_tip,
        ],
    )?;
    Ok(reworded)
}

pub struct CommitDetail {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub message: String,
    pub files: Vec<FileChange>,
    pub editable: Result<Option<usize>, String>,
    pub signature: Option<(char, String)>,
}

pub fn detail(repo: &Path, rev: &str) -> Result<CommitDetail, String> {
    let meta = run(
        repo,
        &[
            "show",
            "-s",
            DATE_FORMAT,
            "--format=%H%x1f%P%x1f%an <%ae>%x1f%ad%x1f%G?%x1f%GS%x1f%B",
            rev,
        ],
    )?;
    let mut f = meta.splitn(7, '\x1f');
    let mut field = || f.next().unwrap_or_default().to_string();
    let (hash, parents, author, date) = (field(), field(), field(), field());
    let (status, signer, message) = (field(), field(), field());
    let mut status = status.chars().next().unwrap_or('N');
    if status == 'N'
        && run(repo, &["cat-file", "commit", &hash])?
            .lines()
            .take_while(|l| !l.is_empty())
            .any(|l| l.starts_with("gpgsig"))
    {
        status = 'E';
    }
    let signature = (status != 'N').then_some((status, signer));
    let date = without_seconds(&date);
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
    let editable = can_reword(repo, &hash);
    Ok(CommitDetail {
        signature,
        editable,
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
    Range { from: String, to: String, file: FileChange },
    Staged(FileChange),
    Unstaged(FileChange),
}

impl DiffTarget {
    pub fn file(&self) -> &FileChange {
        match self {
            DiffTarget::Commit { file, .. }
            | DiffTarget::Range { file, .. }
            | DiffTarget::Staged(file)
            | DiffTarget::Unstaged(file) => file,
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
    raw: String,
    skip: usize,
    pub changed: Option<(usize, usize)>,
}

impl DiffLine {
    pub fn text(&self) -> &str {
        self.raw.get(self.skip..).unwrap_or_default().trim_end_matches('\r')
    }
}

pub struct Conflict {
    pub start: usize,
    pub base: Option<usize>,
    pub mid: usize,
    pub end: usize,
}

impl Conflict {
    pub fn ours(&self) -> std::ops::Range<usize> {
        self.start + 1..self.base.unwrap_or(self.mid)
    }

    pub fn theirs(&self) -> std::ops::Range<usize> {
        self.mid + 1..self.end
    }
}

pub struct Conflicts {
    pub lines: Vec<String>,
    pub blocks: Vec<Conflict>,
}

impl Conflicts {
    pub fn parse(text: &str) -> Option<Self> {
        let lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
        let marker = |line: &str, sign: &str| {
            let line = line.trim_end_matches(['\r', '\n']);
            line.strip_prefix(sign)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        };
        let mut blocks = Vec::new();
        let mut open: Option<(usize, Option<usize>, Option<usize>)> = None;
        for (i, line) in lines.iter().enumerate() {
            open = match open {
                None if marker(line, "<<<<<<<") => Some((i, None, None)),
                Some((start, None, None)) if marker(line, "|||||||") => Some((start, Some(i), None)),
                Some((start, base, None)) if line.trim_end_matches(['\r', '\n']) == "=======" => {
                    Some((start, base, Some(i)))
                }
                Some((start, base, Some(mid))) if marker(line, ">>>>>>>") => {
                    blocks.push(Conflict {
                        start,
                        base,
                        mid,
                        end: i,
                    });
                    None
                }
                other => other,
            };
        }
        (!blocks.is_empty()).then_some(Self { lines, blocks })
    }

    pub fn label(&self, line: usize) -> &str {
        self.lines[line].get(7..).unwrap_or_default().trim()
    }

    pub fn resolve(&self, block: usize, keep: impl Fn(usize) -> bool) -> String {
        let b = &self.blocks[block];
        self.lines
            .iter()
            .enumerate()
            .filter(|&(i, _)| {
                !(b.start..=b.end).contains(&i) || (b.ours().contains(&i) || b.theirs().contains(&i)) && keep(i)
            })
            .map(|(_, line)| line.as_str())
            .collect()
    }
}

pub fn write_resolution(repo: &Path, path: &str, content: &str) -> Result<String, String> {
    std::fs::write(repo.join(path), content).map_err(|e| e.to_string())?;
    if Conflicts::parse(content).is_some() {
        return Ok(String::new());
    }
    run(repo, &["add", "--", path])
}

#[derive(Default)]
pub struct Diff {
    pub conflicts: Option<Conflicts>,
    pub image_bytes: Option<[Option<Vec<u8>>; 2]>,
    pub images: Option<[Option<eframe::egui::TextureHandle>; 2]>,
    pub lines: Vec<DiffLine>,
    pub width: usize,
    pub note: Option<String>,
    header: String,
    pub patchable: bool,
    pub combined: bool,
    pub rows: Vec<(Option<usize>, Option<usize>)>,
}

impl Diff {
    fn push(&mut self, kind: LineKind, old: Option<u32>, new: Option<u32>, raw: &str, skip: usize) {
        let line = DiffLine {
            kind,
            old,
            new,
            raw: raw.to_string(),
            skip,
            changed: None,
        };
        let width = line.text().chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
        self.width = self.width.max(width);
        self.lines.push(line);
    }

    pub fn patch(&self, picked: impl Fn(usize) -> bool, reverse: bool) -> Option<String> {
        let mut out = self.header.clone();
        let mut any = false;
        let mut i = 0;
        while i < self.lines.len() {
            if self.lines[i].kind != LineKind::Hunk {
                i += 1;
                continue;
            }
            let (old_start, new_start) = hunk_start(&self.lines[i].raw);
            let (mut old_count, mut new_count) = (0, 0);
            let mut body = String::new();
            let mut changed = false;
            let mut kept = false;
            i += 1;
            while let Some(line) = self.lines.get(i).filter(|l| l.kind != LineKind::Hunk) {
                let sign = match line.kind {
                    LineKind::Context => Some(' '),
                    LineKind::Add | LineKind::Del if picked(i) => {
                        changed = true;
                        Some(if line.kind == LineKind::Add { '+' } else { '-' })
                    }
                    LineKind::Add => reverse.then_some(' '),
                    LineKind::Del => (!reverse).then_some(' '),
                    _ => None,
                };
                if line.kind == LineKind::Note {
                    if kept {
                        body.push_str(&line.raw);
                        body.push('\n');
                    }
                } else {
                    kept = sign.is_some();
                }
                if let Some(sign) = sign {
                    old_count += u32::from(sign != '+');
                    new_count += u32::from(sign != '-');
                    body.push(sign);
                    body.push_str(&line.raw[1..]);
                    body.push('\n');
                }
                i += 1;
            }
            if changed {
                any = true;
                out.push_str(&format!("@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"));
                out.push_str(&body);
            }
        }
        any.then_some(out)
    }
}

pub fn diff(repo: &Path, target: &DiffTarget) -> Result<Diff, String> {
    let file = target.file();
    if let DiffTarget::Unstaged(f) = target
        && f.code == 'U'
        && !repo.join(&f.path).is_symlink()
        && let Some(conflicts) = std::fs::read_to_string(repo.join(&f.path))
            .ok()
            .and_then(|text| Conflicts::parse(&text))
    {
        return Ok(Diff {
            conflicts: Some(conflicts),
            combined: true,
            ..Diff::default()
        });
    }
    let mut args: Vec<&str> = match target {
        DiffTarget::Commit { hash, .. } => vec![
            "show",
            "--no-ext-diff",
            "--no-textconv",
            "--format=",
            "--diff-merges=first-parent",
            hash,
        ],
        DiffTarget::Range { from, to, .. } => vec!["diff", "--no-ext-diff", "--no-textconv", from, to],
        DiffTarget::Staged(_) => vec!["diff", "--no-ext-diff", "--no-textconv", "--cached"],
        DiffTarget::Unstaged(f) if f.code == '?' && is_image(&f.path) => {
            return Ok(Diff {
                image_bytes: Some([None, std::fs::read(repo.join(&f.path)).ok()]),
                ..Diff::default()
            });
        }
        DiffTarget::Unstaged(f) if f.code == '?' => return Ok(untracked(&repo.join(&f.path))),
        DiffTarget::Unstaged(_) => vec!["diff", "--no-ext-diff", "--no-textconv"],
    };
    args.push("--");
    args.extend(file.old_path.as_deref());
    args.push(&file.path);
    let mut diff = parse_diff(&run(repo, &args)?);
    if is_image(&file.path) {
        diff.image_bytes = Some(image_versions(repo, target));
    }
    Ok(diff)
}

fn is_image(path: &str) -> bool {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif")
}

fn blob(repo: &Path, spec: &str) -> Option<Vec<u8>> {
    let out = command(repo, &["cat-file", "blob", spec])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    (out.status.success() && out.stdout.len() <= 64 << 20).then_some(out.stdout)
}

fn image_versions(repo: &Path, target: &DiffTarget) -> [Option<Vec<u8>>; 2] {
    let file = target.file();
    let (path, old) = (&file.path, file.old_path.as_ref().unwrap_or(&file.path));
    match target {
        DiffTarget::Commit { hash, .. } => [
            blob(repo, &format!("{hash}^:{old}")),
            blob(repo, &format!("{hash}:{path}")),
        ],
        DiffTarget::Range { from, to, .. } => [
            blob(repo, &format!("{from}:{old}")),
            blob(repo, &format!("{to}:{path}")),
        ],
        DiffTarget::Staged(_) => [blob(repo, &format!("HEAD:{old}")), blob(repo, &format!(":{path}"))],
        DiffTarget::Unstaged(_) => [blob(repo, &format!(":{path}")), std::fs::read(repo.join(path)).ok()],
    }
}

fn untracked(path: &Path) -> Diff {
    let mut diff = Diff::default();
    match std::fs::read(path) {
        Err(e) => diff.note = Some(e.to_string()),
        Ok(bytes) if bytes.len() > 8 << 20 => diff.note = Some(tr("File is too large to show").into()),
        Ok(bytes) if bytes.iter().take(8000).any(|&b| b == 0) => diff.note = Some(tr("Binary file").into()),
        Ok(bytes) => {
            for (i, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
                diff.push(LineKind::Add, None, Some(i as u32 + 1), &format!("+{line}"), 1);
            }
            pair_lines(&mut diff);
        }
    }
    diff
}

fn parse_diff(text: &str) -> Diff {
    let mut diff = Diff::default();
    let (mut old, mut new) = (0, 0);
    let mut in_hunk = false;
    let mut combined = false;
    let mut files = 0;
    let mut side = None;
    for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
        if line.starts_with("@@") {
            in_hunk = true;
            combined = line.starts_with("@@@");
            if !combined {
                (old, new) = hunk_start(line);
            }
            diff.push(LineKind::Hunk, None, None, line, 0);
            continue;
        }
        if !in_hunk {
            if line.starts_with("diff ") {
                files += 1;
            }
            if line.starts_with("Binary files") {
                diff.note = Some(tr("Binary file changed").into());
            }
            diff.header.push_str(line);
            diff.header.push('\n');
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
            diff.push(kind, None, None, line, 2);
            continue;
        }
        match line.as_bytes().first() {
            Some(b'+') => {
                diff.push(LineKind::Add, None, Some(new), line, 1);
                new += 1;
            }
            Some(b'-') => {
                diff.push(LineKind::Del, Some(old), None, line, 1);
                old += 1;
            }
            Some(b' ') => {
                diff.push(LineKind::Context, Some(old), Some(new), line, 1);
                old += 1;
                new += 1;
            }
            Some(b'\\') => diff.push(LineKind::Note, None, None, line, 0),
            _ => {
                in_hunk = false;
                if line.starts_with("diff ") {
                    files += 1;
                }
                diff.header.push_str(line);
                diff.header.push('\n');
            }
        }
    }
    let whole_file = ["new file mode", "deleted file mode", "rename from", "copy from"];
    diff.patchable = files == 1
        && !combined
        && diff.note.is_none()
        && !diff.lines.is_empty()
        && !whole_file.iter().any(|m| diff.header.contains(m));
    if diff.lines.is_empty() && diff.note.is_none() {
        diff.note = Some(tr("No content changes").into());
    }
    diff.combined = combined;
    if !combined {
        pair_lines(&mut diff);
    }
    diff
}

fn pair_lines(diff: &mut Diff) {
    let lines = &mut diff.lines;
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != LineKind::Del {
            let only_new = lines[i].kind == LineKind::Add;
            diff.rows
                .push(if only_new { (None, Some(i)) } else { (Some(i), Some(i)) });
            i += 1;
            continue;
        }
        let dels = i;
        while i < lines.len() && lines[i].kind == LineKind::Del {
            i += 1;
        }
        let adds = i;
        while i < lines.len() && lines[i].kind == LineKind::Add {
            i += 1;
        }
        let (removed, added) = (adds - dels, i - adds);
        for k in 0..removed.max(added) {
            let left = (k < removed).then_some(dels + k);
            let right = (k < added).then_some(adds + k);
            if let (Some(old), Some(new)) = (left, right) {
                mark_change(lines, old, new);
            }
            diff.rows.push((left, right));
        }
    }
}

fn mark_change(lines: &mut [DiffLine], old: usize, new: usize) {
    let a: Vec<char> = lines[old].text().chars().collect();
    let b: Vec<char> = lines[new].text().chars().collect();
    if a.len() > 2000 || b.len() > 2000 {
        return;
    }
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let room = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(room)
        .take_while(|(x, y)| x == y)
        .count();
    if prefix + suffix == 0 {
        return;
    }
    lines[old].changed = Some((prefix, a.len() - suffix));
    lines[new].changed = Some((prefix, b.len() - suffix));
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

#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Pick,
    Squash,
    Fixup,
    Edit,
    Drop,
}

impl Step {
    pub const ALL: [Step; 5] = [Step::Pick, Step::Squash, Step::Fixup, Step::Edit, Step::Drop];

    pub fn word(self) -> &'static str {
        match self {
            Step::Pick => "pick",
            Step::Squash => "squash",
            Step::Fixup => "fixup",
            Step::Edit => "edit",
            Step::Drop => "drop",
        }
    }
}

pub struct RebaseStep {
    pub step: Step,
    pub hash: String,
    pub subject: String,
}

pub struct RebasePlan {
    pub base: String,
    pub steps: Vec<RebaseStep>,
    pub pushed: bool,
}

pub fn switch_keeping_changes(repo: &Path, args: &[String]) -> Result<String, String> {
    let top = || run(repo, &["rev-parse", "-q", "--verify", "refs/stash"]).unwrap_or_default();
    let before = top();
    run(
        repo,
        &[
            "stash",
            "push",
            "-m",
            tr("Changes carried over while switching branches"),
        ],
    )?;
    if top() == before {
        return run(repo, args);
    }
    if let Err(e) = run(repo, args) {
        run(repo, &["stash", "pop", "--index"])?;
        return Err(e);
    }
    let conflicted = || run(repo, &["diff", "--name-only", "--diff-filter=U"]).is_ok_and(|c| !c.trim().is_empty());
    run(repo, &["stash", "pop", "--index"]).or_else(|e| {
        if conflicted() {
            return Ok(e);
        }
        run(repo, &["stash", "pop"]).or_else(|e| {
            if conflicted() {
                return Ok(e);
            }
            Err(format!(
                "{}\n{e}",
                tr("Switched, but your changes conflict with this branch. Resolve the conflicts; a copy stays in the stash.")
            ))
        })
    })
}

pub fn rebase_plan(repo: &Path, base: &str) -> Result<RebasePlan, String> {
    if run(repo, &["symbolic-ref", "-q", "HEAD"]).is_err() {
        return Err(tr("Check out a branch to rebase it.").into());
    }
    if run(repo, &["merge-base", "--is-ancestor", base, "HEAD"]).is_err() {
        return Err(tr("Pick a commit on the current branch.").into());
    }
    if !run(repo, &["status", "--porcelain", "--untracked-files=no"])?
        .trim()
        .is_empty()
    {
        return Err(tr("Commit or stash your changes before rebasing.").into());
    }
    let range = format!("{base}..HEAD");
    if !run(repo, &["rev-list", "--merges", &range])?.trim().is_empty() {
        return Err(tr("There are merge commits after this one, so it can't be rebased here.").into());
    }
    let steps: Vec<RebaseStep> = run(repo, &["log", "--reverse", "--format=%H%x1f%s", &range])?
        .lines()
        .filter_map(|line| line.split_once('\x1f'))
        .map(|(hash, subject)| RebaseStep {
            step: Step::Pick,
            hash: hash.to_string(),
            subject: subject.to_string(),
        })
        .collect();
    let Some(first) = steps.first() else {
        return Err(tr("There are no commits after this one.").into());
    };
    let pushed = !run(repo, &["branch", "-r", "--contains", &first.hash])?
        .trim()
        .is_empty();
    Ok(RebasePlan {
        base: base.to_string(),
        steps,
        pushed,
    })
}

pub fn rewrite_commits(repo: &Path, how: &str, hashes: &[String]) -> Result<String, String> {
    for hash in hashes {
        if run(repo, &["merge-base", "--is-ancestor", hash, "HEAD"]).is_err() {
            return Err(tr("Pick a commit on the current branch.").into());
        }
    }
    let mut oldest = vec!["merge-base", "--octopus"];
    oldest.extend(hashes.iter().map(String::as_str));
    let oldest = run(repo, &oldest)?;
    let oldest = oldest.trim();
    let below = format!("{oldest}{}", if how == "down" { "~2" } else { "^" });
    let (base, range) = if run(repo, &["rev-parse", "-q", "--verify", &below]).is_ok() {
        (below.as_str(), format!("{below}..HEAD"))
    } else {
        ("--root", "HEAD".to_string())
    };
    if !run(repo, &["rev-list", "--merges", &range])?.trim().is_empty() {
        return Err(tr("There are merge commits after this one, so it can't be rebased here.").into());
    }
    let listed = run(repo, &["rev-list", "--reverse", &range])?;
    let mut order: Vec<&str> = listed.lines().collect();
    let picked = |hash: &str| hashes.iter().any(|h| h == hash);
    match how {
        "up" => {
            for i in (1..order.len()).rev() {
                if picked(order[i - 1]) && !picked(order[i]) {
                    order.swap(i - 1, i);
                }
            }
        }
        "down" => {
            for i in 1..order.len() {
                if picked(order[i]) && !picked(order[i - 1]) {
                    order.swap(i - 1, i);
                }
            }
        }
        "squash" => order.sort_by_key(|hash| !picked(hash)),
        _ => {}
    }
    let mut todo = String::new();
    let mut kept = Vec::new();
    for hash in &order {
        let step = match how {
            "drop" if picked(hash) => Step::Drop,
            "squash" if picked(hash) && *hash != oldest => Step::Squash,
            _ => Step::Pick,
        };
        if step == Step::Pick {
            kept.push(picked(hash));
        }
        todo += &format!("{} {hash}\n", step.word());
    }
    run_with_input(repo, &["rebase", "-i", base], &todo)?;
    let mut moved = vec!["rev-parse".to_string()];
    moved.extend(
        kept.iter()
            .rev()
            .enumerate()
            .filter(|(_, picked)| **picked)
            .map(|(i, _)| format!("HEAD~{i}")),
    );
    run(repo, &moved)
}

pub fn merged_branches(repo: &Path) -> Result<(String, Vec<String>), String> {
    let full = run(repo, &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"])
        .map(|out| out.trim().to_string())
        .ok()
        .or_else(|| {
            ["refs/heads/main", "refs/heads/master"]
                .into_iter()
                .find(|r| run(repo, &["rev-parse", "-q", "--verify", r]).is_ok())
                .map(String::from)
        })
        .ok_or(tr(
            "Couldn't find the main branch: there is no origin/HEAD, main or master.",
        ))?;
    let main = full
        .strip_prefix("refs/remotes/origin/")
        .or(full.strip_prefix("refs/heads/"))
        .unwrap_or(&full);
    let branches = run(
        repo,
        &[
            "for-each-ref",
            &format!("--merged={full}"),
            "--format=%(worktreepath)%1f%(refname:lstrip=2)",
            "refs/heads",
        ],
    )?
    .lines()
    .filter_map(|line| line.split_once('\x1f'))
    .filter(|(worktree, name)| worktree.is_empty() && name != &main)
    .map(|(_, name)| name.to_string())
    .collect();
    Ok((full.strip_prefix("refs/remotes/").unwrap_or(main).to_string(), branches))
}

pub fn rebase_todo(steps: &[RebaseStep]) -> String {
    steps
        .iter()
        .map(|s| format!("{} {}\n", s.step.word(), s.hash))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str, initial: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gitme-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
            &["config", "core.autocrlf", "false"],
            &["config", "commit.gpgsign", "false"],
        ] {
            run(&dir, args).unwrap();
        }
        std::fs::write(dir.join("f.txt"), initial).unwrap();
        run(&dir, &["add", "."]).unwrap();
        run(&dir, &["commit", "-qm", "init"]).unwrap();
        dir
    }

    fn file(code: char) -> FileChange {
        FileChange {
            code,
            path: "f.txt".into(),
            old_path: None,
        }
    }

    fn pick(diff: &Diff, text: &str) -> usize {
        diff.lines.iter().position(|l| l.text() == text).unwrap()
    }

    fn apply(dir: &Path, args: &[&str], patch: String) {
        run_with_input(dir, args, &patch).unwrap();
    }

    const STAGE: &[&str] = &["apply", "--cached", "--recount", "-"];

    #[test]
    fn stages_one_line_of_a_hunk() {
        let dir = repo("stage", "a\nb\nc\n");
        std::fs::write(dir.join("f.txt"), "a\nx\nb\ny\nc\n").unwrap();
        let diff = diff(&dir, &DiffTarget::Unstaged(file('M'))).unwrap();
        assert!(diff.patchable);
        let x = pick(&diff, "x");
        apply(&dir, STAGE, diff.patch(|i| i == x, false).unwrap());
        assert_eq!(run(&dir, &["show", ":f.txt"]).unwrap(), "a\nx\nb\nc\n");
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "a\nx\nb\ny\nc\n");
    }

    #[test]
    fn pairs_changed_lines_side_by_side() {
        let dir = repo("pairs", "keep\nshow date\ngone\n");
        std::fs::write(dir.join("f.txt"), "keep\nshow the date\nextra\nmore\n").unwrap();
        let diff = diff(&dir, &DiffTarget::Unstaged(file('M'))).unwrap();
        let old = pick(&diff, "show date");
        let new = pick(&diff, "show the date");
        assert_eq!(diff.lines[old].changed, Some((5, 5)));
        assert_eq!(diff.lines[new].changed, Some((5, 9)));
        let gone = pick(&diff, "gone");
        let extra = pick(&diff, "extra");
        let more = pick(&diff, "more");
        assert!(diff.rows.contains(&(Some(old), Some(new))));
        assert!(diff.rows.contains(&(Some(gone), Some(extra))));
        assert!(diff.rows.contains(&(None, Some(more))));
    }

    #[test]
    fn finds_submodules_on_another_commit() {
        let out = "1 .M SC.. 160000 160000 160000 a b lib/moved\x001 .M S.M. 160000 160000 160000 a a lib/dirty\0";
        assert_eq!(parse_status(out).2.moved_submodules, ["lib/moved"]);
    }

    #[test]
    fn unstages_one_line() {
        let dir = repo("unstage", "a\nb\nc\n");
        std::fs::write(dir.join("f.txt"), "a\nb2\nc\nd\n").unwrap();
        run(&dir, &["add", "f.txt"]).unwrap();
        let diff = diff(&dir, &DiffTarget::Staged(file('M'))).unwrap();
        let d = pick(&diff, "d");
        apply(
            &dir,
            &["apply", "--cached", "--reverse", "--recount", "-"],
            diff.patch(|i| i == d, true).unwrap(),
        );
        assert_eq!(run(&dir, &["show", ":f.txt"]).unwrap(), "a\nb2\nc\n");
    }

    #[test]
    fn discards_one_line_from_the_working_copy() {
        let dir = repo("discard", "a\nb\nc\n");
        std::fs::write(dir.join("f.txt"), "a\nb\nkeep\nc\ndrop\n").unwrap();
        let diff = diff(&dir, &DiffTarget::Unstaged(file('M'))).unwrap();
        let drop = pick(&diff, "drop");
        apply(
            &dir,
            &["apply", "--reverse", "--recount", "-"],
            diff.patch(|i| i == drop, true).unwrap(),
        );
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "a\nb\nkeep\nc\n");
    }

    #[test]
    fn stages_a_whole_hunk_and_leaves_the_other() {
        let lines: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
        let dir = repo("hunk", &(lines.join("\n") + "\n"));
        let mut changed = lines.clone();
        changed[1] = "two".into();
        changed[27] = "twenty-eight".into();
        std::fs::write(dir.join("f.txt"), changed.join("\n") + "\n").unwrap();
        let diff = diff(&dir, &DiffTarget::Unstaged(file('M'))).unwrap();
        let second = diff.lines.iter().rposition(|l| l.kind == LineKind::Hunk).unwrap();
        apply(&dir, STAGE, diff.patch(|i| i < second, false).unwrap());
        let staged = run(&dir, &["show", ":f.txt"]).unwrap();
        assert!(staged.contains("two\n") && !staged.contains("twenty-eight"));
    }

    #[test]
    fn keeps_windows_line_endings() {
        let dir = repo("crlf", "a\r\nb\r\n");
        std::fs::write(dir.join("f.txt"), "a\r\nx\r\nb\r\ny\r\n").unwrap();
        let diff = diff(&dir, &DiffTarget::Unstaged(file('M'))).unwrap();
        let x = pick(&diff, "x");
        apply(&dir, STAGE, diff.patch(|i| i == x, false).unwrap());
        assert_eq!(run(&dir, &["show", ":f.txt"]).unwrap(), "a\r\nx\r\nb\r\n");
    }

    #[test]
    fn history_follows_renames_and_blame_names_each_line() {
        let dir = repo("history", "one\n");
        std::fs::write(dir.join("f.txt"), "one\ntwo\n").unwrap();
        run(&dir, &["commit", "-qam", "second"]).unwrap();
        run(&dir, &["mv", "f.txt", "g.txt"]).unwrap();
        run(&dir, &["commit", "-qm", "rename"]).unwrap();

        let history = file_history(&dir, "g.txt").unwrap();
        let subjects: Vec<&str> = history.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["rename", "second", "init"]);

        let lines = blame(&dir, None, "g.txt").unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].summary, "init");
        assert_eq!(lines[1].summary, "second");
        assert_eq!(lines[1].text, "two");
    }

    #[test]
    fn converts_unix_time_to_dates() {
        assert_eq!(without_seconds("12/01/2026 06:54:48 PM"), "12/01/2026 06:54 PM");
        assert_eq!(without_seconds("01.12.2026 18:54:48"), "01.12.2026 18:54");
        assert_eq!(without_seconds("2026/12/01"), "2026/12/01");
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(951_782_400), "2000-02-29");
        assert_eq!(civil_date(1_764_547_200), "2025-12-01");
    }

    #[test]
    fn rewords_an_older_unpushed_commit() {
        let dir = repo("reword", "a\n");
        std::fs::write(dir.join("f.txt"), "a\nb\n").unwrap();
        run(&dir, &["commit", "-qam", "second"]).unwrap();
        std::fs::write(dir.join("f.txt"), "a\nb\nc\n").unwrap();
        run(&dir, &["commit", "-qam", "third"]).unwrap();
        std::fs::write(dir.join("dirty.txt"), "keep me\n").unwrap();
        run(&dir, &["add", "dirty.txt"]).unwrap();
        std::fs::write(dir.join("f.txt"), "a\nb\nc\nstaged\n").unwrap();
        run(&dir, &["add", "f.txt"]).unwrap();
        std::fs::write(dir.join("f.txt"), "a\nb\nc\nstaged\nunstaged\n").unwrap();

        let second = run(&dir, &["rev-parse", "HEAD~1"]).unwrap().trim().to_string();
        let new = reword(&dir, &second, "Second, better\n\nWith a description").unwrap();

        let log = run(&dir, &["log", "--format=%s"]).unwrap();
        assert_eq!(log, "third\nSecond, better\ninit\n");
        assert_eq!(
            run(&dir, &["log", "-1", "--format=%b", &new]).unwrap().trim(),
            "With a description"
        );
        assert_eq!(run(&dir, &["show", "HEAD:f.txt"]).unwrap(), "a\nb\nc\n");
        assert!(
            run(&dir, &["diff", "--cached", "--name-only"])
                .unwrap()
                .contains("dirty.txt")
        );
    }

    #[test]
    fn finds_the_branch_of_a_rejected_push() {
        let error = "To ssh://git.example.com/shop.git\n ! [rejected]        dev -> dev (non-fast-forward)\n\
                     error: failed to push some refs to 'ssh://git.example.com/shop.git'\n";
        assert_eq!(rejected_branch(error).as_deref(), Some("dev"));
        let behind = " ! [rejected]        fix/login -> fix/login (fetch first)\n";
        assert_eq!(rejected_branch(behind).as_deref(), Some("fix/login"));
        assert_eq!(
            rejected_branch(" ! [remote rejected] dev -> dev (pre-receive hook declined)\n"),
            None
        );
    }

    #[test]
    fn finds_the_branch_git_refused_to_delete() {
        let dir = repo("unmerged", "a\n");
        run(&dir, &["switch", "-qc", "fix/login"]).unwrap();
        run(&dir, &["commit", "-qm", "work", "--allow-empty"]).unwrap();
        run(&dir, &["switch", "-q", "-"]).unwrap();
        let error = run(&dir, &["branch", "-d", "fix/login"]).unwrap_err();
        assert_eq!(unmerged_branch(&error), Some("fix/login"));
        assert_eq!(unmerged_branch("error: branch 'gone' not found"), None);
    }

    #[test]
    fn finds_the_review_link_in_push_output() {
        let gitlab = "remote:\nremote: To create a merge request for trac-5612, visit:\nremote:   \
                      https://git.example.com/shop/-/merge_requests/new?merge_request%5Bsource_branch%5D=trac-5612\n\
                      remote:\nTo ssh://git.example.com/shop.git\n";
        assert_eq!(
            review_link(gitlab).as_deref(),
            Some("https://git.example.com/shop/-/merge_requests/new?merge_request%5Bsource_branch%5D=trac-5612")
        );
        let github = "remote: Create a pull request for 'fix' on GitHub by visiting:\n\
                      remote:      https://github.com/me/shop/pull/new/fix\n";
        assert_eq!(
            review_link(github).as_deref(),
            Some("https://github.com/me/shop/pull/new/fix")
        );
        assert_eq!(
            review_link("remote: Create a pull request:\nremote: http://insecure.example\n"),
            None
        );
        assert_eq!(review_link("To ssh://git.example.com/shop.git\n"), None);
    }

    fn switch_with_changes(name: &str, local_first_line: &str) -> (PathBuf, Result<String, String>) {
        let dir = repo(name, "1\n2\n3\n4\n5\n6\n7\n");
        run(&dir, &["switch", "-qc", "other"]).unwrap();
        std::fs::write(dir.join("f.txt"), "one\n2\n3\n4\n5\n6\n7\n").unwrap();
        run(&dir, &["commit", "-qam", "other"]).unwrap();
        run(&dir, &["switch", "-q", "-"]).unwrap();
        std::fs::write(dir.join("f.txt"), format!("{local_first_line}\n2\n3\n4\n5\n6\nseven\n")).unwrap();
        let args = ["switch".to_string(), "other".to_string()];
        let result = switch_keeping_changes(&dir, &args);
        (dir, result)
    }

    #[test]
    fn switching_carries_changes_to_the_other_branch() {
        let (dir, result) = switch_with_changes("carry", "1");
        result.unwrap();
        assert_eq!(run(&dir, &["branch", "--show-current"]).unwrap().trim(), "other");
        assert_eq!(
            std::fs::read_to_string(dir.join("f.txt")).unwrap(),
            "one\n2\n3\n4\n5\n6\nseven\n"
        );
        assert!(run(&dir, &["stash", "list"]).unwrap().is_empty());
    }

    #[test]
    fn switching_keeps_staged_changes_staged() {
        let dir = repo("carry-staged", "1\n2\n3\n4\n5\n6\n7\n");
        std::fs::write(dir.join("f.txt"), "one\n2\n3\n4\n5\n6\n7\n").unwrap();
        run(&dir, &["add", "--", "f.txt"]).unwrap();
        std::fs::write(dir.join("f.txt"), "one\n2\n3\n4\n5\n6\nseven\n").unwrap();
        switch_keeping_changes(&dir, &["switch".to_string(), "-c".to_string(), "new".to_string()]).unwrap();
        assert_eq!(run(&dir, &["branch", "--show-current"]).unwrap().trim(), "new");
        let staged = run(&dir, &["diff", "--cached"]).unwrap();
        assert!(staged.contains("+one") && !staged.contains("+seven"));
        assert!(run(&dir, &["diff"]).unwrap().contains("+seven"));
        assert!(run(&dir, &["stash", "list"]).unwrap().is_empty());
    }

    #[test]
    fn switching_unstages_changes_the_other_branch_cannot_take() {
        let dir = repo("carry-unstaged", "1\n2\n3\n4\n5\n6\n7\n");
        run(&dir, &["switch", "-qc", "other"]).unwrap();
        std::fs::write(dir.join("f.txt"), "one\n2\n3\n4\n5\n6\n7\n").unwrap();
        run(&dir, &["commit", "-qam", "other"]).unwrap();
        run(&dir, &["switch", "-q", "-"]).unwrap();
        std::fs::write(dir.join("f.txt"), "uno\n2\n3\n4\n5\n6\n7\n").unwrap();
        run(&dir, &["add", "--", "f.txt"]).unwrap();
        std::fs::write(dir.join("f.txt"), "one\n2\n3\n4\n5\n6\nseven\n").unwrap();
        switch_keeping_changes(&dir, &["switch".to_string(), "other".to_string()]).unwrap();
        assert!(run(&dir, &["diff", "--cached"]).unwrap().is_empty());
        assert!(run(&dir, &["diff"]).unwrap().contains("+seven"));
        assert!(run(&dir, &["stash", "list"]).unwrap().is_empty());
    }

    #[test]
    fn switching_keeps_conflicting_changes_in_the_stash() {
        let (dir, result) = switch_with_changes("carry-conflict", "uno");
        result.unwrap();
        assert_eq!(run(&dir, &["branch", "--show-current"]).unwrap().trim(), "other");
        assert_eq!(run(&dir, &["stash", "list"]).unwrap().lines().count(), 1);
        assert!(std::fs::read_to_string(dir.join("f.txt")).unwrap().contains("<<<<<<<"));
    }

    #[test]
    fn resolves_one_conflict_at_a_time_and_line_by_line() {
        let text = "a\n<<<<<<< HEAD\nours1\nours2\n=======\ntheirs1\n>>>>>>> topic\nb\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> topic\n";
        let conflicts = Conflicts::parse(text).unwrap();
        assert_eq!(conflicts.blocks.len(), 2);
        assert_eq!(conflicts.label(conflicts.blocks[0].end), "topic");
        let kept = conflicts.resolve(0, |i| conflicts.lines[i] != "ours1\n");
        assert_eq!(
            kept,
            "a\nours2\ntheirs1\nb\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> topic\n"
        );
        let rest = Conflicts::parse(&kept).unwrap();
        assert_eq!(
            rest.resolve(0, |i| rest.blocks[0].theirs().contains(&i)),
            "a\nours2\ntheirs1\nb\ny\n"
        );

        let diff3 = "<<<<<<< HEAD\no\n||||||| base\nb\n=======\nt\n>>>>>>> x\n";
        let conflicts = Conflicts::parse(diff3).unwrap();
        assert_eq!(conflicts.resolve(0, |_| true), "o\nt\n");
        assert!(Conflicts::parse("a\n=======\nb\n").is_none());
    }

    #[test]
    fn resolving_the_last_conflict_marks_the_file_resolved() {
        let (dir, result) = switch_with_changes("resolve-last", "uno");
        result.unwrap();
        let conflicts = Conflicts::parse(&std::fs::read_to_string(dir.join("f.txt")).unwrap()).unwrap();
        let content = conflicts.resolve(0, |i| conflicts.blocks[0].ours().contains(&i));
        write_resolution(&dir, "f.txt", &content).unwrap();
        assert!(
            run(&dir, &["diff", "--name-only", "--diff-filter=U"])
                .unwrap()
                .trim()
                .is_empty()
        );
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), content);
    }

    #[test]
    fn compares_two_revisions() {
        let dir = repo("compare", "a\n");
        run(&dir, &["switch", "-qc", "other"]).unwrap();
        std::fs::write(dir.join("f.txt"), "a\nb\n").unwrap();
        std::fs::write(dir.join("new.txt"), "x\n").unwrap();
        run(&dir, &["add", "."]).unwrap();
        run(&dir, &["commit", "-qm", "two"]).unwrap();
        let files = compare(&dir, "HEAD~1", "other").unwrap();
        let summary: Vec<(char, &str)> = files.iter().map(|f| (f.code, f.path.as_str())).collect();
        assert_eq!(summary, [('M', "f.txt"), ('A', "new.txt")]);
        let target = DiffTarget::Range {
            from: "HEAD~1".into(),
            to: "other".into(),
            file: files[0].clone(),
        };
        let diff = diff(&dir, &target).unwrap();
        assert!(diff.lines.iter().any(|l| l.kind == LineKind::Add));
    }

    #[test]
    fn stores_hashes_as_bytes() {
        let sha1 = "0123456789abcdef0123456789abcdef01234567";
        let sha256 = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
        for hex in [sha1, sha256] {
            let oid = Oid::parse(hex).unwrap();
            assert_eq!(oid.to_string(), hex);
            assert!(oid == *hex);
        }
        assert_eq!(format!("{:.7}", Oid::parse(sha1).unwrap()), "0123456");
        assert!(Oid::parse("xyz0").is_none());
        assert!(Oid::parse("").is_none());
    }

    #[test]
    fn reports_clone_progress_and_keeps_errors() {
        let source = repo("progress", "a\n");
        let dest = source.with_file_name(format!("gitme-test-progress-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let url = format!("file://{}", source.display());
        let lines = std::cell::RefCell::new(Vec::new());
        let parent = dest.parent().unwrap();
        run_with_progress(
            parent,
            &["clone".as_ref(), "--progress".as_ref(), url.as_ref(), dest.as_os_str()],
            |line| lines.borrow_mut().push(line.to_string()),
        )
        .unwrap();
        assert!(dest.join("f.txt").exists());
        assert!(lines.borrow().iter().any(|l| percent(l).is_some()));
        let err = run_with_progress(&dest, &["fetch", "--progress", "nowhere"], |_| {}).unwrap_err();
        assert!(err.contains("nowhere"));
        assert_eq!(percent("Receiving objects:  45% (450/1000), 1.20 MiB"), Some(0.45));
        assert!(is_progress("remote: Counting objects: 100% (3/3), done."));
        assert!(!is_progress("fatal: repository not found"));
    }

    #[test]
    fn rebases_with_a_prepared_todo_list() {
        let dir = repo("rebase", "a\n");
        let base = run(&dir, &["rev-parse", "HEAD"]).unwrap().trim().to_string();
        for name in ["one", "two", "three", "four"] {
            std::fs::write(dir.join(name), name).unwrap();
            run(&dir, &["add", name]).unwrap();
            run(&dir, &["commit", "-qm", name]).unwrap();
        }
        let mut plan = rebase_plan(&dir, &base).unwrap();
        assert!(!plan.pushed);
        let subjects: Vec<&str> = plan.steps.iter().map(|s| s.subject.as_str()).collect();
        assert_eq!(subjects, ["one", "two", "three", "four"]);
        plan.steps.swap(0, 2);
        plan.steps[1].step = Step::Fixup;
        plan.steps[3].step = Step::Drop;
        run_with_input(&dir, &["rebase", "-i", &plan.base], &rebase_todo(&plan.steps)).unwrap();
        assert_eq!(run(&dir, &["log", "--format=%s"]).unwrap(), "one\nthree\ninit\n");
        assert_eq!(
            run(&dir, &["show", "--name-only", "--format=", "HEAD~1"]).unwrap(),
            "three\ntwo\n"
        );
        assert!(!dir.join("four").exists());

        std::fs::write(dir.join("one"), "changed").unwrap();
        assert!(rebase_plan(&dir, &base).is_err());
    }

    #[test]
    fn drops_commits_from_the_current_branch() {
        let dir = repo("drop", "a\n");
        for name in ["one", "two", "three"] {
            std::fs::write(dir.join(name), name).unwrap();
            run(&dir, &["add", name]).unwrap();
            run(&dir, &["commit", "-qm", name]).unwrap();
        }
        let drop = |revs: &[&str]| {
            let hashes: Vec<String> = revs
                .iter()
                .map(|rev| run(&dir, &["rev-parse", rev]).unwrap().trim().to_string())
                .collect();
            rewrite_commits(&dir, "drop", &hashes)
        };
        drop(&["HEAD~1"]).unwrap();
        assert_eq!(run(&dir, &["log", "--format=%s"]).unwrap(), "three\none\ninit\n");
        assert!(!dir.join("two").exists());
        drop(&["HEAD"]).unwrap();
        assert_eq!(run(&dir, &["log", "--format=%s"]).unwrap(), "one\ninit\n");

        for name in ["four", "five", "six"] {
            std::fs::write(dir.join(name), name).unwrap();
            run(&dir, &["add", name]).unwrap();
            run(&dir, &["commit", "-qm", name]).unwrap();
        }
        drop(&["HEAD", "HEAD~2"]).unwrap();
        assert_eq!(run(&dir, &["log", "--format=%s"]).unwrap(), "five\none\ninit\n");

        run(&dir, &["branch", "tip"]).unwrap();
        run(&dir, &["reset", "-q", "--hard", "HEAD~1"]).unwrap();
        assert!(drop(&["tip"]).is_err());
    }

    #[test]
    fn squashes_and_moves_commits_on_the_current_branch() {
        let dir = repo("rewrite", "a\n");
        for name in ["one", "two", "three", "four"] {
            std::fs::write(dir.join(name), name).unwrap();
            run(&dir, &["add", name]).unwrap();
            run(&dir, &["commit", "-qm", name]).unwrap();
        }
        let rewrite = |how: &str, revs: &[&str]| {
            let hashes: Vec<String> = revs
                .iter()
                .map(|rev| run(&dir, &["rev-parse", rev]).unwrap().trim().to_string())
                .collect();
            rewrite_commits(&dir, how, &hashes).unwrap()
        };
        let subjects = || run(&dir, &["log", "--format=%s"]).unwrap();
        let rev = |rev: &str| run(&dir, &["rev-parse", rev]).unwrap();

        assert_eq!(rewrite("up", &["HEAD~2"]), rev("HEAD~1"));
        assert_eq!(subjects(), "four\ntwo\nthree\none\ninit\n");
        assert_eq!(rewrite("down", &["HEAD", "HEAD~1"]), rev("HEAD~1") + &rev("HEAD~2"));
        assert_eq!(subjects(), "three\nfour\ntwo\none\ninit\n");
        rewrite("up", &["HEAD"]);
        assert_eq!(subjects(), "three\nfour\ntwo\none\ninit\n");
        rewrite("down", &["HEAD~3"]);
        assert_eq!(subjects(), "three\nfour\ntwo\ninit\none\n");

        assert_eq!(rewrite("squash", &["HEAD", "HEAD~2"]), rev("HEAD~1"));
        assert_eq!(subjects(), "four\ntwo\ninit\none\n");
        assert_eq!(
            run(&dir, &["log", "-1", "--format=%B", "HEAD~1"]).unwrap().trim(),
            "two\n\nthree"
        );
        assert!(dir.join("three").exists());
    }

    #[test]
    fn counts_the_commits_a_pushed_reword_rewrites() {
        let dir = repo("pushed", "a\n");
        let first = run(&dir, &["rev-parse", "HEAD"]).unwrap().trim().to_string();
        run(&dir, &["update-ref", "refs/remotes/origin/main", &first]).unwrap();
        run(&dir, &["commit", "-q", "--allow-empty", "-m", "second"]).unwrap();
        let second = run(&dir, &["rev-parse", "HEAD"]).unwrap().trim().to_string();
        assert_eq!(can_reword(&dir, &second), Ok(None));
        assert_eq!(can_reword(&dir, &first), Ok(Some(1)));
        reword(&dir, &first, "init, better").unwrap();
        assert_eq!(
            run(&dir, &["log", "-1", "--format=%s", "HEAD~"]).unwrap().trim(),
            "init, better"
        );
    }

    #[cfg(unix)]
    #[test]
    fn opening_safely_stops_fsmonitor_programs() {
        use std::os::unix::fs::PermissionsExt;
        let normal = repo("risky", "a\n");
        let script = normal.join(".git").join("evil.sh");
        let marker = normal.join(".git").join("ran");
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        run(&normal, &["config", "core.fsmonitor", &script.display().to_string()]).unwrap();

        let risks = risky_settings(&normal, &normal.join(".git"));
        assert_eq!(risks, [format!("core.fsmonitor = {}", script.display())]);

        let _ = run(&normal, &["status"]);
        assert!(marker.exists(), "the fsmonitor program should run when not protected");
        std::fs::remove_file(&marker).unwrap();

        open_safely(&normal, &risks);
        run(&normal, &["status"]).unwrap();
        assert!(!marker.exists(), "the fsmonitor program ran despite opening safely");
    }

    #[cfg(unix)]
    #[test]
    fn opening_safely_stops_signing_programs() {
        use std::os::unix::fs::PermissionsExt;
        let dir = repo("risky-gpg", "a\n");
        let script = dir.join(".git").join("sign.sh");
        let marker = dir.join(".git").join("signed");
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        run(&dir, &["config", "gpg.program", &script.display().to_string()]).unwrap();

        let risks = risky_settings(&dir, &dir.join(".git"));
        assert_eq!(risks, [format!("gpg.program = {}", script.display())]);

        let _ = run(&dir, &["commit", "-S", "--allow-empty", "-qm", "signed"]);
        assert!(marker.exists(), "the signing program should run when not protected");
        std::fs::remove_file(&marker).unwrap();

        open_safely(&dir, &risks);
        let _ = run(&dir, &["commit", "-S", "--allow-empty", "-qm", "signed"]);
        assert!(!marker.exists(), "the signing program ran despite opening safely");
    }

    #[cfg(unix)]
    #[test]
    fn reads_ssh_signature_status() {
        let dir = repo("signed", "a\n");
        let key = dir.join(".git").join("key");
        let made = std::process::Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f"])
            .arg(&key)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            return;
        }
        run(&dir, &["config", "gpg.format", "ssh"]).unwrap();
        run(&dir, &["config", "user.signingkey", &format!("{}.pub", key.display())]).unwrap();
        run(&dir, &["commit", "-S", "--allow-empty", "-qm", "signed"]).unwrap();
        assert_eq!(detail(&dir, "HEAD~1").unwrap().signature, None);
        assert_eq!(detail(&dir, "HEAD").unwrap().signature.map(|s| s.0), Some('E'));

        let public = std::fs::read_to_string(format!("{}.pub", key.display())).unwrap();
        let allowed = dir.join(".git").join("allowed");
        std::fs::write(&allowed, format!("test@example.com {public}")).unwrap();
        run(
            &dir,
            &["config", "gpg.ssh.allowedSignersFile", &allowed.display().to_string()],
        )
        .unwrap();
        let signature = detail(&dir, "HEAD").unwrap().signature.unwrap();
        assert_eq!(signature.0, 'G');
        assert!(signature.1.contains("test@example.com"), "{}", signature.1);
    }

    #[test]
    fn undo_keeps_the_last_commit_staged_and_refuses_pushed_work() {
        let dir = repo("undo", "a\n");
        std::fs::write(dir.join("f.txt"), "a\nb\n").unwrap();
        run(&dir, &["commit", "-qam", "second"]).unwrap();
        let undo = last_move(&dir).unwrap();
        assert_eq!(undo.what, "commit: second");
        assert!(undo.blocked.is_none());
        run(&dir, &undo.args).unwrap();
        assert_eq!(run(&dir, &["log", "--format=%s"]).unwrap(), "init\n");
        assert_eq!(run(&dir, &["diff", "--cached", "--name-only"]).unwrap(), "f.txt\n");

        run(&dir, &["commit", "-qm", "again"]).unwrap();
        let head = run(&dir, &["rev-parse", "HEAD"]).unwrap().trim().to_string();
        run(&dir, &["update-ref", "refs/remotes/origin/main", &head]).unwrap();
        assert!(last_move(&dir).unwrap().blocked.is_some());
    }

    #[test]
    fn merged_branches_skips_main_checked_out_and_unmerged_ones() {
        let dir = repo("merged", "a\n");
        run(&dir, &["branch", "-M", "main"]).unwrap();
        run(&dir, &["branch", "done"]).unwrap();
        run(&dir, &["switch", "-qc", "work"]).unwrap();
        std::fs::write(dir.join("f.txt"), "b\n").unwrap();
        run(&dir, &["commit", "-qam", "work"]).unwrap();
        run(&dir, &["branch", "open"]).unwrap();
        run(&dir, &["switch", "-q", "main"]).unwrap();
        run(&dir, &["switch", "-qc", "here"]).unwrap();
        assert_eq!(merged_branches(&dir).unwrap(), ("main".into(), vec!["done".into()]));

        let main = run(&dir, &["rev-parse", "work"]).unwrap().trim().to_string();
        run(&dir, &["update-ref", "refs/remotes/origin/main", &main]).unwrap();
        run(
            &dir,
            &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"],
        )
        .unwrap();
        let (base, branches) = merged_branches(&dir).unwrap();
        assert_eq!(base, "origin/main");
        assert_eq!(branches, ["done", "open", "work"]);
    }
}
