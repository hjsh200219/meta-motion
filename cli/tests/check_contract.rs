use std::{path::Path, process::Command};
fn write(root: &Path, file: &str, text: &str) {
    let p = root.join(file);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}
fn compare(old: &Path, project: &Path) -> usize {
    for flags in [
        vec!["--no-zone", "--json"],
        vec!["--no-zone", "--json", "--strict"],
        vec!["--no-zone"],
    ] {
        let a = Command::new("python3")
            .arg(old)
            .arg(project)
            .args(&flags)
            .output()
            .unwrap();
        let b = support::cli()
            .arg("check")
            .arg(project)
            .args(&flags)
            .output()
            .unwrap();
        assert_eq!(
            a.status.code(),
            b.status.code(),
            "{}",
            String::from_utf8_lossy(&b.stderr)
        );
        if flags.contains(&"--json") {
            let av: serde_json::Value = serde_json::from_slice(&a.stdout).unwrap();
            let bv: serde_json::Value = serde_json::from_slice(&b.stdout).unwrap();
            for key in [
                "determinism",
                "linebreak",
                "text_budget",
                "skipped",
                "zones",
            ] {
                if let (Some(aa), Some(bb)) = (av[key].as_array(), bv[key].as_array()) {
                    for i in 0..aa.len().max(bb.len()) {
                        assert_eq!(
                            aa.get(i),
                            bb.get(i),
                            "{} {key} finding {i}",
                            project.display()
                        );
                    }
                } else {
                    assert_eq!(av[key], bv[key], "{key}");
                }
            }
        }
        assert_eq!(a.stdout, b.stdout, "{} stdout", project.display());
        assert_eq!(a.stderr, b.stderr, "{} stderr", project.display());
    }
    3
}
#[test]
#[ignore = "차등 시험은 Python 필요"]
fn check_matches_saved_html_and_regressions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let old = temp.path().join("check.py");
    let source = Command::new("git")
        .args(["show", "161dcc9:skills/meta-motion/check.py"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(source.status.success());
    std::fs::write(&old, source.stdout).unwrap();
    let cases = temp.path().join("cases");
    write(
        &cases,
        "index.html",
        "<script>\nconst a=Math.random();\nsetTimeout(()=>go(),50);\ntl.to('#t',{scrambleText:{text:'A'}},1);\n</script>",
    );
    write(
        &cases,
        "compositions/s2.html",
        "<script>\ngsap.ticker.add(tick);\n// setInterval 주석\ngsap.delayedCall(1,f);\n</script>",
    );
    write(
        &cases,
        "js/scene.js",
        "const r = Math.random();\nconst n=Date.now();\nrequestAnimationFrame(f);\nconst ok=rand(seed); // Math.random 대신 시드\n",
    );
    write(&cases, "js/gsap.min.js", "Math.random();setTimeout(f)");
    write(&cases, "node_modules/x/i.js", "Math.random()");
    write(&cases, "js/shaders.iife.js", "Math.random()");
    write(
        &cases,
        "js/packed.js",
        &format!("Math.random();{}", "x".repeat(1200)),
    );
    let mut comparisons = compare(&old, &cases);
    let linebreak = temp.path().join("linebreak");
    write(
        &linebreak,
        "index.html",
        r#"<style>.fixed-line { white-space: nowrap }</style>
<h1 class="title" style="word-break:keep-all">2단계 · 파일 끌어 놓기</h1>
<p class="caption">받은 <b>파일을</b> 이 창 위로 끌어다 놓기</p>
<p class="caption"><span class="fixed-line">파일을 받아</span><br><span style="white-space:nowrap">여기에 놓기</span></p>
<h2 style="white-space: nowrap">폭이 넉넉한 한 줄</h2>
<p class="sub">한줄</p>
<p>일반 본문은 검사 대상 밖</p>
<!-- <h1>주석 속 제목</h1> -->
<script>const html = '<h1>문자열 속 제목</h1>';</script>"#,
    );
    write(
        &linebreak,
        "scene.html",
        r#"<script src="assets/linebreak.js?v=1"></script><h2 class="title">공용 도구로 적용할 제목</h2>"#,
    );
    write(
        &linebreak,
        "inline.html",
        r#"<h2 class="title">공용 도구를 부르는 제목</h2><script>KoLineBreak.apply(document.querySelector('.title'));</script>"#,
    );
    comparisons += compare(&old, &linebreak);
    let budget = temp.path().join("budget");
    write(
        &budget,
        "index.html",
        &[
            "<script src=\"assets/linebreak.js\"></script>".into(),
            format!("<h1>{}!</h1>", "가".repeat(32)),
            "<div class=\"body-copy\">첫째<br/>둘째<br>셋째</div>".into(),
            format!("<p>{}<br>{}</p>", "가".repeat(16), "가".repeat(16)),
            format!("<div class=\"caption\">{}&nbsp;１2!</div>", "A".repeat(60)),
            format!("<p>{}<b>漢</b></p>", "가".repeat(32)),
            format!("<div class=\"caption\">{}&hellip;</div>", "𠮷".repeat(32)),
            format!(
                "<p>앞<script>const text = \"{}\";</script>뒤</p>",
                "가".repeat(40)
            ),
            format!("<div>{}</div>", "가".repeat(40)),
            format!(
                "<div class=\"caption\"><span style=\"white-space: nowrap\">{}</span></div>",
                "가".repeat(17)
            ),
            "<div class=\"caption-track\">".into(),
            format!(
                "  <div class=\"caption\" data-start=\"0\">{}</div>",
                "가".repeat(20)
            ),
            format!(
                "  <div class=\"caption\" data-start=\"2\">{}</div>",
                "나".repeat(20)
            ),
            format!(
                "  <div class=\"caption\" data-start=\"4\">{}</div>",
                "다".repeat(33)
            ),
            "</div>".into(),
        ]
        .join("\n"),
    );
    comparisons += compare(&old, &budget);
    fn count_html(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                if p.is_dir() {
                    count_html(&p)
                } else {
                    usize::from(p.extension().is_some_and(|e| e == "html"))
                }
            })
            .sum()
    }
    assert_eq!(count_html(&root.join("skills/meta-motion/data")), 152);
    comparisons += compare(&old, &root.join("skills/meta-motion/data"));
    eprintln!(
        "check differential {comparisons} CLI comparisons, all saved HTML covered, 0 differences"
    );
}

#[test]
#[cfg(unix)]
fn caption_zone_calls_filter_rectangles_and_strict_warnings() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let bin = temp.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let project = temp.path().join("project");
    write(
        &project,
        "index.html",
        r#"<div data-composition-id="main" data-duration="10" data-width="1080" data-height="1920"><div data-start="0" data-duration="4"></div><div data-start="4" data-duration="6"></div></div>"#,
    );
    let stub = bin.join("npx");
    std::fs::write(&stub,r#"#!/bin/sh
printf '%s\n' "$*" >> "$CHECK_CALLS"
if [ "$CHECK_SCENARIO" = skip ]; then printf '%s' '{"browserSkipped":true}'; exit 0; fi
if [ "$CHECK_SCENARIO" = broken ]; then printf '%s' 'broken output'; exit 1; fi
printf '%s' '{"layout":{"findings":[{"code":"caption_zone_collision","rect":{"top":100,"bottom":160,"right":500}},{"code":"caption_zone_collision","rect":{"top":150,"bottom":210,"right":500}},{"code":"caption_zone_collision","rect":{"top":1640,"bottom":1700,"right":900}},{"code":"caption_zone_collision","rect":{"top":1400,"bottom":1500,"right":900}},{"code":"caption_zone_collision","rect":{"top":1000,"bottom":1100,"right":980}},{"code":"caption_zone_collision","rect":{"top":1000,"bottom":1100,"right":726}},{"code":"different_finding"}]}}'
"#).unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let calls = temp.path().join("calls");
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let invoke = |flags: &[&str], scenario: &str| {
        support::cli()
            .arg("check")
            .arg(&project)
            .arg("--json")
            .args(flags)
            .env("PATH", &path)
            .env("CHECK_CALLS", &calls)
            .env("CHECK_SCENARIO", scenario)
            .output()
            .unwrap()
    };
    let result = invoke(&[], "");
    assert_eq!(result.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        value["zones"]["top"]["findings"].as_array().unwrap().len(),
        2
    );
    assert_eq!(value["zones"]["top"]["findings"][0]["severity"], "error");
    assert_eq!(value["zones"]["top"]["findings"][1]["severity"], "warning");
    assert_eq!(value["zones"]["right"]["boxes_only"], 5);
    let arguments = std::fs::read_to_string(&calls).unwrap();
    assert_eq!(arguments.lines().count(), 3);
    assert!(arguments.contains("--yes hyperframes@0.8.162 check"));
    assert!(arguments.contains(
        "--no-contrast --caption-zone x0=0;y0=0;x1=1;y1=0.125;severity=warning;seek=0.2,0.7"
    ));
    let result = invoke(&["--strict"], "");
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["zones"]["top"]["findings"][1]["severity"], "error");
    let result = invoke(&[], "skip");
    assert_eq!(result.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(
        value["zones"]["top"]["error"]
            .as_str()
            .unwrap()
            .contains("브라우저")
    );
    let result = invoke(&[], "broken");
    assert_eq!(result.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["zones"]["top"]["error"], "broken output");
    let before = std::fs::read(&calls).unwrap();
    let result = invoke(&["--no-zone"], "");
    assert_eq!(result.status.code(), Some(0));
    assert_eq!(before, std::fs::read(&calls).unwrap());
}

mod support;
