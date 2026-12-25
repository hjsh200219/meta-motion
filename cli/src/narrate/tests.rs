use super::*;
use std::collections::BTreeMap;
use std::process::Command;
fn baseline(dir: &Path) {
    for name in ["narrate.mjs", "tts-normalize.mjs", "ko-read.mjs"] {
        let result = Command::new("git")
            .args([
                "show",
                &format!("161dcc9:skills/meta-motion/narrate/{name}"),
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(result.status.success());
        fs::write(dir.join(name), result.stdout).unwrap();
    }
}
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, result: &mut BTreeMap<String, Vec<u8>>) {
        let mut files = fs::read_dir(dir)
            .unwrap()
            .map(|p| p.unwrap().path())
            .collect::<Vec<_>>();
        files.sort();
        for path in files {
            if path.is_dir() {
                walk(base, &path, result);
            } else {
                result.insert(
                    path.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(dir, dir, &mut result);
    result
}
#[test]
fn sentence_boundaries_and_key() {
    assert_eq!(js_fixed(1.125, 2), "1.13");
    assert_eq!(js_fixed(1.0625, 3), "1.063");
    assert_eq!(js_fixed(0.145, 2), "0.14");
    assert_eq!(
        sentences("안녕하세요. 숫자는 삼십퍼센트입니다! 다음? 끝"),
        ["안녕하세요.", "숫자는 삼십퍼센트입니다!", "다음?", "끝"]
    );
    assert_eq!(cache_key("안녕하세요."), "edb4db988d31847a7f5d5642f0191078");
}
#[test]
fn fish_errors_and_request() {
    let dir = tempfile::tempdir().unwrap();
    for (status, data, expected) in [
        (402, b"credits".to_vec(), "Fish Audio 402: credits"),
        (200, vec![0; 8], "오디오가 너무 작다 (8B)"),
    ] {
        let server = test_http::Mock::new(move |_| (status, data.clone()));
        let error = synth(
            "숫자 삼십퍼센트",
            &dir.path().join("fail.mp3"),
            "fish-test-0123456789",
            &server.endpoint,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(expected), "{error}");
        assert!(!dir.path().join("fail.mp3").exists());
        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].headers["model"], MODEL);
        assert_eq!(
            requests[0].headers["authorization"],
            "Bearer fish-test-0123456789"
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&requests[0].body).unwrap(),
            json!({"text":"숫자 삼십퍼센트","reference_id":REFERENCE,"format":"mp3","prosody":{"speed":1}})
        );
    }
}
#[test]
#[ignore = "기준 Node.js와 ffmpeg로 내레이션 파일을 대조하는 시험"]
fn differential_synthesis_cache_and_files() {
    let dir = tempfile::tempdir().unwrap();
    baseline(dir.path());
    let silent = dir.path().join("response.mp3");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=44100:cl=mono",
            "-t",
            "1.1",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
        ])
        .arg(&silent)
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = fs::read(silent).unwrap();
    assert!(bytes.len() > MIN_BYTES);
    let server = test_http::Mock::new(move |_| (200, bytes.clone()));
    let script = dir.path().join("대본.txt");
    fs::write(
        &script,
        "안녕하세요. 오늘 5개를 봅니다.\n\n안녕하세요. 30%를 확인해요.",
    )
    .unwrap();
    let out = dir.path().join("결과 ' 폴더");
    fs::write(dir.path().join("driver.mjs"),r#"const endpoint=process.argv[2];const args=process.argv.slice(3);const original=globalThis.fetch;globalThis.fetch=(url,options)=>{if(url!=='https://api.fish.audio/v1/tts')throw Error('외부 요청 차단');return original(endpoint,options);};process.argv=[process.argv[0],new URL('./narrate.mjs',import.meta.url).pathname,...args];await import('./narrate.mjs');"#).unwrap();
    let args = vec![
        script.to_string_lossy().into_owned(),
        "--out".into(),
        out.to_string_lossy().into_owned(),
    ];
    let (_work, mut node) = crate::tools::command("node").unwrap();
    let old = node
        .arg(dir.path().join("driver.mjs"))
        .arg(&server.endpoint)
        .args(&args)
        .env("FISH_AUDIO_API_KEY", "fish-test-0123456789")
        .output()
        .unwrap();
    assert!(
        old.status.success(),
        "{}",
        String::from_utf8_lossy(&old.stderr)
    );
    let old_tree = tree(&out);
    let old_requests = server.requests.lock().unwrap().clone();
    server.requests.lock().unwrap().clear();
    fs::remove_dir_all(&out).unwrap();
    let mut log = Vec::new();
    assert_eq!(
        execute(
            &args,
            Some("fish-test-0123456789"),
            &server.endpoint,
            &mut log
        )
        .unwrap(),
        0
    );
    let new_tree = tree(&out);
    assert_eq!(
        old_tree.keys().collect::<Vec<_>>(),
        new_tree.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in &old_tree {
        assert_eq!(bytes, &new_tree[name], "생성 파일 {name}");
    }
    assert_eq!(old.stdout, log);
    let requests = server.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), old_requests.len());
    for (old, new) in old_requests.iter().zip(&requests) {
        assert_eq!(old.body, new.body);
        assert_eq!(old.headers["model"], new.headers["model"]);
        assert_eq!(old.headers["authorization"], new.headers["authorization"]);
    }
    let mut cached = Vec::new();
    assert_eq!(
        execute(
            &args,
            Some("fish-test-0123456789"),
            &server.endpoint,
            &mut cached
        )
        .unwrap(),
        0
    );
    assert_eq!(server.requests.lock().unwrap().len(), requests.len());
    assert!(
        String::from_utf8(cached)
            .unwrap()
            .contains("과금 0자 · 캐시 적중 4")
    );
    let mut dry = args.clone();
    dry.push("--dry-run".into());
    let mut dry_log = Vec::new();
    assert_eq!(
        execute(&dry, None, &server.endpoint, &mut dry_log).unwrap(),
        0
    );
    assert_eq!(server.requests.lock().unwrap().len(), requests.len());
    let mut force = args;
    force.push("--force".into());
    let mut forced = Vec::new();
    assert_eq!(
        execute(
            &force,
            Some("fish-test-0123456789"),
            &server.endpoint,
            &mut forced
        )
        .unwrap(),
        0
    );
    assert_eq!(server.requests.lock().unwrap().len(), requests.len() + 4);
    eprintln!(
        "내레이션 차등 2장면 · {}파일 · 요청 {}개 · 캐시/강제/미리보기 · 차이 0",
        old_tree.len(),
        requests.len()
    );
}
