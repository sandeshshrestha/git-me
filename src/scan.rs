use std::path::{Path, PathBuf};

const SKIP: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "build",
    "dist",
    "Library",
    "AppData",
    "Applications",
    "snap",
    "go",
    "venv",
    "__pycache__",
];

pub fn find_repos() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(home) = dirs::home_dir() {
        children(&home, 4, &mut found);
    }
    found.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
    found
}

fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if dir.join(".git").exists() {
        found.push(dir.to_path_buf());
        return;
    }
    if depth > 0 {
        children(dir, depth - 1, found);
    }
}

fn children(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SKIP.contains(&name.as_ref()) {
            continue;
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            walk(&entry.path(), depth, found);
        }
    }
}
