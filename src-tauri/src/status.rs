//! Aggregate setup status for the UI.

use serde::Serialize;

use crate::engine::{self, find_engine_exe};
use crate::error::AppResult;
use crate::models::{self, ModelStatus};
use crate::settings::{self, AppSettings};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub settings: AppSettings,
    pub engine_ready: bool,
    pub engine_path: Option<String>,
    pub engine_version_hint: String,
    pub model_ready: std::collections::BTreeMap<String, bool>,
    pub model_missing: Vec<String>,
    pub disk_free_gi_b: Option<u64>,
    pub hf_cli: String,
}

pub fn get_setup_status() -> AppResult<SetupStatus> {
    let settings = settings::load_settings()?;
    let engine_path = find_engine_exe(&settings.engine_dir).map(|p| p.display().to_string());
    let ModelStatus { ready, missing } = models::inspect_models(&settings.model_dir);
    Ok(SetupStatus {
        // Disk probing is intentionally omitted for portability; the UI still
        // warns users about large model downloads in copy.
        disk_free_gi_b: None,
        settings,
        engine_ready: engine_path.is_some(),
        engine_path,
        engine_version_hint: engine::RELEASE_TAG.to_string(),
        model_ready: ready,
        model_missing: missing,
        hf_cli: "hf".to_string(),
    })
}
