use std::path::Path;
use std::process::Command;

fn spawn(mut cmd: Command) -> std::io::Result<()> {
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn hidden(mut cmd: Command) -> Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000);
    cmd
}

#[cfg(target_os = "macos")]
pub fn open_file(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new("open");
    cmd.arg(path);
    spawn(cmd).map_err(|e| e.to_string())
}

#[cfg(windows)]
pub fn open_file(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new("explorer");
    cmd.arg(path);
    spawn(cmd).map_err(|e| e.to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn open_file(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(path);
    spawn(cmd).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
pub fn terminal(dir: &Path) -> Result<(), String> {
    let mut cmd = Command::new("open");
    cmd.args(["-a", "Terminal"]).arg(dir);
    spawn(cmd).map_err(|e| e.to_string())
}

#[cfg(windows)]
pub fn terminal(dir: &Path) -> Result<(), String> {
    let mut wt = Command::new("wt");
    wt.arg("-d").arg(dir);
    if spawn(wt).is_ok() {
        return Ok(());
    }
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "start", "cmd.exe"]).current_dir(dir);
    spawn(hidden(cmd)).map_err(|e| e.to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn terminal(dir: &Path) -> Result<(), String> {
    let configured = std::env::var("TERMINAL").ok();
    let candidates = configured.iter().map(String::as_str).chain([
        "x-terminal-emulator",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "kitty",
        "alacritty",
        "wezterm",
        "foot",
        "xterm",
    ]);
    for term in candidates {
        let mut cmd = Command::new(term);
        cmd.current_dir(dir);
        if spawn(cmd).is_ok() {
            return Ok(());
        }
    }
    Err("No terminal found. Set the TERMINAL environment variable to your terminal's command.".into())
}

const NO_VSCODE: &str = "VS Code was not found. Install it and make sure the `code` command is on your PATH.";

#[cfg(windows)]
pub fn vscode(dir: &Path) -> Result<(), String> {
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "code"]).arg(dir);
    spawn(hidden(cmd)).map_err(|_| NO_VSCODE.to_string())
}

#[cfg(not(windows))]
pub fn vscode(dir: &Path) -> Result<(), String> {
    let mut cmd = Command::new("code");
    cmd.arg(dir);
    if spawn(cmd).is_ok() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        cmd.args(["-a", "Visual Studio Code"]).arg(dir);
        if spawn(cmd).is_ok() {
            return Ok(());
        }
    }
    Err(NO_VSCODE.into())
}
