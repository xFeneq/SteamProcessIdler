use serde::Deserialize;
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/xFeneq/SteamProcessIdler/releases?per_page=20";
pub const GITHUB_RELEASES_PAGE_URL: &str =
    "https://github.com/xFeneq/SteamProcessIdler/releases";

#[derive(Clone, Debug, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Clone, Debug)]
pub struct ReleaseEntry {
    pub version: String,
    pub title: String,
    pub published_at: String,
    pub body: String,
}

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub changelog: String,
    pub download_url: String,
    pub releases: Vec<ReleaseEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStage {
    Downloading,
    Verifying,
    Restarting,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct UpdateProgress {
    pub stage: UpdateStage,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownSpan {
    Normal(String),
    Bold(String),
    Code(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading(u8, Vec<MarkdownSpan>),
    Bullet(Vec<MarkdownSpan>),
    Paragraph(Vec<MarkdownSpan>),
    Empty,
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim_start_matches('v')
        .trim_start_matches('V')
        .trim()
        .split(['.', '-', '+'])
        .filter_map(|part| part.parse::<u32>().ok())
        .collect()
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let va = parse_version(a);
    let vb = parse_version(b);
    let max_len = va.len().max(vb.len());
    for i in 0..max_len {
        let pa = va.get(i).copied().unwrap_or(0);
        let pb = vb.get(i).copied().unwrap_or(0);
        match pa.cmp(&pb) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    compare_versions(latest, current) == Ordering::Greater
}

pub fn filter_newer_releases(
    releases: &[GitHubRelease],
    current_version: &str,
) -> Vec<GitHubRelease> {
    let mut newer: Vec<GitHubRelease> = releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease && is_newer_version(&r.tag_name, current_version))
        .cloned()
        .collect();
    newer.sort_by(|a, b| compare_versions(&b.tag_name, &a.tag_name));
    newer
}

pub fn check_for_updates() -> Result<Option<UpdateInfo>, String> {
    let current_version = env!("CARGO_PKG_VERSION");
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(15))
        .build();

    let response = agent
        .get(GITHUB_RELEASES_API_URL)
        .set("User-Agent", "SteamProcessIdler")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Failed to fetch GitHub releases: {}", e))?;

    let releases: Vec<GitHubRelease> = response
        .into_json()
        .map_err(|e| format!("Failed to parse GitHub releases JSON: {}", e))?;

    let newer = filter_newer_releases(&releases, current_version);
    if newer.is_empty() {
        return Ok(None);
    }

    let latest = &newer[0];
    let latest_version = latest
        .tag_name
        .trim_start_matches('v')
        .trim_start_matches('V')
        .trim()
        .to_string();

    let download_url = latest
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().ends_with(".exe"))
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| {
            format!(
                "Release v{} does not contain a Windows .exe asset.",
                latest_version
            )
        })?;

    let entries: Vec<ReleaseEntry> = newer
        .iter()
        .map(|r| {
            let ver = r
                .tag_name
                .trim_start_matches('v')
                .trim_start_matches('V')
                .trim()
                .to_string();
            let title = r
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("v{}", ver));
            let published_at = r
                .published_at
                .as_deref()
                .unwrap_or("")
                .split('T')
                .next()
                .unwrap_or("")
                .to_string();
            let body = r
                .body
                .as_deref()
                .unwrap_or("No changelog provided.")
                .trim()
                .to_string();
            ReleaseEntry {
                version: ver,
                title,
                published_at,
                body,
            }
        })
        .collect();

    let combined_changelog = entries
        .iter()
        .map(|e| format!("## {}\n{}", e.title, e.body))
        .collect::<Vec<_>>()
        .join("\n\n");

    Ok(Some(UpdateInfo {
        latest_version,
        changelog: combined_changelog,
        download_url,
        releases: entries,
    }))
}

fn send_progress(
    tx: &Sender<UpdateProgress>,
    ctx: Option<&egui::Context>,
    progress: UpdateProgress,
) {
    let _ = tx.send(progress);
    if let Some(c) = ctx {
        c.request_repaint();
    }
}

pub fn download_and_install_update(
    download_url: &str,
    progress_tx: Sender<UpdateProgress>,
    cancel_flag: Arc<AtomicBool>,
    repaint_ctx: Option<egui::Context>,
) -> Result<(), String> {
    let temp_dir = std::env::temp_dir();
    let part_exe = temp_dir.join("SteamProcessIdler_update.exe.part");
    let temp_exe = temp_dir.join("SteamProcessIdler_update.exe");

    let _ = fs::remove_file(&part_exe);

    send_progress(
        &progress_tx,
        repaint_ctx.as_ref(),
        UpdateProgress {
            stage: UpdateStage::Downloading,
            downloaded_bytes: 0,
            total_bytes: None,
            message: Some("Connecting to GitHub Releases...".to_string()),
        },
    );

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();

    let response = agent
        .get(download_url)
        .set("User-Agent", "SteamProcessIdler")
        .call()
        .map_err(|e| format!("Download failed: {}", e))?;

    let total_bytes = response
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok());

    send_progress(
        &progress_tx,
        repaint_ctx.as_ref(),
        UpdateProgress {
            stage: UpdateStage::Downloading,
            downloaded_bytes: 0,
            total_bytes,
            message: None,
        },
    );

    let mut reader = response.into_reader();
    let mut file = File::create(&part_exe)
        .map_err(|e| format!("Failed to create temporary update file: {}", e))?;

    let mut buf = [0u8; 65536];
    let mut downloaded: u64 = 0;
    let mut last_report = Instant::now();

    loop {
        if cancel_flag.load(AtomicOrdering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&part_exe);
            send_progress(
                &progress_tx,
                repaint_ctx.as_ref(),
                UpdateProgress {
                    stage: UpdateStage::Cancelled,
                    downloaded_bytes: downloaded,
                    total_bytes,
                    message: Some("Update cancelled by user.".to_string()),
                },
            );
            return Ok(());
        }

        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&part_exe);
            format!("Network read error while downloading update: {}", e)
        })?;
        if n == 0 {
            break;
        }

        file.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&part_exe);
            format!("Failed to write update data to disk: {}", e)
        })?;
        downloaded += n as u64;

        if last_report.elapsed() >= Duration::from_millis(40) || Some(downloaded) == total_bytes {
            last_report = Instant::now();
            send_progress(
                &progress_tx,
                repaint_ctx.as_ref(),
                UpdateProgress {
                    stage: UpdateStage::Downloading,
                    downloaded_bytes: downloaded,
                    total_bytes,
                    message: None,
                },
            );
        }
    }

    file.flush()
        .map_err(|e| format!("Failed to flush downloaded update binary: {}", e))?;
    drop(file);

    send_progress(
        &progress_tx,
        repaint_ctx.as_ref(),
        UpdateProgress {
            stage: UpdateStage::Verifying,
            downloaded_bytes: downloaded,
            total_bytes,
            message: Some("Verifying downloaded executable...".to_string()),
        },
    );

    verify_downloaded_executable(&part_exe, total_bytes).inspect_err(|_| {
        let _ = fs::remove_file(&part_exe);
    })?;

    let _ = fs::remove_file(&temp_exe);
    fs::rename(&part_exe, &temp_exe).map_err(|e| {
        let _ = fs::remove_file(&part_exe);
        format!("Failed to prepare update binary: {}", e)
    })?;

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current executable path: {}", e))?;

    send_progress(
        &progress_tx,
        repaint_ctx.as_ref(),
        UpdateProgress {
            stage: UpdateStage::Restarting,
            downloaded_bytes: downloaded,
            total_bytes: total_bytes.or(Some(downloaded)),
            message: Some("Replacing binary and restarting SteamProcessIdler...".to_string()),
        },
    );

    launch_updater_script(&temp_exe, &current_exe, std::process::id())?;
    std::thread::sleep(Duration::from_millis(150));
    std::process::exit(0);
}

pub fn verify_downloaded_executable(path: &Path, expected_size: Option<u64>) -> Result<(), String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Verification failed (unable to read file metadata): {}", e))?;
    let actual_size = meta.len();

    if actual_size < 1024 {
        return Err(format!(
            "Verification failed: downloaded file is unexpectedly small ({} bytes).",
            actual_size
        ));
    }

    if let Some(expected) = expected_size {
        if expected > 0 && actual_size != expected {
            return Err(format!(
                "Verification failed: expected {} bytes, got {} bytes.",
                expected, actual_size
            ));
        }
    }

    let mut f = File::open(path)
        .map_err(|e| format!("Verification failed (unable to open file): {}", e))?;
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Verification failed (unable to read PE header): {}", e))?;

    if magic != [0x4D, 0x5A] {
        return Err("Verification failed: downloaded file is not a valid Windows PE executable.".to_string());
    }

    Ok(())
}

fn escape_batch_value(s: &str) -> String {
    s.replace('%', "%%")
}

pub fn build_updater_cmd_script(temp_exe: &Path, current_exe: &Path, pid: u32) -> String {
    let temp_str = escape_batch_value(&temp_exe.to_string_lossy());
    let current_str = escape_batch_value(&current_exe.to_string_lossy());
    let current_dir = current_exe
        .parent()
        .map(|p| escape_batch_value(&p.to_string_lossy()))
        .unwrap_or_default();

    format!(
        "@echo off\r\n\
setlocal\r\n\
set \"SRC={temp_str}\"\r\n\
set \"DST={current_str}\"\r\n\
set \"DST_DIR={current_dir}\"\r\n\
set \"TARGET_PID={pid}\"\r\n\
set /a WAIT_COUNT=0\r\n\
:wait_pid\r\n\
tasklist /FI \"PID eq %TARGET_PID%\" 2>NUL | find /I \"%TARGET_PID%\" >NUL\r\n\
if not errorlevel 1 (\r\n\
    set /a WAIT_COUNT+=1\r\n\
    if %WAIT_COUNT% GEQ 15 goto move_stage\r\n\
    timeout /t 1 /nobreak >NUL\r\n\
    goto wait_pid\r\n\
)\r\n\
:move_stage\r\n\
set /a RETRIES=0\r\n\
:retry_move\r\n\
move /Y \"%SRC%\" \"%DST%\" >NUL 2>&1\r\n\
if errorlevel 1 (\r\n\
    set /a RETRIES+=1\r\n\
    if %RETRIES% GEQ 15 goto cleanup\r\n\
    timeout /t 1 /nobreak >NUL\r\n\
    goto retry_move\r\n\
)\r\n\
start \"\" /D \"%DST_DIR%\" \"%DST%\"\r\n\
:cleanup\r\n\
if exist \"%SRC%\" del /F /Q \"%SRC%\" >NUL 2>&1\r\n\
(goto) 2>NUL & del /F /Q \"%~f0\"\r\n"
    )
}

fn launch_updater_script(temp_exe: &PathBuf, current_exe: &PathBuf, pid: u32) -> Result<(), String> {
    let script_path = std::env::temp_dir().join("SteamProcessIdler_updater.cmd");
    let script_content = build_updater_cmd_script(temp_exe, current_exe, pid);

    fs::write(&script_path, script_content)
        .map_err(|e| format!("Failed to write updater script: {}", e))?;

    let script_str = script_path.to_string_lossy();
    let raw_cmd = format!("/C \"\"{}\"\"", script_str);

    Command::new("cmd.exe")
        .raw_arg(&raw_cmd)
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| format!("Failed to spawn updater script: {}", e))?;

    Ok(())
}

pub fn parse_markdown_spans(text: &str) -> Vec<MarkdownSpan> {
    let mut spans = Vec::new();
    let mut normal = String::new();
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        if i + 1 < len && chars[i] == '*' && chars[i + 1] == '*' {
            let mut end = None;
            let mut j = i + 2;
            while j + 1 < len {
                if chars[j] == '*' && chars[j + 1] == '*' {
                    end = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(close_idx) = end {
                if !normal.is_empty() {
                    spans.push(MarkdownSpan::Normal(std::mem::take(&mut normal)));
                }
                let bold_text: String = chars[i + 2..close_idx].iter().collect();
                if !bold_text.is_empty() {
                    spans.push(MarkdownSpan::Bold(bold_text));
                }
                i = close_idx + 2;
                continue;
            }
        }

        if chars[i] == '`' {
            let mut end = None;
            let mut j = i + 1;
            while j < len {
                if chars[j] == '`' {
                    end = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(close_idx) = end {
                if !normal.is_empty() {
                    spans.push(MarkdownSpan::Normal(std::mem::take(&mut normal)));
                }
                let code_text: String = chars[i + 1..close_idx].iter().collect();
                if !code_text.is_empty() {
                    spans.push(MarkdownSpan::Code(code_text));
                }
                i = close_idx + 1;
                continue;
            }
        }

        normal.push(chars[i]);
        i += 1;
    }

    if !normal.is_empty() {
        spans.push(MarkdownSpan::Normal(normal));
    }

    spans
}

pub fn parse_markdown(input: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();

    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            blocks.push(MarkdownBlock::Empty);
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("### ") {
            blocks.push(MarkdownBlock::Heading(3, parse_markdown_spans(rest.trim())));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            blocks.push(MarkdownBlock::Heading(2, parse_markdown_spans(rest.trim())));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            blocks.push(MarkdownBlock::Heading(1, parse_markdown_spans(rest.trim())));
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            blocks.push(MarkdownBlock::Bullet(parse_markdown_spans(rest.trim())));
        } else {
            blocks.push(MarkdownBlock::Paragraph(parse_markdown_spans(trimmed)));
        }
    }

    blocks
}
