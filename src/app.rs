use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use chrono::Utc;
use image::RgbaImage;
use onyxium::{
    Config, GameExitEvent, GameLog, LaunchProgress, LogStream, ProgressUnit, Settings,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};
use tokio::runtime::Runtime;
use crate::about;
use crate::controllers::{accounts, launch, logs, profiles, settings, versions};
use crate::i18n::{self, I18n};
use crate::infra::cancel::ActiveCancels;
use crate::infra::constants::{
    APP_ID, APP_NAME, APP_VERSION, AUTHOR, COPYRIGHT_YEAR, DEFAULT_LOADER,
    EMPTY_VALUE_PLACEHOLDER, JVM_ARGUMENTS_MAX_LENGTH, LATEST_RELEASE_VERSION_ID,
    LATEST_SNAPSHOT_VERSION_ID, LICENSE_NAME, LOADER_IDS, MICROSOFT_CLIENT_ID,
    OFFLINE_USERNAME_MAX_LENGTH, PROFILE_NAME_MAX_LENGTH, RESOLUTION_INPUT_MAX_LENGTH,
    RESOLUTION_PRESETS, TOAST_TICK_INTERVAL_MS, UPDATE_RESTART_DELAY_MS,
};
use crate::infra::error::AppError;
use crate::infra::opener::open_with_system;
use crate::infra::toast::{ToastEntry, ToastKind, ToastManager};
use crate::state::{
    ActiveLaunch, AppData, LaunchKind, PendingConfirm, ScreenCategory, UpdatePhase, UpdateStatus,
    VersionsCacheEntry, VersionsStatus,
};
use crate::updater;
use crate::{
    AboutModel, AppWindow, ConfirmDialogModel, CreateProfileModel, EditProfileModel,
    HomeAccountView, HomeProfileView, LaunchItem, LibraryProfileView, LoaderOption, LogLineView,
    LogRunView, MemoryModel, MenuOption, OfflineLoginModel, SelectOption, SelectStatus, Strings,
    ToastIcon, ToastItem, UpdateModel,
};

static NEXT_LAUNCH_ID: AtomicU64 = AtomicU64::new(1);

struct SharedState {
    data: AppData,
    i18n: I18n,
    logs: logs::GameLogs,
    toasts: ToastManager,
    skins: HashMap<String, RgbaImage>,
    requested_skins: Vec<String>,
    language_query: String,
    create_draft: CreateDraft,
    edit_draft: EditDraft,
    offline_draft: OfflineDraft,
}

#[derive(Default)]
struct CreateDraft {
    name: String,
    loader: String,
    include_snapshots: bool,
    preferred_version: String,
    version_query: String,
    loader_version: String,
    loader_version_query: String,
    show_errors: bool,
    submitting: bool,
}

#[derive(Default)]
struct EditDraft {
    profile_id: String,
    name: String,
    name_locked: bool,
    loader: String,
    supports_loader_version: bool,
    loader_version: String,
    loader_version_query: String,
    resolved_mc_version: String,
    is_snapshot: bool,
    width: String,
    height: String,
    memory_mb: Option<u32>,
    jvm_arguments: String,
    default_jvm_arguments: Option<String>,
    more_options_open: bool,
    show_errors: bool,
    saving: bool,
}

#[derive(Default)]
struct OfflineDraft {
    username: String,
    error: String,
    submitting: bool,
}

struct AppContext {
    runtime: Runtime,
    cancels: ActiveCancels,
    state: Mutex<SharedState>,
    default_head: RgbaImage,
    window: Weak<AppWindow>,
}

impl AppContext {
    fn lock(&self) -> std::sync::MutexGuard<'_, SharedState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn spawn<F>(self: &Arc<Self>, future: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.runtime.spawn(future);
    }

    fn push_error_toast(&self, title_key: &str, error: &AppError) {
        if error.code.is_user_cancellation() {
            return;
        }
        let mut state = self.lock();
        let title = state.i18n.t(title_key);
        let subtitle = state.i18n.t(error.code.translation_key());
        state.toasts.push(title, subtitle, ToastKind::Error, None);
    }

    fn push_toast(
        &self,
        title: String,
        subtitle: String,
        kind: ToastKind,
        avatar: Option<RgbaImage>,
    ) {
        self.lock().toasts.push(title, subtitle, kind, avatar);
    }

    fn sync_ui(self: &Arc<Self>) {
        let ctx = Arc::clone(self);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(window) = ctx.window.upgrade() {
                let snapshot = ctx.build_snapshot();
                apply_snapshot(&window, snapshot);
            }
        });
    }

    fn sync_toasts(self: &Arc<Self>) {
        let ctx = Arc::clone(self);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(window) = ctx.window.upgrade() {
                let default_head = accounts::rgba_to_slint_image(&ctx.default_head);
                let items: Vec<ToastItem> = ctx
                    .lock()
                    .toasts
                    .entries()
                    .iter()
                    .map(|entry| toast_item_from_entry(entry, &default_head))
                    .collect();
                apply_toasts(&window, items);
            }
        });
    }

    fn sync_launches(self: &Arc<Self>) {
        let ctx = Arc::clone(self);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(window) = ctx.window.upgrade() {
                let state = ctx.lock();
                let items = build_launch_items(&state.data, &state.i18n);
                drop(state);
                apply_launches(&window, items);
            }
        });
    }

    fn build_snapshot(&self) -> UiSnapshot {
        let state = self.lock();
        let data = &state.data;
        let i18n = &state.i18n;
        let latest = data.latest_versions.as_ref();

        let startup_progress = if data.startup_total > 0 {
            (data.startup_completed as f32 / data.startup_total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let language_query = state.language_query.trim().to_ascii_lowercase();
        let language_options: Vec<SelectOption> = i18n
            .available_languages()
            .iter()
            .map(|tag| (tag, i18n.language_display_name(tag)))
            .filter(|(tag, name)| {
                language_query.is_empty()
                    || tag.to_ascii_lowercase().contains(&language_query)
                    || name.to_ascii_lowercase().contains(&language_query)
            })
            .map(|(tag, name)| SelectOption {
                value: tag.clone().into(),
                label: name.into(),
            })
            .collect();

        let default_head_image = accounts::rgba_to_slint_image(&self.default_head);
        let mut has_active_account = false;
        let mut active_username = String::new();
        let mut active_avatar = default_head_image.clone();

        let account_items: Vec<HomeAccountView> = data
            .accounts
            .iter()
            .map(|account| {
                let avatar = state
                    .skins
                    .get(&account.uuid)
                    .map(accounts::rgba_to_slint_image)
                    .unwrap_or_else(|| default_head_image.clone());
                if account.active {
                    has_active_account = true;
                    active_username = account.username.clone();
                    active_avatar = avatar.clone();
                }
                HomeAccountView {
                    username: account.username.clone().into(),
                    active: account.active,
                    avatar,
                }
            })
            .collect();

        let selected_profile_ref = data
            .selected_profile_id
            .as_deref()
            .and_then(|id| data.profiles.iter().find(|profile| profile.id == id))
            .or_else(|| profiles::most_recently_played(&data.profiles));

        let search_query = data.library_search.trim().to_ascii_lowercase();
        let mut profile_items = Vec::new();
        let mut sorted_profiles: Vec<_> = data.profiles.iter().collect();
        sorted_profiles.sort_by(|first, second| second.last_used.cmp(&first.last_used));

        let picker_profiles: Vec<MenuOption> = sorted_profiles
            .iter()
            .map(|profile| {
                let version_label = profiles::profile_version_label(profile, latest);
                MenuOption {
                    id: profile.id.clone().into(),
                    label: profiles::profile_display_name(profile, i18n).into(),
                    detail: if version_label.is_empty() {
                        EMPTY_VALUE_PLACEHOLDER.into()
                    } else {
                        version_label.into()
                    },
                    icon: profiles::decode_loader_icon(
                        &profile.loader,
                        profiles::is_latest_snapshot(profile),
                    ),
                    has_icon: true,
                    active: selected_profile_ref
                        .is_some_and(|selected| selected.id == profile.id),
                }
            })
            .collect();

        let mut selected_item = HomeProfileView::default();
        let mut has_selected = false;
        let mut selected_last_played = String::new();

        for profile in &data.profiles {
            let name = profiles::profile_display_name(profile, i18n);
            let version_label = profiles::profile_version_label(profile, latest);
            let is_busy = data
                .active_launches
                .values()
                .any(|entry| entry.profile_id == profile.id);
            let icon = profiles::decode_loader_icon(
                &profile.loader,
                profiles::is_latest_snapshot(profile),
            );
            let display_version = if version_label.is_empty() {
                EMPTY_VALUE_PLACEHOLDER.to_string()
            } else {
                version_label.clone()
            };

            if selected_profile_ref.is_some_and(|selected| selected.id == profile.id) {
                selected_item = HomeProfileView {
                    id: profile.id.clone().into(),
                    name: name.clone().into(),
                    icon: icon.clone(),
                    is_busy,
                };
                has_selected = true;
                selected_last_played = if profiles::has_been_played(profile) {
                    match i18n::format_time_ago(&profile.last_used, Utc::now().timestamp()) {
                        Some(time) => i18n.t_with("home.last_played", &[("time", &time)]),
                        None => i18n.t("home.played_just_now"),
                    }
                } else {
                    i18n.t("home.never_played")
                };
            }

            if search_query.is_empty()
                || name.to_ascii_lowercase().contains(&search_query)
                || version_label.to_ascii_lowercase().contains(&search_query)
                || profile.loader.to_ascii_lowercase().contains(&search_query)
            {
                profile_items.push(LibraryProfileView {
                    id: profile.id.clone().into(),
                    name: name.into(),
                    version_label: display_version.into(),
                    icon,
                    is_builtin: profile.builtin,
                    is_busy,
                });
            }
        }

        let active_launches = build_launch_items(data, i18n);

        let log_runs: Vec<LogRunView> = state
            .logs
            .runs()
            .iter()
            .map(|run| LogRunView {
                run_id: run.run_id.clone().into(),
                profile_name: run.profile_name.clone().into(),
                started_at: run.started_at.clone().into(),
            })
            .collect();

        let (selected_log_run_id, log_lines) = match state.logs.selected_run() {
            Some(run) => (
                run.run_id.clone(),
                run.lines
                    .iter()
                    .map(|line| LogLineView {
                        id: line.id as i32,
                        is_stderr: line.stream == LogStream::Stderr,
                        text: line.line.clone().into(),
                    })
                    .collect(),
            ),
            None => (String::new(), Vec::new()),
        };

        let toasts: Vec<ToastItem> = state
            .toasts
            .entries()
            .iter()
            .map(|entry| toast_item_from_entry(entry, &default_head_image))
            .collect();

        let strings = build_strings_snapshot(i18n, data.library_search.trim());

        let about_model = build_about_model(data, i18n);
        let update_model = build_update_model(&data.update_status, i18n);
        let min_value = data.memory_info.min_mb.to_string();
        let max_value = data.memory_info.max_mb.to_string();
        let recommended_value = data.memory_info.recommended_mb.to_string();
        let memory_model = MemoryModel {
            minimum: data.memory_info.min_mb as i32,
            maximum: data.memory_info.max_mb as i32,
            recommended: data.memory_info.recommended_mb as i32,
            step: crate::infra::constants::MEMORY_STEP_MB as i32,
            min_label: i18n
                .t_with("edit_profile.memory_value", &[("value", &min_value)])
                .into(),
            recommended_label: i18n
                .t_with(
                    "edit_profile.memory_recommended",
                    &[("value", &recommended_value)],
                )
                .into(),
            max_label: i18n
                .t_with("edit_profile.memory_value", &[("value", &max_value)])
                .into(),
        };
        let create_model = build_create_model(data, &state.create_draft, i18n);
        let edit_model = build_edit_model(data, &state.edit_draft, i18n);
        let offline_model = OfflineLoginModel {
            open: data.offline_login_open,
            username: state.offline_draft.username.clone().into(),
            error: state.offline_draft.error.clone().into(),
            submitting: state.offline_draft.submitting,
        };
        let confirm_dialog = match &data.pending_confirm {
            Some(PendingConfirm::DeleteProfile(target)) => data
                .profiles
                .iter()
                .find(|profile| profile.id == *target)
                .map(|profile| ConfirmDialogModel {
                    open: true,
                    message: i18n.t("delete_profile.message").into(),
                    detail: profiles::profile_display_name(profile, i18n).into(),
                    confirm_label: i18n.t("delete_profile.confirm").into(),
                    busy: data.pending_confirm_busy,
                })
                .unwrap_or_default(),
            Some(PendingConfirm::SignOutAccount(username)) => ConfirmDialogModel {
                open: true,
                message: i18n.t("accounts.sign_out_confirm_message").into(),
                detail: username.clone().into(),
                confirm_label: i18n.t("accounts.sign_out").into(),
                busy: data.pending_confirm_busy,
            },
            None => ConfirmDialogModel::default(),
        };

        UiSnapshot {
            is_ready: data.is_ready,
            startup_progress,
            active_category: data.category.as_id().to_string(),
            settings_tab: data.settings_tab.clone(),
            settings_load_failed: data.settings_failed,
            profiles_load_failed: data.profiles_failed,
            language: i18n.current_language().to_string(),
            language_label: i18n.language_display_name(i18n.current_language()),
            language_options,
            accounts: account_items,
            has_active_account,
            active_username,
            active_avatar,
            default_head: default_head_image,
            profiles: profile_items,
            picker_profiles,
            selected_profile: selected_item,
            has_selected_profile: has_selected,
            selected_profile_last_played: selected_last_played,
            library_search: data.library_search.clone(),
            active_launches,
            log_runs,
            selected_log_run_id,
            log_lines,
            toasts,
            strings,
            about: about_model,
            update: update_model,
            memory: memory_model,
            create_profile: create_model,
            edit_profile: edit_model,
            offline_login: offline_model,
            confirm_dialog,
        }
    }

    fn ensure_skins(self: &Arc<Self>) {
        let missing: Vec<String> = {
            let mut state = self.lock();
            let list: Vec<String> = state
                .data
                .accounts
                .iter()
                .filter(|account| {
                    !state.skins.contains_key(&account.uuid)
                        && !state.requested_skins.contains(&account.uuid)
                })
                .map(|account| account.uuid.clone())
                .collect();
            state.requested_skins.extend(list.iter().cloned());
            list
        };

        for uuid in missing {
            let ctx = Arc::clone(self);
            self.spawn(async move {
                if let Some(image) = accounts::fetch_skin_head_image(&uuid).await {
                    ctx.lock().skins.insert(uuid, image);
                    ctx.sync_ui();
                }
            });
        }
    }

    fn ensure_versions(self: &Arc<Self>, loader: String, include_snapshots: bool) {
        let key = (loader.clone(), include_snapshots);
        {
            let mut state = self.lock();
            if matches!(
                state.data.version_cache.get(&key).map(|entry| entry.status),
                Some(VersionsStatus::Ready)
            ) {
                return;
            }
            state.data.version_cache.insert(
                key.clone(),
                VersionsCacheEntry {
                    status: VersionsStatus::Loading,
                    versions: Vec::new(),
                },
            );
        }
        let ctx = Arc::clone(self);
        self.spawn(async move {
            let entry = match versions::versions_for_loader(&loader, include_snapshots).await {
                Ok(list) if !list.is_empty() => VersionsCacheEntry {
                    status: VersionsStatus::Ready,
                    versions: list,
                },
                _ => VersionsCacheEntry {
                    status: VersionsStatus::Error,
                    versions: Vec::new(),
                },
            };
            ctx.lock().data.version_cache.insert(key, entry);
            ctx.sync_ui();
        });
    }

    fn ensure_loader_versions(self: &Arc<Self>, loader: String, mc_version: String) {
        if loader == DEFAULT_LOADER || mc_version.is_empty() {
            return;
        }
        let key = (loader.clone(), mc_version.clone());
        {
            let mut state = self.lock();
            if matches!(
                state.data.loader_version_cache.get(&key).map(|entry| entry.status),
                Some(VersionsStatus::Ready)
            ) {
                return;
            }
            state.data.loader_version_cache.insert(
                key.clone(),
                VersionsCacheEntry {
                    status: VersionsStatus::Loading,
                    versions: Vec::new(),
                },
            );
        }
        let ctx = Arc::clone(self);
        self.spawn(async move {
            let entry = match versions::loader_versions(&loader, &mc_version).await {
                Ok(list) => VersionsCacheEntry {
                    status: VersionsStatus::Ready,
                    versions: list,
                },
                Err(_) => VersionsCacheEntry {
                    status: VersionsStatus::Error,
                    versions: Vec::new(),
                },
            };
            ctx.lock().data.loader_version_cache.insert(key, entry);
            ctx.sync_ui();
        });
    }

    fn refresh_accounts(self: &Arc<Self>) {
        let ctx = Arc::clone(self);
        self.spawn(async move {
            match accounts::list_accounts().await {
                Ok(list) => {
                    ctx.lock().data.accounts = list;
                    ctx.ensure_skins();
                }
                Err(error) => {
                    ctx.push_error_toast("accounts.load_error", &error);
                }
            }
            ctx.sync_ui();
        });
    }

    fn refresh_profiles(self: &Arc<Self>) {
        let ctx = Arc::clone(self);
        self.spawn(async move {
            match profiles::list_profiles() {
                Ok(response) => {
                    let mut state = ctx.lock();
                    state.data.profiles = response.profiles;
                    state.data.selected_profile_id = response.selected_profile_id;
                    state.data.profiles_failed = false;
                }
                Err(error) => {
                    ctx.lock().data.profiles_failed = true;
                    ctx.push_error_toast("library.profiles_load_error", &error);
                }
            }
            ctx.sync_ui();
        });
    }

    fn load_about(self: &Arc<Self>) {
        let ctx = Arc::clone(self);
        self.spawn(async move {
            let info = about::about_info().await;
            let version = info.app_version.clone();
            {
                let mut state = ctx.lock();
                state.data.about_info = Some(info);
                state.data.about_failed = false;
            }
            ctx.sync_ui();
            if let Ok(Some(date)) = about::release_date(&version).await {
                ctx.lock().data.release_date = Some(date);
                ctx.sync_ui();
            }
        });
    }

    fn load_settings(self: &Arc<Self>) {
        match settings::load_settings() {
            Ok(loaded) => {
                let mut state = self.lock();
                let resolved = state.i18n.set_language(&loaded.language);
                state.data.language = resolved;
                state.data.settings_failed = false;
            }
            Err(error) => {
                self.lock().data.settings_failed = true;
                self.push_error_toast("settings.load_error", &error);
            }
        }
        self.sync_ui();
    }

    fn run_startup(self: &Arc<Self>) {
        let total = 5u32;
        {
            let mut state = self.lock();
            state.data.startup_total = total;
            state.data.startup_completed = 0;
            state.data.memory_info = profiles::memory_info();
        }
        self.sync_ui();

        let mark_done = |ctx: &Arc<Self>| {
            let mut state = ctx.lock();
            state.data.startup_completed += 1;
            if state.data.startup_completed >= state.data.startup_total {
                state.data.is_ready = true;
            }
        };

        let ctx_settings = Arc::clone(self);
        self.spawn(async move {
            ctx_settings.load_settings();
            mark_done(&ctx_settings);
            ctx_settings.sync_ui();
        });

        let ctx_profiles = Arc::clone(self);
        self.spawn(async move {
            if let Ok(response) = profiles::list_profiles() {
                let mut state = ctx_profiles.lock();
                state.data.profiles = response.profiles;
                state.data.selected_profile_id = response.selected_profile_id;
                state.data.profiles_failed = false;
            } else {
                ctx_profiles.lock().data.profiles_failed = true;
            }
            mark_done(&ctx_profiles);
            ctx_profiles.sync_ui();
        });

        let ctx_accounts = Arc::clone(self);
        self.spawn(async move {
            if let Ok(list) = accounts::list_accounts().await {
                ctx_accounts.lock().data.accounts = list;
                ctx_accounts.ensure_skins();
            }
            mark_done(&ctx_accounts);
            ctx_accounts.sync_ui();
        });

        let ctx_latest = Arc::clone(self);
        self.spawn(async move {
            if let Ok(latest) = versions::latest_versions().await {
                ctx_latest.lock().data.latest_versions = Some(latest);
            }
            mark_done(&ctx_latest);
            ctx_latest.sync_ui();
        });

        let ctx_versions = Arc::clone(self);
        self.spawn(async move {
            if let Ok(list) = versions::versions_for_loader(DEFAULT_LOADER, false).await
                && !list.is_empty()
            {
                ctx_versions.lock().data.version_cache.insert(
                    (DEFAULT_LOADER.to_string(), false),
                    VersionsCacheEntry {
                        status: VersionsStatus::Ready,
                        versions: list,
                    },
                );
            }
            mark_done(&ctx_versions);
            ctx_versions.sync_ui();
        });

        let ctx_update = Arc::clone(self);
        self.spawn(async move {
            let ctx_progress = Arc::clone(&ctx_update);
            let result = updater::check_and_install(move |status| {
                ctx_progress.lock().data.update_status = status;
                ctx_progress.sync_ui();
            })
            .await;
            match result {
                Ok(true) => {
                    tokio::time::sleep(Duration::from_millis(UPDATE_RESTART_DELAY_MS)).await;
                    let _ = slint::invoke_from_event_loop(|| {
                        let _ = slint::quit_event_loop();
                    });
                }
                Ok(false) | Err(_) => {
                    ctx_update.lock().data.update_status = UpdateStatus::default();
                    ctx_update.sync_ui();
                }
            }
        });
    }
}

struct StringsSnapshot {
    app_name: String,
    splash_title: String,
    sidebar_home: String,
    sidebar_library: String,
    sidebar_logs: String,
    sidebar_settings: String,
    home_welcome: String,
    home_loading_profiles: String,
    accounts_click_to_login: String,
    accounts_sign_in: String,
    accounts_sign_out: String,
    accounts_account_ready: String,
    accounts_account_sign_in_subtitle: String,
    accounts_logged_in_as: String,
    accounts_add_account: String,
    accounts_add_username: String,
    library_new_profile: String,
    library_version_search: String,
    library_launch: String,
    library_edit: String,
    library_duplicate: String,
    library_repair: String,
    library_open_folder: String,
    library_delete: String,
    library_no_results_title: String,
    library_no_results_hint: String,
    library_clear_search: String,
    library_profiles_load_error: String,
    common_cancel: String,
    common_save: String,
    common_retry: String,
    create_profile_name_label: String,
    create_profile_name_placeholder: String,
    create_profile_loader_label: String,
    create_profile_version_label: String,
    create_profile_version_search: String,
    create_profile_include_snapshots: String,
    create_profile_versions_loading: String,
    create_profile_versions_empty: String,
    create_profile_versions_error: String,
    create_profile_create: String,
    profile_form_loader_version_label: String,
    profile_form_loader_version_search: String,
    profile_form_loader_versions_loading: String,
    profile_form_loader_versions_empty: String,
    profile_form_loader_versions_error: String,
    edit_profile_title: String,
    edit_profile_name_label: String,
    edit_profile_resolution_label: String,
    edit_profile_resolution_auto: String,
    edit_profile_resolution_separator: String,
    edit_profile_more_options: String,
    edit_profile_less_options: String,
    edit_profile_jvm_arguments_label: String,
    edit_profile_jvm_arguments_placeholder: String,
    edit_profile_memory_label: String,
    edit_profile_memory_auto: String,
    accounts_offline_login_title: String,
    accounts_offline_sign_in: String,
    accounts_offline_sign_in_subtitle: String,
    accounts_offline_nickname: String,
    accounts_offline_login: String,
    logs_title: String,
    logs_empty_title: String,
    logs_empty_hint: String,
    settings_tab_general: String,
    settings_tab_about: String,
    settings_language_label: String,
    settings_language_search: String,
    settings_languages_empty: String,
    settings_loading: String,
    settings_load_error: String,
    about_system: String,
    about_version: String,
    about_components: String,
    about_slint: String,
    about_onyxium: String,
    about_source_code: String,
    about_legal: String,
    about_copyright: String,
    about_license: String,
    about_disclaimer: String,
    about_load_error: String,
}

fn build_strings_snapshot(i18n: &I18n, search_query: &str) -> StringsSnapshot {
    let year = COPYRIGHT_YEAR.to_string();
    StringsSnapshot {
        app_name: APP_NAME.to_string(),
        splash_title: APP_NAME.to_lowercase(),
        sidebar_home: i18n.t("sidebar.home"),
        sidebar_library: i18n.t("sidebar.library"),
        sidebar_logs: i18n.t("sidebar.logs"),
        sidebar_settings: i18n.t("sidebar.settings"),
        home_welcome: i18n.t_with("home.welcome", &[("appName", APP_NAME)]),
        home_loading_profiles: i18n.t("home.loading_profiles"),
        accounts_click_to_login: i18n.t("accounts.click_to_login"),
        accounts_sign_in: i18n.t("accounts.sign_in"),
        accounts_sign_out: i18n.t("accounts.sign_out"),
        accounts_account_ready: i18n.t("accounts.account_ready"),
        accounts_account_sign_in_subtitle: i18n.t("accounts.account_sign_in_subtitle"),
        accounts_logged_in_as: i18n.t("accounts.logged_in_as"),
        accounts_add_account: i18n.t("accounts.add_account"),
        accounts_add_username: i18n.t("accounts.add_username"),
        library_new_profile: i18n.t("library.new_profile"),
        library_version_search: i18n.t("library.version_search"),
        library_launch: i18n.t("library.launch"),
        library_edit: i18n.t("library.edit"),
        library_duplicate: i18n.t("library.duplicate"),
        library_repair: i18n.t("library.repair"),
        library_open_folder: i18n.t("library.open_folder"),
        library_delete: i18n.t("library.delete"),
        library_no_results_title: i18n
            .t_with("library.no_results_title", &[("query", search_query)]),
        library_no_results_hint: i18n.t("library.no_results_hint"),
        library_clear_search: i18n.t("library.clear_search"),
        library_profiles_load_error: i18n.t("library.profiles_load_error"),
        common_cancel: i18n.t("common.cancel"),
        common_save: i18n.t("common.save"),
        common_retry: i18n.t("common.retry"),
        create_profile_name_label: i18n.t("create_profile.name_label"),
        create_profile_name_placeholder: i18n.t("create_profile.name_placeholder"),
        create_profile_loader_label: i18n.t("create_profile.loader_label"),
        create_profile_version_label: i18n.t("create_profile.version_label"),
        create_profile_version_search: i18n.t("create_profile.version_search"),
        create_profile_include_snapshots: i18n.t("create_profile.include_snapshots"),
        create_profile_versions_loading: i18n.t("create_profile.versions_loading"),
        create_profile_versions_empty: i18n.t("create_profile.versions_empty"),
        create_profile_versions_error: i18n.t("create_profile.versions_error"),
        create_profile_create: i18n.t("create_profile.create"),
        profile_form_loader_version_label: i18n.t("profile_form.loader_version_label"),
        profile_form_loader_version_search: i18n.t("profile_form.loader_version_search"),
        profile_form_loader_versions_loading: i18n.t("profile_form.loader_versions_loading"),
        profile_form_loader_versions_empty: i18n.t("profile_form.loader_versions_empty"),
        profile_form_loader_versions_error: i18n.t("profile_form.loader_versions_error"),
        edit_profile_title: i18n.t("edit_profile.title"),
        edit_profile_name_label: i18n.t("edit_profile.name_label"),
        edit_profile_resolution_label: i18n.t("edit_profile.resolution_label"),
        edit_profile_resolution_auto: i18n.t("edit_profile.resolution_auto"),
        edit_profile_resolution_separator: i18n.t("edit_profile.resolution_separator"),
        edit_profile_more_options: i18n.t("edit_profile.more_options"),
        edit_profile_less_options: i18n.t("edit_profile.less_options"),
        edit_profile_jvm_arguments_label: i18n.t("edit_profile.jvm_arguments_label"),
        edit_profile_jvm_arguments_placeholder: i18n.t("edit_profile.jvm_arguments_placeholder"),
        edit_profile_memory_label: i18n.t("edit_profile.memory_label"),
        edit_profile_memory_auto: i18n.t("edit_profile.memory_auto"),
        accounts_offline_login_title: i18n.t("accounts.offline_login_title"),
        accounts_offline_sign_in: i18n.t("accounts.offline_sign_in"),
        accounts_offline_sign_in_subtitle: i18n.t("accounts.offline_sign_in_subtitle"),
        accounts_offline_nickname: i18n.t("accounts.offline_nickname"),
        accounts_offline_login: i18n.t("accounts.offline_login"),
        logs_title: i18n.t("logs.title"),
        logs_empty_title: i18n.t("logs.empty_title"),
        logs_empty_hint: i18n.t("logs.empty_hint"),
        settings_tab_general: i18n.t("settings.tab_general"),
        settings_tab_about: i18n.t("settings.tab_about"),
        settings_language_label: i18n.t("settings.language_label"),
        settings_language_search: i18n.t("settings.language_search"),
        settings_languages_empty: i18n.t("settings.languages_empty"),
        settings_loading: i18n.t("settings.loading"),
        settings_load_error: i18n.t("settings.load_error"),
        about_system: i18n.t("about.system"),
        about_version: i18n.t("about.version"),
        about_components: i18n.t("about.components"),
        about_slint: i18n.t("about.slint"),
        about_onyxium: i18n.t("about.onyxium"),
        about_source_code: i18n.t("about.source_code"),
        about_legal: i18n.t("about.legal"),
        about_copyright: i18n.t_with("about.copyright", &[("year", &year), ("author", AUTHOR)]),
        about_license: i18n.t_with("about.license", &[("license", LICENSE_NAME)]),
        about_disclaimer: i18n.t("about.disclaimer"),
        about_load_error: i18n.t("about.load_error"),
    }
}

fn apply_strings(window: &AppWindow, strings: StringsSnapshot) {
    let global = window.global::<Strings>();
    global.set_app_name(strings.app_name.into());
    global.set_splash_title(strings.splash_title.into());
    global.set_sidebar_home(strings.sidebar_home.into());
    global.set_sidebar_library(strings.sidebar_library.into());
    global.set_sidebar_logs(strings.sidebar_logs.into());
    global.set_sidebar_settings(strings.sidebar_settings.into());
    global.set_home_welcome(strings.home_welcome.into());
    global.set_home_loading_profiles(strings.home_loading_profiles.into());
    global.set_accounts_click_to_login(strings.accounts_click_to_login.into());
    global.set_accounts_sign_in(strings.accounts_sign_in.into());
    global.set_accounts_sign_out(strings.accounts_sign_out.into());
    global.set_accounts_account_ready(strings.accounts_account_ready.into());
    global.set_accounts_account_sign_in_subtitle(strings.accounts_account_sign_in_subtitle.into());
    global.set_accounts_logged_in_as(strings.accounts_logged_in_as.into());
    global.set_accounts_add_account(strings.accounts_add_account.into());
    global.set_accounts_add_username(strings.accounts_add_username.into());
    global.set_library_new_profile(strings.library_new_profile.into());
    global.set_library_version_search(strings.library_version_search.into());
    global.set_library_launch(strings.library_launch.into());
    global.set_library_edit(strings.library_edit.into());
    global.set_library_duplicate(strings.library_duplicate.into());
    global.set_library_repair(strings.library_repair.into());
    global.set_library_open_folder(strings.library_open_folder.into());
    global.set_library_delete(strings.library_delete.into());
    global.set_library_no_results_title(strings.library_no_results_title.into());
    global.set_library_no_results_hint(strings.library_no_results_hint.into());
    global.set_library_clear_search(strings.library_clear_search.into());
    global.set_library_profiles_load_error(strings.library_profiles_load_error.into());
    global.set_common_cancel(strings.common_cancel.into());
    global.set_common_save(strings.common_save.into());
    global.set_common_retry(strings.common_retry.into());
    global.set_create_profile_name_label(strings.create_profile_name_label.into());
    global.set_create_profile_name_placeholder(strings.create_profile_name_placeholder.into());
    global.set_create_profile_loader_label(strings.create_profile_loader_label.into());
    global.set_create_profile_version_label(strings.create_profile_version_label.into());
    global.set_create_profile_version_search(strings.create_profile_version_search.into());
    global.set_create_profile_include_snapshots(strings.create_profile_include_snapshots.into());
    global.set_create_profile_versions_loading(strings.create_profile_versions_loading.into());
    global.set_create_profile_versions_empty(strings.create_profile_versions_empty.into());
    global.set_create_profile_versions_error(strings.create_profile_versions_error.into());
    global.set_create_profile_create(strings.create_profile_create.into());
    global.set_profile_form_loader_version_label(strings.profile_form_loader_version_label.into());
    global.set_profile_form_loader_version_search(strings.profile_form_loader_version_search.into());
    global.set_profile_form_loader_versions_loading(strings.profile_form_loader_versions_loading.into());
    global.set_profile_form_loader_versions_empty(strings.profile_form_loader_versions_empty.into());
    global.set_profile_form_loader_versions_error(strings.profile_form_loader_versions_error.into());
    global.set_edit_profile_title(strings.edit_profile_title.into());
    global.set_edit_profile_name_label(strings.edit_profile_name_label.into());
    global.set_edit_profile_resolution_label(strings.edit_profile_resolution_label.into());
    global.set_edit_profile_resolution_auto(strings.edit_profile_resolution_auto.into());
    global.set_edit_profile_resolution_separator(strings.edit_profile_resolution_separator.into());
    global.set_edit_profile_more_options(strings.edit_profile_more_options.into());
    global.set_edit_profile_less_options(strings.edit_profile_less_options.into());
    global.set_edit_profile_jvm_arguments_label(strings.edit_profile_jvm_arguments_label.into());
    global.set_edit_profile_jvm_arguments_placeholder(strings.edit_profile_jvm_arguments_placeholder.into());
    global.set_edit_profile_memory_label(strings.edit_profile_memory_label.into());
    global.set_edit_profile_memory_auto(strings.edit_profile_memory_auto.into());
    global.set_accounts_offline_login_title(strings.accounts_offline_login_title.into());
    global.set_accounts_offline_sign_in(strings.accounts_offline_sign_in.into());
    global.set_accounts_offline_sign_in_subtitle(strings.accounts_offline_sign_in_subtitle.into());
    global.set_accounts_offline_nickname(strings.accounts_offline_nickname.into());
    global.set_accounts_offline_login(strings.accounts_offline_login.into());
    global.set_logs_title(strings.logs_title.into());
    global.set_logs_empty_title(strings.logs_empty_title.into());
    global.set_logs_empty_hint(strings.logs_empty_hint.into());
    global.set_settings_tab_general(strings.settings_tab_general.into());
    global.set_settings_tab_about(strings.settings_tab_about.into());
    global.set_settings_language_label(strings.settings_language_label.into());
    global.set_settings_language_search(strings.settings_language_search.into());
    global.set_settings_languages_empty(strings.settings_languages_empty.into());
    global.set_settings_loading(strings.settings_loading.into());
    global.set_settings_load_error(strings.settings_load_error.into());
    global.set_about_system(strings.about_system.into());
    global.set_about_version(strings.about_version.into());
    global.set_about_components(strings.about_components.into());
    global.set_about_slint(strings.about_slint.into());
    global.set_about_onyxium(strings.about_onyxium.into());
    global.set_about_source_code(strings.about_source_code.into());
    global.set_about_legal(strings.about_legal.into());
    global.set_about_copyright(strings.about_copyright.into());
    global.set_about_license(strings.about_license.into());
    global.set_about_disclaimer(strings.about_disclaimer.into());
    global.set_about_load_error(strings.about_load_error.into());
}

struct UiSnapshot {
    is_ready: bool,
    startup_progress: f32,
    active_category: String,
    settings_tab: String,
    settings_load_failed: bool,
    profiles_load_failed: bool,
    language: String,
    language_label: String,
    language_options: Vec<SelectOption>,
    accounts: Vec<HomeAccountView>,
    has_active_account: bool,
    active_username: String,
    active_avatar: slint::Image,
    default_head: slint::Image,
    profiles: Vec<LibraryProfileView>,
    picker_profiles: Vec<MenuOption>,
    selected_profile: HomeProfileView,
    has_selected_profile: bool,
    selected_profile_last_played: String,
    library_search: String,
    active_launches: Vec<LaunchItem>,
    log_runs: Vec<LogRunView>,
    selected_log_run_id: String,
    log_lines: Vec<LogLineView>,
    toasts: Vec<ToastItem>,
    strings: StringsSnapshot,
    about: AboutModel,
    update: UpdateModel,
    memory: MemoryModel,
    create_profile: CreateProfileModel,
    edit_profile: EditProfileModel,
    offline_login: OfflineLoginModel,
    confirm_dialog: ConfirmDialogModel,
}

fn toast_item_from_entry(entry: &ToastEntry, default_head: &slint::Image) -> ToastItem {
    ToastItem {
        id: entry.id as i32,
        title: entry.title.clone().into(),
        subtitle: entry.subtitle.clone().into(),
        icon: match entry.kind {
            ToastKind::Account => ToastIcon::Account,
            ToastKind::Complete => ToastIcon::Complete,
            ToastKind::Error => ToastIcon::Error,
        },
        avatar: entry
            .avatar
            .as_ref()
            .map(accounts::rgba_to_slint_image)
            .unwrap_or_else(|| default_head.clone()),
        progress: entry.progress(),
        closing: entry.closing,
    }
}

fn apply_toasts(window: &AppWindow, items: Vec<ToastItem>) {
    let model = window.get_toasts();
    let Some(vec_model) = model.as_any().downcast_ref::<VecModel<ToastItem>>() else {
        window.set_toasts(ModelRc::new(VecModel::from(items)));
        return;
    };

    for idx in (0..vec_model.row_count()).rev() {
        if let Some(existing) = vec_model.row_data(idx)
            && !items.iter().any(|item| item.id == existing.id)
        {
            vec_model.remove(idx);
        }
    }

    for (idx, mut item) in items.into_iter().enumerate() {
        if let Some(existing) = vec_model.row_data(idx) {
            if existing.id == item.id {
                item.avatar = existing.avatar.clone();
            }
            if existing.id != item.id
                || existing.title != item.title
                || existing.subtitle != item.subtitle
                || existing.icon != item.icon
                || existing.closing != item.closing
                || (existing.progress - item.progress).abs() > f32::EPSILON
            {
                vec_model.set_row_data(idx, item);
            }
        } else {
            vec_model.push(item);
        }
    }
}

fn build_launch_items(data: &AppData, i18n: &I18n) -> Vec<LaunchItem> {
    let mut launches: Vec<_> = data.active_launches.values().collect();
    launches.sort_by(|first, second| first.id.cmp(&second.id));
    launches
        .into_iter()
        .map(|entry| {
            let fraction = launch::launch_fraction(entry);
            LaunchItem {
                id: entry.profile_id.clone().into(),
                text: launch::launch_status_text(entry, i18n).into(),
                progress: fraction.unwrap_or(0.0),
                indeterminate: fraction.is_none(),
            }
        })
        .collect()
}

fn apply_launches(window: &AppWindow, items: Vec<LaunchItem>) {
    let model = window.get_active_launches();
    let Some(vec_model) = model.as_any().downcast_ref::<VecModel<LaunchItem>>() else {
        window.set_active_launches(ModelRc::new(VecModel::from(items)));
        return;
    };

    for idx in (0..vec_model.row_count()).rev() {
        if let Some(existing) = vec_model.row_data(idx)
            && !items.iter().any(|item| item.id == existing.id)
        {
            vec_model.remove(idx);
        }
    }

    for (idx, item) in items.into_iter().enumerate() {
        if let Some(existing) = vec_model.row_data(idx) {
            if existing.id != item.id
                || existing.text != item.text
                || existing.indeterminate != item.indeterminate
                || (existing.progress - item.progress).abs() > f32::EPSILON
            {
                vec_model.set_row_data(idx, item);
            }
        } else {
            vec_model.push(item);
        }
    }
}

fn apply_log_runs(window: &AppWindow, items: Vec<LogRunView>) {
    let model = window.get_log_runs();
    let Some(vec_model) = model.as_any().downcast_ref::<VecModel<LogRunView>>() else {
        window.set_log_runs(ModelRc::new(VecModel::from(items)));
        return;
    };

    for idx in (0..vec_model.row_count()).rev() {
        if let Some(existing) = vec_model.row_data(idx)
            && !items.iter().any(|item| item.run_id == existing.run_id)
        {
            vec_model.remove(idx);
        }
    }

    for (idx, item) in items.into_iter().enumerate() {
        if let Some(existing) = vec_model.row_data(idx) {
            if existing.run_id != item.run_id
                || existing.profile_name != item.profile_name
                || existing.started_at != item.started_at
            {
                vec_model.set_row_data(idx, item);
            }
        } else {
            vec_model.push(item);
        }
    }
}

fn apply_confirm_dialog(window: &AppWindow, model: ConfirmDialogModel) {
    if !model.open {
        let mut closing = window.get_confirm_dialog();
        closing.open = false;
        closing.busy = false;
        window.set_confirm_dialog(closing);
        return;
    }
    window.set_confirm_dialog(model);
}

fn apply_snapshot(window: &AppWindow, snapshot: UiSnapshot) {
    apply_strings(window, snapshot.strings);
    window.set_is_ready(snapshot.is_ready);
    window.set_startup_progress(snapshot.startup_progress);
    window.set_active_category(snapshot.active_category.into());
    window.set_settings_tab(snapshot.settings_tab.into());
    window.set_settings_load_failed(snapshot.settings_load_failed);
    window.set_profiles_load_failed(snapshot.profiles_load_failed);
    window.set_language(snapshot.language.into());
    window.set_language_label(snapshot.language_label.into());
    window.set_language_options(ModelRc::new(VecModel::from(snapshot.language_options)));
    window.set_accounts(ModelRc::new(VecModel::from(snapshot.accounts)));
    window.set_has_active_account(snapshot.has_active_account);
    window.set_active_username(snapshot.active_username.into());
    window.set_active_avatar(snapshot.active_avatar);
    window.set_default_head(snapshot.default_head);
    window.set_profiles(ModelRc::new(VecModel::from(snapshot.profiles)));
    window.set_picker_profiles(ModelRc::new(VecModel::from(snapshot.picker_profiles)));
    window.set_selected_profile(snapshot.selected_profile);
    window.set_has_selected_profile(snapshot.has_selected_profile);
    window.set_selected_profile_last_played(snapshot.selected_profile_last_played.into());
    window.set_library_search(snapshot.library_search.into());
    apply_launches(window, snapshot.active_launches);
    apply_log_runs(window, snapshot.log_runs);
    window.set_selected_log_run_id(snapshot.selected_log_run_id.into());
    window.set_log_lines(ModelRc::new(VecModel::from(snapshot.log_lines)));
    apply_toasts(window, snapshot.toasts);
    window.set_about(snapshot.about);
    window.set_update(snapshot.update);
    window.set_memory(snapshot.memory);
    window.set_create_profile(snapshot.create_profile);
    window.set_edit_profile(snapshot.edit_profile);
    window.set_offline_login(snapshot.offline_login);
    apply_confirm_dialog(window, snapshot.confirm_dialog);
}

fn display_url(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .to_string()
}

fn build_about_model(data: &AppData, i18n: &I18n) -> AboutModel {
    let Some(info) = &data.about_info else {
        return AboutModel {
            system_version: EMPTY_VALUE_PLACEHOLDER.into(),
            app_version: EMPTY_VALUE_PLACEHOLDER.into(),
            version_date: EMPTY_VALUE_PLACEHOLDER.into(),
            slint_version: EMPTY_VALUE_PLACEHOLDER.into(),
            onyxium_version: EMPTY_VALUE_PLACEHOLDER.into(),
            source_url: String::new().into(),
            onyxium_source_url: String::new().into(),
            load_failed: data.about_failed,
        };
    };

    let version_date = if let Some(date) = &data.release_date {
        let formatted = i18n::format_iso_date(date).unwrap_or_else(|| date.clone());
        i18n.t_with("about.released", &[("date", &formatted)])
    } else if let Some(timestamp) = info.build_timestamp {
        match i18n::format_long_date(timestamp) {
            Some(formatted) => i18n.t_with("about.built", &[("date", &formatted)]),
            None => String::new(),
        }
    } else {
        String::new()
    };

    let system_version = info
        .system_version
        .clone()
        .unwrap_or_else(|| i18n.t("about.unknown"));

    AboutModel {
        system_version: system_version.into(),
        app_version: info.app_version.clone().into(),
        version_date: version_date.into(),
        slint_version: info.slint_version.into(),
        onyxium_version: info.onyxium_version.into(),
        source_url: display_url(&info.source_url).into(),
        onyxium_source_url: display_url(&info.onyxium_source_url).into(),
        load_failed: data.about_failed,
    }
}

fn build_update_model(status: &UpdateStatus, i18n: &I18n) -> UpdateModel {
    match status.phase {
        UpdatePhase::Idle | UpdatePhase::Checking => UpdateModel::default(),
        UpdatePhase::Downloading => {
            let text = if status.bytes_total > 0 {
                let pair = i18n::format_byte_pair(status.bytes_downloaded, status.bytes_total);
                i18n.t_with(
                    "updater.downloading_size",
                    &[
                        ("current", &pair.current),
                        ("total", &pair.total),
                        ("unit", pair.unit),
                    ],
                )
            } else {
                i18n.t("updater.downloading")
            };
            UpdateModel {
                active: true,
                text: text.into(),
                progress: status.percent as f32 / 100.0,
                indeterminate: status.bytes_total == 0,
            }
        }
        UpdatePhase::Installing => UpdateModel {
            active: true,
            text: i18n.t("updater.installing").into(),
            progress: 1.0,
            indeterminate: false,
        },
    }
}

fn to_select_status(status: VersionsStatus) -> SelectStatus {
    match status {
        VersionsStatus::Loading => SelectStatus::Loading,
        VersionsStatus::Ready => SelectStatus::Ready,
        VersionsStatus::Error => SelectStatus::Error,
    }
}

fn resolve_create_mc_version(data: &AppData, selected: &str) -> String {
    if selected == LATEST_RELEASE_VERSION_ID {
        return data
            .latest_versions
            .as_ref()
            .map(|value| value.release.clone())
            .unwrap_or_default();
    }
    if selected == LATEST_SNAPSHOT_VERSION_ID {
        return data
            .latest_versions
            .as_ref()
            .map(|value| value.snapshot.clone())
            .unwrap_or_default();
    }
    selected.to_string()
}

fn build_create_model(data: &AppData, draft: &CreateDraft, i18n: &I18n) -> CreateProfileModel {
    let loader = if draft.loader.is_empty() {
        DEFAULT_LOADER
    } else {
        draft.loader.as_str()
    };
    let entry = data
        .version_cache
        .get(&(loader.to_string(), draft.include_snapshots))
        .or_else(|| {
            data.version_cache
                .get(&(loader.to_string(), !draft.include_snapshots))
                .filter(|item| item.status == VersionsStatus::Ready)
        });
    let (version_status, raw_versions) = match entry {
        Some(item) => (item.status, item.versions.as_slice()),
        None => (VersionsStatus::Loading, &[][..]),
    };

    let mut all_version_options = Vec::new();
    if version_status == VersionsStatus::Ready {
        if loader == DEFAULT_LOADER {
            all_version_options.push(SelectOption {
                value: LATEST_RELEASE_VERSION_ID.into(),
                label: i18n.t("library.latest_release").into(),
            });
            if draft.include_snapshots {
                all_version_options.push(SelectOption {
                    value: LATEST_SNAPSHOT_VERSION_ID.into(),
                    label: i18n.t("library.latest_snapshot").into(),
                });
            }
        }
        for version in raw_versions {
            all_version_options.push(SelectOption {
                value: version.clone().into(),
                label: version.clone().into(),
            });
        }
    }

    let selected_version = all_version_options
        .iter()
        .find(|option| option.value.as_str() == draft.preferred_version)
        .or_else(|| all_version_options.first())
        .map(|option| option.value.to_string())
        .unwrap_or_default();
    let selected_version_label = all_version_options
        .iter()
        .find(|option| option.value.as_str() == selected_version)
        .map(|option| option.label.to_string())
        .unwrap_or_default();

    let version_query = draft.version_query.trim().to_ascii_lowercase();
    let version_options: Vec<SelectOption> = all_version_options
        .into_iter()
        .filter(|option| {
            version_query.is_empty()
                || option.label.to_ascii_lowercase().contains(&version_query)
                || option.value.to_ascii_lowercase().contains(&version_query)
        })
        .collect();

    let supports_loader_version = loader != DEFAULT_LOADER;
    let resolved_mc = resolve_create_mc_version(data, &selected_version);
    let (loader_version_status, all_loader_options) = if !supports_loader_version {
        (SelectStatus::Ready, Vec::new())
    } else if resolved_mc.is_empty() {
        (SelectStatus::Loading, Vec::new())
    } else {
        match data
            .loader_version_cache
            .get(&(loader.to_string(), resolved_mc))
        {
            Some(item) if item.status == VersionsStatus::Ready => {
                let mut opts = vec![SelectOption {
                    value: "".into(),
                    label: i18n.t("profile_form.loader_version_latest").into(),
                }];
                for version in &item.versions {
                    opts.push(SelectOption {
                        value: version.clone().into(),
                        label: version.clone().into(),
                    });
                }
                (SelectStatus::Ready, opts)
            }
            Some(item) => (to_select_status(item.status), Vec::new()),
            None => (SelectStatus::Loading, Vec::new()),
        }
    };

    let selected_loader_version = all_loader_options
        .iter()
        .find(|option| option.value.as_str() == draft.loader_version)
        .map(|option| option.value.to_string())
        .unwrap_or_default();
    let selected_loader_label = if selected_loader_version.is_empty() {
        i18n.t("profile_form.loader_version_latest")
    } else {
        selected_loader_version.clone()
    };

    let loader_query = draft.loader_version_query.trim().to_ascii_lowercase();
    let loader_options: Vec<SelectOption> = all_loader_options
        .into_iter()
        .filter(|option| {
            loader_query.is_empty()
                || option.label.to_ascii_lowercase().contains(&loader_query)
                || option.value.to_ascii_lowercase().contains(&loader_query)
        })
        .collect();

    let loader_tiles: Vec<LoaderOption> = LOADER_IDS
        .iter()
        .map(|id| LoaderOption {
            id: (*id).into(),
            name: profiles::loader_display_name(id).into(),
            icon: profiles::decode_loader_icon(id, false),
        })
        .collect();

    let name_error = if draft.show_errors {
        profiles::validate_profile_name(&draft.name, i18n).unwrap_or_default()
    } else {
        String::new()
    };
    let version_error = if draft.show_errors {
        profiles::validate_profile_version(&selected_version, i18n).unwrap_or_default()
    } else {
        String::new()
    };

    CreateProfileModel {
        open: data.create_profile_open,
        name: draft.name.clone().into(),
        loader: loader.into(),
        loader_options: ModelRc::new(VecModel::from(loader_tiles)),
        include_snapshots: draft.include_snapshots,
        supports_loader_version,
        version_status: to_select_status(version_status),
        version_options: ModelRc::new(VecModel::from(version_options)),
        selected_version: selected_version.clone().into(),
        selected_version_label: selected_version_label.into(),
        loader_version_status,
        loader_version_options: ModelRc::new(VecModel::from(loader_options)),
        selected_loader_version: selected_loader_version.into(),
        selected_loader_version_label: selected_loader_label.into(),
        header_icon: profiles::decode_loader_icon(
            loader,
            selected_version == LATEST_SNAPSHOT_VERSION_ID,
        ),
        name_error: name_error.into(),
        version_error: version_error.into(),
        submitting: draft.submitting,
    }
}

fn build_edit_model(data: &AppData, draft: &EditDraft, i18n: &I18n) -> EditProfileModel {
    let (loader_version_status, all_loader_options) = if !draft.supports_loader_version {
        (SelectStatus::Ready, Vec::new())
    } else if draft.resolved_mc_version.is_empty() {
        (SelectStatus::Loading, Vec::new())
    } else {
        match data
            .loader_version_cache
            .get(&(draft.loader.clone(), draft.resolved_mc_version.clone()))
        {
            Some(item) if item.status == VersionsStatus::Ready => {
                let mut opts = vec![SelectOption {
                    value: "".into(),
                    label: i18n.t("profile_form.loader_version_latest").into(),
                }];
                if !draft.loader_version.is_empty()
                    && !item.versions.contains(&draft.loader_version)
                {
                    opts.push(SelectOption {
                        value: draft.loader_version.clone().into(),
                        label: draft.loader_version.clone().into(),
                    });
                }
                for version in &item.versions {
                    opts.push(SelectOption {
                        value: version.clone().into(),
                        label: version.clone().into(),
                    });
                }
                (SelectStatus::Ready, opts)
            }
            Some(item) => (to_select_status(item.status), Vec::new()),
            None => (SelectStatus::Loading, Vec::new()),
        }
    };

    let loader_query = draft.loader_version_query.trim().to_ascii_lowercase();
    let loader_options: Vec<SelectOption> = all_loader_options
        .into_iter()
        .filter(|option| {
            loader_query.is_empty()
                || option.label.to_ascii_lowercase().contains(&loader_query)
                || option.value.to_ascii_lowercase().contains(&loader_query)
        })
        .collect();

    let loader_label = if draft.loader_version.is_empty() {
        i18n.t("profile_form.loader_version_latest")
    } else {
        draft.loader_version.clone()
    };

    let mut preset_options = vec![MenuOption {
        id: "".into(),
        label: i18n.t("edit_profile.resolution_auto").into(),
        detail: "".into(),
        icon: slint::Image::default(),
        has_icon: false,
        active: draft.width.is_empty() && draft.height.is_empty(),
    }];
    for &(preset_w, preset_h) in RESOLUTION_PRESETS {
        let w_text = preset_w.to_string();
        let h_text = preset_h.to_string();
        preset_options.push(MenuOption {
            id: format!("{preset_w}x{preset_h}").into(),
            label: i18n
                .t_with(
                    "edit_profile.resolution_preset",
                    &[("width", &w_text), ("height", &h_text)],
                )
                .into(),
            detail: "".into(),
            icon: slint::Image::default(),
            has_icon: false,
            active: draft.width == w_text && draft.height == h_text,
        });
    }

    let memory_auto = draft.memory_mb.is_none();
    let effective_memory = draft.memory_mb.unwrap_or(data.memory_info.recommended_mb);
    let memory_readout = if memory_auto {
        i18n.t("edit_profile.memory_auto")
    } else {
        let value_text = effective_memory.to_string();
        i18n.t_with("edit_profile.memory_value", &[("value", &value_text)])
    };

    let name_error = if draft.show_errors && !draft.name_locked {
        profiles::validate_profile_name(&draft.name, i18n).unwrap_or_default()
    } else {
        String::new()
    };
    let resolution_error = if draft.show_errors {
        profiles::check_resolution(&draft.width, &draft.height, i18n)
            .error
            .unwrap_or_default()
    } else {
        String::new()
    };

    EditProfileModel {
        open: data.editing_profile_id.is_some(),
        profile_id: draft.profile_id.clone().into(),
        header_icon: profiles::decode_loader_icon(&draft.loader, draft.is_snapshot),
        name: draft.name.clone().into(),
        name_locked: draft.name_locked,
        supports_loader_version: draft.supports_loader_version,
        loader_version: draft.loader_version.clone().into(),
        loader_version_status,
        loader_version_options: ModelRc::new(VecModel::from(loader_options)),
        loader_version_label: loader_label.into(),
        width: draft.width.clone().into(),
        height: draft.height.clone().into(),
        preset_options: ModelRc::new(VecModel::from(preset_options)),
        memory_mb: effective_memory as i32,
        memory_auto,
        memory_readout: memory_readout.into(),
        jvm_arguments: draft.jvm_arguments.clone().into(),
        more_options_open: draft.more_options_open,
        name_error: name_error.into(),
        resolution_error: resolution_error.into(),
        saving: draft.saving,
    }
}

fn wire_callbacks(window: &AppWindow, ctx: &Arc<AppContext>) {
    {
        let ctx = Arc::clone(ctx);
        window.on_change_category(move |category: SharedString| {
            let next = ScreenCategory::from_id(category.as_str());
            ctx.lock().data.category = next;
            if next == ScreenCategory::Settings {
                ctx.load_settings();
            }
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_change_settings_tab(move |tab: SharedString| {
            let tab_id = tab.to_string();
            ctx.lock().data.settings_tab = tab_id.clone();
            if tab_id == "about" {
                ctx.load_about();
            }
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_retry_settings(move || {
            ctx.load_settings();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_filter_languages(move |query: SharedString| {
            ctx.lock().language_query = query.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_select_language(move |language: SharedString| {
            let requested = language.to_string();
            let resolved = {
                let mut state = ctx.lock();
                let next = state.i18n.set_language(&requested);
                state.data.language = next.clone();
                next
            };
            if let Err(error) = settings::save_settings(&Settings { language: resolved }) {
                ctx.push_error_toast("settings.save_error", &error);
            }
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_retry_about(move || {
            ctx.load_about();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_open_source_code(move |id: SharedString| {
            let Some(url) = about::source_url(id.as_str()) else {
                return;
            };
            let ctx_task = Arc::clone(&ctx);
            ctx.spawn(async move {
                if let Err(error) = open_with_system(url).await {
                    ctx_task.push_error_toast("about.open_source_error", &error);
                    ctx_task.sync_ui();
                }
            });
        });
    }

    wire_account_callbacks(window, ctx);
    wire_profile_callbacks(window, ctx);
    wire_create_callbacks(window, ctx);
    wire_edit_callbacks(window, ctx);

    {
        let ctx = Arc::clone(ctx);
        window.on_select_log_run(move |run_id: SharedString| {
            ctx.lock().logs.select_run(run_id.as_str());
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_dismiss_toast(move |id: i32| {
            if id >= 0 && ctx.lock().toasts.dismiss(id as u64) {
                ctx.sync_toasts();
            }
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_toast_hover_changed(move |id: i32, hovered: bool| {
            if id >= 0 {
                ctx.lock().toasts.set_hovered(id as u64, hovered);
            }
        });
    }
}

fn wire_account_callbacks(window: &AppWindow, ctx: &Arc<AppContext>) {
    {
        let ctx = Arc::clone(ctx);
        window.on_start_microsoft_login(move || {
            let ctx_task = Arc::clone(&ctx);
            ctx.spawn(async move {
                let callback_pages = accounts::build_login_callback_pages(&ctx_task.lock().i18n);
                let profile = match accounts::start_microsoft_login(&ctx_task.cancels, callback_pages).await {
                    Ok(profile) => profile,
                    Err(error) => {
                        ctx_task.push_error_toast("accounts.login_error_title", &error);
                        ctx_task.sync_ui();
                        return;
                    }
                };
                if accounts::has_account_named(&ctx_task.lock().data.accounts, &profile.name) {
                    let (title, subtitle) = {
                        let state = ctx_task.lock();
                        (
                            state.i18n.t("accounts.already_exists"),
                            state.i18n.t("accounts.already_exists_subtitle"),
                        )
                    };
                    ctx_task.push_toast(title, subtitle, ToastKind::Error, None);
                    ctx_task.sync_ui();
                    return;
                }
                if let Err(error) = accounts::add_microsoft_account(
                    profile.name.clone(),
                    profile.id.clone(),
                    profile.mc_token,
                    profile.refresh_token,
                )
                .await
                {
                    ctx_task.push_error_toast("accounts.login_error_title", &error);
                    ctx_task.sync_ui();
                    return;
                }
                let _ = accounts::select_account(profile.name.clone()).await;
                let avatar = accounts::fetch_skin_head_image(&profile.id).await;
                let (title, subtitle) = {
                    let state = ctx_task.lock();
                    (
                        state.i18n.t("accounts.added"),
                        state
                            .i18n
                            .t_with("accounts.added_subtitle", &[("name", &profile.name)]),
                    )
                };
                ctx_task.push_toast(title, subtitle, ToastKind::Account, avatar);
                ctx_task.refresh_accounts();
            });
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_open_offline_login(move || {
            let mut state = ctx.lock();
            state.data.offline_login_open = true;
            state.offline_draft = OfflineDraft::default();
            drop(state);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_close_offline_login(move || {
            ctx.lock().data.offline_login_open = false;
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_offline_username_changed(move |value: SharedString| {
            let mut state = ctx.lock();
            state.offline_draft.username = value
                .chars()
                .take(OFFLINE_USERNAME_MAX_LENGTH)
                .collect();
            state.offline_draft.error.clear();
            drop(state);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_submit_offline_login(move |value: SharedString| {
            let username = match accounts::validate_offline_username(value.as_str()) {
                Ok(valid) => valid,
                Err(_) => {
                    let mut state = ctx.lock();
                    state.offline_draft.error = state.i18n.t("accounts.offline_invalid_username");
                    drop(state);
                    ctx.sync_ui();
                    return;
                }
            };
            {
                let mut state = ctx.lock();
                if accounts::has_account_named(&state.data.accounts, &username) {
                    let title = state.i18n.t("accounts.already_exists");
                    let subtitle = state.i18n.t("accounts.already_exists_subtitle");
                    state.toasts.push(title, subtitle, ToastKind::Error, None);
                    drop(state);
                    ctx.sync_ui();
                    return;
                }
                state.offline_draft.submitting = true;
            }
            ctx.sync_ui();

            let ctx_task = Arc::clone(&ctx);
            ctx.spawn(async move {
                if let Err(error) = accounts::add_offline_account(username.clone()).await {
                    ctx_task.lock().offline_draft.submitting = false;
                    ctx_task.push_error_toast("accounts.login_error_title", &error);
                    ctx_task.sync_ui();
                    return;
                }
                let _ = accounts::select_account(username.clone()).await;
                let (title, subtitle) = {
                    let mut state = ctx_task.lock();
                    state.offline_draft.submitting = false;
                    state.data.offline_login_open = false;
                    (
                        state.i18n.t("accounts.added"),
                        state
                            .i18n
                            .t_with("accounts.added_subtitle", &[("name", &username)]),
                    )
                };
                let avatar = Some(ctx_task.default_head.clone());
                ctx_task.push_toast(title, subtitle, ToastKind::Account, avatar);
                ctx_task.refresh_accounts();
            });
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_select_account(move |username: SharedString| {
            let target = username.to_string();
            let ctx_task = Arc::clone(&ctx);
            ctx.spawn(async move {
                if let Err(error) = accounts::select_account(target.clone()).await {
                    ctx_task.push_error_toast("accounts.login_error_title", &error);
                } else {
                    let (title, subtitle, avatar) = {
                        let state = ctx_task.lock();
                        let avatar = state
                            .data
                            .accounts
                            .iter()
                            .find(|account| account.username.eq_ignore_ascii_case(&target))
                            .and_then(|account| state.skins.get(&account.uuid).cloned())
                            .or_else(|| Some(ctx_task.default_head.clone()));
                        (
                            state.i18n.t("accounts.switched"),
                            state
                                .i18n
                                .t_with("accounts.switched_subtitle", &[("name", &target)]),
                            avatar,
                        )
                    };
                    ctx_task.push_toast(title, subtitle, ToastKind::Account, avatar);
                }
                ctx_task.refresh_accounts();
            });
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_request_sign_out(move |username: SharedString| {
            let mut state = ctx.lock();
            state.data.pending_confirm = Some(PendingConfirm::SignOutAccount(username.to_string()));
            state.data.pending_confirm_busy = false;
            drop(state);
            ctx.sync_ui();
        });
    }
}

fn wire_profile_callbacks(window: &AppWindow, ctx: &Arc<AppContext>) {
    {
        let ctx = Arc::clone(ctx);
        window.on_retry_profiles(move || {
            ctx.refresh_profiles();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_library_search_changed(move |query: SharedString| {
            ctx.lock().data.library_search = query.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_select_profile(move |id: SharedString| {
            let profile_id = id.to_string();
            let previous = {
                let mut state = ctx.lock();
                let prev = state.data.selected_profile_id.clone();
                state.data.selected_profile_id = Some(profile_id.clone());
                prev
            };
            ctx.sync_ui();
            if let Err(error) = profiles::select_profile(profile_id) {
                ctx.lock().data.selected_profile_id = previous;
                ctx.push_error_toast("home.select_error", &error);
                ctx.sync_ui();
            }
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_launch_profile(move |id: SharedString| {
            start_profile_launch(&ctx, id.to_string(), LaunchKind::Launch);
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_repair_profile(move |id: SharedString| {
            start_profile_launch(&ctx, id.to_string(), LaunchKind::Repair);
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_cancel_launch(move |id: SharedString| {
            let launch_id = ctx
                .lock()
                .data
                .active_launches
                .values()
                .find(|entry| entry.profile_id == id.as_str())
                .map(|entry| entry.id.clone());
            if let Some(launch_id) = launch_id {
                let _ = launch::cancel_launch(&ctx.cancels, &launch_id);
            }
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_duplicate_profile(move |id: SharedString| {
            let source_name = {
                let state = ctx.lock();
                state
                    .data
                    .profiles
                    .iter()
                    .find(|profile| profile.id == id.as_str())
                    .map(|profile| profiles::profile_display_name(profile, &state.i18n))
                    .unwrap_or_default()
            };
            match profiles::duplicate_profile(id.to_string(), source_name) {
                Ok(created) => {
                    let (title, subtitle) = {
                        let mut state = ctx.lock();
                        let name = profiles::profile_display_name(&created, &state.i18n);
                        state.data.profiles.push(created);
                        (
                            state.i18n.t("duplicate_profile.done"),
                            state
                                .i18n
                                .t_with("duplicate_profile.done_subtitle", &[("name", &name)]),
                        )
                    };
                    ctx.push_toast(title, subtitle, ToastKind::Complete, None);
                }
                Err(error) => {
                    ctx.push_error_toast("duplicate_profile.error", &error);
                }
            }
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_open_profile_folder(move |id: SharedString| {
            let profile_id = id.to_string();
            let ctx_task = Arc::clone(&ctx);
            ctx.spawn(async move {
                if let Err(error) = profiles::open_profile_folder(&profile_id).await {
                    ctx_task.push_error_toast("library.open_folder_error", &error);
                    ctx_task.sync_ui();
                }
            });
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_request_delete_profile(move |id: SharedString| {
            let mut state = ctx.lock();
            state.data.pending_confirm = Some(PendingConfirm::DeleteProfile(id.to_string()));
            state.data.pending_confirm_busy = false;
            drop(state);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_cancel_confirm_dialog(move || {
            let mut state = ctx.lock();
            if state.data.pending_confirm_busy {
                return;
            }
            state.data.pending_confirm = None;
            drop(state);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_confirm_dialog_action(move || {
            let pending = {
                let mut state = ctx.lock();
                if state.data.pending_confirm_busy {
                    return;
                }
                match state.data.pending_confirm.clone() {
                    Some(action) => {
                        state.data.pending_confirm_busy = true;
                        action
                    }
                    None => return,
                }
            };
            match pending {
                PendingConfirm::DeleteProfile(target) => {
                    let Some((id, name)) = ({
                        let state = ctx.lock();
                        state
                            .data
                            .profiles
                            .iter()
                            .find(|profile| profile.id == target)
                            .map(|profile| {
                                (
                                    profile.id.clone(),
                                    profiles::profile_display_name(profile, &state.i18n),
                                )
                            })
                    }) else {
                        let mut state = ctx.lock();
                        state.data.pending_confirm = None;
                        state.data.pending_confirm_busy = false;
                        drop(state);
                        ctx.sync_ui();
                        return;
                    };
                    match profiles::delete_profile(id.clone()) {
                        Ok(()) => {
                            let (title, subtitle) = {
                                let mut state = ctx.lock();
                                state.data.profiles.retain(|profile| profile.id != id);
                                if state.data.selected_profile_id.as_deref() == Some(&id) {
                                    state.data.selected_profile_id = None;
                                }
                                state.data.pending_confirm = None;
                                state.data.pending_confirm_busy = false;
                                (
                                    state.i18n.t("delete_profile.deleted"),
                                    state.i18n.t_with(
                                        "delete_profile.deleted_subtitle",
                                        &[("name", &name)],
                                    ),
                                )
                            };
                            ctx.push_toast(title, subtitle, ToastKind::Complete, None);
                        }
                        Err(error) => {
                            let mut state = ctx.lock();
                            state.data.pending_confirm = None;
                            state.data.pending_confirm_busy = false;
                            drop(state);
                            ctx.push_error_toast("delete_profile.error", &error);
                        }
                    }
                    ctx.sync_ui();
                }
                PendingConfirm::SignOutAccount(target) => {
                    ctx.sync_ui();
                    let ctx_task = Arc::clone(&ctx);
                    ctx.spawn(async move {
                        let result = accounts::delete_account(target.clone()).await;
                        {
                            let mut state = ctx_task.lock();
                            state.data.pending_confirm = None;
                            state.data.pending_confirm_busy = false;
                        }
                        match result {
                            Ok(()) => {
                                let (title, subtitle) = {
                                    let state = ctx_task.lock();
                                    (
                                        state.i18n.t("accounts.signed_out"),
                                        state.i18n.t_with(
                                            "accounts.signed_out_subtitle",
                                            &[("name", &target)],
                                        ),
                                    )
                                };
                                ctx_task.push_toast(title, subtitle, ToastKind::Complete, None);
                            }
                            Err(error) => {
                                ctx_task.push_error_toast("accounts.load_error", &error);
                            }
                        }
                        ctx_task.refresh_accounts();
                    });
                }
            }
        });
    }
}

fn start_profile_launch(ctx: &Arc<AppContext>, profile_id: String, kind: LaunchKind) {
    let username = if kind == LaunchKind::Launch {
        let state = ctx.lock();
        match state.data.accounts.iter().find(|account| account.active) {
            Some(account) => account.username.clone(),
            None => {
                let title = state.i18n.t("library.launch_error");
                let subtitle = state.i18n.t("library.no_account");
                drop(state);
                ctx.push_toast(title, subtitle, ToastKind::Error, None);
                ctx.sync_ui();
                return;
            }
        }
    } else {
        String::new()
    };

    let launch_id = format!("launch-{}", NEXT_LAUNCH_ID.fetch_add(1, Ordering::Relaxed));
    {
        let mut state = ctx.lock();
        if state
            .data
            .active_launches
            .values()
            .any(|entry| entry.profile_id == profile_id)
        {
            return;
        }
        state.data.active_launches.insert(
            launch_id.clone(),
            ActiveLaunch {
                id: launch_id.clone(),
                profile_id: profile_id.clone(),
                kind,
                stage: None,
                unit: ProgressUnit::Indeterminate,
                current: 0,
                total: 0,
            },
        );
    }
    ctx.sync_ui();

    let ctx_task = Arc::clone(ctx);
    ctx.spawn(async move {
        let ctx_progress = Arc::clone(&ctx_task);
        let on_progress = move |event: LaunchProgress| {
            let mut state = ctx_progress.lock();
            if let Some(entry) = state.data.active_launches.get_mut(&event.launch_id) {
                entry.stage = Some(event.stage);
                entry.unit = event.unit;
                entry.current = event.current;
                entry.total = event.total;
            }
            drop(state);
            ctx_progress.sync_launches();
        };

        let result = match kind {
            LaunchKind::Launch => {
                let ctx_log = Arc::clone(&ctx_task);
                let on_log = move |event: GameLog| {
                    let mut state = ctx_log.lock();
                    let name = state
                        .data
                        .profiles
                        .iter()
                        .find(|profile| profile.id == event.profile_id)
                        .map(|profile| profiles::profile_display_name(profile, &state.i18n))
                        .unwrap_or_else(|| event.profile_id.clone());
                    state.logs.append(event, name);
                    drop(state);
                    ctx_log.sync_ui();
                };
                let ctx_exit = Arc::clone(&ctx_task);
                let on_exit = move |event: GameExitEvent| {
                    if ctx_exit.lock().logs.remove_run(&event.run_id) {
                        ctx_exit.sync_ui();
                    }
                };
                launch::launch_profile(
                    &ctx_task.cancels,
                    launch_id.clone(),
                    profile_id,
                    username,
                    on_progress,
                    on_log,
                    on_exit,
                )
                .await
                .map(|_| ())
            }
            LaunchKind::Repair => {
                launch::repair_profile(&ctx_task.cancels, launch_id.clone(), profile_id, on_progress)
                    .await
            }
        };

        ctx_task.lock().data.active_launches.remove(&launch_id);
        match result {
            Ok(()) => {
                let (title, subtitle) = {
                    let state = ctx_task.lock();
                    if kind == LaunchKind::Repair {
                        (
                            state.i18n.t("library.repair_done"),
                            state.i18n.t("library.repair_done_subtitle"),
                        )
                    } else {
                        (
                            state.i18n.t("downloads.done"),
                            state.i18n.t("downloads.done_subtitle"),
                        )
                    }
                };
                ctx_task.push_toast(title, subtitle, ToastKind::Complete, None);
            }
            Err(error) => {
                let key = if kind == LaunchKind::Repair {
                    "library.repair_error"
                } else {
                    "library.launch_error"
                };
                ctx_task.push_error_toast(key, &error);
            }
        }
        ctx_task.sync_ui();
    });
}

fn wire_create_callbacks(window: &AppWindow, ctx: &Arc<AppContext>) {
    {
        let ctx = Arc::clone(ctx);
        window.on_open_create_profile(move || {
            {
                let mut state = ctx.lock();
                state.data.create_profile_open = true;
                state.create_draft = CreateDraft {
                    loader: DEFAULT_LOADER.to_string(),
                    ..CreateDraft::default()
                };
            }
            for loader in LOADER_IDS {
                ctx.ensure_versions((*loader).to_string(), false);
                ctx.ensure_versions((*loader).to_string(), true);
            }
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_close_create_profile(move || {
            ctx.lock().data.create_profile_open = false;
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_name_changed(move |name: SharedString| {
            ctx.lock().create_draft.name = name
                .chars()
                .take(PROFILE_NAME_MAX_LENGTH)
                .collect();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_loader_changed(move |loader: SharedString| {
            let next_loader = loader.to_string();
            let (include_snapshots, resolved_mc) = {
                let mut state = ctx.lock();
                state.create_draft.loader = next_loader.clone();
                state.create_draft.loader_version.clear();
                state.create_draft.loader_version_query.clear();
                let mc = resolve_create_mc_version(&state.data, &state.create_draft.preferred_version);
                (state.create_draft.include_snapshots, mc)
            };
            ctx.ensure_versions(next_loader.clone(), include_snapshots);
            ctx.ensure_loader_versions(next_loader, resolved_mc);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_toggle_snapshots(move || {
            let (loader, include_snapshots) = {
                let mut state = ctx.lock();
                state.create_draft.include_snapshots = !state.create_draft.include_snapshots;
                (
                    state.create_draft.loader.clone(),
                    state.create_draft.include_snapshots,
                )
            };
            ctx.ensure_versions(loader, include_snapshots);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_version_changed(move |version: SharedString| {
            let (loader, resolved_mc) = {
                let mut state = ctx.lock();
                state.create_draft.preferred_version = version.to_string();
                state.create_draft.loader_version.clear();
                state.create_draft.loader_version_query.clear();
                let loader = state.create_draft.loader.clone();
                let mc = resolve_create_mc_version(&state.data, version.as_str());
                (loader, mc)
            };
            ctx.ensure_loader_versions(loader, resolved_mc);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_filter_versions(move |query: SharedString| {
            ctx.lock().create_draft.version_query = query.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_loader_version_changed(move |version: SharedString| {
            ctx.lock().create_draft.loader_version = version.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_filter_loader_versions(move |query: SharedString| {
            ctx.lock().create_draft.loader_version_query = query.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_retry_versions(move || {
            let (loader, include_snapshots) = {
                let state = ctx.lock();
                (
                    state.create_draft.loader.clone(),
                    state.create_draft.include_snapshots,
                )
            };
            ctx.ensure_versions(loader, include_snapshots);
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_create_profile_retry_loader_versions(move || {
            let (loader, resolved_mc) = {
                let state = ctx.lock();
                (
                    state.create_draft.loader.clone(),
                    resolve_create_mc_version(&state.data, &state.create_draft.preferred_version),
                )
            };
            ctx.ensure_loader_versions(loader, resolved_mc);
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_submit_create_profile(move || {
            let submission = {
                let mut state = ctx.lock();
                if state.create_draft.submitting {
                    return;
                }
                state.create_draft.show_errors = true;
                let model = build_create_model(&state.data, &state.create_draft, &state.i18n);
                let name = state.create_draft.name.trim().to_string();
                let version = model.selected_version.to_string();
                let loader = model.loader.to_string();
                let loader_version = if loader != DEFAULT_LOADER
                    && !model.selected_loader_version.is_empty()
                {
                    Some(model.selected_loader_version.to_string())
                } else {
                    None
                };
                if profiles::validate_profile_name(&name, &state.i18n).is_some()
                    || profiles::validate_profile_version(&version, &state.i18n).is_some()
                {
                    None
                } else {
                    state.create_draft.submitting = true;
                    Some((name, loader, version, loader_version))
                }
            };
            let Some((name, loader, version, loader_version)) = submission else {
                ctx.sync_ui();
                return;
            };
            match profiles::create_profile(name.clone(), loader, version, loader_version) {
                Ok(created) => {
                    let (title, subtitle) = {
                        let mut state = ctx.lock();
                        state.data.profiles.push(created);
                        state.data.create_profile_open = false;
                        state.create_draft.submitting = false;
                        (
                            state.i18n.t("create_profile.created"),
                            state
                                .i18n
                                .t_with("create_profile.created_subtitle", &[("name", &name)]),
                        )
                    };
                    ctx.push_toast(title, subtitle, ToastKind::Complete, None);
                }
                Err(error) => {
                    ctx.lock().create_draft.submitting = false;
                    ctx.push_error_toast("create_profile.error", &error);
                }
            }
            ctx.sync_ui();
        });
    }
}

fn wire_edit_callbacks(window: &AppWindow, ctx: &Arc<AppContext>) {
    {
        let ctx = Arc::clone(ctx);
        window.on_open_edit_profile(move |id: SharedString| {
            let (loader, resolved_mc, profile_id) = {
                let mut state = ctx.lock();
                let Some(profile) = state
                    .data
                    .profiles
                    .iter()
                    .find(|item| item.id == id.as_str())
                    .cloned()
                else {
                    return;
                };
                let resolved_mc =
                    profiles::profile_version_label(&profile, state.data.latest_versions.as_ref());
                let supports_loader_version = profile.loader != DEFAULT_LOADER;
                let has_jvm = profile
                    .jvm_arguments
                    .as_deref()
                    .is_some_and(|text| !text.is_empty());
                state.edit_draft = EditDraft {
                    profile_id: profile.id.clone(),
                    name: profiles::profile_display_name(&profile, &state.i18n),
                    name_locked: profile.builtin,
                    loader: profile.loader.clone(),
                    supports_loader_version,
                    loader_version: profile.loader_version.clone().unwrap_or_default(),
                    loader_version_query: String::new(),
                    resolved_mc_version: resolved_mc.clone(),
                    is_snapshot: profiles::is_latest_snapshot(&profile),
                    width: profile
                        .resolution
                        .map(|res| res.width.to_string())
                        .unwrap_or_default(),
                    height: profile
                        .resolution
                        .map(|res| res.height.to_string())
                        .unwrap_or_default(),
                    memory_mb: profile.memory_mb,
                    jvm_arguments: profile.jvm_arguments.clone().unwrap_or_default(),
                    default_jvm_arguments: None,
                    more_options_open: has_jvm,
                    show_errors: false,
                    saving: false,
                };
                state.data.editing_profile_id = Some(profile.id.clone());
                (profile.loader, resolved_mc, profile.id)
            };
            ctx.ensure_loader_versions(loader, resolved_mc);
            let ctx_jvm = Arc::clone(&ctx);
            ctx.spawn(async move {
                if let Ok(defaults) = profiles::default_jvm_arguments(&profile_id).await {
                    let mut state = ctx_jvm.lock();
                    if state.edit_draft.profile_id == profile_id {
                        if state.edit_draft.jvm_arguments.is_empty() {
                            state.edit_draft.jvm_arguments = defaults.clone();
                        }
                        state.edit_draft.default_jvm_arguments = Some(defaults);
                        drop(state);
                        ctx_jvm.sync_ui();
                    }
                }
            });
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_close_edit_profile(move || {
            ctx.lock().data.editing_profile_id = None;
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_name_changed(move |name: SharedString| {
            ctx.lock().edit_draft.name = name
                .chars()
                .take(PROFILE_NAME_MAX_LENGTH)
                .collect();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_loader_version_changed(move |version: SharedString| {
            ctx.lock().edit_draft.loader_version = version.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_filter_loader_versions(move |query: SharedString| {
            ctx.lock().edit_draft.loader_version_query = query.to_string();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_retry_loader_versions(move || {
            let (loader, mc) = {
                let state = ctx.lock();
                (
                    state.edit_draft.loader.clone(),
                    state.edit_draft.resolved_mc_version.clone(),
                )
            };
            ctx.ensure_loader_versions(loader, mc);
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_width_changed(move |value: SharedString| {
            ctx.lock().edit_draft.width = value
                .chars()
                .filter(char::is_ascii_digit)
                .take(RESOLUTION_INPUT_MAX_LENGTH)
                .collect();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_height_changed(move |value: SharedString| {
            ctx.lock().edit_draft.height = value
                .chars()
                .filter(char::is_ascii_digit)
                .take(RESOLUTION_INPUT_MAX_LENGTH)
                .collect();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_preset_selected(move |preset_id: SharedString| {
            let id = preset_id.as_str();
            if id.is_empty() {
                let mut state = ctx.lock();
                state.edit_draft.width.clear();
                state.edit_draft.height.clear();
                drop(state);
                ctx.sync_ui();
                return;
            }
            if let Some((preset_w, preset_h)) = RESOLUTION_PRESETS
                .iter()
                .copied()
                .find(|(w, h)| format!("{w}x{h}") == id)
            {
                let mut state = ctx.lock();
                state.edit_draft.width = preset_w.to_string();
                state.edit_draft.height = preset_h.to_string();
                drop(state);
                ctx.sync_ui();
            }
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_memory_changed(move |value: i32| {
            if value > 0 {
                ctx.lock().edit_draft.memory_mb = Some(value as u32);
                ctx.sync_ui();
            }
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_memory_reset_auto(move || {
            ctx.lock().edit_draft.memory_mb = None;
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_jvm_changed(move |value: SharedString| {
            ctx.lock().edit_draft.jvm_arguments = value
                .chars()
                .take(JVM_ARGUMENTS_MAX_LENGTH)
                .collect();
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_edit_profile_toggle_more_options(move || {
            let mut state = ctx.lock();
            state.edit_draft.more_options_open = !state.edit_draft.more_options_open;
            drop(state);
            ctx.sync_ui();
        });
    }

    {
        let ctx = Arc::clone(ctx);
        window.on_submit_edit_profile(move || {
            let payload = {
                let mut state = ctx.lock();
                if state.edit_draft.saving {
                    return;
                }
                state.edit_draft.show_errors = true;
                let name_error = if state.edit_draft.name_locked {
                    None
                } else {
                    profiles::validate_profile_name(&state.edit_draft.name, &state.i18n)
                };
                let resolution = profiles::check_resolution(
                    &state.edit_draft.width,
                    &state.edit_draft.height,
                    &state.i18n,
                );
                if name_error.is_some() || resolution.error.is_some() {
                    None
                } else {
                    let normalized_args = profiles::normalize_arguments(&state.edit_draft.jvm_arguments);
                    let custom_args = if !normalized_args.is_empty()
                        && Some(normalized_args.as_str())
                            != state.edit_draft.default_jvm_arguments.as_deref()
                    {
                        Some(normalized_args)
                    } else {
                        None
                    };
                    let next_name = if state.edit_draft.name_locked {
                        None
                    } else {
                        Some(state.edit_draft.name.trim().to_string())
                    };
                    let next_loader_version = if state.edit_draft.supports_loader_version
                        && !state.edit_draft.loader_version.is_empty()
                    {
                        Some(state.edit_draft.loader_version.clone())
                    } else {
                        None
                    };
                    state.edit_draft.saving = true;
                    Some((
                        state.edit_draft.profile_id.clone(),
                        next_name,
                        next_loader_version,
                        resolution.value,
                        state.edit_draft.memory_mb,
                        custom_args,
                    ))
                }
            };
            let Some((id, name, loader_version, resolution, memory_mb, jvm_arguments)) = payload
            else {
                ctx.sync_ui();
                return;
            };
            match profiles::update_profile(id, name, loader_version, resolution, memory_mb, jvm_arguments) {
                Ok(saved) => {
                    let (title, subtitle) = {
                        let mut state = ctx.lock();
                        let display_name = profiles::profile_display_name(&saved, &state.i18n);
                        if let Some(existing) = state
                            .data
                            .profiles
                            .iter_mut()
                            .find(|profile| profile.id == saved.id)
                        {
                            *existing = saved;
                        }
                        state.edit_draft.saving = false;
                        state.data.editing_profile_id = None;
                        (
                            state.i18n.t("edit_profile.saved"),
                            state
                                .i18n
                                .t_with("edit_profile.saved_subtitle", &[("name", &display_name)]),
                        )
                    };
                    ctx.push_toast(title, subtitle, ToastKind::Complete, None);
                }
                Err(error) => {
                    ctx.lock().edit_draft.saving = false;
                    ctx.push_error_toast("edit_profile.error", &error);
                }
            }
            ctx.sync_ui();
        });
    }
}

pub fn run() -> Result<(), slint::PlatformError> {
    let _ = onyxium::init(Config {
        app_id: APP_ID.to_string(),
        app_version: APP_VERSION.to_string(),
        microsoft_client_id: Some(MICROSOFT_CLIENT_ID.to_string()),
    });

    let runtime = Runtime::new()
        .map_err(|error| slint::PlatformError::Other(error.to_string()))?;
    let window = AppWindow::new()?;
    slint::set_xdg_app_id(APP_ID)?;
    let default_head = accounts::default_player_head_image();

    let ctx = Arc::new(AppContext {
        runtime,
        cancels: ActiveCancels::default(),
        state: Mutex::new(SharedState {
            data: AppData::default(),
            i18n: I18n::new(),
            logs: logs::GameLogs::default(),
            toasts: ToastManager::default(),
            skins: HashMap::new(),
            requested_skins: Vec::new(),
            language_query: String::new(),
            create_draft: CreateDraft::default(),
            edit_draft: EditDraft::default(),
            offline_draft: OfflineDraft::default(),
        }),
        default_head,
        window: window.as_weak(),
    });

    let snapshot = ctx.build_snapshot();
    apply_snapshot(&window, snapshot);
    wire_callbacks(&window, &ctx);

    let toast_timer = Rc::new(Timer::default());
    let ctx_timer = Arc::clone(&ctx);
    toast_timer.start(
        TimerMode::Repeated,
        Duration::from_millis(TOAST_TICK_INTERVAL_MS),
        move || {
            if ctx_timer.lock().toasts.tick(TOAST_TICK_INTERVAL_MS) {
                ctx_timer.sync_toasts();
            }
        },
    );

    ctx.run_startup();
    window.run()
}
