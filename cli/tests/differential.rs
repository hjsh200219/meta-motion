//! 기준 커밋에서 코드와 바뀐 안내를 복원한다. 생성물 비교는 안내 위치만 치환한다.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;
#[path = "support/guidance.rs"]
mod guidance;
const BASE: &str = "161dcc9cdebe716eabd09e1a27d9b26b47d965ef";
fn old(temp: &Path) -> PathBuf {
    let path = temp.join("skill");
    fs::create_dir_all(&path).unwrap();
    for file in [
        "motion",
        "hf",
        "fonts",
        "animskills",
        "cokac",
        "build_cokac",
        "export_kb",
        "catalog",
        "setup",
        "jev",
    ] {
        let result = Command::new("git")
            .args(["show", &format!("{BASE}:skills/meta-motion/{file}.py")])
            .output()
            .unwrap();
        assert!(result.status.success(), "git show {file}");
        fs::write(path.join(format!("{file}.py")), result.stdout).unwrap();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("skills/meta-motion");
    guidance::restore_inputs(&root, &path);
    fs::create_dir(path.join("narrate")).unwrap();
    path
}
fn invoke(temp: &Path, path: &Path, file: &str, args: &[&str], before: bool) -> Output {
    let mut cmd = if before {
        let mut x = Command::new("python3");
        x.arg(path.join(format!("{file}.py")));
        x
    } else {
        let mut x = support::cli();
        if file != "motion" {
            x.args(["dev", file]);
        }
        x
    };
    cmd.args(args)
        .current_dir(temp)
        .env("HOME", temp)
        .env("USERPROFILE", temp)
        .env("JEV_API_KEY", "fixture-jev-123456")
        .env("FISH_AUDIO_API_KEY", "fixture-fish-123456")
        .output()
        .unwrap()
}
fn compare(a: Output, b: Output, args: &[&str]) {
    assert_eq!(
        a.status.code(),
        b.status.code(),
        "{args:?} {:?}",
        String::from_utf8_lossy(&b.stderr)
    );
    for (before, after) in [(a.stdout, b.stdout), (a.stderr, b.stderr)] {
        let text = String::from_utf8(before)
            .unwrap()
            .replace("python3 motion.py", "meta-motion")
            .replace("python3 export_kb.py", "meta-motion dev export_kb")
            .replace("python3 animskills.py", "meta-motion dev animskills")
            .replace("fonts.py list", "meta-motion fonts list")
            .replace("fonts.py pick", "meta-motion fonts pick");
        let expected = text.as_bytes();
        if expected != after {
            let p = expected
                .iter()
                .zip(&after)
                .position(|(a, b)| a != b)
                .unwrap_or(expected.len().min(after.len()));
            panic!(
                "{args:?} byte {p}: {:?} vs {:?}",
                String::from_utf8_lossy(&expected[p..expected.len().min(p + 120)]),
                String::from_utf8_lossy(&after[p..after.len().min(p + 120)])
            );
        }
    }
}
#[test]
#[ignore = "git show + Python 3"]
fn commands() {
    let t = TempDir::new().unwrap();
    let d = t.path();
    let src = old(d);
    let cases: &[&[&str]] = &[
        &["help"],
        &["unknown"],
        &["list"],
        &["list", "자막"],
        &["list", "--cards"],
        &["fields", "I02"],
        &["order", "T01", "I02", "-v", "--template", "navy-lime"],
        &["search", "잉크"],
        &["search", "남색", "라임"],
        &["search", "--cards", "로고"],
        &["search", "--kind", "theme"],
        &["show", "does-not-exist"],
        &[
            "show",
            "I02",
            "--template",
            "navy-lime",
            "--mix",
            "mix-deep-042",
        ],
        &["show", "as-graph"],
        &["theme", "navy-lime"],
        &["theme"],
        &["examples"],
        &["examples", "chart"],
        &["example", "no-item"],
        &["mixes"],
        &["mixes", "deep"],
        &["registry"],
        &["registry", "--portrait"],
        &["registry", "--template", "missing-id"],
        &["registry", "caption", "karaoke"],
        &["registry", "--type", "block", "로고"],
        &["registry", "XXX-no-match"],
        &["add", "canopy-part-title"],
        &["registry-add"],
        &["technique"],
        &["technique", "gsap"],
        &["technique", "--group", "웹"],
        &["technique", "unknown"],
        &["setup", "--check"],
    ];
    for a in cases {
        compare(
            invoke(d, &src, "motion", a, true),
            invoke(d, &src, "motion", a, false),
            a,
        );
    }
    let a = ["--help"];
    compare(
        invoke(d, &src, "export_kb", &a, true),
        invoke(d, &src, "export_kb", &a, false),
        &a,
    );
    eprintln!("{} commands matched", cases.len() + 1);
}
fn files(root: &Path, rel: &Path) -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    for entry in fs::read_dir(root.join(rel)).unwrap() {
        let path = rel.join(entry.unwrap().file_name());
        if root.join(&path).is_dir() {
            paths.extend(files(root, &path))
        } else {
            paths.insert(path);
        }
    }
    paths
}
#[test]
#[ignore = "git show + Python 3"]
fn exported_bytes() {
    let t = TempDir::new().unwrap();
    let d = t.path();
    let src = old(d);
    for args in [&["out"][..], &["out", "--base-only"][..]] {
        let a = invoke(d, &src, "export_kb", args, true);
        assert!(a.status.success(), "{a:?}");
        fs::rename(d.join("out"), d.join("old")).unwrap();
        let b = invoke(d, &src, "export_kb", args, false);
        compare(a, b, args);
        let paths = files(&d.join("old"), Path::new(""));
        assert_eq!(paths, files(&d.join("out"), Path::new("")));
        for p in &paths {
            let mut a = fs::read(d.join("old").join(p)).unwrap();
            if let Some(file) = p.to_str()
                && matches!(
                    file,
                    "index.html"
                        | "anim_skills.json"
                        | "anim_herk_paper.json"
                        | "anim_herk_glow2.json"
                )
            {
                a = guidance::update(file, std::str::from_utf8(&a).unwrap()).into_bytes();
            }
            let b = fs::read(d.join("out").join(p)).unwrap();
            assert!(
                a == b,
                "{p:?} {} != {} at {:?}",
                a.len(),
                b.len(),
                a.iter().zip(&b).position(|(x, y)| x != y)
            );
        }
        eprintln!("{args:?} {} files matched", paths.len());
        for name in ["out", "old"] {
            fs::remove_dir_all(d.join(name)).unwrap();
        }
    }
}

mod support;
