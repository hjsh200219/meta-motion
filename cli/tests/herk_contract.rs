use std::fs;
#[test]
fn card_rejects_unknown_before_writing_output() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir
        .path()
        .join(".cache/meta-motion/herk-edit-kit/style-library");
    fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("registry.json"), r#"{"styles":[{"cards":[]}]}"#).unwrap();
    let output = support::cli()
        .args(["dev", "build_herk", "card", "unknown-card"])
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("없는 카드"));
    assert!(!dir.path().join("compositions").exists());
}

mod support;
