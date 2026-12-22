use std::collections::HashMap;
use onyxium::{LaunchStage, LatestVersions, LogStream, MemoryInfo, Profile, ProgressUnit, Resolution};
use serde::Deserialize;
use crate::about::AboutInfo;
use crate::infra::constants::{MEMORY_DEFAULT_MB, MEMORY_MAX_MB, MEMORY_MIN_MB};

#[derive(Debug, Clone, Deserialize)]
pub struct AccountRecord {
    pub username: String,
    pub active: bool,
    pub uuid: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenCategory {
    Home,
    Library,
    Logs,
    Settings,
}

impl ScreenCategory {
    pub const fn as_id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Library => "library",
            Self::Logs => "logs",
            Self::Settings => "settings",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "library" => Self::Library,
            "logs" => Self::Logs,
            "settings" => Self::Settings,
            _ => Self::Home,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionsStatus {
    Loading,
    Ready,
    Error,
}

#[derive(Debug, Clone)]
pub struct VersionsCacheEntry {
    pub status: VersionsStatus,
    pub versions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchKind {
    Launch,
    Repair,
}

#[derive(Debug, Clone)]
pub struct ActiveLaunch {
    pub id: String,
    pub profile_id: String,
    pub kind: LaunchKind,
    pub stage: Option<LaunchStage>,
    pub unit: ProgressUnit,
    pub current: u64,
    pub total: u64,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub id: u64,
    pub stream: LogStream,
    pub line: String,
}

#[derive(Debug, Clone)]
pub struct LogRun {
    pub run_id: String,
    pub profile_name: String,
    pub started_at: String,
    pub lines: Vec<LogLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
    Idle,
    Checking,
    Downloading,
    Installing,
}

#[derive(Debug, Clone)]
pub struct UpdateStatus {
    pub phase: UpdatePhase,
    pub bytes_downloaded: u64,
    pub bytes_total: u64,
    pub percent: u8,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            phase: UpdatePhase::Idle,
            bytes_downloaded: 0,
            bytes_total: 0,
            percent: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolutionCheck {
    pub value: Option<Resolution>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingConfirm {
    DeleteProfile(String),
    SignOutAccount(String),
}

pub struct AppData {
    pub category: ScreenCategory,
    pub accounts: Vec<AccountRecord>,
    pub profiles: Vec<Profile>,
    pub selected_profile_id: Option<String>,
    pub memory_info: MemoryInfo,
    pub latest_versions: Option<LatestVersions>,
    pub version_cache: HashMap<(String, bool), VersionsCacheEntry>,
    pub loader_version_cache: HashMap<(String, String), VersionsCacheEntry>,
    pub active_launches: HashMap<String, ActiveLaunch>,
    pub language: String,
    pub settings_tab: String,
    pub about_info: Option<AboutInfo>,
    pub release_date: Option<String>,
    pub about_failed: bool,
    pub profiles_failed: bool,
    pub settings_failed: bool,
    pub update_status: UpdateStatus,
    pub startup_completed: u32,
    pub startup_total: u32,
    pub is_ready: bool,
    pub offline_login_open: bool,
    pub create_profile_open: bool,
    pub editing_profile_id: Option<String>,
    pub pending_confirm: Option<PendingConfirm>,
    pub pending_confirm_busy: bool,
    pub library_search: String,
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            category: ScreenCategory::Home,
            accounts: Vec::new(),
            profiles: Vec::new(),
            selected_profile_id: None,
            memory_info: MemoryInfo {
                min_mb: MEMORY_MIN_MB,
                max_mb: MEMORY_MAX_MB,
                total_mb: MEMORY_MAX_MB,
                recommended_mb: MEMORY_DEFAULT_MB,
            },
            latest_versions: None,
            version_cache: HashMap::new(),
            loader_version_cache: HashMap::new(),
            active_launches: HashMap::new(),
            language: crate::infra::constants::DEFAULT_LANGUAGE.to_string(),
            settings_tab: "general".to_string(),
            about_info: None,
            release_date: None,
            about_failed: false,
            profiles_failed: false,
            settings_failed: false,
            update_status: UpdateStatus::default(),
            startup_completed: 0,
            startup_total: 0,
            is_ready: false,
            offline_login_open: false,
            create_profile_open: false,
            editing_profile_id: None,
            pending_confirm: None,
            pending_confirm_busy: false,
            library_search: String::new(),
        }
    }
}
