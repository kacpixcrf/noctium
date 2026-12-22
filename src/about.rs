use std::fs;
use std::io::ErrorKind;
use serde::{Deserialize, Serialize};
use crate::infra::constants::{
    APP_VERSION, BUILD_TIMESTAMP, GITHUB_API_REPOS_URL, GITHUB_REPOSITORY, GITHUB_URL,
    ONYXIUM_REPOSITORY, ONYXIUM_VERSION, RELEASE_TAG_PREFIX, SLINT_VERSION, SOURCE_ID_NOCTIUM,
    SOURCE_ID_ONYXIUM,
};
use crate::infra::error::{AppResult, ErrorCode, WithErrorCode};
use crate::infra::files::{release_cache_file, write_creating_parent};
use crate::infra::http;

#[derive(Clone, Debug)]
pub struct AboutInfo {
    pub app_version: String,
    pub slint_version: &'static str,
    pub onyxium_version: &'static str,
    pub system_version: Option<String>,
    pub build_timestamp: Option<u64>,
    pub source_url: String,
    pub onyxium_source_url: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    published_at: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct ReleaseCache {
    version: String,
    published_at: String,
}

pub fn source_url(id: &str) -> Option<String> {
    let repository = match id {
        SOURCE_ID_NOCTIUM => GITHUB_REPOSITORY,
        SOURCE_ID_ONYXIUM => ONYXIUM_REPOSITORY,
        _ => return None,
    };
    Some(format!("{GITHUB_URL}/{repository}"))
}

pub async fn about_info() -> AboutInfo {
    AboutInfo {
        app_version: APP_VERSION.to_string(),
        slint_version: SLINT_VERSION,
        onyxium_version: ONYXIUM_VERSION,
        system_version: system_version().await,
        build_timestamp: BUILD_TIMESTAMP.parse().ok(),
        source_url: format!("{GITHUB_URL}/{GITHUB_REPOSITORY}"),
        onyxium_source_url: format!("{GITHUB_URL}/{ONYXIUM_REPOSITORY}"),
    }
}

pub async fn release_date(version: &str) -> AppResult<Option<String>> {
    if let Some(cached) = cached_release_date(version)? {
        return Ok(Some(cached));
    }
    let published_at = fetch_release_date(version).await?;
    if let Some(date) = &published_at {
        store_release_date(version, date)?;
    }
    Ok(published_at)
}

fn cached_release_date(version: &str) -> AppResult<Option<String>> {
    let text = match fs::read_to_string(release_cache_file()) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_code(ErrorCode::Storage),
    };
    Ok(serde_json::from_str::<ReleaseCache>(&text)
        .ok()
        .filter(|cache| cache.version == version)
        .map(|cache| cache.published_at))
}

fn store_release_date(version: &str, published_at: &str) -> AppResult<()> {
    let cache = ReleaseCache {
        version: version.to_string(),
        published_at: published_at.to_string(),
    };
    let serialized = serde_json::to_string_pretty(&cache).with_code(ErrorCode::Storage)?;
    write_creating_parent(&release_cache_file(), &serialized)
}

async fn fetch_release_date(version: &str) -> AppResult<Option<String>> {
    let url = format!(
        "{GITHUB_API_REPOS_URL}/{GITHUB_REPOSITORY}/releases/tags/{RELEASE_TAG_PREFIX}{version}"
    );
    match http::get_json::<GithubRelease>(&url).await {
        Ok(release) => Ok(release.published_at),
        Err(error) if error.code == ErrorCode::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(target_os = "windows")]
async fn system_version() -> Option<String> {
    let mut command = tokio::process::Command::new("cmd");
    command
        .args(["/C", "ver"])
        .creation_flags(crate::infra::constants::CREATE_NO_WINDOW);
    let output = command.output().await.ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let bracketed = text.split_once('[')?.1.split_once(']')?.0;
    let version = bracketed.split_whitespace().last()?;
    Some(format!("Windows {version}"))
}

#[cfg(target_os = "macos")]
async fn system_version() -> Option<String> {
    let output = tokio::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .await
        .ok()?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!version.is_empty()).then(|| format!("macOS {version}"))
}

#[cfg(target_os = "linux")]
async fn system_version() -> Option<String> {
    let text = fs::read_to_string("/etc/os-release").ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|value| value.trim_matches('"').to_string())
}
