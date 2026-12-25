#[allow(dead_code)]
#[path = "../src/normalize.rs"]
mod normalize;

#[test]
fn baseline_normalization() {
    assert_eq!(
        normalize::normalize("9:16 세로, 16:10 가로 영상")["text"],
        "구 대 십육 세로, 십육 대 십 가로 영상"
    );
    assert_eq!(
        normalize::normalize("화면비 9:16으로")["text"],
        "화면비 구 대 십육으로"
    );
    assert_eq!(
        normalize::normalize("09:00에 시작")["text"],
        "아홉시에 시작"
    );
}

#[test]
#[ignore = "기준 커밋과 Node.js가 필요한 차등 시험"]
fn differential_normalization() {
    use std::{fs, process::Command};
    let dir = tempfile::tempdir().unwrap();
    for name in ["tts-normalize.mjs", "ko-read.mjs"] {
        let out = Command::new("git")
            .args([
                "show",
                &format!("161dcc9:skills/meta-motion/narrate/{name}"),
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(out.status.success());
        fs::write(dir.path().join(name), out.stdout).unwrap();
    }
    let mut corpus = vec![
        "출력은 $50, 입력은 $10입니다.",
        "최대 30% 인상",
        "v21.0 기준",
        "GPT-5.6과 비교",
        "16:9 세로 영상",
        "09:00에 시작",
        "9:16 세로, 16:10 가로 영상",
        "화면비 9:16으로",
        "3시 30분에",
        "3~5편을 낸다",
        "초안 → 발행",
        "70k 토큰",
        "1.4M 컨텍스트",
        "오차는 ±0.15초",
        "입력/출력 단가",
        "MCP 서버와 RAG 파이프라인",
        "1.7배로 늘었다",
        "카드 5개와 3번의 시도",
        "600,000자를 쓴다",
        "Claude가 영상을 본다",
        "ChatGPT와 GPT-5.6",
        "한 되는 7홉이다.",
        "하지만 일단 열심히 천천히 사실을 확인했다.",
        "",
        "😃 3개 𐐀 5%",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for n in [
        0, 1, 2, 3, 4, 5, 9, 10, 11, 19, 20, 21, 24, 30, 42, 99, 100, 101, 999, 1000, 10000,
        1000000,
    ] {
        for counter in [
            "개",
            "명",
            "시간",
            "년",
            "분",
            "페이지",
            "퍼센트포인트",
            "홉",
        ] {
            corpus.push(format!("{n}{counter}와 {n} {counter}를 살펴봐요."));
        }
    }
    for prefix in [
        "",
        "화면비 ",
        "화면 ",
        "비율 ",
        "가로 ",
        "정사각 ",
        "화면비\t",
        "화면비\n",
    ] {
        for time in ["09:00", "9:16", "16:10", "01:23", "24:00"] {
            for suffix in ["", " 세로", " 가로", " 정사각", "으로", "에 시작"] {
                corpus.push(format!("{prefix}{time}{suffix}"));
            }
        }
    }
    for raw in [
        "3.15%",
        "1,000원",
        "23~31개",
        "abc-GPT-1.2",
        "fooAPIbar",
        "SaaS",
        "saas",
        "Claude-3.5",
        "v1.2.03",
        "0.001M",
        "5개짜리",
        "5개별",
        "5개월",
        "1,2.3배",
        "API한글",
        "한글API",
    ] {
        corpus.push(raw.into());
    }
    fs::write(
        dir.path().join("corpus.json"),
        serde_json::to_vec(&corpus).unwrap(),
    )
    .unwrap();
    fs::write(dir.path().join("compare.mjs"),"import {normalize} from './tts-normalize.mjs'; import {readFileSync} from 'node:fs'; console.log(JSON.stringify(JSON.parse(readFileSync(new URL('./corpus.json',import.meta.url))).map(normalize)));\n").unwrap();
    let old = Command::new("node")
        .arg(dir.path().join("compare.mjs"))
        .output()
        .unwrap();
    assert!(
        old.status.success(),
        "{}",
        String::from_utf8_lossy(&old.stderr)
    );
    let expected: Vec<serde_json::Value> = serde_json::from_slice(&old.stdout).unwrap();
    assert_eq!(expected.len(), corpus.len());
    for (source, expected) in corpus.iter().zip(expected) {
        assert_eq!(normalize::normalize(source), expected, "{source:?}");
    }
    eprintln!("정규화 차등 {}입력, 차이 0", corpus.len());
}
