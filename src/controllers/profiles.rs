use image::ImageFormat;
use onyxium::{LatestVersions, MemoryInfo, Profile, Profiles, Resolution};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use crate::i18n::I18n;
use crate::infra::constants::{
    DEFAULT_LOADER, LATEST_RELEASE_VERSION_ID, LATEST_SNAPSHOT_VERSION_ID,
    LOADER_ICON_DIRT_BYTES, LOADER_ICON_FABRIC_BYTES, LOADER_ICON_FORGE_BYTES,
    LOADER_ICON_NEOFORGE_BYTES, LOADER_ICON_QUILT_BYTES, LOADER_ICON_VANILLA_BYTES,
    PROFILE_NAME_MAX_LENGTH, RESOLUTION_MAX_DIMENSION, RESOLUTION_MIN_HEIGHT,
    RESOLUTION_MIN_WIDTH,
};
use crate::infra::error::AppResult;
use crate::state::ResolutionCheck;

pub fn list_profiles() -> AppResult<Profiles> {
    Ok(onyxium::profiles()?)
}

pub fn create_profile(
    name: String,
    loader: String,
    version_id: String,
    loader_version: Option<String>,
) -> AppResult<Profile> {
    Ok(onyxium::create_profile(name, loader, version_id, loader_version)?)
}

pub fn update_profile(
    id: String,
    name: Option<String>,
    loader_version: Option<String>,
    resolution: Option<Resolution>,
    memory_mb: Option<u32>,
    jvm_arguments: Option<String>,
) -> AppResult<Profile> {
    Ok(onyxium::update_profile(id, name, loader_version, resolution, memory_mb, jvm_arguments)?)
}

pub async fn default_jvm_arguments(id: &str) -> AppResult<String> {
    Ok(onyxium::default_jvm_arguments(id).await?)
}

pub fn duplicate_profile(id: String, source_name: String) -> AppResult<Profile> {
    Ok(onyxium::duplicate_profile(id, source_name)?)
}

pub fn delete_profile(id: String) -> AppResult<()> {
    Ok(onyxium::delete_profile(id)?)
}

pub fn select_profile(id: String) -> AppResult<()> {
    Ok(onyxium::select_profile(id)?)
}

pub async fn open_profile_folder(id: &str) -> AppResult<()> {
    Ok(onyxium::open_profile_folder(id).await?)
}

pub fn memory_info() -> MemoryInfo {
    onyxium::memory_info()
}

pub fn is_latest_release(profile: &Profile) -> bool {
    profile.version_id == LATEST_RELEASE_VERSION_ID
}

pub fn is_latest_snapshot(profile: &Profile) -> bool {
    profile.version_id == LATEST_SNAPSHOT_VERSION_ID
}

pub fn has_been_played(profile: &Profile) -> bool {
    profile.last_used != profile.created
}

pub fn most_recently_played(profiles: &[Profile]) -> Option<&Profile> {
    profiles
        .iter()
        .filter(|profile| has_been_played(profile))
        .max_by(|left, right| left.last_used.cmp(&right.last_used))
        .or_else(|| profiles.first())
}

pub fn profile_display_name(profile: &Profile, i18n: &I18n) -> String {
    if let Some(name) = &profile.name {
        return name.clone();
    }
    if is_latest_release(profile) {
        return i18n.t("library.latest_release");
    }
    if is_latest_snapshot(profile) {
        return i18n.t("library.latest_snapshot");
    }
    i18n.t("library.minecraft")
}

pub fn profile_version_label(profile: &Profile, latest: Option<&LatestVersions>) -> String {
    if is_latest_release(profile) {
        return latest
            .map(|value| value.release.clone())
            .or_else(|| profile.last_version.clone())
            .unwrap_or_default();
    }
    if is_latest_snapshot(profile) {
        return latest
            .map(|value| value.snapshot.clone())
            .or_else(|| profile.last_version.clone())
            .unwrap_or_default();
    }
    profile.version_id.clone()
}

pub fn loader_display_name(loader: &str) -> &'static str {
    match loader {
        "vanilla" => "Vanilla",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "Vanilla",
    }
}

pub fn loader_icon_bytes(loader: &str, is_snapshot: bool) -> &'static [u8] {
    if is_snapshot {
        return LOADER_ICON_DIRT_BYTES;
    }
    match loader {
        "fabric" => LOADER_ICON_FABRIC_BYTES,
        "quilt" => LOADER_ICON_QUILT_BYTES,
        "forge" => LOADER_ICON_FORGE_BYTES,
        "neoforge" => LOADER_ICON_NEOFORGE_BYTES,
        DEFAULT_LOADER => LOADER_ICON_VANILLA_BYTES,
        _ => LOADER_ICON_VANILLA_BYTES,
    }
}

pub fn decode_loader_icon(loader: &str, is_snapshot: bool) -> Image {
    let bytes = loader_icon_bytes(loader, is_snapshot);
    image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .ok()
        .map(|decoded| {
            let rgba = decoded.to_rgba8();
            let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
            );
            Image::from_rgba8(buffer)
        })
        .unwrap_or_else(|| Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::new(1, 1)))
}

pub fn validate_profile_name(name: &str, i18n: &I18n) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > PROFILE_NAME_MAX_LENGTH {
        return Some(i18n.t("validation.name_required"));
    }
    None
}

pub fn validate_profile_version(version: &str, i18n: &I18n) -> Option<String> {
    if version.trim().is_empty() {
        return Some(i18n.t("validation.version_required"));
    }
    None
}

pub fn check_resolution(width_text: &str, height_text: &str, i18n: &I18n) -> ResolutionCheck {
    let width_trimmed = width_text.trim();
    let height_trimmed = height_text.trim();
    if width_trimmed.is_empty() && height_trimmed.is_empty() {
        return ResolutionCheck { value: None, error: None };
    }
    let width_digits = width_trimmed.chars().all(|character| character.is_ascii_digit());
    let height_digits = height_trimmed.chars().all(|character| character.is_ascii_digit());
    if width_trimmed.is_empty() || height_trimmed.is_empty() || !width_digits || !height_digits {
        return ResolutionCheck {
            value: None,
            error: Some(i18n.t("validation.resolution_incomplete")),
        };
    }
    let (Ok(width), Ok(height)) = (width_trimmed.parse::<u32>(), height_trimmed.parse::<u32>()) else {
        return ResolutionCheck {
            value: None,
            error: Some(i18n.t("validation.resolution_incomplete")),
        };
    };
    if width < RESOLUTION_MIN_WIDTH || height < RESOLUTION_MIN_HEIGHT {
        let min_width = RESOLUTION_MIN_WIDTH.to_string();
        let min_height = RESOLUTION_MIN_HEIGHT.to_string();
        return ResolutionCheck {
            value: None,
            error: Some(i18n.t_with(
                "validation.resolution_min",
                &[("width", &min_width), ("height", &min_height)],
            )),
        };
    }
    if width > RESOLUTION_MAX_DIMENSION || height > RESOLUTION_MAX_DIMENSION {
        let max_dim = RESOLUTION_MAX_DIMENSION.to_string();
        return ResolutionCheck {
            value: None,
            error: Some(i18n.t_with(
                "validation.resolution_max",
                &[("width", &max_dim), ("height", &max_dim)],
            )),
        };
    }
    ResolutionCheck {
        value: Some(Resolution { width, height }),
        error: None,
    }
}

pub fn normalize_arguments(value: &str) -> String {
    value.split_whitespace().collect::<Vec<&str>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_resolutions() {
        let i18n = I18n::new();
        assert!(check_resolution("", "", &i18n).error.is_none());
        assert!(check_resolution("1280", "", &i18n).error.is_some());
        assert!(check_resolution("100", "200", &i18n).error.is_some());
        assert!(check_resolution("99999", "1080", &i18n).error.is_some());
        let ok = check_resolution("1920", "1080", &i18n);
        assert!(ok.error.is_none());
        assert_eq!(ok.value.unwrap().width, 1920);
    }

    #[test]
    fn normalizes_jvm_arguments() {
        assert_eq!(normalize_arguments("  -Xmx4G   -XX:+UseG1GC "), "-Xmx4G -XX:+UseG1GC");
    }
}
