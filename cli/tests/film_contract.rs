use std::process::Command;
#[test]
#[ignore = "차등 시험은 Python 필요"]
fn film_matches_baseline_files_and_stdout() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for file in ["film.py", "fonts.py", "test_film.py"] {
        let out = Command::new("git")
            .args(["show", &format!("161dcc9:skills/meta-motion/{file}")])
            .current_dir(root)
            .output()
            .unwrap();
        assert!(out.status.success());
        std::fs::write(tmp.path().join(file), out.stdout).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        root.join("skills/meta-motion/data"),
        tmp.path().join("data"),
    )
    .unwrap();
    #[cfg(windows)]
    {
        let target = tmp.path().join("data");
        std::fs::create_dir_all(target.join("fonts")).unwrap();
        for entry in std::fs::read_dir(root.join("skills/meta-motion/data/fonts")).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_file() {
                std::fs::copy(entry.path(), target.join("fonts").join(entry.file_name())).unwrap();
            }
        }
        for file in ["color_mixes.json", "linebreak.js"] {
            std::fs::copy(
                root.join("skills/meta-motion/data").join(file),
                target.join(file),
            )
            .unwrap();
        }
    }
    let script = "import test_film, json; print(json.dumps(test_film.REC, ensure_ascii=False))";
    let out = Command::new("python3")
        .args(["-c", script])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let rec = tmp.path().join("rec.json");
    std::fs::write(&rec, stdout.lines().last().unwrap()).unwrap();
    for (i, options) in [
        vec!["--template", "navy-lime", "-v"],
        vec![
            "--template",
            "black-neon",
            "-h",
            "--intro",
            "0",
            "--outro",
            "0",
        ],
        vec!["--template", "navy-lime", "--mix", "mix-deep-042"],
        vec!["-h", "--intro", "0", "--outro", "0"],
        vec![
            "--template",
            "navy-lime",
            "--source",
            "clips/my reel $(touch unsafe);.mp4",
        ],
    ]
    .iter()
    .enumerate()
    {
        let old = tmp.path().join(format!("old{i}"));
        let new = tmp.path().join(format!("new{i}"));
        let a = Command::new("python3")
            .arg(tmp.path().join("film.py"))
            .arg(&rec)
            .args(["--durs", " 3.2,5 ,2.5 "])
            .args(options)
            .arg("--out")
            .arg(&old)
            .output()
            .unwrap();
        let b = support::cli()
            .arg("film")
            .arg(&rec)
            .args(["--durs", " 3.2,5 ,2.5 "])
            .args(options)
            .arg("--out")
            .arg(&new)
            .output()
            .unwrap();
        assert_eq!(
            a.status.code(),
            b.status.code(),
            "{}",
            String::from_utf8_lossy(&b.stderr)
        );
        let normalize = |s: &[u8]| {
            String::from_utf8_lossy(s)
                .replace(
                    tmp.path().canonicalize().unwrap().to_str().unwrap(),
                    "<skill>",
                )
                .replace(tmp.path().to_str().unwrap(), "<skill>")
                .replace(root.join("skills/meta-motion").to_str().unwrap(), "<skill>")
                .replace(&format!("old{i}"), "out")
                .replace(&format!("new{i}"), "out")
        };
        assert_eq!(normalize(&a.stdout), normalize(&b.stdout));
        let mut names: Vec<_> = std::fs::read_dir(&old)
            .unwrap()
            .map(|x| x.unwrap().file_name())
            .collect();
        names.sort();
        let mut nn: Vec<_> = std::fs::read_dir(&new)
            .unwrap()
            .map(|x| x.unwrap().file_name())
            .collect();
        nn.sort();
        assert_eq!(names, nn);
        for name in names {
            assert_eq!(
                normalize(&std::fs::read(old.join(&name)).unwrap()),
                normalize(&std::fs::read(new.join(&name)).unwrap()),
                "{name:?}"
            );
        }
    }
    eprintln!("film differential 5 generated trees and stdout, 0 differences");
}

mod support;
