use std::collections::HashMap;
#[cfg(any(target_os = "linux", target_os = "macos", test))]
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;
use futures_util::StreamExt;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use crate::infra::constants::{APP_VERSION, UPDATE_ENDPOINT_URL, UPDATE_PUBLIC_KEY};
#[cfg(any(target_os = "linux", test))]
use crate::infra::constants::{UPDATE_APPIMAGE_PREFIX, UPDATE_APPIMAGE_SUFFIX};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::infra::error::AppError;
use crate::infra::error::{AppResult, ErrorCode, WithErrorCode, http_error};
use crate::infra::http;
use crate::state::{UpdatePhase, UpdateStatus};

#[derive(Debug, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub platforms: HashMap<String, PlatformArtifact>,
}

#[derive(Debug, Deserialize)]
pub struct PlatformArtifact {
    pub url: String,
    pub signature: String,
}

pub fn platform_key() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("darwin-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("darwin-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else {
        None
    }
}

pub fn parse_newer_version(current: &str, candidate: &str) -> Option<Version> {
    let current_version = Version::parse(current.trim_start_matches('v')).ok()?;
    let candidate_version = Version::parse(candidate.trim_start_matches('v')).ok()?;
    (candidate_version > current_version).then_some(candidate_version)
}

#[cfg(any(target_os = "linux", test))]
fn is_versioned_appimage_name(file_name: &str) -> bool {
    file_name.starts_with(UPDATE_APPIMAGE_PREFIX) && file_name.ends_with(UPDATE_APPIMAGE_SUFFIX)
}

#[cfg(any(target_os = "linux", test))]
fn target_appimage_path(current_path: &Path, new_version: &Version) -> PathBuf {
    let file_name = current_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if is_versioned_appimage_name(file_name) {
        let next_name = format!("{UPDATE_APPIMAGE_PREFIX}{new_version}{UPDATE_APPIMAGE_SUFFIX}");
        if let Some(parent) = current_path.parent() {
            return parent.join(next_name);
        }
        return PathBuf::from(next_name);
    }
    current_path.to_path_buf()
}

fn verify_signature(bytes: &[u8], signature_text: &str) -> AppResult<()> {
    let public_key = PublicKey::from_base64(UPDATE_PUBLIC_KEY).with_code(ErrorCode::InstallFailed)?;
    let signature = Signature::decode(signature_text).with_code(ErrorCode::InstallFailed)?;
    public_key
        .verify(bytes, &signature, false)
        .with_code(ErrorCode::InstallFailed)
}

async fn download_artifact(
    url: &str,
    on_progress: &(impl Fn(UpdateStatus) + Send + Sync),
) -> AppResult<Vec<u8>> {
    let response = http::client()
        .get(url)
        .send()
        .await
        .map_err(http_error)?
        .error_for_status()
        .map_err(http_error)?;
    let total = response.content_length().unwrap_or(0);
    let mut downloaded = 0u64;
    let mut buffer = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(http_error)?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        buffer.extend_from_slice(&chunk);
        let percent = downloaded
            .saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100) as u8;
        on_progress(UpdateStatus {
            phase: UpdatePhase::Downloading,
            bytes_downloaded: downloaded,
            bytes_total: total,
            percent,
        });
    }
    Ok(buffer)
}

pub async fn check_and_install(
    on_progress: impl Fn(UpdateStatus) + Send + Sync,
) -> AppResult<bool> {
    let Some(platform) = platform_key() else {
        return Ok(false);
    };
    on_progress(UpdateStatus {
        phase: UpdatePhase::Checking,
        ..UpdateStatus::default()
    });
    let manifest: UpdateManifest = http::get_json(UPDATE_ENDPOINT_URL).await?;
    let Some(new_version) = parse_newer_version(APP_VERSION, &manifest.version) else {
        on_progress(UpdateStatus::default());
        return Ok(false);
    };
    let Some(artifact) = manifest.platforms.get(platform) else {
        on_progress(UpdateStatus::default());
        return Ok(false);
    };
    let bytes = download_artifact(&artifact.url, &on_progress).await?;
    verify_signature(&bytes, &artifact.signature)?;
    on_progress(UpdateStatus {
        phase: UpdatePhase::Installing,
        bytes_downloaded: bytes.len() as u64,
        bytes_total: bytes.len() as u64,
        percent: 100,
    });
    apply_update(&bytes, &new_version).await?;
    Ok(true)
}

#[cfg(target_os = "linux")]
async fn apply_update(bytes: &[u8], new_version: &Version) -> AppResult<()> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use tokio::process::Command;
    use crate::infra::opener::clear_appimage_env;

    let current_path = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| AppError::new(ErrorCode::Unsupported, "APPIMAGE is not set"))?;
    let target_path = target_appimage_path(&current_path, new_version);
    let staging_path = target_path.with_extension("AppImage.tmp");
    fs::write(&staging_path, bytes).with_code(ErrorCode::Storage)?;
    let mut permissions = fs::metadata(&staging_path)
        .with_code(ErrorCode::Storage)?
        .permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&staging_path, permissions).with_code(ErrorCode::Storage)?;
    fs::rename(&staging_path, &target_path).with_code(ErrorCode::Storage)?;
    if target_path != current_path {
        let _ = fs::remove_file(&current_path);
    }
    let mut command = Command::new(&target_path);
    clear_appimage_env(&mut command);
    command.spawn().with_code(ErrorCode::LaunchFailed)?;
    Ok(())
}

#[cfg(target_os = "windows")]
async fn apply_update(bytes: &[u8], new_version: &Version) -> AppResult<()> {
    use std::fs;
    use tokio::process::Command;
    use crate::infra::constants::{
        UPDATE_APPIMAGE_PREFIX, UPDATE_WINDOWS_INSTALLER_SUFFIX,
    };

    let installer_name = format!(
        "{UPDATE_APPIMAGE_PREFIX}{new_version}{UPDATE_WINDOWS_INSTALLER_SUFFIX}"
    );
    let installer_path = std::env::temp_dir().join(installer_name);
    fs::write(&installer_path, bytes).with_code(ErrorCode::Storage)?;
    Command::new(&installer_path)
        .spawn()
        .with_code(ErrorCode::LaunchFailed)?;
    Ok(())
}

#[cfg(target_os = "macos")]
async fn apply_update(bytes: &[u8], _new_version: &Version) -> AppResult<()> {
    use std::fs;
    use std::io::Cursor;
    use flate2::read::GzDecoder;
    use tar::Archive;
    use tokio::process::Command;

    let executable = std::env::current_exe().with_code(ErrorCode::Storage)?;
    let app_bundle = executable
        .ancestors()
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("app"))
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::new(ErrorCode::Unsupported, "Not running from an app bundle"))?;
    let parent_dir = app_bundle
        .parent()
        .ok_or_else(|| AppError::new(ErrorCode::Storage, "Missing app bundle parent directory"))?;
    let staging_dir = std::env::temp_dir().join("noctium-update");
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    fs::create_dir_all(&staging_dir).with_code(ErrorCode::Storage)?;
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    archive.unpack(&staging_dir).with_code(ErrorCode::InstallFailed)?;
    let extracted_bundle = fs::read_dir(&staging_dir)
        .with_code(ErrorCode::Storage)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("app"))
        .ok_or_else(|| AppError::new(ErrorCode::InstallFailed, "Missing app bundle in archive"))?;
    let destination = parent_dir.join(
        app_bundle
            .file_name()
            .ok_or_else(|| AppError::new(ErrorCode::Storage, "Missing app bundle name"))?,
    );
    let backup = destination.with_extension("app.old");
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    fs::rename(&destination, &backup).with_code(ErrorCode::Storage)?;
    if let Err(error) = fs::rename(&extracted_bundle, &destination) {
        let _ = fs::rename(&backup, &destination);
        return Err(AppError::new(ErrorCode::Storage, error.to_string()));
    }
    let _ = fs::remove_dir_all(&backup);
    let _ = fs::remove_dir_all(&staging_dir);
    Command::new("open")
        .arg(&destination)
        .spawn()
        .with_code(ErrorCode::LaunchFailed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_update_public_key() {
        assert!(PublicKey::from_base64(UPDATE_PUBLIC_KEY).is_ok());
    }

    #[test]
    fn compares_semantic_versions() {
        assert!(parse_newer_version("0.1.0", "0.2.0").is_some());
        assert!(parse_newer_version("0.1.0", "v0.1.1").is_some());
        assert!(parse_newer_version("0.1.0", "0.1.0").is_none());
        assert!(parse_newer_version("0.2.0", "0.1.9").is_none());
    }

    #[test]
    fn resolves_appimage_target_path() {
        let next = Version::parse("0.2.0").unwrap();
        assert_eq!(
            target_appimage_path(Path::new("/home/user/Applications/Noctium-0.1.0.AppImage"), &next),
            PathBuf::from("/home/user/Applications/Noctium-0.2.0.AppImage")
        );
        assert_eq!(
            target_appimage_path(Path::new("/home/user/Applications/CustomLauncher.AppImage"), &next),
            PathBuf::from("/home/user/Applications/CustomLauncher.AppImage")
        );
    }
}
