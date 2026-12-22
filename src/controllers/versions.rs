use onyxium::LatestVersions;
use crate::infra::error::AppResult;

pub async fn versions_for_loader(loader: &str, include_snapshots: bool) -> AppResult<Vec<String>> {
    Ok(onyxium::versions(loader, include_snapshots).await?)
}

pub async fn latest_versions() -> AppResult<LatestVersions> {
    Ok(onyxium::latest_versions().await?)
}

pub async fn loader_versions(loader: &str, mc_version: &str) -> AppResult<Vec<String>> {
    Ok(onyxium::loader_versions(loader, mc_version).await?)
}
