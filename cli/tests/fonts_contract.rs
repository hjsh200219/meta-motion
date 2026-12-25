#[cfg(unix)]
use std::process::Command;
#[test]
fn fonts_templates_do_not_install() {
    let home = tempfile::tempdir().unwrap();
    let out = support::cli()
        .args(["fonts", "templates"])
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["templates"].as_object().unwrap().len(), 18);
    assert_eq!(data["catalog"].as_object().unwrap().len(), 21);
    assert!(!home.path().join("Library/Fonts").exists());
}
#[test]
#[cfg(not(windows))]
fn font_install_is_idempotent_and_preserves_source() {
    let home = tempfile::tempdir().unwrap();
    let invoke = || {
        support::cli()
            .args(["fonts", "install"])
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("LOCALAPPDATA", home.path().join("local"))
            .output()
            .unwrap()
    };
    let first = invoke();
    assert!(first.status.success());
    let first: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(first["installed"].as_array().unwrap().len(), 21);
    let again = invoke();
    assert!(again.status.success());
    let again: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(again["installed"], serde_json::json!([]));
}
#[test]
#[cfg(unix)]
#[ignore = "requires baseline Git history and Python 3"]
fn fonts_cli_differential() {
    use std::{fs, path::PathBuf};
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let temp = tempfile::tempdir().unwrap();
    let baseline = temp.path().join("fonts.py");
    let source = Command::new("git")
        .args(["show", "161dcc9:skills/meta-motion/fonts.py"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(source.status.success());
    fs::write(&baseline, source.stdout).unwrap();
    std::os::unix::fs::symlink(
        root.join("skills/meta-motion/data"),
        temp.path().join("data"),
    )
    .unwrap();
    let home = temp.path().join("home");
    fs::create_dir(&home).unwrap();
    let script = temp.path().join("script.txt");
    fs::write(&script, "신고 절차와 수수료 안내\n한글 2026").unwrap();
    let old_hist = temp.path().join("before-history.jsonl");
    let new_hist = temp.path().join("after-history.jsonl");
    let invoke = |old: bool, args: &[String]| {
        let mut c = if old {
            let mut c = Command::new("python3");
            c.arg(&baseline);
            c
        } else {
            let mut c = support::cli();
            c.arg("fonts");
            c
        };
        c.args(args)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env(
                "META_MOTION_HISTORY",
                if old { &old_hist } else { &new_hist },
            )
            .current_dir(&root)
            .output()
            .unwrap()
    };
    let data: serde_json::Value = serde_json::from_slice(
        &fs::read(root.join("skills/meta-motion/data/font-catalog.json")).unwrap(),
    )
    .unwrap();
    let mut cases = vec![
        vec!["list".into()],
        vec!["templates".into()],
        vec!["mixes".into()],
    ];
    for mood in data["MIX_MOOD"].as_object().unwrap().keys() {
        cases.push(vec!["mixes".into(), mood.clone()]);
    }
    for id in data["TEMPLATES"].as_object().unwrap().keys() {
        cases.push(vec![
            "pick".into(),
            script.to_string_lossy().into(),
            "--keyword".into(),
            "--template".into(),
            id.clone(),
        ]);
    }
    for id in data["CATALOG"].as_object().unwrap().keys() {
        cases.push(vec![
            "pick".into(),
            script.to_string_lossy().into(),
            "--keyword".into(),
            "--font".into(),
            id.clone(),
        ]);
    }
    for mood in data["FONTS"].as_object().unwrap().keys() {
        cases.push(vec![
            "pick".into(),
            script.to_string_lossy().into(),
            "--tone".into(),
            mood.clone(),
            "--mix".into(),
            "auto".into(),
        ]);
    }
    for (slug, template) in [
        ("daily-1", "black-red"),
        ("other", "white-red"),
        ("daily-1", "navy-lime"),
    ] {
        cases.push(vec![
            "record".into(),
            script.to_string_lossy().into(),
            "--slug".into(),
            slug.into(),
            "--template".into(),
            template.into(),
            "--series".into(),
            "daily".into(),
            "--title".into(),
            "제목".into(),
        ]);
    }
    cases.push(vec!["history".into()]);
    cases.push(vec!["history".into(), "1".into()]);
    cases.push(vec![
        "pick".into(),
        script.to_string_lossy().into(),
        "--series".into(),
        "daily".into(),
        "--mix".into(),
        "auto".into(),
    ]);
    let dates = regex::Regex::new(r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}").unwrap();
    let normalize = |bytes: Vec<u8>| {
        let text = String::from_utf8(bytes)
            .unwrap()
            .replace(&temp.path().display().to_string(), "<ROOT>")
            .replace("before-history.jsonl", "history.jsonl")
            .replace("after-history.jsonl", "history.jsonl")
            .replace(
                &root.join("skills/meta-motion").display().to_string(),
                "<ROOT>",
            );
        dates.replace_all(&text, "<DATE>").into_owned()
    };
    let mut count = 0;
    for args in &cases {
        let font_home = home.join("Library/Fonts");
        if font_home.exists() {
            fs::remove_dir_all(&font_home).unwrap();
        }
        let font_home_linux = home.join(".local/share/fonts");
        if font_home_linux.exists() {
            fs::remove_dir_all(&font_home_linux).unwrap();
        }
        let a = invoke(true, args);
        if font_home.exists() {
            fs::remove_dir_all(&font_home).unwrap();
        }
        if font_home_linux.exists() {
            fs::remove_dir_all(&font_home_linux).unwrap();
        }
        let b = invoke(false, args);
        assert_eq!(
            a.status.code(),
            b.status.code(),
            "{args:?}: {}",
            String::from_utf8_lossy(&b.stderr)
        );
        assert_eq!(normalize(a.stdout), normalize(b.stdout), "{args:?}");
        assert_eq!(a.stderr, b.stderr, "{args:?}");
        count += 1;
    }
    assert_eq!(
        normalize(fs::read(old_hist).unwrap()),
        normalize(fs::read(new_hist).unwrap())
    );
    println!("fonts CLI differential: {count} inputs and history files, differences 0");
}

mod support;
