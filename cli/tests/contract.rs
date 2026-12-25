use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::Stdio,
    time::Duration,
};
#[test]
fn versions_agree() {
    for file in ["plugin", "marketplace"] {
        let v: Value = serde_json::from_str(
            &fs::read_to_string(format!("../.claude-plugin/{file}.json")).unwrap(),
        )
        .unwrap();
        let entry = if file == "plugin" {
            &v
        } else {
            &v["plugins"][0]
        };
        assert_eq!(entry["name"], "meta-motion");
        assert_eq!(entry["version"], env!("CARGO_PKG_VERSION"));
    }
}
#[test]
fn command_status_and_guidance() {
    let t = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        support::cli()
            .current_dir(t.path())
            .args(args)
            .output()
            .unwrap()
    };
    let help = run(&["help"]);
    assert!(help.status.success());
    assert_eq!(run(&["unknown"]).stdout, help.stdout);
    assert_eq!(run(&["narrate"]).status.code(), Some(2));
    assert_eq!(run(&["show", "absent"]).status.code(), Some(1));
    assert!(run(&["dev", "export_kb", "--help"]).status.code() == Some(1));
    assert!(!t.path().join("--help").exists());
    let flags = run(&["-v", "show", "I02", "-h"]);
    assert_eq!(flags.stdout, run(&["show", "I02", "-h"]).stdout);
    let r = run(&["registry", "--portrait"]);
    let lines = String::from_utf8(r.stdout).unwrap();
    assert_eq!(lines.lines().count(), 14);
    for row in lines.lines() {
        let size = row.split('\t').rev().nth(3).unwrap();
        let (w, h) = size.split_once('x').unwrap();
        assert!(w.parse::<u32>().unwrap() < h.parse::<u32>().unwrap());
    }
}
#[test]
fn no_command_serves_local_catalog_and_rejects_other_hosts() {
    let t = tempfile::tempdir().unwrap();
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut server = support::cli()
        .args([
            "--no-open",
            "--port",
            &occupied.local_addr().unwrap().port().to_string(),
        ])
        .env("HOME", t.path())
        .env("USERPROFILE", t.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(server.stdout.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = stdout.read_line(&mut line);
        let _ = tx.send(line);
    });
    let result = std::panic::catch_unwind(|| {
        let line = rx.recv_timeout(Duration::from_secs(45)).unwrap();
        let host = line
            .split("http://")
            .nth(1)
            .unwrap()
            .split('/')
            .next()
            .unwrap();
        assert!(host.starts_with("127.0.0.1:") && line.contains("/motion/"));
        assert_ne!(host, occupied.local_addr().unwrap().to_string());
        let get = |h: &str, url: &str| {
            let mut socket = TcpStream::connect(host).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            write!(
                socket,
                "GET {url} HTTP/1.1\r\nHost: {h}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).unwrap();
            response
        };
        assert!(
            get("invalid.test", "/motion/")
                .lines()
                .next()
                .unwrap()
                .contains("403")
        );
        let response = get(host, "/motion/");
        assert!(
            response.contains("window.MOTION_MEDIA = 'origin'")
                && !response.contains("← PillDocKb")
                && !response.contains("/static/")
        );
        let path = t.path().join(".cache/meta-motion/kb/motion");
        assert_eq!(
            response.split_once("\r\n\r\n").unwrap().1,
            fs::read_to_string(path.join("index.html")).unwrap()
        );
    });
    let _ = server.kill();
    server.wait().unwrap();
    if let Err(err) = result {
        std::panic::resume_unwind(err);
    }
}
#[cfg(unix)]
#[test]
fn registry_add_accepts_host_snippets_without_network() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().canonicalize().unwrap();
    fs::write(
        dir.join("index.html"),
        r#"<div data-width="1080" data-height="1920"></div>"#,
    )
    .unwrap();
    fs::write(dir.join("part.html"),r#"<div data-width="1920" data-height="1080" data-composition-id="part" data-duration="5"></div>"#).unwrap();
    let stub = dir.join("npx");
    fs::write(&stub,r#"#!/bin/sh
test "$1" = --yes && test "$3" = add && test "$5" = --dir && test "$7" = --json && test "$8" = --no-clipboard || exit 2
printf 'ok\n{"ok":true,"written":["%s/part.html","%s/img/photo.jpg"],"snippet":"<div data-duration=\\"4.8\\"></div>"}\n' "$6" "$6"
"#).unwrap();
    fs::set_permissions(stub, fs::Permissions::from_mode(0o755)).unwrap();
    for cmd in ["add", "registry-add"] {
        let result = support::cli()
            .env("PATH", &dir)
            .args([cmd, "instagram-follow", "--dir"])
            .arg(&dir)
            .args(["--start", "0.5", "--track", "2"])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        for note in [
            "data-start=\"0.5\"",
            "data-track-index=\"2\"",
            "data-duration=\"4.8\"",
            "비율 다름",
            "견본 그림 1개",
            "브랜드 흉내",
        ] {
            assert!(text.contains(note), "{text}");
        }
    }
    fs::remove_file(dir.join("part.html")).unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.join("part.html")).unwrap();
    let linked = support::cli()
        .env("PATH", &dir)
        .args(["registry-add", "instagram-follow", "--dir"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        !linked.status.success() && String::from_utf8_lossy(&linked.stderr).contains("링크"),
        "{linked:?}"
    );
}

mod support;
