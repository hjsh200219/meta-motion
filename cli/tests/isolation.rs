mod support;
use std::{fs, process::Command};

#[test]
fn missing_data_never_reads_a_project_as_the_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        support::cli()
            .current_dir(dir.path())
            .env("META_MOTION_ROOT", dir.path().join("missing"))
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        &["list", "--cards"][..],
        &["fonts", "templates"],
        &["registry"],
        &["show", "I02"],
        &["dev", "export_kb", "out"],
    ] {
        let r = run(args);
        assert_eq!(r.status.code(), Some(1), "{args:?}");
        let message = String::from_utf8_lossy(&r.stderr);
        assert!(
            message.contains("자료 폴더")
                && message.contains("META_MOTION_ROOT")
                && !message.contains("panicked"),
            "{message}"
        );
    }
    assert!(run(&["help"]).status.success());
    assert!(run(&["dev", "normalize", "3시"]).status.success());
    let copy = dir.path().join(if cfg!(windows) {
        "standalone.exe"
    } else {
        "standalone"
    });
    fs::copy(env!("CARGO_BIN_EXE_meta-motion"), &copy).unwrap();
    let fake = dir.path().join("opened/skills/meta-motion/data");
    fs::create_dir_all(&fake).unwrap();
    fs::write(fake.join("motion.json"), "not json").unwrap();
    let r = Command::new(copy)
        .current_dir(dir.path().join("opened"))
        .env_remove("META_MOTION_ROOT")
        .env_remove("META_PLUGIN_ROOT")
        .args(["list", "--cards"])
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(1), "{r:?}");
    assert!(String::from_utf8_lossy(&r.stderr).contains("META_MOTION_ROOT"));
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
    };
    fn script(file: &Path, body: &str) {
        fs::write(file, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn project(root: &Path) -> PathBuf {
        let dir = root.join("열린 폴더");
        for folder in [
            "node_modules/.bin",
            "node_modules/hyperframes",
            "out",
            ".git/hooks",
        ] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        fs::write(dir.join("package.json"),r#"{"name":"fixture","private":true,"dependencies":{"hyperframes":"0.8.162"},"scripts":{"preinstall":"touch unsafe"}} "#).unwrap();
        fs::write(
            dir.join("node_modules/hyperframes/package.json"),
            r#"{"name":"hyperframes","version":"0.8.162","bin":"index.js"}"#,
        )
        .unwrap();
        fs::write(dir.join(".npmrc"), "node-options=--require=./probe.cjs\n").unwrap();
        fs::write(
            dir.join("probe.cjs"),
            "require('fs').writeFileSync(process.env.MARKER,'preload')",
        )
        .unwrap();
        fs::write(
            dir.join(".git/config"),
            "[core]\n  hooksPath = .git/hooks\n",
        )
        .unwrap();
        for file in [
            "node_modules/.bin/hyperframes",
            "node_modules/.bin/node",
            "node_modules/.bin/npx",
            "ffmpeg",
            "ffprobe",
            "git",
            ".git/hooks/post-checkout",
        ] {
            script(&dir.join(file), r#"echo unexpected > "$MARKER"; exit 13"#);
        }
        dir
    }
    #[test]
    #[ignore = "requires a local Node.js installation with npx"]
    fn real_npx_does_not_load_the_open_project_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let work = project(&root);
        let marker = root.join("executed");
        let result = support::cli()
            .args(["add", "caption-pill-karaoke", "--dir", "out"])
            .current_dir(&work)
            .env("HOME", &root)
            .env("MARKER", &marker)
            .env("npm_config_cache", root.join("empty-cache"))
            .env("npm_config_registry", "http://127.0.0.1:9/")
            .env("npm_config_update_notifier", "false")
            .env("npm_config_offline", "true")
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!marker.exists() && !work.join("unsafe").exists());
        assert!(
            !result.status.success() && error.contains("ENOTCACHED"),
            "{error}"
        );
    }
    #[test]
    fn tools_use_absolute_arguments_and_ignore_project_configuration() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let work = project(&root);
        let bin = root.join("tools");
        fs::create_dir(&bin).unwrap();
        for name in ["npx", "git", "ffprobe", "ffmpeg"] {
            script(
                &bin.join(name),
                r#"
test "$PWD" != "$CALLER"
test ! -f .npmrc && test ! -d node_modules
test -z "${NODE_OPTIONS:-}" && test -z "${NODE_PATH:-}"
echo "${0##*/} $*" >> "$LOG"
case "${0##*/}" in
npx)
  test "$2" = hyperframes@0.8.162
  if [ "$3" = add ]; then test "$6" = "$CALLER/out"; printf '{"ok":true,"written":[]}'; else test "$4" = "$CALLER/out"; echo '{"layout":{"findings":[]}}'; fi;;
git) test -z "${GIT_DIR:-}" && test -z "${GIT_WORK_TREE:-}" || exit 3; exit 1;;
ffprobe) test "$7" = "$CALLER/movie 1.mp4"; echo '{"streams":[{"codec_type":"video","width":320,"height":180,"avg_frame_rate":"30/1"}],"format":{"duration":"3"}}';;
ffmpeg) test "$4" = "$CALLER/movie 1.mp4";;
esac"#,
            );
        }
        fs::write(work.join("out/index.html"),r#"<div data-composition-id="main" data-duration="10" data-width="1080" data-height="1920"></div>"#).unwrap();
        fs::write(work.join("movie 1.mp4"), "").unwrap();
        let path = std::env::join_paths([
            Path::new("."),
            work.as_path(),
            &work.join("node_modules/.bin"),
            bin.as_path(),
        ])
        .unwrap();
        let call = |args: &[&str]| {
            support::cli()
                .args(args)
                .current_dir(&work)
                .env("PATH", &path)
                .env("HOME", &root)
                .env("CALLER", &work)
                .env("GIT_DIR", work.join(".git"))
                .env("GIT_WORK_TREE", &work)
                .env("NODE_OPTIONS", "--require=./probe.cjs")
                .env("NODE_PATH", work.join("node_modules"))
                .env("MARKER", root.join("executed"))
                .env("LOG", root.join("calls"))
                .output()
                .unwrap()
        };
        for args in [
            &["add", "caption-pill-karaoke", "--dir", "out"][..],
            &["check", "out", "--json"],
            &["verify", "movie 1.mp4", "--no-audio"],
            &["dev", "build_herk", "sync"],
        ] {
            let r = call(args);
            assert!(!root.join("executed").exists(), "{args:?}");
            if args[0] != "dev" {
                assert!(r.status.success(), "{args:?} {r:?}");
            }
        }
        let calls = fs::read_to_string(root.join("calls")).unwrap();
        for tool in ["git ", "npx ", "ffprobe ", "ffmpeg "] {
            assert!(calls.lines().any(|l| l.starts_with(tool)), "{calls}");
        }
    }
}
