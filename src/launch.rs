use std::path::Path;
use std::process::Command;

use crate::i18n::{tr, trf};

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

pub fn terminal(command: &str, dir: &Path) -> Result<(), String> {
    let mut words = command.split_whitespace();
    let Some(program) = words.next() else {
        return system_terminal(dir);
    };
    let mut cmd = Command::new(program);
    cmd.args(words).arg(dir).current_dir(dir);
    spawn(cmd).map_err(|_| {
        trf(
            "Could not start the terminal \"{program}\". Install it, make sure the command is on your PATH, or choose another terminal in Settings.",
            &[("program", program)],
        )
    })
}

#[cfg(target_os = "macos")]
fn system_terminal(dir: &Path) -> Result<(), String> {
    let mut cmd = Command::new("open");
    cmd.args(["-a", "Terminal"]).arg(dir);
    spawn(cmd).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn system_terminal(dir: &Path) -> Result<(), String> {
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
fn system_terminal(dir: &Path) -> Result<(), String> {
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
    Err(tr("No terminal found. Choose your terminal in Settings.").into())
}

pub fn editor(command: &str, path: &Path) -> Result<(), String> {
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or("code");
    let args: Vec<&str> = words.collect();
    let attempt = |program: &str| {
        let mut cmd = Command::new(program);
        cmd.args(&args).arg(path);
        #[cfg(windows)]
        let cmd = hidden(cmd);
        spawn(cmd)
    };
    if attempt(program).is_ok() {
        return Ok(());
    }
    #[cfg(windows)]
    if attempt(&format!("{program}.cmd")).is_ok() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if program == "code" {
        let mut cmd = Command::new("open");
        cmd.args(["-a", "Visual Studio Code"]).arg(path);
        if spawn(cmd).is_ok() {
            return Ok(());
        }
    }
    Err(trf(
        "Could not start the editor \"{program}\". Install it, make sure the command is on your PATH, or choose another editor in Settings.",
        &[("program", program)],
    ))
}

#[cfg(target_os = "macos")]
pub fn install_git() -> Result<(), String> {
    let mut cmd = Command::new("xcode-select");
    cmd.arg("--install");
    spawn(cmd).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn install_git() -> Result<(), String> {
    let page = if cfg!(windows) {
        "https://git-scm.com/download/win"
    } else {
        "https://git-scm.com/download/linux"
    };
    open_file(Path::new(page))
}
