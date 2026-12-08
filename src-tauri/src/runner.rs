//! Spawn and supervise `h3-ncnn-vulkan` generation jobs.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::engine::find_engine_exe;
use crate::error::{AppError, AppResult};
use crate::models::model_root_ready;
use crate::settings::AppSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Workflow {
    T2va,
    Fl2va,
    Ref2va,
}

impl Workflow {
    fn as_str(&self) -> &'static str {
        match self {
            Self::T2va => "t2va",
            Self::Fl2va => "fl2va",
            Self::Ref2va => "ref2va",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraSpec {
    pub path: String,
    #[serde(default = "default_lora_scale")]
    pub scale: f32,
}

fn default_lora_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateRequest {
    pub workflow: Workflow,
    pub prompt: String,
    pub prompts: Option<Vec<String>>,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub steps: u32,
    pub seed: i64,
    pub rough_mode: u8,
    pub output_name: String,
    pub images: Vec<String>,
    #[serde(default)]
    pub last_image: String,
    #[serde(default)]
    pub reference_audio: Option<String>,
    #[serde(default)]
    pub reference_video: Option<String>,
    #[serde(default)]
    pub reference_audios: Vec<String>,
    #[serde(default)]
    pub reference_videos: Vec<String>,
    #[serde(default)]
    pub reference_short_edge: u32,
    #[serde(default)]
    pub reference_video_short_edge: u32,
    #[serde(default)]
    pub segment_frames: Vec<u32>,
    #[serde(default)]
    pub kv_cache_mi_b: u32,
    #[serde(default)]
    pub bake_modulations: String,
    #[serde(default)]
    pub loras: Vec<LoraSpec>,
    pub ram_budget_mi_b: u32,
    pub vram_budget_mi_b: u32,
    pub estimate_only: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum JobEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        command: String,
        cwd: String,
        output_path: String,
    },
    Log {
        line: String,
    },
    #[serde(rename_all = "camelCase")]
    Exit {
        code: Option<i32>,
        output_path: String,
    },
    Error {
        message: String,
    },
}

#[derive(Default)]
pub struct JobState {
    pub running: AtomicBool,
    pub child_id: Mutex<Option<u32>>,
}

async fn read_lossy_line<R>(reader: &mut R) -> std::io::Result<Option<String>>
where
    R: AsyncBufRead + Unpin,
{
    let mut buf = Vec::new();
    let n = reader.read_until(b'\n', &mut buf).await?;
    if n == 0 {
        return Ok(None);
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn sanitize_output_name(name: &str) -> String {
    let trimmed = name.trim();
    let base = if trimmed.is_empty() {
        "output"
    } else {
        trimmed
    };
    let safe: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let lower = safe.to_ascii_lowercase();
    if lower.ends_with(".webm") || lower.ends_with(".mkv") {
        safe
    } else {
        format!("{safe}.webm")
    }
}

fn nonempty(values: &[String]) -> Vec<&str> {
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect()
}

fn is_pi_h3(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    lower.contains("pi_h3") || lower.contains("pi-h3")
}

fn frame_count_ok(frames: u32) -> bool {
    // h3_config.h: clips are 17 frames with a 5-frame tail, max 345.
    frames > 5 && frames <= 345
}

pub fn validate_request(req: &GenerateRequest) -> AppResult<()> {
    let fail = |message: &str| Err(AppError::from(message));
    if req.steps < 2 || req.steps > 1000 {
        return fail("步数要在 2 到 1000 之间。");
    }
    if req.rough_mode > 3 {
        return fail("粗糙模式只能是 0 到 3。");
    }
    if !(32..=4096).contains(&req.width)
        || !(32..=4096).contains(&req.height)
        || req.width % 32 != 0
        || req.height % 32 != 0
    {
        return fail("宽和高必须是 32 到 4096 之间的 32 倍数。");
    }

    let baking = matches!(
        req.bake_modulations.as_str(),
        "none" | "video" | "audio" | "both"
    );
    if !req.bake_modulations.is_empty() && !baking {
        return fail("调制表类型无效。");
    }
    let images = nonempty(&req.images);
    let audios = nonempty(&req.reference_audios);
    let videos = nonempty(&req.reference_videos);
    let last_image = !req.last_image.trim().is_empty();
    if baking
        && (req.rough_mode != 0
            || !images.is_empty()
            || !audios.is_empty()
            || !videos.is_empty()
            || last_image
            || req.segment_frames.len() > 1
            || req.prompts.as_ref().is_some_and(|items| items.len() > 1))
    {
        return fail("预计算调制表不能带图片、音视频、最后一帧，粗糙模式也必须是 0。");
    }

    let pi_loras: Vec<_> = req
        .loras
        .iter()
        .filter(|lora| !lora.path.trim().is_empty() && is_pi_h3(&lora.path))
        .collect();
    if pi_loras.len() > 1 {
        return fail("不能同时使用两个 pi-H3。");
    }
    if !pi_loras.is_empty() && matches!(req.workflow, Workflow::Ref2va) {
        return fail("pi-H3 只能用于文生视频或首尾帧。");
    }
    if pi_loras.iter().any(|lora| (lora.scale - 1.0).abs() > 0.001) {
        return fail("pi-H3 的强度必须是 1。");
    }

    if !baking {
        let prompts_empty = match &req.prompts {
            Some(items) => items.iter().all(|item| item.trim().is_empty()),
            None => true,
        };
        if req.prompt.trim().is_empty() && prompts_empty {
            return fail("请先填写提示词。");
        }
        match req.workflow {
            Workflow::T2va => {
                if !images.is_empty() || !audios.is_empty() || !videos.is_empty() || last_image {
                    return fail("文生视频不能带图片或参考素材。");
                }
                if req.segment_frames.len() > 1
                    || req.prompts.as_ref().is_some_and(|items| items.len() > 1)
                {
                    return fail("只有多关键帧的首尾帧可以重复提示词和帧数。");
                }
            }
            Workflow::Fl2va => {
                if audios.len() > 1 || !videos.is_empty() {
                    return fail("首尾帧只能有一条参考音频，不能带参考视频。");
                }
                let keyframes = images.len() + usize::from(last_image);
                if keyframes == 0 && audios.is_empty() {
                    return fail("首尾帧至少要一张关键帧、最后一帧，或一条参考音频。");
                }
                if keyframes > 2 {
                    let expected = keyframes - 1;
                    if req.segment_frames.len() != expected {
                        return fail("三张及以上关键帧时，帧数个数必须等于关键帧数减 1。");
                    }
                    if let Some(prompts) = &req.prompts {
                        let count = prompts
                            .iter()
                            .filter(|item| !item.trim().is_empty())
                            .count();
                        if count != 1 && count != expected {
                            return fail("多段首尾帧要么共用一条提示词，要么每段一条。");
                        }
                    }
                } else if req.segment_frames.len() > 1
                    || req.prompts.as_ref().is_some_and(|items| items.len() > 1)
                {
                    return fail("两张及以下关键帧只能有一条提示词和一条帧数。");
                }
            }
            Workflow::Ref2va => {
                if last_image {
                    return fail("参考生成不能带最后一帧。");
                }
                if images.is_empty() && audios.is_empty() && videos.is_empty() {
                    return fail("参考生成至少要一张图、一段视频或一条音频。");
                }
                if images.len() > 9 || videos.len() > 3 || audios.len() > 3 {
                    return fail("参考生成最多 9 张图、3 段视频和 3 条音频。");
                }
                if req.segment_frames.len() > 1
                    || req.prompts.as_ref().is_some_and(|items| items.len() > 1)
                {
                    return fail("只有多关键帧的首尾帧可以重复提示词和帧数。");
                }
            }
        }
    }

    let frames = if req.segment_frames.is_empty() {
        vec![req.frames]
    } else {
        req.segment_frames.clone()
    };
    if frames.iter().any(|count| !frame_count_ok(*count)) {
        return fail("每段帧数要大于 5，并且不超过 345。");
    }
    if req.reference_short_edge > 0 && !(32..=4096).contains(&req.reference_short_edge) {
        return fail("参考图短边要在 32 到 4096 之间。");
    }
    if req.reference_video_short_edge > 0 && !(32..=768).contains(&req.reference_video_short_edge) {
        return fail("参考视频短边要在 32 到 768 之间。");
    }
    Ok(())
}

pub fn build_args(req: &GenerateRequest, settings: &AppSettings) -> (Vec<String>, PathBuf) {
    let output_path = Path::new(&settings.output_dir).join(sanitize_output_name(&req.output_name));
    let mut args = vec![
        "-t".to_string(),
        req.workflow.as_str().to_string(),
        "-m".to_string(),
        Path::new(&settings.model_dir)
            .join("h3")
            .to_string_lossy()
            .to_string(),
    ];

    let prompts = req
        .prompts
        .clone()
        .filter(|items| !items.is_empty())
        .unwrap_or_else(|| vec![req.prompt.clone()]);
    for prompt in prompts {
        let text = prompt.trim();
        if !text.is_empty() {
            args.push("-p".to_string());
            args.push(text.to_string());
        }
    }

    args.push("-s".to_string());
    args.push(format!("{},{}", req.width, req.height));
    let frame_counts = if req.segment_frames.is_empty() {
        vec![req.frames]
    } else {
        req.segment_frames.clone()
    };
    for count in frame_counts {
        args.push("-f".to_string());
        args.push(count.to_string());
    }
    args.push("-l".to_string());
    args.push(req.steps.to_string());
    args.push("-r".to_string());
    args.push(req.seed.to_string());
    args.push("--rough-mode".to_string());
    args.push(req.rough_mode.to_string());
    args.push("-o".to_string());
    args.push(output_path.to_string_lossy().to_string());

    if settings.preferred_gpu >= 0 {
        args.push("-g".to_string());
        args.push(settings.preferred_gpu.to_string());
    }

    for image in &req.images {
        if !image.trim().is_empty() {
            args.push("-i".to_string());
            args.push(image.clone());
        }
    }
    if !req.last_image.trim().is_empty() {
        args.push("--last-image".to_string());
        args.push(req.last_image.trim().to_string());
    }
    let mut audios = req.reference_audios.clone();
    if let Some(audio) = &req.reference_audio {
        audios.insert(0, audio.clone());
    }
    for audio in audios {
        if !audio.trim().is_empty() {
            args.push("--reference-audio".to_string());
            args.push(audio);
        }
    }
    let mut videos = req.reference_videos.clone();
    if let Some(video) = &req.reference_video {
        videos.insert(0, video.clone());
    }
    for video in videos {
        if !video.trim().is_empty() {
            args.push("--reference-video".to_string());
            args.push(video);
        }
    }
    if req.reference_short_edge > 0 {
        args.push("--reference-short-edge".to_string());
        args.push(req.reference_short_edge.to_string());
    }
    if req.reference_video_short_edge > 0 {
        args.push("--reference-video-short-edge".to_string());
        args.push(req.reference_video_short_edge.to_string());
    }

    let mut lora_scales: Vec<String> = Vec::new();
    for lora in &req.loras {
        let path = lora.path.trim();
        if path.is_empty() {
            continue;
        }
        args.push("--lora".to_string());
        args.push(path.to_string());
        lora_scales.push(lora.scale.to_string());
    }
    for scale in lora_scales {
        args.push("--lora-scale".to_string());
        args.push(scale);
    }

    if req.ram_budget_mi_b > 0 {
        args.push("--ram-budget".to_string());
        args.push(req.ram_budget_mi_b.to_string());
    }
    if req.vram_budget_mi_b > 0 {
        args.push("--vram-budget".to_string());
        args.push(req.vram_budget_mi_b.to_string());
    }
    if req.kv_cache_mi_b > 0 {
        args.push("--kv-cache-mib".to_string());
        args.push(req.kv_cache_mi_b.to_string());
    }
    if matches!(
        req.bake_modulations.as_str(),
        "none" | "video" | "audio" | "both"
    ) {
        args.push("--bake-modulations".to_string());
        args.push(req.bake_modulations.clone());
    }
    if req.estimate_only {
        args.push("--estimate-memory".to_string());
    }

    (args, output_path)
}

pub async fn start_generation<F>(
    state: Arc<JobState>,
    req: GenerateRequest,
    settings: AppSettings,
    mut emit: F,
) -> AppResult<()>
where
    F: FnMut(JobEvent) + Send + 'static,
{
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(AppError::from("已有任务在运行，请先停止。"));
    }

    let exe = match find_engine_exe(&settings.engine_dir) {
        Some(path) => path,
        None => {
            state.running.store(false, Ordering::SeqCst);
            return Err(AppError::from(
                "未找到引擎，请先在设置页下载或指定引擎目录。",
            ));
        }
    };

    if !model_root_ready(&settings.model_dir) {
        state.running.store(false, Ordering::SeqCst);
        return Err(AppError::from(
            "未找到 models/h3，请先下载模型或选择正确的模型目录。",
        ));
    }
    if let Err(err) = validate_request(&req) {
        state.running.store(false, Ordering::SeqCst);
        return Err(err);
    }

    let _ = std::fs::create_dir_all(&settings.output_dir);
    let _ = std::fs::create_dir_all(&settings.weight_tmp_dir);

    let (args, output_path) = build_args(&req, &settings);
    let command = format!(
        "\"{}\" {}",
        exe.display(),
        args.iter()
            .map(|a| {
                if a.contains(char::is_whitespace) {
                    format!("\"{a}\"")
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    );

    emit(JobEvent::Started {
        command,
        cwd: settings.engine_dir.clone(),
        output_path: output_path.to_string_lossy().to_string(),
    });

    let mut child = match Command::new(&exe)
        .args(&args)
        .current_dir(&settings.engine_dir)
        .env("H3_WEIGHT_TMPDIR", &settings.weight_tmp_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            state.running.store(false, Ordering::SeqCst);
            return Err(AppError::from(err.to_string()));
        }
    };

    if let Some(id) = child.id() {
        *state.child_id.lock().await = Some(id);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let mut stdout_lines = stdout.map(BufReader::new);
    let mut stderr_lines = stderr.map(BufReader::new);

    loop {
        tokio::select! {
            line = async {
                match stdout_lines.as_mut() {
                    Some(lines) => read_lossy_line(lines).await,
                    None => Ok(None),
                }
            } => {
                match line {
                    Ok(Some(text)) if !text.is_empty() => emit(JobEvent::Log { line: text }),
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(err) => {
                        emit(JobEvent::Error { message: err.to_string() });
                        break;
                    }
                }
            }
            line = async {
                match stderr_lines.as_mut() {
                    Some(lines) => read_lossy_line(lines).await,
                    None => Ok(None),
                }
            } => {
                match line {
                    Ok(Some(text)) if !text.is_empty() => emit(JobEvent::Log { line: text }),
                    Ok(Some(_)) | Ok(None) => {}
                    Err(err) => emit(JobEvent::Error { message: err.to_string() }),
                }
            }
        }
    }

    if let Some(lines) = stderr_lines.as_mut() {
        while let Ok(Some(text)) = read_lossy_line(lines).await {
            if !text.is_empty() {
                emit(JobEvent::Log { line: text });
            }
        }
    }

    let status = child.wait().await;
    *state.child_id.lock().await = None;
    state.running.store(false, Ordering::SeqCst);

    match status {
        Ok(code) => {
            emit(JobEvent::Exit {
                code: code.code(),
                output_path: output_path.to_string_lossy().to_string(),
            });
            Ok(())
        }
        Err(err) => {
            emit(JobEvent::Error {
                message: err.to_string(),
            });
            Err(AppError::from(err.to_string()))
        }
    }
}

pub async fn stop_generation(state: Arc<JobState>) -> bool {
    let pid = { state.child_id.lock().await.take() };
    state.running.store(false, Ordering::SeqCst);
    if let Some(pid) = pid {
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .status()
                .await;
            return true;
        }
        #[cfg(not(windows))]
        {
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status()
                .await;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{
        build_args, read_lossy_line, validate_request, GenerateRequest, LoraSpec, Workflow,
    };
    use crate::settings::AppSettings;
    use std::path::PathBuf;
    use tokio::io::BufReader;

    fn sample_request(vram: u32) -> GenerateRequest {
        GenerateRequest {
            workflow: Workflow::T2va,
            prompt: "teapot".to_string(),
            prompts: None,
            width: 384,
            height: 256,
            frames: 56,
            steps: 5,
            seed: 42,
            rough_mode: 0,
            output_name: "teapot.webm".to_string(),
            images: Vec::new(),
            last_image: String::new(),
            reference_audio: None,
            reference_video: None,
            reference_audios: Vec::new(),
            reference_videos: Vec::new(),
            reference_short_edge: 0,
            reference_video_short_edge: 0,
            segment_frames: Vec::new(),
            kv_cache_mi_b: 0,
            bake_modulations: String::new(),
            loras: Vec::new(),
            ram_budget_mi_b: 0,
            vram_budget_mi_b: vram,
            estimate_only: false,
        }
    }

    #[test]
    fn forwards_explicit_vram_budget() {
        let settings = AppSettings::with_work_dir(PathBuf::from("C:/AI/h3-ncnn-vulkan"));
        let (args, _) = build_args(&sample_request(4096), &settings);
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--vram-budget" && pair[1] == "4096"));
        let (auto, _) = build_args(&sample_request(0), &settings);
        assert!(!auto.iter().any(|arg| arg == "--vram-budget"));
    }

    #[test]
    fn forwards_segments_references_and_advanced_flags() {
        let mut settings = AppSettings::with_work_dir(PathBuf::from("C:/AI/h3-ncnn-vulkan"));
        settings.preferred_gpu = 0;
        let mut req = sample_request(4096);
        req.prompts = Some(vec!["one".to_string(), "two".to_string()]);
        req.segment_frames = vec![56, 73];
        req.last_image = "last.png".to_string();
        req.reference_audios = vec!["tone.wav".to_string()];
        req.reference_videos = vec!["clip.webm".to_string()];
        req.reference_short_edge = 1024;
        req.reference_video_short_edge = 512;
        req.kv_cache_mi_b = 2048;
        req.bake_modulations = "video".to_string();
        req.loras = vec![LoraSpec {
            path: "a.safetensors".to_string(),
            scale: 0.5,
        }];
        let (args, _) = build_args(&req, &settings);
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "-p" && pair[1] == "one"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "-p" && pair[1] == "two"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "-f" && pair[1] == "73"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--last-image" && pair[1] == "last.png"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--reference-audio" && pair[1] == "tone.wav"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--reference-video" && pair[1] == "clip.webm"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--reference-short-edge" && pair[1] == "1024"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--reference-video-short-edge" && pair[1] == "512"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--kv-cache-mib" && pair[1] == "2048"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--bake-modulations" && pair[1] == "video"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "--lora-scale" && pair[1] == "0.5"));
        assert!(args
            .windows(2)
            .any(|pair| pair[0] == "-g" && pair[1] == "0"));
        let (auto_gpu, _) = build_args(&req, &AppSettings::with_work_dir(PathBuf::from("C:/AI")));
        assert!(!auto_gpu.iter().any(|arg| arg == "-g"));
    }

    #[test]
    fn rejects_requests_the_engine_would_refuse() {
        let mut req = sample_request(4096);
        assert!(validate_request(&req).is_ok());

        req.steps = 1;
        assert!(validate_request(&req).is_err());
        req.steps = 5;

        req.frames = 4;
        assert!(validate_request(&req).is_err());
        req.frames = 56;

        req.workflow = Workflow::Fl2va;
        assert!(validate_request(&req).is_err());
        req.images = vec!["a.png".to_string(), "b.png".to_string()];
        req.segment_frames = vec![56, 73];
        assert!(validate_request(&req).is_err());
        req.segment_frames.clear();
        assert!(validate_request(&req).is_ok());
        req.images.push("c.png".to_string());
        assert!(validate_request(&req).is_err());
        req.segment_frames = vec![56, 73];
        assert!(validate_request(&req).is_ok());

        req.workflow = Workflow::Ref2va;
        req.images.clear();
        req.segment_frames.clear();
        req.reference_videos = vec!["clip.webm".to_string()];
        req.reference_video_short_edge = 1024;
        assert!(validate_request(&req).is_err());
        req.reference_video_short_edge = 768;
        req.loras = vec![LoraSpec {
            path: "pi_h3_4step_adapter/diffusion_pytorch_model.safetensors".to_string(),
            scale: 1.0,
        }];
        assert!(validate_request(&req).is_err());
        req.workflow = Workflow::T2va;
        req.reference_videos.clear();
        req.loras[0].scale = 0.5;
        assert!(validate_request(&req).is_err());

        req.loras.clear();
        req.images = vec!["a.png".to_string()];
        req.bake_modulations = "video".to_string();
        assert!(validate_request(&req).is_err());
        req.images.clear();
        assert!(validate_request(&req).is_ok());
    }

    #[tokio::test]
    async fn log_line_keeps_invalid_utf8() {
        let bytes = b"prompt = \xff\noutput-path = teapot.webm\n";
        let mut reader = BufReader::new(&bytes[..]);
        let first = read_lossy_line(&mut reader).await.unwrap().unwrap();
        let second = read_lossy_line(&mut reader).await.unwrap().unwrap();
        assert!(first.starts_with("prompt = "));
        assert!(first.contains('\u{FFFD}'));
        assert_eq!(second, "output-path = teapot.webm");
    }
}
