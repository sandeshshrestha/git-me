use std::process::{Command, Stdio};

pub const PAGE: &str = "https://github.com/sandeshshrestha/git-me/releases/latest";

pub fn latest() -> Option<String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "--silent",
        "--fail",
        "--max-time",
        "15",
        "--proto",
        "=https",
        "https://api.github.com/repos/sandeshshrestha/git-me/releases/latest",
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    let release: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let tag = release.get("tag_name")?.as_str()?;
    Some(tag.trim_start_matches('v').to_string())
}

pub fn newer(latest: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    parts(latest) > parts(current)
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn compares_versions_by_number() {
        assert!(newer("0.6.0", "0.5.0"));
        assert!(newer("0.10.0", "0.9.3"));
        assert!(newer("1.0.0", "0.99.99"));
        assert!(!newer("0.5.0", "0.5.0"));
        assert!(!newer("0.4.9", "0.5.0"));
        assert!(!newer("", "0.5.0"));
    }
}
