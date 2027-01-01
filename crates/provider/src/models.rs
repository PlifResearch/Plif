use std::time::Duration;

use serde::Deserialize;

use crate::client::{describe, http_client};
use crate::error::ProviderError;
use crate::wire::error_message;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyCheck {
    Accepted(Vec<String>),
    Unverified(String),
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
}

pub async fn check_key(base_url: &str, api_key: &str) -> Result<KeyCheck, ProviderError> {
    let http = http_client(Duration::from_secs(20))?;
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let response = http
        .get(&url)
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(|error| ProviderError::Unreachable(describe(&error)))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .map_err(|error| ProviderError::Unreachable(describe(&error)))?;
    match status {
        200..=299 => {
            let mut models: Vec<String> = serde_json::from_str::<ModelList>(&body)
                .map(|list| list.data.into_iter().map(|model| model.id).collect())
                .unwrap_or_default();
            models.sort();
            Ok(KeyCheck::Accepted(models))
        }
        401 | 403 => Err(ProviderError::Unauthorized(error_message(&body))),
        402 => Err(ProviderError::InsufficientBalance(error_message(&body))),
        404 | 405 | 501 => Ok(KeyCheck::Unverified(format!(
            "{url} does not list models (HTTP {status})"
        ))),
        code => Err(ProviderError::Rejected {
            status: code,
            message: error_message(&body),
        }),
    }
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
