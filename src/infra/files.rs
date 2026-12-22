use std::fs;
use std::path::{Path, PathBuf};
use crate::infra::constants::{LAUNCHER_DIR_NAME, RELEASE_CACHE_FILE_NAME};
use crate::infra::error::{AppResult, ErrorCode, WithErrorCode};

pub fn release_cache_file() -> PathBuf {
    onyxium::data_dir().join(LAUNCHER_DIR_NAME).join(RELEASE_CACHE_FILE_NAME)
}

pub fn write_creating_parent(path: &Path, contents: &str) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_code(ErrorCode::Storage)?;
    }
    fs::write(path, contents).with_code(ErrorCode::Storage)
}
