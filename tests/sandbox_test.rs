use SteamProcessIdler::process_manager::{resolve_session_paths, validate_relative_path};
use std::fs;
use std::path::PathBuf;

#[test]
fn test_validate_relative_path_rules() {
    assert!(validate_relative_path("cs2.exe", "Exe").is_ok());
    assert!(validate_relative_path("ZenlessZoneZero Game\\ZenlessZoneZero.exe", "Exe").is_ok());
    assert!(validate_relative_path("oh...sir! the insult simulator\\ohsir.exe", "Exe").is_ok());

    assert!(validate_relative_path("C:\\Windows\\System32\\cmd.exe", "Exe").is_err());
    assert!(validate_relative_path("\\\\server\\share\\game.exe", "Exe").is_err());
    assert!(validate_relative_path("..\\outside\\game.exe", "Exe").is_err());
    assert!(validate_relative_path("sub\\..\\outside.exe", "Exe").is_err());
    assert!(validate_relative_path("bad>name.exe", "Exe").is_err());
}

#[test]
fn test_resolve_session_paths_creates_nested_subdirs() {
    let base_root = std::env::temp_dir().join("steam_process_idler_sandbox_test");
    let _ = fs::remove_dir_all(&base_root);

    let (session_dir, target_dir, target_exe, exe_name) = resolve_session_paths(
        &base_root,
        4162040,
        "Zenless Zone Zero",
        "ZenlessZoneZero Game/ZenlessZoneZero.exe",
    )
    .expect("Expected valid nested session paths");

    assert_eq!(exe_name, "ZenlessZoneZero.exe");
    assert_eq!(session_dir, base_root.join("4162040"));
    assert_eq!(
        target_dir,
        base_root
            .join("4162040")
            .join("Zenless Zone Zero")
            .join("ZenlessZoneZero Game")
    );
    assert_eq!(target_exe, target_dir.join("ZenlessZoneZero.exe"));

    fs::create_dir_all(&target_dir).expect("Should create nested directories");
    assert!(target_dir.exists());

    let canonical_session = fs::canonicalize(&session_dir).expect("Canonical session dir");
    let canonical_target = fs::canonicalize(&target_dir).expect("Canonical target dir");
    assert!(canonical_target.starts_with(&canonical_session));

    let _ = fs::remove_dir_all(&base_root);
}

#[test]
fn test_resolve_session_paths_avoids_duplicate_install_dir() {
    let root = PathBuf::from("SessionsRoot");
    let (_, target_dir, target_exe, exe_name) = resolve_session_paths(
        &root,
        240,
        "Counter-Strike Source",
        "counter-strike source/hl2.exe",
    )
    .expect("Expected valid session paths");

    assert_eq!(exe_name, "hl2.exe");
    assert_eq!(target_dir, root.join("240").join("counter-strike source"));
    assert_eq!(target_exe, target_dir.join("hl2.exe"));
}
