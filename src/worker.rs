use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;

use crate::git::{BlameLine, CommitDetail, Diff, DiffTarget, FileCommit, Snapshot, StatusSnapshot};

pub enum Msg {
    Snapshot(PathBuf, u64, Result<Box<Snapshot>, String>),
    Status(PathBuf, u64, Result<StatusSnapshot, String>),
    Detail(PathBuf, String, Result<CommitDetail, String>),
    Diff(PathBuf, DiffTarget, Result<Diff, String>),
    Done(PathBuf, Result<String, String>),
    Cloned(Result<PathBuf, String>),
    Scanned(Vec<PathBuf>),
    DeepSearch(PathBuf, String, std::collections::HashSet<crate::git::Oid>),
    More(
        PathBuf,
        u64,
        Result<(Vec<crate::git::Commit>, crate::git::History), String>,
    ),
    FileHistory(PathBuf, String, Result<Vec<FileCommit>, String>),
    Compared(PathBuf, String, String, Result<Vec<crate::git::FileChange>, String>),
    Blame(PathBuf, String, Result<Vec<BlameLine>, String>),
    Askpass(crate::askpass::Request),
    AiTest(Result<(String, Vec<String>), String>),
    Generated(PathBuf, Result<String, String>),
    Reworded(PathBuf, Result<String, String>),
    RebasePlan(PathBuf, Result<crate::git::RebasePlan, String>),
    Merged(PathBuf, Result<(String, Vec<String>), String>),
    Avatar(String, Option<egui::ColorImage>),
    Progress(Option<PathBuf>, String),
    Fetched(PathBuf),
    Latest(Option<String>),
}

pub struct Worker {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
}

impl Worker {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, ctx }
    }

    pub fn spawn(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    pub fn sender(&self) -> Sender<Msg> {
        self.tx.clone()
    }

    pub fn reporter(&self, path: Option<PathBuf>) -> impl Fn(&str) + Send + 'static {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        move |line| {
            let _ = tx.send(Msg::Progress(path.clone(), line.to_string()));
            ctx.request_repaint();
        }
    }

    pub fn try_recv(&self) -> Option<Msg> {
        self.rx.try_recv().ok()
    }
}
