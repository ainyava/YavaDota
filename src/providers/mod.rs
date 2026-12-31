use reqwest::blocking::Client;
use serde_json::Value;
use std::{sync::LazyLock, time::Duration};
pub static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .timeout(Duration::from_secs(14))
        .build()
        .expect("HTTP client")
});
pub fn get(url: &str) -> Result<Value, String> {
    CLIENT
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| e.to_string())
}
