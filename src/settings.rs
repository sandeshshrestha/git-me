use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::Language;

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

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphColumns {
    pub author: bool,
    pub date: bool,
    pub sha: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    pub endpoint: String,
    pub model: String,
    pub max_tokens: u32,
    pub api_key: String,
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            endpoint: String::new(),
            model: String::new(),
            max_tokens: 10_000,
            api_key: String::new(),
        }
    }
}

impl Ai {
    pub fn configured(&self) -> bool {
        !self.endpoint.trim().is_empty()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Trust {
    pub risks: Vec<String>,
    pub safe: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub recent: Vec<PathBuf>,
    pub last: Option<PathBuf>,
    pub tabs: Vec<PathBuf>,
    pub theme: Theme,
    pub hidden: HashMap<PathBuf, Hidden>,
    pub ai: Ai,
    pub author_pictures: bool,
    pub editor: String,
    pub trust: HashMap<PathBuf, Trust>,
    pub split_diff: bool,
    pub columns: GraphColumns,
    pub zoom: f32,
    pub terminal: String,
    pub fetch_minutes: u64,
    pub language: Language,
    pub check_updates: bool,
    pub update_checked: u64,
    pub latest: String,
    pub sidebar_hidden: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            last: None,
            tabs: Vec::new(),
            theme: Theme::default(),
            hidden: HashMap::new(),
            ai: Ai::default(),
            author_pictures: true,
            editor: "code".into(),
            trust: HashMap::new(),
            split_diff: false,
            columns: GraphColumns::default(),
            zoom: 1.0,
            terminal: String::new(),
            fetch_minutes: 5,
            language: Language::System,
            check_updates: true,
            update_checked: 0,
            latest: String::new(),
            sidebar_hidden: false,
        }
    }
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
        let Ok(json) = serde_json::to_vec_pretty(self) else {
            return;
        };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(0o600);
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        if let Ok(mut file) = options.open(&path) {
            let _ = std::io::Write::write_all(&mut file, &json);
        }
    }

    pub fn add_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(15);
    }
}
