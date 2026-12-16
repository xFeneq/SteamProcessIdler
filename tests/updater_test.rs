use std::path::Path;
use SteamProcessIdler::updater::{
    build_updater_cmd_script, filter_newer_releases, is_newer_version, parse_markdown,
    parse_markdown_spans, verify_downloaded_executable, GitHubRelease, MarkdownBlock, MarkdownSpan,
};

#[test]
fn test_version_comparisons() {
    assert!(!is_newer_version("1.0.0", "1.1.0"));
    assert!(!is_newer_version("v1.0.0", "1.1.0"));
    assert!(!is_newer_version("1.1.0", "1.1.0"));
    assert!(!is_newer_version("v1.1.0", "1.1.0"));
    assert!(!is_newer_version("1.0.9", "1.1.0"));
    assert!(is_newer_version("1.1.1", "1.1.0"));
    assert!(is_newer_version("v1.1.1", "1.1.0"));
    assert!(is_newer_version("1.2.0", "1.1.0"));
    assert!(is_newer_version("2.0.0", "1.1.0"));
    assert!(is_newer_version("1.1.0.1", "1.1.0"));
}

#[test]
fn test_filter_newer_releases() {
    let releases = vec![
        GitHubRelease {
            tag_name: "v1.3.0".to_string(),
            name: Some("v1.3.0".to_string()),
            body: None,
            published_at: None,
            draft: false,
            prerelease: false,
            assets: vec![],
        },
        GitHubRelease {
            tag_name: "v1.3.1".to_string(),
            name: Some("v1.3.1".to_string()),
            body: None,
            published_at: None,
            draft: false,
            prerelease: false,
            assets: vec![],
        },
        GitHubRelease {
            tag_name: "v1.3.3-beta".to_string(),
            name: Some("v1.3.3-beta".to_string()),
            body: None,
            published_at: None,
            draft: false,
            prerelease: true,
            assets: vec![],
        },
        GitHubRelease {
            tag_name: "v1.4.0".to_string(),
            name: Some("v1.4.0".to_string()),
            body: None,
            published_at: None,
            draft: true,
            prerelease: false,
            assets: vec![],
        },
        GitHubRelease {
            tag_name: "v1.3.2".to_string(),
            name: Some("v1.3.2".to_string()),
            body: None,
            published_at: None,
            draft: false,
            prerelease: false,
            assets: vec![],
        },
    ];

    let newer = filter_newer_releases(&releases, "1.3.0");
    assert_eq!(newer.len(), 2);
    assert_eq!(newer[0].tag_name, "v1.3.2");
    assert_eq!(newer[1].tag_name, "v1.3.1");
}

#[test]
fn test_markdown_parser() {
    let md = "# Release v1.3.2\n## Bug Fixes\n- Fixed **auto-updater** with `cmd` script\n* Added progress bar\n\nPlain text paragraph";
    let blocks = parse_markdown(md);
    assert_eq!(
        blocks,
        vec![
            MarkdownBlock::Heading(1, vec![MarkdownSpan::Normal("Release v1.3.2".to_string())]),
            MarkdownBlock::Heading(2, vec![MarkdownSpan::Normal("Bug Fixes".to_string())]),
            MarkdownBlock::Bullet(vec![
                MarkdownSpan::Normal("Fixed ".to_string()),
                MarkdownSpan::Bold("auto-updater".to_string()),
                MarkdownSpan::Normal(" with ".to_string()),
                MarkdownSpan::Code("cmd".to_string()),
                MarkdownSpan::Normal(" script".to_string()),
            ]),
            MarkdownBlock::Bullet(vec![MarkdownSpan::Normal("Added progress bar".to_string())]),
            MarkdownBlock::Empty,
            MarkdownBlock::Paragraph(vec![MarkdownSpan::Normal("Plain text paragraph".to_string())]),
        ]
    );

    let spans = parse_markdown_spans("Unclosed **bold and `code`");
    assert_eq!(
        spans,
        vec![
            MarkdownSpan::Normal("Unclosed **bold and ".to_string()),
            MarkdownSpan::Code("code".to_string()),
        ]
    );
}

#[test]
fn test_build_updater_cmd_script() {
    let temp = Path::new("C:\\Users\\Test User\\AppData\\Local\\Temp\\SteamProcessIdler_update.exe");
    let cur = Path::new("D:\\Tools\\Steam Process Idler\\SteamProcessIdler.exe");
    let script = build_updater_cmd_script(temp, cur, 4242);

    assert!(script.contains("@echo off"));
    assert!(script.contains("set \"TARGET_PID=4242\""));
    assert!(script.contains("move /Y \"%SRC%\" \"%DST%\""));
    assert!(script.contains("start \"\" /D \"%DST_DIR%\" \"%DST%\""));
    assert!(script.contains("del /F /Q \"%~f0\""));
}

#[test]
fn test_verify_downloaded_executable() {
    let dir = std::env::temp_dir();
    let valid_path = dir.join("spi_test_valid_pe.exe");
    let invalid_path = dir.join("spi_test_invalid_pe.exe");

    let mut pe_bytes = vec![0u8; 2048];
    pe_bytes[0] = 0x4D;
    pe_bytes[1] = 0x5A;
    std::fs::write(&valid_path, &pe_bytes).unwrap();
    assert!(verify_downloaded_executable(&valid_path, Some(2048)).is_ok());
    assert!(verify_downloaded_executable(&valid_path, Some(4096)).is_err());

    let bad_bytes = vec![0x7F; 2048];
    std::fs::write(&invalid_path, &bad_bytes).unwrap();
    assert!(verify_downloaded_executable(&invalid_path, Some(2048)).is_err());

    let _ = std::fs::remove_file(&valid_path);
    let _ = std::fs::remove_file(&invalid_path);
}
