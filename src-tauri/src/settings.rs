//! Persistent application settings.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub work_dir: String,
    pub engine_dir: String,
    pub model_dir: String,
    pub output_dir: String,
    pub weight_tmp_dir: String,
    #[serde(default)]
    pub lora_dir: String,
    pub hf_endpoint: String,
    pub preferred_gpu: i32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::with_work_dir(default_work_dir())
    }
}

impl AppSettings {
    pub fn with_work_dir(work_dir: PathBuf) -> Self {
        let work = work_dir.to_string_lossy().to_string();
        Self {
            engine_dir: work_dir.join("engine").to_string_lossy().to_string(),
            model_dir: work_dir.join("models").to_string_lossy().to_string(),
            output_dir: work_dir.join("outputs").to_string_lossy().to_string(),
            weight_tmp_dir: work_dir.join("weight-tmp").to_string_lossy().to_string(),
            lora_dir: work_dir.join("loras").to_string_lossy().to_string(),
            work_dir: work,
            hf_endpoint: "https://huggingface.co".to_string(),
            preferred_gpu: -1,
        }
    }

    pub fn normalize(&mut self) {
        if self.lora_dir.trim().is_empty() {
            self.lora_dir = PathBuf::from(&self.work_dir)
                .join("loras")
                .to_string_lossy()
                .to_string();
        }
    }

    pub fn ensure_dirs(&self) -> AppResult<()> {
        for dir in [
            &self.work_dir,
            &self.engine_dir,
            &self.model_dir,
            &self.output_dir,
            &self.weight_tmp_dir,
            &self.lora_dir,
        ] {
            if !dir.trim().is_empty() {
                fs::create_dir_all(dir)?;
            }
        }
        Ok(())
    }
}

pub fn default_work_dir() -> PathBuf {
    dirs::document_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
        .join("H3 Studio")
}

fn config_path() -> AppResult<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| AppError::from("unable to resolve config directory"))?
        .join("h3-studio");
    fs::create_dir_all(&base)?;
    Ok(base.join(SETTINGS_FILE))
}

pub fn load_settings() -> AppResult<AppSettings> {
    let path = config_path()?;
    if !path.exists() {
        let settings = AppSettings::default();
        settings.ensure_dirs()?;
        save_settings(&settings)?;
        return Ok(settings);
    }

    let raw = fs::read_to_string(&path)?;
    let mut settings: AppSettings = serde_json::from_str(&raw)?;
    if settings.work_dir.trim().is_empty() {
        settings = AppSettings::default();
    }
    settings.normalize();
    settings.ensure_dirs()?;
    Ok(settings)
}

pub fn save_settings(settings: &AppSettings) -> AppResult<AppSettings> {
    let mut next = settings.clone();
    if next.work_dir.trim().is_empty() {
        next = AppSettings::default();
    }
    next.normalize();
    next.ensure_dirs()?;
    let path = config_path()?;
    let raw = serde_json::to_string_pretty(&next)?;
    fs::write(path, raw)?;
    Ok(next)
}

pub fn merge_settings(patch: AppSettingsPatch) -> AppResult<AppSettings> {
    let mut current = load_settings()?;
    if let Some(work_dir) = patch.work_dir.filter(|v| !v.trim().is_empty()) {
        let derived = AppSettings::with_work_dir(PathBuf::from(&work_dir));
        current.work_dir = derived.work_dir;
        if patch.engine_dir.is_none() {
            current.engine_dir = derived.engine_dir;
        }
        if patch.model_dir.is_none() {
            current.model_dir = derived.model_dir;
        }
        if patch.output_dir.is_none() {
            current.output_dir = derived.output_dir;
        }
        if patch.weight_tmp_dir.is_none() {
            current.weight_tmp_dir = derived.weight_tmp_dir;
        }
        if patch.lora_dir.is_none() {
            current.lora_dir = derived.lora_dir;
        }
    }
    if let Some(v) = patch.engine_dir {
        current.engine_dir = v;
    }
    if let Some(v) = patch.model_dir {
        current.model_dir = v;
    }
    if let Some(v) = patch.output_dir {
        current.output_dir = v;
    }
    if let Some(v) = patch.weight_tmp_dir {
        current.weight_tmp_dir = v;
    }
    if let Some(v) = patch.lora_dir {
        current.lora_dir = v;
    }
    if let Some(v) = patch.hf_endpoint {
        current.hf_endpoint = v;
    }
    if let Some(v) = patch.preferred_gpu {
        current.preferred_gpu = v;
    }
    save_settings(&current)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsPatch {
    pub work_dir: Option<String>,
    pub engine_dir: Option<String>,
    pub model_dir: Option<String>,
    pub output_dir: Option<String>,
    pub weight_tmp_dir: Option<String>,
    pub lora_dir: Option<String>,
    pub hf_endpoint: Option<String>,
    pub preferred_gpu: Option<i32>,
}
