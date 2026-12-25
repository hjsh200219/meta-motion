use super::*;
#[test]
fn prompt_and_skill_pages() {
    let ld = r#"<script type="application/ld+json">{"name":"T","uploadDate":"2026-09-26","contentUrl":"https://m/v.mp4","thumbnailUrl":["https://m/p.webp"],"width":1920,"height":1080,"creator":{"name":"A","url":"https://x.com/a"}}</script>"#;
    let tags = r#"<a href="/tags/charts">Charts</a><a href="/tags/code">Code</a><a href="/tags/charts">x</a>"#;
    let p=parse_pm("a-1",&format!("{ld}{tags}<h2 class=\"text-xs font-medium text-muted-foreground\">Prompt</h2><div id=\"entry-prompt\" class=\"x\">Make &lt;inputs&gt; &amp; go</div><script>evil()</script>taken directly from<!-- --> <a href=\"https://x.com/a/status/1\">post</a><dl><dt>Model</dt><dd>Opus 5.5</dd><dt>Iterations</dt><dd>One-shot</dd></dl>")).unwrap();
    assert_eq!(p["prompt"], "Make <inputs> & go");
    assert_eq!(p["tags"], json!(["charts", "code"]));
    assert_eq!(p["source"], "https://x.com/a/status/1");
    assert_eq!(p["model"], "Opus 5.5");
    assert_eq!(p["size"], "1920x1080");
    let s=parse_pm("b-1",&format!("{ld}{tags}<h2 class=\"text-xs font-medium text-muted-foreground\">Skill</h2><p class=\"y\">Does &amp; renders.</p><div><code class=\"z\">npx skills add o/r</code></div><a href=\"https://github.com/o/r\" class=\"w\">View repo</a>")).unwrap();
    assert_eq!(
        s["prompt"],
        "Does & renders.\n설치: npx skills add o/r\nrepo: https://github.com/o/r"
    );
}
#[test]
fn collection_regressions() {
    assert!(validate_pm(0, 0, 233, &[]).is_err());
    assert!(validate_pm(10, 10, 233, &[]).is_err());
    assert!(validate_pm(5, 9, 0, &[]).is_err());
    assert!(validate_pm(230, 240, 233, &[]).is_ok());
    assert_eq!(
        unfinished(
            &["A".into(), "B".into(), "C".into()],
            &["A".into()].into_iter().collect()
        ),
        vec!["B", "C"]
    );
}
#[test]
fn remote_video_protocols_are_limited() {
    assert!(media_url("https://media.prompt-motion.com/a-b/c.mp4"));
    for x in [
        "file:///etc/passwd",
        "http://media.prompt-motion.com/a.mp4",
        "https://evil.invalid/a.mp4",
        "https://media.prompt-motion.com/a.mp4?x=1",
    ] {
        assert!(!media_url(x), "{x}");
    }
}

#[test]
#[ignore = "requires baseline Git objects and Python for migration verification"]
fn differential_saved_cards_and_registry() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "motion",
        "build_pm",
        "build_pm_ko",
        "build_hf",
        "build_hf_ko",
        "build_card_anim",
    ] {
        let o = Command::new("git")
            .args(["show", &format!("161dcc9:skills/meta-motion/{name}.py")])
            .current_dir(crate::skill())
            .output()
            .unwrap();
        assert!(o.status.success());
        fs::write(tmp.path().join(format!("{name}.py")), o.stdout).unwrap();
    }
    fs::create_dir(tmp.path().join("data")).unwrap();
    for entry in fs::read_dir(data()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            fs::copy(&p, tmp.path().join("data").join(p.file_name().unwrap())).unwrap();
        }
    }
    let code = r#"import json,sys
sys.path.insert(0,sys.argv[1])
import motion,build_pm_ko as pm,build_card_anim as ca,build_hf_ko as hf
out={'anim_checks':[[b,ca.check(b)] for b in ['<script>','<video>','@import','https://example.invalid/x','url(test)','onclick=1','transition: all','animation-play-state:running','@keyframes A{} .a{animation: A 1s infinite}']], 'specs':[ca.spec(c) for c in motion.CARDS], 'hashes':[ca.sha(c) for c in motion.CARDS], 'checks':[], 'hf_hashes':[], 'pm_hashes':[], 'harness':ca.HARNESS}
for c in motion.CARDS+motion.MORE:
 out['checks'].append(pm.check(c,{'prompt':'','_dur':(c.get('dx') or {}).get('base')}))
for e in motion.EXAMPLES:out['pm_hashes'].append(pm.sha(e))
for it in hf.REG['items']:out['hf_hashes'].append(hf.sha(it,'분류'))
print(json.dumps(out,ensure_ascii=False))
"#;
    let pyexe = std::env::var("META_MOTION_BASELINE_PYTHON").unwrap_or("python3".into());
    let o = Command::new(pyexe)
        .args(["-c", code, tmp.path().to_str().unwrap()])
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env_remove("JEV_API_KEY")
        .env_remove("FISH_AUDIO_API_KEY")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let oracle: Value = serde_json::from_slice(&o.stdout).unwrap();
    let cards = crate::read_json(&data().join("motion.json")).unwrap();
    let mut all = cards.as_array().unwrap().clone();
    let pm = crate::read_json(&data().join("prompt_motion_ko.json")).unwrap();
    let examples = crate::read_json(&data().join("prompt_motion.json")).unwrap();
    for c in pm.as_object().unwrap().values() {
        all.push(c.clone());
    }
    let hfk = crate::read_json(&data().join("hf_registry_ko.json")).unwrap();
    for c in hfk
        .as_object()
        .unwrap()
        .values()
        .filter(|c| !s(&c["tpl"]).is_empty())
    {
        all.push(c.clone());
    }
    for name in [
        "anim_skills.json",
        "anim_herk_paper.json",
        "anim_herk_glow2.json",
    ] {
        let d = crate::read_json(&data().join(name)).unwrap();
        all.extend(d["items"].as_object().unwrap().values().cloned());
    }
    let mut total = 0;
    for pair in oracle["anim_checks"].as_array().unwrap() {
        assert_eq!(json!(card::check(s(&pair[0]))), pair[1]);
        total += 1;
    }
    for (i, c) in cards.as_array().unwrap().iter().enumerate() {
        assert_eq!(card::spec(c), oracle["specs"][i], "spec {}", s(&c["code"]));
        assert_eq!(
            card::sha(c),
            s(&oracle["hashes"][i]),
            "sha {}",
            s(&c["code"])
        );
        total += 2;
    }
    for (i, c) in all.iter().enumerate() {
        assert_eq!(
            json!(check(c, &json!({"prompt":"","_dur":c["dx"]["base"]}))),
            oracle["checks"][i],
            "validation {i}"
        );
        total += 1;
    }
    for (i, e) in examples.as_array().unwrap().iter().enumerate() {
        assert_eq!(pm::pm_sha(e), s(&oracle["pm_hashes"][i]));
        total += 1;
    }
    let reg = crate::read_json(&data().join("hf_registry.json")).unwrap();
    for (i, it) in reg["items"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            hf::sha(it, "분류").unwrap(),
            s(&oracle["hf_hashes"][i]),
            "registry {}",
            s(&it["name"])
        );
        total += 1;
    }
    assert_eq!(
        include_str!("build_card_anim-harness.txt"),
        s(&oracle["harness"])
    );
    eprintln!("dev differential checks {total}, differences 0");
}

#[test]
fn card_page_entities_fields_and_categories() {
    let page = r#"<section class="sec" id="cat-test"><h2>제목 &amp; 자막</h2><article class="mcard" id="T00" data-name="카드 &amp; 이름" data-en="Title" data-ind="가 나" data-d3="1" data-tpl="{title}"><p class="plain">설명 &lt;그림&gt;</p><div class="meta"><span>⏱ 3초</span><span>이럴 때 · 안내</span></div><span class="lab">제목<em>필수</em></span><input type="text" data-f="title" data-opt="1" data-ex="A &amp; B"></article>"#;
    let dx = json!({"T00":{"dx":{"kind":"scene"}}});
    let cards = pm::parse_cards(page, &dx).unwrap();
    assert_eq!(cards.len(), 1);
    let c = &cards[0];
    assert_eq!(c["name"], "카드 & 이름");
    assert_eq!(c["plain"], "설명 <그림>");
    assert_eq!(c["cat"], "제목 & 자막");
    assert_eq!(c["len"], "3초");
    assert_eq!(c["when"], "안내");
    assert_eq!(
        c["fields"],
        json!([{"k":"title","label":"제목","opt":true,"ex":"A & B"}])
    );
    assert_eq!(c["dx"], dx["T00"]["dx"]);
    assert!(pm::parse_cards(&page.replace(" data-name=\"카드 &amp; 이름\"", ""), &dx).is_err());
}

#[test]
fn limit_and_rounding_preserve_python_rules() {
    assert_eq!(limit(&[], 5).unwrap(), 5);
    assert_eq!(limit(&["--limit".into(), "0".into()], 5).unwrap(), 0);
    assert_eq!(limit(&["--limit".into(), "-1".into()], 5).unwrap(), 4);
    assert!(limit(&["--limit".into(), "invalid".into()], 5).is_err());
    assert!(limit(&["--limit".into()], 5).is_err());
    assert_eq!(rounded(2.55, 1), 2.5);
    assert_eq!(rounded(2.65, 1), 2.6);
    assert_eq!(rounded(0.1235, 3), 0.123);
}

#[test]
fn http_methods_headers_and_preview_statuses_match_baseline() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut requests = vec![];
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut input = vec![];
            while !input.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                input.push(byte[0]);
                assert!(input.len() < 16384);
            }
            let text = String::from_utf8(input).unwrap();
            let status = if text.starts_with("GET /alive ") {
                206
            } else if text.starts_with("GET /created ") {
                201
            } else {
                200
            };
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 {status} OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndata"
                    )
                    .as_bytes(),
                )
                .unwrap();
            requests.push(text);
        }
        requests
    });
    assert_eq!(
        get_with_agent(&format!("{base}/source"), false, "Python-urllib/3.11", 30).unwrap(),
        b"data"
    );
    assert_eq!(get(&format!("{base}/poster"), false).unwrap(), b"data");
    assert!(alive(&format!("{base}/alive")));
    assert!(!alive(&format!("{base}/created")));
    let requests = server.join().unwrap();
    for (i, raw) in requests.iter().enumerate() {
        let lines = raw.lines().collect::<Vec<_>>();
        assert!(lines[0].starts_with("GET "));
        let headers = lines
            .iter()
            .skip(1)
            .filter_map(|line| line.split_once(':'))
            .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string()))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(
            headers["user-agent"],
            if i == 0 {
                "Python-urllib/3.11"
            } else if i == 1 {
                "meta-motion-plugin/1 (internal reference)"
            } else {
                "meta-motion-plugin/1"
            }
        );
        assert_eq!(headers["accept-encoding"], "identity");
        assert_eq!(headers["connection"], "close");
        if i >= 2 {
            assert_eq!(headers["range"], "bytes=0-1")
        } else {
            assert!(!headers.contains_key("range"))
        }
    }
}
