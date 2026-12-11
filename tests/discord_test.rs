use SteamProcessIdler::discord_detectable::{
    enrich_games_with_discord_data, fetch_or_load_detectable, normalize_discord_executable_path,
    DiscordDetectableApplication, DiscordExecutable, DiscordSku,
};
use SteamProcessIdler::models::SteamGame;
use SteamProcessIdler::steam_scanner::is_launcher_or_utility_exe;

#[test]
fn test_discord_detectable_enrichment() {
    let apps = fetch_or_load_detectable(false);
    println!("Total Discord detectable apps: {}", apps.len());
    assert!(!apps.is_empty());

    let steam_path = "c:\\program files (x86)\\steam";
    let mut games = SteamProcessIdler::steam_scanner::scan_games(Some(steam_path));
    enrich_games_with_discord_data(&mut games, &apps);

    let detectable_count = games.iter().filter(|g| g.is_discord_detectable).count();
    println!("Games matched with Discord: {} / {}", detectable_count, games.len());
    assert!(detectable_count > 100);
}

#[test]
fn test_launcher_replaced_with_discord_subdir_path() {
    let detectable = vec![DiscordDetectableApplication {
        id: "1257819671114289184".to_string(),
        name: "Zenless Zone Zero".to_string(),
        executables: vec![DiscordExecutable {
            name: "zenlesszonezero game/zenlesszonezero.exe".to_string(),
            os: "win32".to_string(),
            is_launcher: Some(false),
        }],
        third_party_skus: vec![DiscordSku {
            distributor: Some("steam".to_string()),
            id: Some("4162040".to_string()),
            sku: None,
        }],
    }];

    let mut zzz = SteamGame::new(4162040, "Zenless Zone Zero".to_string());
    zzz.install_dir = "Zenless Zone Zero".to_string();
    zzz.executable_relative_path = "HYP.exe".to_string();
    zzz.default_executable = "HYP.exe".to_string();
    zzz.available_executables = vec!["HYP.exe".to_string()];

    let mut games = vec![zzz];
    enrich_games_with_discord_data(&mut games, &detectable);

    assert!(games[0].is_discord_detectable);
    assert_eq!(
        games[0].executable_relative_path,
        "zenlesszonezero game\\zenlesszonezero.exe"
    );
    assert_eq!(
        games[0].default_executable,
        "zenlesszonezero game\\zenlesszonezero.exe"
    );
}

#[test]
fn test_user_override_preserved_on_discord_enrichment() {
    let detectable = vec![DiscordDetectableApplication {
        id: "1257819671114289184".to_string(),
        name: "Zenless Zone Zero".to_string(),
        executables: vec![DiscordExecutable {
            name: "zenlesszonezero game/zenlesszonezero.exe".to_string(),
            os: "win32".to_string(),
            is_launcher: Some(false),
        }],
        third_party_skus: vec![DiscordSku {
            distributor: Some("steam".to_string()),
            id: Some("4162040".to_string()),
            sku: None,
        }],
    }];

    let mut zzz = SteamGame::new(4162040, "Zenless Zone Zero".to_string());
    zzz.install_dir = "Zenless Zone Zero".to_string();
    zzz.executable_relative_path = "CustomSubdir\\MyGame.exe".to_string();
    zzz.default_executable = "HYP.exe".to_string();
    zzz.available_executables = vec!["CustomSubdir\\MyGame.exe".to_string(), "HYP.exe".to_string()];
    zzz.has_custom_override = true;

    let mut games = vec![zzz];
    enrich_games_with_discord_data(&mut games, &detectable);

    assert!(games[0].is_discord_detectable);
    assert_eq!(games[0].executable_relative_path, "CustomSubdir\\MyGame.exe");
    assert_eq!(
        games[0].default_executable,
        "zenlesszonezero game\\zenlesszonezero.exe"
    );
}

#[test]
fn test_discord_subdir_enforced_when_steam_missing_parent_dir() {
    let detectable = vec![DiscordDetectableApplication {
        id: "1124351937098301590".to_string(),
        name: "Honkai Impact 3rd".to_string(),
        executables: vec![DiscordExecutable {
            name: "honkaiimpact3rd/bh3.exe".to_string(),
            os: "win32".to_string(),
            is_launcher: Some(false),
        }],
        third_party_skus: vec![DiscordSku {
            distributor: Some("steam".to_string()),
            id: Some("1671200".to_string()),
            sku: None,
        }],
    }];

    let mut hi3 = SteamGame::new(1671200, "Honkai Impact 3rd".to_string());
    hi3.install_dir = "Honkai Impact 3rd".to_string();
    hi3.executable_relative_path = "BH3.exe".to_string();
    hi3.default_executable = "BH3.exe".to_string();
    hi3.available_executables = vec!["launcher.exe".to_string(), "BH3.exe".to_string()];

    let mut games = vec![hi3];
    enrich_games_with_discord_data(&mut games, &detectable);

    assert!(games[0].is_discord_detectable);
    assert_eq!(games[0].executable_relative_path, "honkaiimpact3rd\\bh3.exe");
}

#[test]
fn test_normalize_discord_path_and_launcher_detection() {
    assert_eq!(
        normalize_discord_executable_path(">hl2.exe").as_deref(),
        Some("hl2.exe")
    );
    assert_eq!(
        normalize_discord_executable_path("ZenlessZoneZero Game/ZenlessZoneZero.exe").as_deref(),
        Some("ZenlessZoneZero Game\\ZenlessZoneZero.exe")
    );
    assert!(normalize_discord_executable_path("../evil.exe").is_none());
    assert!(is_launcher_or_utility_exe("HYP.exe"));
    assert!(is_launcher_or_utility_exe("SkyrimSELauncher.exe"));
    assert!(is_launcher_or_utility_exe("installers/pbsvc.exe"));
    assert!(!is_launcher_or_utility_exe("ZenlessZoneZero Game\\ZenlessZoneZero.exe"));
}
