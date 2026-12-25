use std::process::Command;

#[test]
#[ignore = "차등 시험은 Python과 ffmpeg 필요"]
fn synthetic_videos_match_baseline() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("verify.py");
    let source = Command::new("git")
        .args(["show", "161dcc9:skills/meta-motion/verify.py"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(source.status.success());
    std::fs::write(&old, source.stdout).unwrap();
    let cases = [
        (
            "good",
            "testsrc2=s=320x180:r=30:d=3[v];sine=f=440:d=3,volume=2.5[a]",
            true,
        ),
        (
            "black",
            "color=c=black:s=320x180:r=30:d=3[v];sine=f=440:d=3,volume=2.5[a]",
            true,
        ),
        (
            "still",
            "color=c=0x3366cc:s=320x180:r=30:d=3[v];sine=f=440:d=3,volume=2.5[a]",
            true,
        ),
        ("mute", "testsrc2=s=320x180:r=30:d=3[v]", false),
        (
            "quiet",
            "testsrc2=s=320x180:r=30:d=3[v];sine=f=440:d=3,volume=0.02[a]",
            true,
        ),
        (
            "blackhead",
            "color=c=black:s=320x180:r=30:d=0.6[b];testsrc2=s=320x180:r=30:d=2.4[m];[b][m]concat=n=2:v=1:a=0[v];sine=f=440:d=3,volume=2.5[a]",
            true,
        ),
        (
            "dead",
            "testsrc2=s=320x180:r=30:d=1.5[m1];color=c=0x3366cc:s=320x180:r=30:d=2.5[s];testsrc2=s=320x180:r=30:d=1.5[m2];[m1][s][m2]concat=n=3:v=1:a=0[v];sine=f=440:d=5.5,volume=2.5[a]",
            true,
        ),
    ];
    let mut count = 0;
    for (name, graph, audio) in cases {
        let path = dir.path().join(format!("{name}.mp4"));
        let mut make = Command::new("ffmpeg");
        make.args(["-v", "error", "-y", "-filter_complex", graph, "-map", "[v]"]);
        if audio {
            make.args(["-map", "[a]", "-c:a", "aac"]);
        }
        assert!(
            make.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-r", "30"])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        for flags in [
            vec!["--json"],
            vec!["--strict"],
            vec!["--no-audio", "--strict"],
            vec!["--size", "1080x1920", "--dur", "10", "--json"],
            vec!["--size", "320x180", "--dur", "3.05", "--json"],
        ] {
            let a = Command::new("python3")
                .arg(&old)
                .arg(&path)
                .args(&flags)
                .output()
                .unwrap();
            let b = support::cli()
                .arg("verify")
                .arg(&path)
                .args(&flags)
                .output()
                .unwrap();
            assert_eq!(
                a.status.code(),
                b.status.code(),
                "{name} {flags:?}: {}",
                String::from_utf8_lossy(&b.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&a.stdout),
                String::from_utf8_lossy(&b.stdout),
                "{name} {flags:?}"
            );
            assert_eq!(a.stderr, b.stderr);
            count += 1;
        }
    }
    let absent = dir.path().join("absent.mp4");
    let a = Command::new("python3")
        .arg(&old)
        .arg(&absent)
        .output()
        .unwrap();
    let b = support::cli().arg("verify").arg(&absent).output().unwrap();
    assert_eq!(a.status.code(), b.status.code());
    assert_eq!(a.stdout, b.stdout);
    eprintln!("verify differential {} cases, 0 differences", count + 1);
}

mod support;
