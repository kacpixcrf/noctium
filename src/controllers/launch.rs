use std::sync::Arc;
use onyxium::{
    ExitCallback, GameExitEvent, GameLog, LaunchProgress, LaunchStage, LogCallback,
    ProgressCallback, ProgressUnit,
};
use crate::i18n::{I18n, format_byte_pair};
use crate::infra::cancel::ActiveCancels;
use crate::infra::error::{AppError, AppResult, ErrorCode};
use crate::state::{ActiveLaunch, LaunchKind};

fn validate_launch_id(launch_id: &str) -> AppResult<()> {
    if launch_id.trim().is_empty() {
        return Err(AppError::new(ErrorCode::InvalidInput, "Launch id is required"));
    }
    Ok(())
}

pub async fn launch_profile(
    cancels: &ActiveCancels,
    launch_id: String,
    profile_id: String,
    username: String,
    on_progress: impl Fn(LaunchProgress) + Send + Sync + 'static,
    on_log: impl Fn(GameLog) + Send + Sync + 'static,
    on_exit: impl Fn(GameExitEvent) + Send + Sync + 'static,
) -> AppResult<String> {
    validate_launch_id(&launch_id)?;
    let guard = cancels.register(launch_id.clone());
    let progress_cb: ProgressCallback = Arc::new(move |mut event| {
        event.launch_id = launch_id.clone();
        on_progress(event);
    });
    let log_cb: LogCallback = Arc::new(on_log);
    let exit_cb: ExitCallback = Arc::new(on_exit);
    Ok(onyxium::launch(
        profile_id,
        username,
        progress_cb,
        Some(log_cb),
        Some(exit_cb),
        guard.handle(),
    )
    .await?)
}

pub async fn repair_profile(
    cancels: &ActiveCancels,
    launch_id: String,
    profile_id: String,
    on_progress: impl Fn(LaunchProgress) + Send + Sync + 'static,
) -> AppResult<()> {
    validate_launch_id(&launch_id)?;
    let guard = cancels.register(launch_id.clone());
    let progress_cb: ProgressCallback = Arc::new(move |mut event| {
        event.launch_id = launch_id.clone();
        on_progress(event);
    });
    Ok(onyxium::repair(profile_id, progress_cb, guard.handle()).await?)
}

pub fn cancel_launch(cancels: &ActiveCancels, launch_id: &str) -> AppResult<()> {
    validate_launch_id(launch_id)?;
    cancels.cancel(launch_id);
    Ok(())
}

pub fn launch_fraction(launch: &ActiveLaunch) -> Option<f32> {
    if launch.unit == ProgressUnit::Indeterminate || launch.total == 0 {
        return None;
    }
    Some((launch.current as f32 / launch.total as f32).min(1.0))
}

pub fn launch_status_text(launch: &ActiveLaunch, i18n: &I18n) -> String {
    let stage = match launch.stage {
        None => {
            return if launch.kind == LaunchKind::Repair {
                i18n.t("launch.stage.repairing")
            } else {
                i18n.t("launch.stage.preparing")
            };
        }
        Some(stage) => stage,
    };

    let is_download = matches!(
        stage,
        LaunchStage::Client
            | LaunchStage::Libraries
            | LaunchStage::Assets
            | LaunchStage::Java
            | LaunchStage::LoaderLibraries
            | LaunchStage::LoaderInstaller
    );
    if !is_download {
        let key = match stage {
            LaunchStage::Authenticating => "launch.stage.authenticating",
            LaunchStage::JavaExtract => "launch.stage.java_extract",
            LaunchStage::LoaderInstall => "launch.stage.loader_install",
            LaunchStage::Starting => "launch.stage.starting",
            _ => "launch.stage.preparing",
        };
        return i18n.t(key);
    }

    let Some(fraction) = launch_fraction(launch) else {
        return i18n.t("launch.downloading");
    };
    if launch.unit == ProgressUnit::Bytes {
        let pair = format_byte_pair(launch.current, launch.total);
        return i18n.t_with(
            "launch.downloading_size",
            &[
                ("current", &pair.current),
                ("total", &pair.total),
                ("unit", pair.unit),
            ],
        );
    }
    let percent = ((fraction * 100.0).floor() as u32).to_string();
    i18n.t_with("launch.downloading_percent", &[("value", &percent)])
}
