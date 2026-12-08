//! Discover LoRA / adapter files and suggest sampling presets.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::AppResult;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub suggested_steps: Option<u32>,
    pub note: String,
}

/// Infer a beginner-friendly `-l` value from well-known adapter names.
///
/// Upstream `-l` counts scheduler points including the final zero, so a 4-step
/// sampler usually wants `-l 5`.
pub fn suggest_steps(path: &str) -> (Option<u32>, String) {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    let file = Path::new(&lower)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let parent = Path::new(&lower)
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let haystack = format!("{parent}/{file}");

    if haystack.contains("pi_h3_4step")
        || haystack.contains("pi-h3-4step")
        || haystack.contains("pi_h3_4")
    {
        return (
            Some(5),
            "检测到 pi-H3 4-step：自动建议步数 5（4 次 DiT forward）".to_string(),
        );
    }
    if haystack.contains("pi_h3_2step")
        || haystack.contains("pi-h3-2step")
        || haystack.contains("pi_h3_2")
    {
        return (
            Some(3),
            "检测到 pi-H3 2-step：自动建议步数 3（2 次 DiT forward）".to_string(),
        );
    }
    if haystack.contains("orbit") || haystack.contains("flf2v_lora") {
        return (
            Some(29),
            "检测到 Orbit 类 FL2VA adapter：自动建议步数 29".to_string(),
        );
    }
    let larry_turbo = (haystack.contains("larry") && haystack.contains("turbo"))
        || haystack.contains("minimax_h3_turbo");
    if larry_turbo {
        if haystack.contains("v4") || haystack.contains("6step") || haystack.contains("6_step") {
            return (
                Some(7),
                "检测到 Larry Turbo V4：自动建议步数 7（6 次 DiT forward）".to_string(),
            );
        }
        return (
            Some(5),
            "检测到 Larry Turbo：自动建议步数 5（4 次 DiT forward）".to_string(),
        );
    }
    if haystack.contains("flex") && haystack.contains("turbo") {
        if haystack.contains("8") {
            return (
                Some(9),
                "检测到 Pika Flex Turbo 8-step：建议步数 9".to_string(),
            );
        }
        if haystack.contains("4") {
            return (
                Some(5),
                "检测到 Pika Flex Turbo 4-step：建议步数 5".to_string(),
            );
        }
        if haystack.contains("2") {
            return (
                Some(3),
                "检测到 Pika Flex Turbo 2-step：建议步数 3".to_string(),
            );
        }
    }

    (
        None,
        "未识别到专用采样预设，请按 adapter 说明手动设置步数".to_string(),
    )
}

fn push_safetensors(dir: &Path, root: &Path, out: &mut Vec<LoraItem>) -> AppResult<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            push_safetensors(&path, root, out)?;
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".safetensors") {
            continue;
        }

        let rel = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| name.to_string());
        let abs = path.to_string_lossy().to_string();
        let (suggested_steps, note) = suggest_steps(&abs);
        let display = if rel.is_empty() {
            name.to_string()
        } else {
            rel.replace('\\', "/")
        };

        out.push(LoraItem {
            id: abs.clone(),
            name: display,
            path: abs,
            suggested_steps,
            note,
        });
    }
    Ok(())
}

pub fn list_loras(lora_dir: &str) -> AppResult<Vec<LoraItem>> {
    let root = PathBuf::from(lora_dir);
    let mut items = Vec::new();
    if root.is_dir() {
        push_safetensors(&root, &root, &mut items)?;
    }
    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    Ok(items)
}

struct LoraDownload {
    id: &'static str,
    repo: &'static str,
    includes: &'static [&'static str],
    /// Extra files from `nihui-szyl/h3-ncnn`, written into the model directory.
    model_includes: &'static [&'static str],
}

const LORA_DOWNLOADS: &[LoraDownload] = &[
    LoraDownload {
        id: "pi-h3-4step",
        repo: "Lakonik/pi-H3",
        includes: &["pi_h3_4step_adapter/*"],
        model_includes: &["h3/transformer/pi-h3.safetensors"],
    },
    LoraDownload {
        id: "pi-h3-2step",
        repo: "Lakonik/pi-H3",
        includes: &["pi_h3_2step_adapter/*"],
        model_includes: &["h3/transformer/pi-h3.safetensors"],
    },
    LoraDownload {
        id: "orbit",
        repo: "pablodawson/MiniMax-H3-360-Orbit-LoRA",
        includes: &["minimax_h3_flf2v_lora_v1.safetensors"],
        model_includes: &[],
    },
    LoraDownload {
        id: "larry-turbo-v4",
        repo: "larryvrh/MiniMax-H3-Turbo-Lora",
        includes: &["minimax_h3_turbo_v4_step600.safetensors"],
        model_includes: &[],
    },
    LoraDownload {
        id: "larry-turbo-4step",
        repo: "larryvrh/MiniMax-H3-Turbo-Lora",
        includes: &["minimax_h3_turbo_4step.safetensors"],
        model_includes: &[],
    },
    LoraDownload {
        id: "pika-flex-4step-fl2va",
        repo: "Pika-Labs/Pika-H3-Flex-Turbo-LoRA",
        includes: &["pika_h3_flex_turbo_4step_fl2va.safetensors"],
        model_includes: &[],
    },
    LoraDownload {
        id: "character-swap-v1-5",
        repo: "akatz-ai/MiniMax-H3-Character-Swap-LoRA",
        includes: &["h3_character_swap_v1.5.safetensors"],
        model_includes: &[],
    },
    LoraDownload {
        id: "fight-flow-v2",
        repo: "JOKER141/H3-Fight-Flow-Fight-Interaction-LoRA",
        includes: &["H3_Fight_Flow_V2.safetensors"],
        model_includes: &[],
    },
];

fn find_download(id: &str) -> AppResult<&'static LoraDownload> {
    LORA_DOWNLOADS
        .iter()
        .find(|pack| pack.id == id)
        .ok_or_else(|| crate::error::AppError::from(format!("未知的 LoRA：{id}")))
}

fn hf_download_args(repo: &str, local_dir: &str, includes: &[&str]) -> Vec<String> {
    let mut args = vec![
        "download".to_string(),
        repo.to_string(),
        "--local-dir".to_string(),
        local_dir.to_string(),
    ];
    for include in includes {
        args.push("--include".to_string());
        args.push((*include).to_string());
    }
    args
}

pub async fn download_lora<F>(
    id: &str,
    lora_dir: &str,
    model_dir: &str,
    hf_endpoint: &str,
    mut on_log: F,
) -> AppResult<()>
where
    F: FnMut(String),
{
    let pack = find_download(id)?;
    fs::create_dir_all(lora_dir)?;
    let args = hf_download_args(pack.repo, lora_dir, pack.includes);
    on_log(format!("使用命令：hf {}", args.join(" ")));
    on_log(format!("HF endpoint：{hf_endpoint}"));
    on_log("文件会保持上游文件名，方便自动识别步数。".to_string());
    crate::models::run_hf(&args, hf_endpoint, &mut on_log).await?;

    if !pack.model_includes.is_empty() {
        fs::create_dir_all(model_dir)?;
        let model_args = hf_download_args("nihui-szyl/h3-ncnn", model_dir, pack.model_includes);
        on_log("pi-H3 还需要模型目录里的 pi-h3.safetensors".to_string());
        on_log(format!("使用命令：hf {}", model_args.join(" ")));
        crate::models::run_hf(&model_args, hf_endpoint, &mut on_log).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{find_download, suggest_steps};

    #[test]
    fn suggests_steps_for_published_filenames() {
        let (steps, _) =
            suggest_steps("loras/pi_h3_4step_adapter/diffusion_pytorch_model.safetensors");
        assert_eq!(steps, Some(5));
        let (steps, _) =
            suggest_steps("loras/pi_h3_2step_adapter/diffusion_pytorch_model.safetensors");
        assert_eq!(steps, Some(3));
        let (steps, _) = suggest_steps("loras/minimax_h3_flf2v_lora_v1.safetensors");
        assert_eq!(steps, Some(29));
        let (steps, _) = suggest_steps("loras/minimax_h3_turbo_v4_step600.safetensors");
        assert_eq!(steps, Some(7));
        let (steps, _) = suggest_steps("loras/minimax_h3_turbo_4step.safetensors");
        assert_eq!(steps, Some(5));
        let (steps, _) = suggest_steps("loras/pika_h3_flex_turbo_4step_fl2va.safetensors");
        assert_eq!(steps, Some(5));
        let (steps, _) = suggest_steps("loras/h3_character_swap_v1.5.safetensors");
        assert_eq!(steps, None);
    }

    #[test]
    fn pi_h3_download_keeps_folder_and_shared_weight() {
        let pack = find_download("pi-h3-4step").unwrap();
        assert_eq!(pack.repo, "Lakonik/pi-H3");
        assert_eq!(pack.includes, ["pi_h3_4step_adapter/*"]);
        assert_eq!(pack.model_includes, ["h3/transformer/pi-h3.safetensors"]);
        assert!(find_download("missing").is_err());
    }
}
