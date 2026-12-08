//! H3 Studio Tauri backend.
//!
//! This crate wraps the upstream `h3-ncnn-vulkan` CLI for beginners:
//! engine install, model pack download, and guided generation jobs.

mod engine;
mod error;
mod loras;
mod models;
mod runner;
mod settings;
mod status;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::error::AppResult;
use crate::loras::LoraItem;
use crate::models::ModelPack;
use crate::runner::{GenerateRequest, JobEvent, JobState};
use crate::settings::{AppSettings, AppSettingsPatch};
use crate::status::SetupStatus;

#[tauri::command]
fn get_setup_status() -> AppResult<SetupStatus> {
    status::get_setup_status()
}

#[tauri::command]
fn save_settings(patch: AppSettingsPatch) -> AppResult<SetupStatus> {
    settings::merge_settings(patch)?;
    status::get_setup_status()
}

#[tauri::command]
fn reset_paths() -> AppResult<SetupStatus> {
    settings::save_settings(&AppSettings::default())?;
    status::get_setup_status()
}

#[tauri::command]
fn download_engine(app: AppHandle) -> AppResult<SetupStatus> {
    let settings = settings::load_settings()?;
    let handle = app.clone();
    engine::download_engine(&settings.engine_dir, move |line| {
        let _ = handle.emit(
            "download://event",
            serde_json::json!({ "type": "log", "line": line }),
        );
    })?;
    status::get_setup_status()
}

#[tauri::command]
async fn download_models(app: AppHandle, pack: ModelPack) -> AppResult<SetupStatus> {
    let settings = settings::load_settings()?;
    let handle = app.clone();
    models::download_models(
        pack,
        &settings.model_dir,
        &settings.hf_endpoint,
        move |line| {
            let _ = handle.emit(
                "download://event",
                serde_json::json!({ "type": "log", "line": line }),
            );
        },
    )
    .await?;
    status::get_setup_status()
}

#[tauri::command]
async fn start_job(
    app: AppHandle,
    state: State<'_, Arc<JobState>>,
    request: GenerateRequest,
) -> AppResult<()> {
    let settings = settings::load_settings()?;
    let job_state = state.inner().clone();
    let handle = app.clone();
    runner::start_generation(job_state, request, settings, move |event: JobEvent| {
        let _ = handle.emit("job://event", event);
    })
    .await
}

#[tauri::command]
async fn stop_job(state: State<'_, Arc<JobState>>) -> AppResult<bool> {
    Ok(runner::stop_generation(state.inner().clone()).await)
}

#[tauri::command]
fn list_loras() -> AppResult<Vec<LoraItem>> {
    let settings = settings::load_settings()?;
    loras::list_loras(&settings.lora_dir)
}

#[tauri::command]
async fn download_lora(app: AppHandle, id: String) -> AppResult<Vec<LoraItem>> {
    let settings = settings::load_settings()?;
    let handle = app.clone();
    loras::download_lora(
        &id,
        &settings.lora_dir,
        &settings.model_dir,
        &settings.hf_endpoint,
        move |line| {
            let _ = handle.emit(
                "download://event",
                serde_json::json!({ "type": "log", "line": line }),
            );
        },
    )
    .await?;
    loras::list_loras(&settings.lora_dir)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .manage(Arc::new(JobState::default()))
        .invoke_handler(tauri::generate_handler![
            get_setup_status,
            save_settings,
            reset_paths,
            download_engine,
            download_models,
            list_loras,
            download_lora,
            start_job,
            stop_job
        ])
        .setup(|app| {
            // Ensure settings / work dirs exist on first launch.
            let _ = settings::load_settings();
            let _ = app;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running H3 Studio");
}
