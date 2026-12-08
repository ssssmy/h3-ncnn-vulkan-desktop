//! Model pack inspection and Hugging Face CLI download helpers.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ModelPack {
    T2va,
    Fl2va,
    Ref2va,
    Full,
}

impl ModelPack {
    pub fn includes(self) -> &'static [&'static str] {
        match self {
            Self::T2va => &[
                "h3/LICENSE",
                "h3/NOTICE",
                "h3/processor/*",
                "h3/text_encoder/*",
                "h3/vae/decoder.ncnn.*",
                "h3/audio_vae/decoder.ncnn.*",
                "h3/transformer/fl2va/transformer-core.ncnn.*",
                "h3/transformer/fl2va/fixed-build/modulations.ncnn.*",
                "h3/transformer/fl2va/fixed-modulations-bf16-steps50-none.bin",
            ],
            Self::Fl2va => &[
                "h3/vision/*",
                "h3/vae/encoder_spatial.ncnn.*",
                "h3/transformer/fl2va/fixed-modulations-bf16-steps50-video.bin",
            ],
            Self::Ref2va => &[
                "h3/vision/*",
                "h3/vae/encoder_spatial.ncnn.*",
                "h3/audio_vae/encoder.ncnn.*",
                "h3/transformer/ref2va/transformer-core.ncnn.*",
                "h3/transformer/ref2va/fixed-build/modulations.ncnn.*",
                "h3/transformer/ref2va/fixed-modulations-bf16-steps50-both.bin",
            ],
            Self::Full => &["h3/*"],
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub ready: BTreeMap<String, bool>,
    pub missing: Vec<String>,
}

fn marker_ok(model_dir: &Path, marker: &str) -> bool {
    let path = model_dir.join(marker);
    if marker.contains('.') && !marker.ends_with('/') {
        return path.is_file();
    }
    path.is_dir()
        && fs::read_dir(&path)
            .map(|mut it| it.next().is_some())
            .unwrap_or(false)
}

pub fn inspect_models(model_dir: &str) -> ModelStatus {
    let root = Path::new(model_dir);
    let mut missing = Vec::new();

    let t2va_markers = [
        "h3/processor",
        "h3/text_encoder",
        "h3/vae",
        "h3/audio_vae",
        "h3/transformer/fl2va/transformer-core.ncnn.param",
        "h3/transformer/fl2va/fixed-modulations-bf16-steps50-none.bin",
    ];
    let fl2va_markers = [
        "h3/vision",
        "h3/vae/encoder_spatial.ncnn.param",
        "h3/transformer/fl2va/fixed-modulations-bf16-steps50-video.bin",
    ];
    let ref2va_markers = [
        "h3/vision",
        "h3/audio_vae/encoder.ncnn.param",
        "h3/transformer/ref2va/transformer-core.ncnn.param",
        "h3/transformer/ref2va/fixed-modulations-bf16-steps50-both.bin",
    ];

    let t2va_ok = t2va_markers.iter().all(|m| {
        let ok = marker_ok(root, m);
        if !ok {
            missing.push((*m).to_string());
        }
        ok
    });
    let fl2va_ok = t2va_ok
        && fl2va_markers.iter().all(|m| {
            let ok = marker_ok(root, m);
            if !ok {
                missing.push((*m).to_string());
            }
            ok
        });
    let ref2va_ok = t2va_ok
        && ref2va_markers.iter().all(|m| {
            let ok = marker_ok(root, m);
            if !ok {
                missing.push((*m).to_string());
            }
            ok
        });

    let mut ready = BTreeMap::new();
    ready.insert("t2va".to_string(), t2va_ok);
    ready.insert("fl2va".to_string(), fl2va_ok);
    ready.insert("ref2va".to_string(), ref2va_ok);
    ready.insert("full".to_string(), fl2va_ok && ref2va_ok);

    missing.sort();
    missing.dedup();
    ModelStatus { ready, missing }
}

pub fn build_hf_args(pack: ModelPack, model_dir: &str) -> Vec<String> {
    let mut args = vec![
        "download".to_string(),
        "nihui-szyl/h3-ncnn".to_string(),
        "--local-dir".to_string(),
        model_dir.to_string(),
    ];
    for include in pack.includes() {
        args.push("--include".to_string());
        args.push((*include).to_string());
    }
    args
}

pub async fn download_models<F>(
    pack: ModelPack,
    model_dir: &str,
    hf_endpoint: &str,
    mut on_log: F,
) -> AppResult<()>
where
    F: FnMut(String),
{
    fs::create_dir_all(model_dir)?;
    let args = build_hf_args(pack, model_dir);
    on_log(format!("使用命令：hf {}", args.join(" ")));
    on_log(format!("HF endpoint：{hf_endpoint}"));
    on_log("模型体积很大。国内可把 Endpoint 改成 https://hf-mirror.com".to_string());
    run_hf(&args, hf_endpoint, on_log).await
}

pub async fn run_hf<F>(args: &[String], hf_endpoint: &str, mut on_log: F) -> AppResult<()>
where
    F: FnMut(String),
{
    let mut command = Command::new("hf");
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env("HF_ENDPOINT", hf_endpoint)
        .env("HUGGINGFACE_HUB_ENDPOINT", hf_endpoint);

    let mut child = command.spawn().map_err(|err| {
        AppError::from(format!(
            "无法启动 hf CLI：{err}。请先安装：pip install -U \"huggingface_hub[cli]\""
        ))
    })?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::from("missing stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::from("missing stderr"))?;

    let mut stdout_lines = BufReader::new(stdout).lines();
    let mut stderr_lines = BufReader::new(stderr).lines();

    loop {
        tokio::select! {
            line = stdout_lines.next_line() => {
                match line? {
                    Some(text) if !text.is_empty() => on_log(text),
                    Some(_) => {}
                    None => break,
                }
            }
            line = stderr_lines.next_line() => {
                match line? {
                    Some(text) if !text.is_empty() => on_log(text),
                    Some(_) => {}
                    None => {}
                }
            }
        }
    }

    while let Some(text) = stderr_lines.next_line().await? {
        if !text.is_empty() {
            on_log(text);
        }
    }

    let status = child.wait().await?;
    if status.success() {
        Ok(())
    } else {
        Err(AppError::from(format!(
            "下载退出码 {}",
            status.code().unwrap_or(-1)
        )))
    }
}

pub fn model_root_ready(model_dir: &str) -> bool {
    PathBuf::from(model_dir).join("h3").is_dir()
}
