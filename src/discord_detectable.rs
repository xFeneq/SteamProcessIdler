use crate::models::SteamGame;
use crate::process_manager::{normalize_relative_path, validate_relative_path};
use crate::steam_scanner::is_launcher_or_utility_exe;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiscordExecutable {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub is_launcher: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiscordSku {
    #[serde(default)]
    pub distributor: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub sku: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiscordDetectableApplication {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub executables: Vec<DiscordExecutable>,
    #[serde(default)]
    pub third_party_skus: Vec<DiscordSku>,
}

pub fn get_detectable_cache_path() -> PathBuf {
    let local_app_data = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    local_app_data.join("SteamProcessIdler").join("discord_detectable.json")
}

pub fn fetch_or_load_detectable(force_refresh: bool) -> Vec<DiscordDetectableApplication> {
    let cache_path = get_detectable_cache_path();

    if !force_refresh && cache_path.exists() {
        if let Ok(metadata) = fs::metadata(&cache_path) {
            if metadata.len() > 100 {
                if let Ok(modified) = metadata.modified() {
                    if let Ok(elapsed) = SystemTime::now().duration_since(modified) {
                        if elapsed < Duration::from_secs(24 * 3600) {
                            if let Ok(content) = fs::read_to_string(&cache_path) {
                                if let Ok(apps) = serde_json::from_str::<Vec<DiscordDetectableApplication>>(&content) {
                                    if !apps.is_empty() {
                                        return apps;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .build();

    match agent
        .get("https://discord.com/api/v9/applications/detectable")
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .set("Accept", "application/json")
        .call()
    {
        Ok(response) => {
            let mut reader = response.into_reader();
            let mut content = String::new();
            if reader.read_to_string(&mut content).is_ok() {
                if let Ok(apps) = serde_json::from_str::<Vec<DiscordDetectableApplication>>(&content) {
                    if !apps.is_empty() {
                        if let Some(parent) = cache_path.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let _ = fs::write(&cache_path, &content);
                        return apps;
                    }
                }
            }
            load_cached_fallback(&cache_path)
        }
        Err(_) => load_cached_fallback(&cache_path),
    }
}

fn load_cached_fallback(cache_path: &Path) -> Vec<DiscordDetectableApplication> {
    if cache_path.exists() {
        if let Ok(content) = fs::read_to_string(cache_path) {
            if let Ok(apps) = serde_json::from_str::<Vec<DiscordDetectableApplication>>(&content) {
                if !apps.is_empty() {
                    return apps;
                }
            }
        }
    }
    Vec::new()
}

pub fn normalize_discord_executable_path(raw: &str) -> Option<String> {
    let normalized = normalize_relative_path(raw);
    if normalized.is_empty() || !normalized.to_lowercase().ends_with(".exe") {
        return None;
    }
    if validate_relative_path(&normalized, "DiscordExecutable").is_err() {
        return None;
    }
    Some(normalized)
}

fn matches_steam_sku(app: &DiscordDetectableApplication, app_id_str: &str) -> bool {
    app.third_party_skus.iter().any(|sku| {
        let is_steam = sku
            .distributor
            .as_deref()
            .map(|d| d.eq_ignore_ascii_case("steam"))
            .unwrap_or(false);
        let sku_matches = sku
            .sku
            .as_deref()
            .or(sku.id.as_deref())
            .map(|id| id == app_id_str)
            .unwrap_or(false);
        is_steam && sku_matches
    })
}

fn steam_exe_satisfies_discord_entry(install_dir: &str, steam_exe: &str, discord_exe: &str) -> bool {
    let norm_steam = normalize_relative_path(steam_exe).to_lowercase();
    let norm_discord = normalize_relative_path(discord_exe).to_lowercase();
    if norm_steam.is_empty() || norm_discord.is_empty() {
        return false;
    }

    let norm_install = normalize_relative_path(install_dir).to_lowercase();
    let full_simulated = if !norm_install.is_empty() {
        format!("{}\\{}", norm_install, norm_steam)
    } else {
        norm_steam.clone()
    };

    if norm_steam == norm_discord || full_simulated == norm_discord {
        return true;
    }

    let suffix = format!("\\{}", norm_discord);
    norm_steam.ends_with(&suffix) || full_simulated.ends_with(&suffix)
}

fn score_discord_executable(discord_exe: &str, game: &SteamGame) -> i32 {
    let lower_path = discord_exe.to_lowercase();
    let file_name = Path::new(&lower_path)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or(&lower_path);

    let mut score = 0;

    if discord_exe.is_ascii() {
        score += 30;
    }

    if lower_path.contains('\\') {
        score += 20;
    }

    let matches_steam_filename = game.available_executables.iter().any(|steam_exe| {
        !is_launcher_or_utility_exe(steam_exe)
            && Path::new(steam_exe)
                .file_name()
                .and_then(|f| f.to_str())
                .map(|f| f.eq_ignore_ascii_case(file_name))
                .unwrap_or(false)
    });
    if matches_steam_filename {
        score += 60;
    }

    let clean_game_name: String = game
        .name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let clean_file_name: String = file_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if !clean_game_name.is_empty() && clean_file_name.contains(&clean_game_name) {
        score += 25;
    }

    if lower_path.contains("win64") || lower_path.contains("x64") || lower_path.contains("steam") || lower_path.contains("shipping") {
        score += 12;
    }

    if file_name.contains("server")
        || file_name.contains("editor")
        || file_name.contains("workshop")
        || file_name.contains("tool")
        || file_name.contains("_be.exe")
        || file_name.contains("vr.exe")
        || file_name.contains("_old")
    {
        score -= 40;
    }

    if is_launcher_or_utility_exe(discord_exe) {
        score -= 100;
    }

    score
}

pub fn select_best_discord_executable(
    game: &SteamGame,
    app: &DiscordDetectableApplication,
) -> Option<String> {
    let mut all_win_candidates: Vec<String> = Vec::new();
    for exe in &app.executables {
        let os_match = exe.os.is_empty() || exe.os.eq_ignore_ascii_case("win32");
        if !os_match || exe.is_launcher.unwrap_or(false) {
            continue;
        }
        if let Some(normalized) = normalize_discord_executable_path(&exe.name) {
            if !all_win_candidates.iter().any(|c| c.eq_ignore_ascii_case(&normalized)) {
                all_win_candidates.push(normalized);
            }
        }
    }

    if all_win_candidates.is_empty() {
        return None;
    }

    let clean_candidates: Vec<String> = all_win_candidates
        .iter()
        .filter(|c| !is_launcher_or_utility_exe(c))
        .cloned()
        .collect();

    let candidates = if !clean_candidates.is_empty() {
        clean_candidates
    } else {
        all_win_candidates
    };

    for steam_exe in &game.available_executables {
        if is_launcher_or_utility_exe(steam_exe) {
            continue;
        }
        if steam_exe.eq_ignore_ascii_case("game.exe") {
            continue;
        }
        let norm_steam = normalize_relative_path(steam_exe);
        if validate_relative_path(&norm_steam, "SteamExecutable").is_err() {
            continue;
        }
        if candidates
            .iter()
            .any(|dc_exe| steam_exe_satisfies_discord_entry(&game.install_dir, &norm_steam, dc_exe))
        {
            return Some(norm_steam);
        }
    }

    let mut scored: Vec<(i32, String)> = candidates
        .into_iter()
        .map(|c| (score_discord_executable(&c, game), c))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));

    scored.into_iter().next().map(|(_, exe)| exe)
}

pub fn enrich_games_with_discord_data(
    games: &mut [SteamGame],
    detectable_apps: &[DiscordDetectableApplication],
) {
    if detectable_apps.is_empty() {
        return;
    }

    for game in games.iter_mut() {
        let app_id_str = game.app_id.to_string();

        let matched_by_sku = detectable_apps
            .iter()
            .find(|app| matches_steam_sku(app, &app_id_str));

        let matched_app = matched_by_sku.or_else(|| {
            let mut non_launcher_game_exes = Vec::new();
            if !game.executable_relative_path.is_empty()
                && !is_launcher_or_utility_exe(&game.executable_relative_path)
            {
                if let Some(file_name) = Path::new(&game.executable_relative_path)
                    .file_name()
                    .and_then(|f| f.to_str())
                {
                    non_launcher_game_exes.push(file_name.to_lowercase());
                }
            }
            for exe in &game.available_executables {
                if is_launcher_or_utility_exe(exe) {
                    continue;
                }
                if let Some(file_name) = Path::new(exe).file_name().and_then(|f| f.to_str()) {
                    let lower = file_name.to_lowercase();
                    if !non_launcher_game_exes.contains(&lower) {
                        non_launcher_game_exes.push(lower);
                    }
                }
            }

            if non_launcher_game_exes.is_empty() {
                return None;
            }

            detectable_apps.iter().find(|app| {
                app.executables.iter().any(|exe| {
                    let os_match = exe.os.is_empty() || exe.os.eq_ignore_ascii_case("win32");
                    if !os_match || exe.is_launcher.unwrap_or(false) {
                        return false;
                    }
                    let Some(normalized) = normalize_discord_executable_path(&exe.name) else {
                        return false;
                    };
                    if is_launcher_or_utility_exe(&normalized) {
                        return false;
                    }
                    let exe_name = Path::new(&normalized)
                        .file_name()
                        .and_then(|f| f.to_str())
                        .unwrap_or(&normalized)
                        .to_lowercase();
                    non_launcher_game_exes.iter().any(|g| g == &exe_name)
                })
            })
        });

        if let Some(app) = matched_app {
            game.is_discord_detectable = true;

            if let Some(preferred_exe) = select_best_discord_executable(game, app) {
                if !game
                    .available_executables
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(&preferred_exe))
                {
                    game.available_executables.insert(0, preferred_exe.clone());
                }

                if !game.is_custom {
                    game.default_executable = preferred_exe.clone();
                }

                if !game.has_custom_override && !game.is_custom {
                    game.executable_relative_path = preferred_exe;
                }
            }
        }
    }
}
