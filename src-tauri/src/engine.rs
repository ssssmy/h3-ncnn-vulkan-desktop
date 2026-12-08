//! Download and locate the upstream `h3-ncnn-vulkan` executable.

use std::fs::{self, File};
use std::io::{copy, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use zip::ZipArchive;

use crate::error::AppResult;

pub const RELEASE_TAG: &str = "20261205";
const RELEASE_ASSET: &str = "h3-ncnn-vulkan-20261205-windows.zip";

pub fn release_url() -> String {
    format!(
        "https://github.com/nihui/h3-ncnn-vulkan/releases/download/{RELEASE_TAG}/{RELEASE_ASSET}"
    )
}

pub fn find_engine_exe(engine_dir: &str) -> Option<PathBuf> {
    let direct = Path::new(engine_dir).join("h3-ncnn-vulkan.exe");
    if direct.is_file() {
        return Some(direct);
    }

    let Ok(entries) = fs::read_dir(engine_dir) else {
        return None;
    };

    for entry in entries.flatten() {
        let nested = entry.path().join("h3-ncnn-vulkan.exe");
        if nested.is_file() {
            return Some(nested);
        }
    }
    None
}

pub fn download_engine<F>(engine_dir: &str, mut on_log: F) -> AppResult<PathBuf>
where
    F: FnMut(String),
{
    fs::create_dir_all(engine_dir)?;
    let url = release_url();
    on_log(format!("开始下载引擎：{url}"));

    let client = reqwest::blocking::Client::builder()
        .user_agent("H3-Studio/0.1 (+https://github.com/ssssmy/h3-ncnn-vulkan-desktop)")
        .build()
        .context("build HTTP client")?;

    let mut response = client
        .get(&url)
        .send()
        .with_context(|| format!("request {url}"))?
        .error_for_status()
        .with_context(|| format!("download {url}"))?;

    let total = response.content_length().unwrap_or(0);
    let zip_path = Path::new(engine_dir).join(RELEASE_ASSET);
    let mut file = File::create(&zip_path)?;

    let mut received: u64 = 0;
    let mut last_pct: i64 = -1;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = {
            use std::io::Read;
            response.read(&mut buffer)?
        };
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])?;
        received += n as u64;
        if let Some(pct) = received.saturating_mul(100).checked_div(total) {
            let pct = pct as i64;
            if pct != last_pct && pct % 5 == 0 {
                last_pct = pct;
                on_log(format!("引擎下载进度 {pct}%"));
            }
        }
    }
    file.flush()?;
    on_log("引擎压缩包下载完成，开始解压…".to_string());

    let extract_dir = Path::new(engine_dir).join(format!("_extract_{}", timestamp()));
    fs::create_dir_all(&extract_dir)?;
    extract_zip(&zip_path, &extract_dir)?;

    let extracted = find_engine_exe(extract_dir.to_string_lossy().as_ref())
        .ok_or_else(|| anyhow!("解压后未找到 h3-ncnn-vulkan.exe"))?;
    let package_root = extracted
        .parent()
        .ok_or_else(|| anyhow!("invalid extracted engine path"))?;

    for entry in fs::read_dir(package_root)? {
        let entry = entry?;
        let from = entry.path();
        let name = entry.file_name();
        let to = Path::new(engine_dir).join(name);
        if to.exists() {
            if to.is_dir() {
                fs::remove_dir_all(&to)?;
            } else {
                fs::remove_file(&to)?;
            }
        }
        fs::rename(&from, &to)?;
    }

    let _ = fs::remove_dir_all(&extract_dir);
    let _ = fs::remove_file(&zip_path);

    let exe = find_engine_exe(engine_dir).ok_or_else(|| anyhow!("引擎安装后仍未找到可执行文件"))?;
    on_log(format!("引擎已就绪：{}", exe.display()));
    Ok(exe)
}

fn extract_zip(zip_path: &Path, target: &Path) -> AppResult<()> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let out_path = match file.enclosed_name() {
            Some(path) => target.join(path),
            None => continue,
        };
        if file.name().ends_with('/') {
            fs::create_dir_all(&out_path)?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut outfile = File::create(&out_path)?;
        copy(&mut file, &mut outfile)?;
    }
    Ok(())
}

fn timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
