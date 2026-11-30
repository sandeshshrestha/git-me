use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hidden {
    pub local: Vec<String>,
    pub remote: Vec<String>,
    pub tags: Vec<String>,
    pub stashes: Vec<String>,
}

impl Hidden {
    pub fn is_empty(&self) -> bool {
        self.local.is_empty() && self.remote.is_empty() && self.tags.is_empty() && self.stashes.is_empty()
    }

    pub fn hides_local(&self, name: &str) -> bool {
        self.local.iter().any(|n| n == name)
    }

    pub fn hides_tag(&self, name: &str) -> bool {
        self.tags.iter().any(|t| t == "*" || t == name)
    }

    pub fn hides_stash(&self, hash: &str) -> bool {
        self.stashes.iter().any(|h| h == "*" || h == hash)
    }

    pub fn hides_remote(&self, name: &str) -> bool {
        self.remote.iter().any(|pattern| match pattern.strip_suffix('*') {
            Some(prefix) => name.starts_with(prefix),
            None => pattern == name,
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub recent: Vec<PathBuf>,
    pub last: Option<PathBuf>,
    pub tabs: Vec<PathBuf>,
    pub theme: Theme,
    pub hidden: HashMap<PathBuf, Hidden>,
}

fn file() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("gitme").join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        file()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn add_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(15);
    }
}
