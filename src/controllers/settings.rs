use onyxium::Settings;
use crate::infra::error::AppResult;

pub fn load_settings() -> AppResult<Settings> {
    Ok(onyxium::settings()?)
}

pub fn save_settings(settings: &Settings) -> AppResult<()> {
    Ok(onyxium::save_settings(settings)?)
}
