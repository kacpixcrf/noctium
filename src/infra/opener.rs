use std::ffi::OsStr;
use tokio::process::Command;
#[cfg(not(target_os = "windows"))]
use crate::infra::error::AppError;
use crate::infra::error::{AppResult, ErrorCode, WithErrorCode};

#[cfg(target_os = "windows")]
const SYSTEM_OPENER: &str = "explorer";
#[cfg(target_os = "macos")]
const SYSTEM_OPENER: &str = "open";
#[cfg(target_os = "linux")]
const SYSTEM_OPENER: &str = "xdg-open";

#[cfg(target_os = "linux")]
fn strip_appdir_entries(command: &mut Command, key: &str, appdir: &str) {
    let Ok(current) = std::env::var(key) else {
        return;
    };
    let normalized = appdir.trim_end_matches('/');
    let prefix = format!("{normalized}/");
    let split_on_whitespace = key == "LD_PRELOAD";
    let entries: Vec<&str> = current
        .split(|character: char| character == ':' || (split_on_whitespace && character.is_whitespace()))
        .filter(|entry| !entry.is_empty())
        .collect();
    let kept: Vec<&str> = entries
        .iter()
        .copied()
        .filter(|entry| *entry != normalized && !entry.starts_with(&prefix))
        .collect();
    if kept.is_empty() {
        command.env_remove(key);
    } else if kept.len() != entries.len() {
        command.env(key, kept.join(":"));
    }
}

#[cfg(target_os = "linux")]
pub fn clear_appimage_env(command: &mut Command) {
    let Ok(appdir) = std::env::var("APPDIR") else {
        return;
    };
    if appdir.is_empty() {
        return;
    }
    strip_appdir_entries(command, "LD_LIBRARY_PATH", &appdir);
    strip_appdir_entries(command, "LD_PRELOAD", &appdir);
}

#[cfg(not(target_os = "linux"))]
pub fn clear_appimage_env(_command: &mut Command) {}

#[cfg(target_os = "windows")]
async fn run(mut command: Command) -> AppResult<()> {
    command.spawn().with_code(ErrorCode::Unsupported)?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
async fn run(mut command: Command) -> AppResult<()> {
    let status = command.status().await.with_code(ErrorCode::Unsupported)?;
    if status.success() {
        return Ok(());
    }
    Err(AppError::new(
        ErrorCode::Unsupported,
        format!("{SYSTEM_OPENER} exited with {status}"),
    ))
}

pub async fn open_with_system(target: impl AsRef<OsStr>) -> AppResult<()> {
    let mut command = Command::new(SYSTEM_OPENER);
    clear_appimage_env(&mut command);
    command.arg(target);
    run(command).await
}
