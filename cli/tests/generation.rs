#![cfg(unix)]
mod support;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
#[test]
#[ignore = "requires baseline Python and the built CLI"]
fn differential_generation_request_and_output() {
    use std::os::unix::fs::PermissionsExt;
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../skills/meta-motion/data");
    for fallback in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old");
        let new = tmp.path().join("new");
        let home = tmp.path().join("home");
        let tools = tmp.path().join("tools");
        fs::create_dir_all(home.join(".local/bin")).unwrap();
        fs::create_dir_all(&tools).unwrap();
        for root in [&old, &new] {
            fs::create_dir_all(root.join("skills/meta-motion/data")).unwrap();
            for name in ["motion.json", "prompt_motion.json"] {
                fs::copy(
                    data.join(name),
                    root.join("skills/meta-motion/data").join(name),
                )
                .unwrap();
            }
            fs::write(
                root.join("skills/meta-motion/data/prompt_motion_ko.json"),
                "{}",
            )
            .unwrap();
        }
        {
            let name = "build_pm_ko";
            let o = Command::new("git")
                .args(["show", &format!("161dcc9:skills/meta-motion/{name}.py")])
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .output()
                .unwrap();
            assert!(o.status.success());
            fs::write(
                old.join("skills/meta-motion").join(format!("{name}.py")),
                o.stdout,
            )
            .unwrap();
        }
        if fallback {
            for root in [&old, &new] {
                let path = root.join("skills/meta-motion/data/prompt_motion.json");
                let mut examples =
                    serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap();
                examples[0]["video"] = json!("file:///not-a-remote-video");
                fs::write(path, serde_json::to_vec(&examples).unwrap()).unwrap();
            }
        }
        let all =
            serde_json::from_slice::<Value>(&fs::read(data.join("motion.json")).unwrap()).unwrap();
        let mut c = all
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["code"] == "T06")
            .unwrap()
            .clone();
        let ex =
            serde_json::from_slice::<Value>(&fs::read(data.join("prompt_motion.json")).unwrap())
                .unwrap();
        c["id"] = ex[0]["id"].clone();
        let response = tmp.path().join("response");
        fs::write(&response, format!("```json\n{}\n```\n", json!([c]))).unwrap();
        let edb = home.join(".local/bin/edb-p");
        fs::write(
            &edb,
            "#!/bin/sh\ncat > \"$META_PORT_TASK\"\ncat \"$META_PORT_RESPONSE\"\n",
        )
        .unwrap();
        fs::set_permissions(&edb, fs::Permissions::from_mode(0o755)).unwrap();
        let probe = tools.join("ffprobe");
        fs::write(&probe, "#!/bin/sh\nprintf '10.0\\n'\n").unwrap();
        fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!(
            "{}:{}",
            tools.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let pyexe = std::env::var("META_MOTION_BASELINE_PYTHON").unwrap_or("python3".into());
        let task_old = tmp.path().join("task-old");
        let task_new = tmp.path().join("task-new");
        let mut pycmd = Command::new(&pyexe);
        pycmd
            .args(["build_pm_ko.py", "--limit", "1", "--workers", "1"])
            .current_dir(old.join("skills/meta-motion"));
        pycmd
            .env("HOME", &home)
            .env("PATH", &path)
            .env("META_PORT_TASK", &task_old)
            .env("META_PORT_RESPONSE", &response)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env_remove("JEV_API_KEY")
            .env_remove("FISH_AUDIO_API_KEY");
        let before = pycmd.output().unwrap();
        assert!(
            before.status.success(),
            "{}",
            String::from_utf8_lossy(&before.stderr)
        );
        let after = support::cli()
            .args(["dev", "build_pm_ko", "--limit", "1", "--workers", "1"])
            .env("HOME", &home)
            .env("PATH", &path)
            .env("META_MOTION_ROOT", &new)
            .env("META_PORT_TASK", &task_new)
            .env("META_PORT_RESPONSE", &response)
            .env_remove("JEV_API_KEY")
            .env_remove("FISH_AUDIO_API_KEY")
            .output()
            .unwrap();
        assert!(
            after.status.success(),
            "{}",
            String::from_utf8_lossy(&after.stderr)
        );
        assert_eq!(before.stdout, after.stdout);
        assert_eq!(before.stderr, after.stderr);
        assert_eq!(
            fs::read(task_old).unwrap(),
            fs::read(task_new).unwrap(),
            "generation request bytes"
        );
        assert_eq!(
            fs::read(old.join("skills/meta-motion/data/prompt_motion_ko.json")).unwrap(),
            fs::read(new.join("skills/meta-motion/data/prompt_motion_ko.json")).unwrap(),
            "generated catalog bytes"
        );
        eprintln!("dev mock generation comparisons 4, differences 0");
    }
}
