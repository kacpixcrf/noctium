pub const APP_NAME: &str = "Noctium Client";
pub const APP_ID: &str = "noctium";
pub const AUTHOR: &str = "kacpixcrf";
pub const COPYRIGHT_YEAR: u32 = 2026;
pub const LICENSE_NAME: &str = "GPL-3.0";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SLINT_VERSION: &str = env!("SLINT_VERSION");
pub const ONYXIUM_VERSION: &str = env!("ONYXIUM_VERSION");
pub const BUILD_TIMESTAMP: &str = env!("BUILD_TIMESTAMP");

pub const DEFAULT_PLAYER_HEAD_BYTES: &[u8] = include_bytes!("../../assets/icons/steve-head.png");
pub const LOADER_ICON_VANILLA_BYTES: &[u8] = include_bytes!("../../assets/icons/loaders/vanilla.png");
pub const LOADER_ICON_FABRIC_BYTES: &[u8] = include_bytes!("../../assets/icons/loaders/fabric.png");
pub const LOADER_ICON_QUILT_BYTES: &[u8] = include_bytes!("../../assets/icons/loaders/quilt.png");
pub const LOADER_ICON_FORGE_BYTES: &[u8] = include_bytes!("../../assets/icons/loaders/forge.png");
pub const LOADER_ICON_NEOFORGE_BYTES: &[u8] = include_bytes!("../../assets/icons/loaders/neoforge.png");
pub const LOADER_ICON_DIRT_BYTES: &[u8] = include_bytes!("../../assets/icons/loaders/dirt.png");

pub const GITHUB_URL: &str = "https://github.com";
pub const GITHUB_REPOSITORY: &str = "kacpixcrf/noctium";
pub const GITHUB_LABEL: &str = "GitHub";
pub const ONYXIUM_REPOSITORY: &str = "kacpixcrf/onyxium";
pub const WEBSITE_URL: &str = "https://noctium.xyz";
pub const WEBSITE_DOWNLOAD_URL: &str = "https://noctium.xyz/download";
pub const SOURCE_ID_NOCTIUM: &str = "noctium";
pub const SOURCE_ID_ONYXIUM: &str = "onyxium";
pub const GITHUB_API_REPOS_URL: &str = "https://api.github.com/repos";
pub const RELEASE_TAG_PREFIX: &str = "v";

pub const UPDATE_ENDPOINT_URL: &str =
    "https://github.com/kacpixcrf/noctium/releases/latest/download/latest.json";
pub const UPDATE_PUBLIC_KEY: &str =
    "RWQLO+yo1Zodwus5kffkUWFIPzgWrIJDRy1kUGhlJil0ELxK6EzkyCmq";
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub const UPDATE_APPIMAGE_PREFIX: &str = "Noctium-";
#[cfg(any(target_os = "linux", test))]
pub const UPDATE_APPIMAGE_SUFFIX: &str = ".AppImage";
#[cfg(target_os = "windows")]
pub const UPDATE_WINDOWS_INSTALLER_SUFFIX: &str = "-setup.exe";
pub const UPDATE_RESTART_DELAY_MS: u64 = 2000;

pub const LAUNCHER_DIR_NAME: &str = "launcher";
pub const RELEASE_CACHE_FILE_NAME: &str = "release.json";

pub const MICROSOFT_CLIENT_ID: &str = "9690cb57-0e27-4121-8518-c8ee1f79d42b";
pub const MICROSOFT_LOGIN_KEY: &str = "microsoft_login";
pub const APP_ICON_SVG: &str = include_str!("../../assets/icons/icon.svg");
pub const CALLBACK_ACCENT_SUCCESS: &str = "#50c878";
pub const CALLBACK_ACCENT_ERROR: &str = "#ed4245";

pub const HTTP_CONNECT_TIMEOUT_SECS: u64 = 15;

pub const DEFAULT_LANGUAGE: &str = "en-US";
pub const EMPTY_VALUE_PLACEHOLDER: &str = "-";

pub const LOADER_IDS: &[&str] = &["vanilla", "fabric", "quilt", "forge", "neoforge"];
pub const DEFAULT_LOADER: &str = "vanilla";

pub const LATEST_RELEASE_VERSION_ID: &str = "latest";
pub const LATEST_SNAPSHOT_VERSION_ID: &str = "latest_snapshot";

pub const PROFILE_NAME_MAX_LENGTH: usize = 32;
pub const RESOLUTION_MIN_WIDTH: u32 = 300;
pub const RESOLUTION_MIN_HEIGHT: u32 = 260;
pub const RESOLUTION_MAX_DIMENSION: u32 = 16384;
pub const RESOLUTION_INPUT_MAX_LENGTH: usize = 5;
pub const JVM_ARGUMENTS_MAX_LENGTH: usize = 2048;
pub const RESOLUTION_PRESETS: &[(u32, u32)] = &[
    (1280, 720),
    (1600, 900),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

pub const MEMORY_MIN_MB: u32 = 512;
pub const MEMORY_MAX_MB: u32 = 65536;
pub const MEMORY_STEP_MB: u32 = 512;
pub const MEMORY_DEFAULT_MB: u32 = 4096;

pub const OFFLINE_USERNAME_MIN_LENGTH: usize = 3;
pub const OFFLINE_USERNAME_MAX_LENGTH: usize = 16;

pub const TOAST_DURATION_MS: u64 = 3000;
pub const TOAST_EXIT_DURATION_MS: u64 = 200;
pub const TOAST_TICK_INTERVAL_MS: u64 = 50;
pub const MAX_VISIBLE_TOASTS: usize = 3;

pub const BYTES_PER_KILOBYTE: f64 = 1024.0;
pub const BYTE_UNITS: &[&str] = &["KB", "MB", "GB"];

pub const SKIN_HEAD_SIZE: u32 = 8;
pub const SKIN_FACE_X: u32 = 8;
pub const SKIN_HAT_X: u32 = 40;
pub const SKIN_HEAD_Y: u32 = 8;

pub const RELATIVE_TIME_UNITS: &[(&str, i64)] = &[
    ("year", 31_536_000),
    ("month", 2_592_000),
    ("week", 604_800),
    ("day", 86_400),
    ("hour", 3_600),
    ("minute", 60),
];

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
