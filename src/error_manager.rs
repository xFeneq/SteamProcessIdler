use serde::{Deserialize, Serialize};
use std::backtrace::Backtrace;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

pub const GITHUB_NEW_ISSUE_BASE: &str =
    "https://github.com/xFeneq/SteamProcessIdler/issues/new";
pub const MAX_ISSUE_URL_LEN: usize = 6000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppError {
    pub code: String,
    pub module: String,
    pub title: String,
    pub message: String,
    pub details: String,
    pub timestamp: u64,
    pub is_crash: bool,
}

impl AppError {
    pub fn new(
        code: impl Into<String>,
        module: impl Into<String>,
        title: impl Into<String>,
        message: impl Into<String>,
        details: impl Into<String>,
    ) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            code: code.into(),
            module: module.into(),
            title: title.into(),
            message: anonymize_text(&message.into()),
            details: anonymize_text(&details.into()),
            timestamp,
            is_crash: false,
        }
    }

    pub fn crash(
        code: impl Into<String>,
        module: impl Into<String>,
        title: impl Into<String>,
        message: impl Into<String>,
        details: impl Into<String>,
    ) -> Self {
        let mut err = Self::new(code, module, title, message, details);
        err.is_crash = true;
        err
    }
}

pub fn anonymize_text(input: &str) -> String {
    let mut text = input.to_string();

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            let slash_profile = trimmed.replace('\\', "/");
            if let Some(drive_prefix) = trimmed.get(..2) {
                let replacement_bs = format!("{}\\Users\\<USER>", drive_prefix);
                let replacement_fs = format!("{}/Users/<USER>", drive_prefix);
                text = replace_case_insensitive(&text, trimmed, &replacement_bs);
                text = replace_case_insensitive(&text, &slash_profile, &replacement_fs);
            }
        }
    }

    anonymize_users_paths(&text)
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_hay = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    if lower_hay.len() != haystack.len() || lower_needle.len() != needle.len() {
        return haystack.replace(needle, replacement);
    }

    let mut result = String::with_capacity(haystack.len());
    let mut last = 0;
    for (idx, _) in lower_hay.match_indices(&lower_needle) {
        if idx >= last {
            result.push_str(&haystack[last..idx]);
            result.push_str(replacement);
            last = idx + needle.len();
        }
    }
    result.push_str(&haystack[last..]);
    result
}

fn anonymize_users_paths(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        if i + 8 <= len
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && (bytes[i + 2] == b'\\' || bytes[i + 2] == b'/')
        {
            let sep = bytes[i + 2];
            if bytes[i + 3..i + 8].eq_ignore_ascii_case(b"users")
                && i + 8 < len
                && (bytes[i + 8] == b'\\' || bytes[i + 8] == b'/')
            {
                let next_sep = bytes[i + 8];
                let user_start = i + 9;
                let mut user_end = user_start;
                while user_end < len {
                    let b = bytes[user_end];
                    if b == b'\\'
                        || b == b'/'
                        || b == b'"'
                        || b == b'\''
                        || b == b'\n'
                        || b == b'\r'
                        || b == b'\t'
                        || b == b')'
                        || b == b']'
                        || b == b'>'
                        || b == b','
                        || b == b';'
                    {
                        break;
                    }
                    user_end += 1;
                }

                if user_end > user_start {
                    let seg = &input[user_start..user_end];
                    if !seg.eq_ignore_ascii_case("Public")
                        && !seg.eq_ignore_ascii_case("Default")
                        && !seg.eq_ignore_ascii_case("<USER>")
                    {
                        out.push(bytes[i] as char);
                        out.push(':');
                        out.push(sep as char);
                        out.push_str(&input[i + 3..i + 8]);
                        out.push(next_sep as char);
                        out.push_str("<USER>");
                        i = user_end;
                        continue;
                    }
                }
            }
        }

        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

pub fn get_windows_version_string() -> String {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(key) = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion") {
        let mut product_name: String = key
            .get_value("ProductName")
            .unwrap_or_else(|_| "Windows".to_string());
        let display_version: String = key.get_value("DisplayVersion").unwrap_or_default();
        let current_build: String = key.get_value("CurrentBuild").unwrap_or_default();
        let ubr: u32 = key.get_value("UBR").unwrap_or(0);

        if let Ok(build_num) = current_build.parse::<u32>() {
            if build_num >= 22000 && product_name.contains("Windows 10") {
                product_name = product_name.replace("Windows 10", "Windows 11");
            }
        }

        let mut parts = vec![product_name];
        if !display_version.is_empty() {
            parts.push(display_version);
        }
        if !current_build.is_empty() {
            if ubr > 0 {
                parts.push(format!("(Build {}.{})", current_build, ubr));
            } else {
                parts.push(format!("(Build {})", current_build));
            }
        }
        return parts.join(" ");
    }

    "Windows (unknown version)".to_string()
}

pub fn format_full_report(err: &AppError, app_version: &str, os_version: &str) -> String {
    let kind = if err.is_crash { "Crash Report" } else { "Runtime Error" };
    let safe_title = anonymize_text(&err.title);
    let safe_message = anonymize_text(&err.message);
    let safe_details = anonymize_text(&err.details);

    format!(
        "### Environment\n\
- **App Version:** v{app_version}\n\
- **OS:** {os_version}\n\
- **Type:** {kind}\n\
- **Error Code:** `{code}`\n\
- **Module:** `{module}`\n\n\
### Summary\n\
**{safe_title}**\n\
{safe_message}\n\n\
### Details / Log\n\
```text\n\
{safe_details}\n\
```",
        code = err.code,
        module = err.module,
    )
}

pub fn url_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char);
            }
            _ => {
                encoded.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    encoded
}

pub fn build_github_issue_url(err: &AppError, app_version: &str, os_version: &str) -> String {
    let safe_title = anonymize_text(&err.title);
    let issue_title = format!("[{}] {}: {}", err.code, err.module, safe_title);
    let prefix = format!(
        "{}?labels=bug&title={}&body=",
        GITHUB_NEW_ISSUE_BASE,
        url_encode(&issue_title)
    );

    let full_body = format_full_report(err, app_version, os_version);
    let encoded_full = url_encode(&full_body);

    if prefix.len() + encoded_full.len() <= MAX_ISSUE_URL_LEN {
        return format!("{}{}", prefix, encoded_full);
    }

    let notice = "\n```\n\n_[Truncated due to URL length limit — paste full report from \"Copy Details\"]_";
    let encoded_notice = url_encode(notice);
    let available = MAX_ISSUE_URL_LEN.saturating_sub(prefix.len() + encoded_notice.len());

    let mut cut_bytes = 0usize;
    let mut encoded_len = 0usize;
    for ch in full_body.chars() {
        let ch_len = ch.len_utf8();
        let mut buf = [0u8; 4];
        let enc_ch_len = url_encode(ch.encode_utf8(&mut buf)).len();
        if encoded_len + enc_ch_len > available {
            break;
        }
        encoded_len += enc_ch_len;
        cut_bytes += ch_len;
    }

    let truncated_body = format!("{}{}", &full_body[..cut_bytes], notice);
    format!("{}{}", prefix, url_encode(&truncated_body))
}

pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    let wide_url: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide_url.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    if (result.0 as isize) <= 32 {
        return Err(format!(
            "Failed to open URL in default browser (ShellExecuteW code {}).",
            result.0 as isize
        ));
    }

    Ok(())
}

pub fn crash_dir() -> PathBuf {
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(local_app_data)
        .join("SteamProcessIdler")
        .join("crash")
}

pub fn save_crash_report(err: &AppError) -> Result<PathBuf, String> {
    let dir = crash_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create crash directory: {}", e))?;
    let file_path = dir.join(format!("crash_{}.json", err.timestamp));
    let json = serde_json::to_string_pretty(err)
        .map_err(|e| format!("Failed to serialize crash report: {}", e))?;
    fs::write(&file_path, json).map_err(|e| format!("Failed to write crash report: {}", e))?;
    Ok(file_path)
}

pub fn load_pending_crash_reports() -> Vec<AppError> {
    let dir = crash_dir();
    let mut reports = Vec::new();

    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(err) = serde_json::from_str::<AppError>(&content) {
                        reports.push(err);
                    }
                }
                let _ = fs::remove_file(&path);
            }
        }
    }

    reports.sort_by_key(|e| e.timestamp);
    reports
}

pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let payload = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic payload".to_string()
        };

        let location = panic_info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());

        let backtrace = Backtrace::force_capture();
        let details = format!(
            "Location: {}\nMessage: {}\n\nBacktrace:\n{}",
            location, payload, backtrace
        );

        let err = AppError::crash(
            "PANIC-001",
            "runtime",
            "Unhandled Application Crash",
            format!("The application terminated unexpectedly at {}: {}", location, payload),
            details,
        );

        let _ = save_crash_report(&err);
        default_hook(panic_info);
    }));
}
