//! The label-scan endpoint (`worker/`), called off the UI thread.

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::data::Serving;

/// No personal details here.
const USER_AGENT: &str = "Loser/0.1 (personal calorie tracker; Rust, ureq)";

fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// What the label scan reads off a nutrition table (the worker's JSON).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Label {
    pub name: Option<String>,
    pub brand: Option<String>,
    /// "g" or "ml".
    pub per_100: Option<String>,
    pub kcal: Option<f64>,
    pub protein: Option<f64>,
    pub carbs: Option<f64>,
    pub sugar: Option<f64>,
    pub fat: Option<f64>,
    pub sat_fat: Option<f64>,
    pub fibre: Option<f64>,
    pub salt: Option<f64>,
    #[serde(default)]
    pub servings: Vec<Serving>,
    /// "high", "medium" or "low".
    pub confidence: Option<String>,
    pub notes: Option<String>,
}

/// One food item the model spotted on a plate.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct PlateItem {
    pub name: String,
    pub grams: Option<f64>,
    pub kcal: f64,
    pub protein: Option<f64>,
    pub carbs: Option<f64>,
    pub fat: Option<f64>,
}

/// What the plate scan estimates from a photo of a meal.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Plate {
    pub name: Option<String>,
    #[serde(default)]
    pub items: Vec<PlateItem>,
    pub kcal: Option<f64>,
    pub protein: Option<f64>,
    pub carbs: Option<f64>,
    pub fat: Option<f64>,
    /// "high", "medium" or "low".
    pub confidence: Option<String>,
    pub notes: Option<String>,
}

fn post_scan<T: serde::de::DeserializeOwned>(endpoint: &str, token: &str, path: &str, jpeg: &[u8]) -> Result<T, String> {
    use base64::Engine;
    if endpoint.trim().is_empty() {
        return Err("Set the scan endpoint in Settings first".into());
    }
    let body = serde_json::json!({
        "image": base64::engine::general_purpose::STANDARD.encode(jpeg),
        "media_type": "image/jpeg",
    });
    let url = format!("{}{path}", endpoint.trim().trim_end_matches('/'));
    let mut resp = agent(60)
        .post(&url)
        .header("Authorization", &format!("Bearer {}", token.trim()))
        .header("User-Agent", USER_AGENT)
        .send_json(&body)
        .map_err(|e| format!("Couldn't reach the scan endpoint: {e}"))?;
    let status = resp.status();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !status.is_success() {
        let msg = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned));
        return Err(match (status.as_u16(), msg) {
            (401, _) => "The scan endpoint refused the token (Settings)".into(),
            (_, Some(m)) => m,
            (s, None) => format!("The scan endpoint answered {s}"),
        });
    }
    serde_json::from_str(&text).map_err(|e| format!("Unexpected answer from the scan endpoint: {e}"))
}

/// Sends a label photo (JPEG bytes) to the scan endpoint.
pub fn scan_label(endpoint: &str, token: &str, jpeg: &[u8]) -> Result<Label, String> {
    post_scan(endpoint, token, "/v1/label", jpeg)
}

/// Sends a plate photo (JPEG bytes) to the scan endpoint.
pub fn scan_plate(endpoint: &str, token: &str, jpeg: &[u8]) -> Result<Plate, String> {
    post_scan(endpoint, token, "/v1/plate", jpeg)
}
