#![allow(dead_code)] // Shared by independent unit and integration migration suites.
use std::{fs, path::Path, process::Command};

pub const BASE: &str = "161dcc9cdebe716eabd09e1a27d9b26b47d965ef";
pub const FILES: [&str; 4] = [
    "preview.html",
    "data/anim_skills.json",
    "data/anim_herk_paper.json",
    "data/anim_herk_glow2.json",
];

pub fn baseline(file: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let result = Command::new("git")
        .args(["show", &format!("{BASE}:skills/meta-motion/{file}")])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(result.status.success(), "git show {file}");
    result.stdout
}

/// The only byte exceptions for the original HTML and stored catalog files.
pub fn update(file: &str, text: &str) -> String {
    match file {
        "preview.html" | "index.html" => text.replace("python3 motion.py ", "meta-motion "),
        "data/anim_skills.json" | "anim_skills.json" => {
            text.replace("python3 motion.py check", "meta-motion check")
        }
        "data/anim_herk_paper.json"
        | "data/anim_herk_glow2.json"
        | "anim_herk_paper.json"
        | "anim_herk_glow2.json"
        | "data/herk/kit.json" => text.replace(
            "python3 build_herk.py card ",
            "meta-motion dev build_herk card ",
        ),
        _ => text.to_owned(),
    }
}

/// Keep unchanged assets shared, but give the old implementation its original text.
pub fn restore_inputs(skill: &Path, old: &Path) {
    let data = old.join("data");
    fs::create_dir_all(&data).unwrap();
    for entry in fs::read_dir(skill.join("data")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let file = format!("data/{}", name.to_string_lossy());
        let destination = data.join(&name);
        if FILES.contains(&file.as_str()) {
            fs::write(destination, baseline(&file)).unwrap();
        } else {
            link_or_copy(&entry.path(), &destination);
        }
    }
    fs::write(old.join("preview.html"), baseline("preview.html")).unwrap();
}

#[cfg(unix)]
fn link_or_copy(source: &Path, destination: &Path) {
    std::os::unix::fs::symlink(source, destination).unwrap();
}
#[cfg(windows)]
fn link_or_copy(source: &Path, destination: &Path) {
    if source.is_dir() {
        fs::create_dir_all(destination).unwrap();
        for entry in fs::read_dir(source).unwrap() {
            let entry = entry.unwrap();
            link_or_copy(&entry.path(), &destination.join(entry.file_name()));
        }
    } else {
        fs::copy(source, destination).unwrap();
    }
}
