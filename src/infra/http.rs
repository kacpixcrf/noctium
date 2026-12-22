use std::sync::LazyLock;
use std::time::Duration;
use reqwest::Client;
use serde::de::DeserializeOwned;
use crate::infra::constants::{APP_ID, APP_VERSION, HTTP_CONNECT_TIMEOUT_SECS};
use crate::infra::error::{AppResult, ErrorCode, http_error};

static HTTP_CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .user_agent(format!("{APP_ID}/{APP_VERSION}"))
        .connect_timeout(Duration::from_secs(HTTP_CONNECT_TIMEOUT_SECS))
        .build()
        .unwrap_or_default()
});

pub fn client() -> &'static Client {
    &HTTP_CLIENT
}

pub async fn get_json<T: DeserializeOwned>(url: &str) -> AppResult<T> {
    let response = client()
        .get(url)
        .send()
        .await
        .map_err(http_error)?
        .error_for_status()
        .map_err(http_error)?;
    response.json().await.map_err(http_error)
}

pub async fn get_bytes(url: &str) -> AppResult<Vec<u8>> {
    let response = client()
        .get(url)
        .send()
        .await
        .map_err(http_error)?
        .error_for_status()
        .map_err(http_error)?;
    let bytes = response.bytes().await.map_err(http_error)?;
    if bytes.is_empty() {
        return Err(crate::infra::error::AppError::new(
            ErrorCode::NotFound,
            "Empty response body",
        ));
    }
    Ok(bytes.to_vec())
}
