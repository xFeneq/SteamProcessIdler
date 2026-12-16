use SteamProcessIdler::error_manager::{
    anonymize_text, build_github_issue_url, format_full_report, url_encode, AppError,
    MAX_ISSUE_URL_LEN,
};

#[test]
fn test_anonymize_windows_paths() {
    let input = "Failed reading C:\\Users\\Alice\\AppData\\Local\\SteamProcessIdler\\settings.json and d:/users/Bob.Smith/Desktop/app.exe";
    let result = anonymize_text(input);
    assert!(!result.contains("Alice"));
    assert!(!result.contains("Bob.Smith"));
    assert!(result.contains("C:\\Users\\<USER>\\AppData\\Local\\SteamProcessIdler\\settings.json"));
    assert!(result.contains("d:/users/<USER>/Desktop/app.exe"));

    let public_path = "C:\\Users\\Public\\Documents\\file.txt";
    assert_eq!(anonymize_text(public_path), public_path);
}

#[test]
fn test_url_encode_basic() {
    assert_eq!(url_encode("hello world"), "hello%20world");
    assert_eq!(url_encode("a+b=c&d"), "a%2Bb%3Dc%26d");
    assert_eq!(url_encode("v1.3.2_ok-1~"), "v1.3.2_ok-1~");
}

#[test]
fn test_github_issue_url_truncation_and_anonymization() {
    let huge_details = format!(
        "Path: C:\\Users\\SecretUser\\AppData\\Local\\log.txt\n{}",
        "StackFrame::execute_long_operation_with_details() at line 123\n".repeat(300)
    );
    let err = AppError::new(
        "UPD-001",
        "updater",
        "Update Failed",
        "Could not replace binary in C:\\Users\\SecretUser\\Tools\\SteamProcessIdler.exe",
        huge_details,
    );

    let full = format_full_report(&err, "1.3.2", "Windows 11 Pro 24H2 (Build 26100)");
    assert!(!full.contains("SecretUser"));
    assert!(full.contains("<USER>"));

    let url = build_github_issue_url(&err, "1.3.2", "Windows 11 Pro 24H2 (Build 26100)");
    assert!(url.starts_with("https://github.com/xFeneq/SteamProcessIdler/issues/new?labels=bug&title="));
    assert!(url.len() <= MAX_ISSUE_URL_LEN);
    assert!(!url.contains("SecretUser"));
    assert!(url.contains("Truncated"));
}
