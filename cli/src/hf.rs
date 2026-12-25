use crate::motion::{registry, s};
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{LazyLock, OnceLock},
};

static SIZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"data-width="(\d+)"[^>]*?data-height="(\d+)""#).unwrap());
pub fn items() -> &'static Value {
    static ITEMS: OnceLock<Value> = OnceLock::new();
    ITEMS.get_or_init(|| {
        Value::Object(
            registry()["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| (s(&v["name"]).into(), v.clone()))
                .collect(),
        )
    })
}
pub fn license_of(id: &str) -> String {
    items()[id]["license"]
        .as_str()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| s(&registry()["license"]))
        .to_owned()
}
pub fn brand_of(id: &str) -> bool {
    static HANDLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@\w").unwrap());
    let it = &items()[id];
    !it.is_null()
        && (id.split('-').any(|x| {
            matches!(
                x,
                "instagram"
                    | "tiktok"
                    | "spotify"
                    | "slack"
                    | "heygen"
                    | "chatgpt"
                    | "claude"
                    | "youtube"
                    | "apple"
                    | "google"
                    | "figma"
                    | "github"
                    | "x"
                    | "twitter"
                    | "linkedin"
            )
        }) || HANDLE.is_match(s(&it["description"])))
}
fn ko() -> Result<Value> {
    let p = crate::skill().join("data/hf_registry_ko.json");
    if p.exists() {
        crate::read_json(&p)
    } else {
        Ok(json!({}))
    }
}
pub fn search(args: &[String]) -> Result<i32> {
    let kind = crate::opt(args, "--type").unwrap_or("");
    let portrait = args.iter().any(|s| s == "--portrait");
    let queries = crate::words(args, "--type");
    let rows = registry()["items"]
        .as_array()
        .context("레지스트리 목록이 없습니다")?;
    let ko = ko()?;
    let mut count = 0;
    for it in rows {
        let d = &it["dimensions"];
        if (!kind.is_empty() && it["type"] != kind)
            || (portrait && d["height"].as_u64().unwrap_or(0) <= d["width"].as_u64().unwrap_or(0))
        {
            continue;
        }
        let name = s(&it["name"]);
        let k = &ko[name];
        let tags: Vec<_> = it["tags"].as_array().unwrap().iter().map(s).collect();
        let hay = [
            name,
            s(&it["title"]),
            s(&it["description"]),
            &tags.join(" "),
            s(&k["name"]),
            s(&k["plain"]),
            s(&k["cat"]),
        ]
        .join(" ")
        .to_lowercase();
        if !queries.iter().all(|q| hay.contains(&q.to_lowercase())) {
            continue;
        }
        let size = if d["width"].is_null() {
            "크기 미표기".to_owned()
        } else {
            format!("{}x{}", d["width"], d["height"])
        };
        let dur = match &it["duration"] {
            Value::Null => String::new(),
            v if v.as_f64() == Some(0.) => String::new(),
            Value::String(t) => format!("{t}초"),
            v => format!("{v}초"),
        };
        let brand = if brand_of(name) {
            "⚠브랜드 흉내\t"
        } else {
            ""
        };
        println!(
            "{brand}{name}\t{}\t{}\t{}\t{size}\t{dur}\t{}\t{}",
            k["name"].as_str().unwrap_or(s(&it["title"])),
            s(&k["cat"]),
            s(&it["type"]),
            tags[..tags.len().min(6)].join(","),
            s(&it["description"]).chars().take(90).collect::<String>()
        );
        count += 1;
    }
    if count == 0 {
        let tags: BTreeSet<_> = rows
            .iter()
            .flat_map(|it| it["tags"].as_array().unwrap().iter().map(s))
            .collect();
        println!(
            "찾은 항목 없음 — 한국어 이름·분류나 영어 태그로 찾기: {}",
            tags.into_iter().take(80).collect::<Vec<_>>().join(" ")
        );
    }
    eprintln!(
        "\n({count}/{}개 · 목록 {} · {} · 넣기: meta-motion registry-add <이름> --dir <프로젝트>)",
        rows.len(),
        s(&registry()["fetched"]),
        s(&registry()["license"])
    );
    Ok(0)
}
fn dimensions(text: &str) -> Option<(&str, &str)> {
    let c = SIZE.captures(text)?;
    Some((c.get(1)?.as_str(), c.get(2)?.as_str()))
}
fn host(
    snippet: &str,
    id: &str,
    rel: &str,
    size: Option<(&str, &str)>,
    dur: &str,
    start: &str,
    track: &str,
) -> String {
    let mut a = indexmap::IndexMap::from([
        ("id", id),
        ("class", "clip"),
        ("data-composition-id", id),
        ("data-composition-src", rel),
        ("data-start", start),
        ("data-duration", dur),
        ("data-track-index", track),
    ]);
    if let Some((w, h)) = size {
        a.insert("data-width", w);
        a.insert("data-height", h);
    }
    if snippet.trim_start().starts_with("<div") {
        static ATTR: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"([\w-]+)="([^"]*)""#).unwrap());
        for cap in ATTR.captures_iter(snippet) {
            let (_, [key, val]) = cap.extract();
            if !matches!(key, "id" | "class" | "data-start" | "data-track-index") {
                a.insert(key, val);
            }
        }
    }
    format!(
        "<div {}></div>",
        a.iter()
            .map(|(k, v)| format!(r#"{k}="{v}""#))
            .collect::<Vec<_>>()
            .join(" ")
    )
}
fn checks(text: &str, size: Option<(&str, &str)>, project: Option<(&str, &str)>) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some((a, b)), Some((w, h))) = (size, project)
        && (a, b) != (w, h)
    {
        let big = Regex::new(r"\b(\d{4})(?:px)?\b")
            .unwrap()
            .captures_iter(text)
            .map(|c| c[1].to_owned())
            .filter(|v| (1000..=4000).contains(&v.parse().unwrap_or(0)))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(", ");
        let big = if big.is_empty() { "없음" } else { &big };
        out.push(format!("비율 다름: 항목 {a}x{b} → 프로젝트 {w}x{h}. 고칠 곳 — viewport meta · html/body 크기 · 루트 data-width/height · 폭을 정한 CSS·스크립트 상수(이 파일의 1000 넘는 수: {big}) · 아래 여백(세로는 화면 아래 20% 위로). 고친 뒤 위 host 의 data-width/height 도 {w}/{h} 로."));
    }
    let fonts = Regex::new(r"fonts\.googleapis\.com/css2\?family=([A-Za-z+]+)")
        .unwrap()
        .captures_iter(text)
        .map(|c| c[1].replace('+', " "))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    if !fonts.is_empty() {
        out.push(format!("영문 서체({fonts}) — 한글은 기본 글꼴로 떨어진다. meta-motion fonts pick 결과 서체로 @font-face·font-family·캔버스 측정용 FONT_FAMILY 를 함께 바꾼다."));
    }
    if text.contains("#a6a6a6") || text.contains("#A6A6A6") {
        out.push(
            "흐린 글자색 #A6A6A6 은 밝은 띠 위 대비 1.94:1 로 check 경고 — #838383 이하로.".into(),
        );
    }
    out
}
pub fn add(args: &[String]) -> Result<i32> {
    let name = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--")))
        .map(|(_, a)| a.as_str())
        .context("사용법: registry-add <이름> --dir <프로젝트> [--start 0] [--track 1]")?;
    if let Some(why) = registry()["excluded"].get(name) {
        bail!("{name} 은 쓰지 않는다 — {}", s(why))
    }
    if items()[name].is_null() {
        eprintln!(
            "주의: {name} 은 저장된 목록({})에 없다 — 새 항목이면 meta-motion dev build_hf 로 목록을 갱신",
            s(&registry()["fetched"])
        );
    }
    let project = crate::absolute(Path::new(crate::opt(args, "--dir").unwrap_or(".")))?;
    crate::paths::component(name)?;
    ensure!(!name.starts_with('-'), "항목 이름이 잘못되었습니다");
    crate::paths::output(&project, "index.html")?;
    let cli = crate::dev::HF;
    let (_work, mut npx) = crate::tools::command("npx")?;
    let r = npx
        .args(["--yes", cli, "add", name, "--dir"])
        .arg(&project)
        .args(["--json", "--no-clipboard"])
        .output()?;
    let stdout = String::from_utf8_lossy(&r.stdout);
    let res: Value = if let Some(i) = stdout.find('{') {
        serde_json::from_str(&stdout[i..])?
    } else {
        json!({})
    };
    if !r.status.success() || res["ok"] != true {
        let err = if r.stderr.is_empty() {
            stdout
        } else {
            String::from_utf8_lossy(&r.stderr)
        };
        let msg = err.trim();
        bail!(
            "add 실패: {}",
            msg.chars()
                .skip(msg.chars().count().saturating_sub(400))
                .collect::<String>()
        );
    }
    let main = if let Some(index) = crate::paths::optional_file(&project, "index.html")? {
        std::fs::read_to_string(index)?
    } else {
        String::new()
    };
    let mut pics = Vec::new();
    let cid = Regex::new(r#"data-composition-id="([^"]+)""#)?;
    let dur = Regex::new(r#"data-duration="([^"]+)""#)?;
    for file in res["written"].as_array().context("파일 목록 없음")? {
        let path = Path::new(s(file));
        let relative = path.strip_prefix(&project)?;
        let path = crate::paths::output(&project, relative)?;
        let rel = relative.to_string_lossy().replace('\\', "/");
        match path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" | "png" | "webp" | "gif" => {
                pics.push(rel);
                continue;
            }
            "html" => {}
            _ => continue,
        }
        let text = std::fs::read_to_string(path)?;
        let size = dimensions(&text);
        println!("# {rel}");
        if let Some(c) = cid.captures(&text) {
            let d = dur
                .captures(&text)
                .and_then(|c| c.get(1))
                .map_or("5", |v| v.as_str());
            println!(
                "장면 컴포지션 — 루트 컴포지션에 아래 host 를 넣는다(data-start·data-track-index 는 장면에 맞게):"
            );
            println!(
                "  {}",
                host(
                    s(&res["snippet"]),
                    &c[1],
                    &rel,
                    size,
                    d,
                    crate::opt(args, "--start").unwrap_or("0"),
                    crate::opt(args, "--track").unwrap_or("1")
                )
            );
        } else {
            println!(
                "붙여 넣는 조각 — 마크업·CSS 를 장면 하위 컴포지션 안에 옮기고, 움직임은 그 장면의 일시정지된 GSAP 타임라인(window.__timelines)에 건다."
            );
        }
        for note in checks(&text, size, dimensions(&main)) {
            println!("- {note}");
        }
    }
    if let Some(p) = pics.first() {
        println!(
            "- 견본 그림 {}개({}/…) — 원본 저장소의 예시(실제 인물·앨범 사진 포함)다. 영상에는 우리 사진으로 바꿔 넣는다.",
            pics.len(),
            p.rsplit_once('/').map_or(".", |x| x.0)
        );
    }
    println!(
        "출처: {}/{name} ({}) · 넣은 뒤 npx --yes {cli} check",
        s(&registry()["source"]),
        license_of(name)
    );
    if brand_of(name) {
        println!(
            "⚠브랜드 흉내 — 남의 제품 화면·로고·실제 @계정을 흉내 낸 항목이다. 그 회사·그 사람 영상이 아니면 쓰지 않는다"
        );
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_coverage() -> Result<()> {
        let ko = ko()?;
        let all = items().as_object().unwrap();
        let excluded = registry()["excluded"].as_object().unwrap();
        assert_eq!(excluded.len(), 3);
        for id in [
            "canopy-part-title",
            "glass-shard-title",
            "frost-sequence-camera-orbit",
        ] {
            assert!(excluded.contains_key(id) && !all.contains_key(id));
        }
        let cats = crate::dev::categories();
        assert_eq!(cats.len(), 16);
        assert_eq!(all.len(), 444);
        let thumbs = std::fs::read_dir(crate::skill().join("data/hf_thumb"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jpg"))
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect::<BTreeSet<_>>();
        assert_eq!(all.keys().cloned().collect::<BTreeSet<_>>(), thumbs);
        assert_eq!(ko.as_object().unwrap().len(), all.len());
        for (id, item) in all {
            assert!(
                matches!(s(&item["type"]), "block" | "component")
                    && !s(&item["description"]).is_empty()
            );
            if item["type"] == "block" {
                assert!(item["dimensions"].is_object());
            }
            assert!(
                item["preview"]
                    .as_object()
                    .unwrap()
                    .values()
                    .all(|v| s(v).starts_with("https://"))
            );
            let k = &ko[id];
            assert!(cats.iter().any(|cat| cat == s(&k["cat"])));
            let prob = k["cat_p"].as_f64().unwrap();
            assert!(prob > 0. && prob <= 1.);
            assert!(
                !s(&k["tpl"]).is_empty()
                    && !k["dx"]["beats"].as_array().unwrap().is_empty()
                    && k["dx"]["base"].as_f64().unwrap() > 0.
            );
        }
        assert!(
            brand_of("instagram-follow")
                && brand_of("blue-sweater-intro-video")
                && !brand_of("caption-highlight")
        );
        assert_eq!(license_of("caret-swap"), "MIT AND OFL-1.1");
        assert_eq!(license_of("caption-pill-karaoke"), "Apache-2.0");
        Ok(())
    }
    #[test]
    fn generated_host_keeps_attributes_and_reports_mismatches() {
        let h = host(
            r#"<div data-composition-id="lt-clean-bar" data-composition-src="compositions/lt-clean-bar.html" data-duration="4.8" data-width="1920" data-height="1080"></div>"#,
            "lt-clean-bar",
            "compositions/lt-clean-bar.html",
            Some(("1920", "1080")),
            "4.8",
            "0",
            "2",
        );
        assert_eq!(
            h,
            r#"<div id="lt-clean-bar" class="clip" data-composition-id="lt-clean-bar" data-composition-src="compositions/lt-clean-bar.html" data-start="0" data-duration="4.8" data-track-index="2" data-width="1920" data-height="1080"></div>"#
        );
        let h = host(
            "<!-- paste -->",
            "cap",
            "compositions/components/cap.html",
            None,
            "8",
            "1",
            "3",
        );
        assert!(
            h.contains("compositions/components/cap.html")
                && h.contains("data-start=\"1\"")
                && !h.contains("data-width")
        );
        let d = Some(("1080", "1920"));
        let msg=checks("https://fonts.googleapis.com/css2?family=Poppins:wght@700 width: 1600px; var W = 1400; color:#A6A6A6",Some(("1920","1080")),d).join(" ");
        for part in ["비율 다름", "1400, 1600", "Poppins", "#838383"] {
            assert!(msg.contains(part), "{msg}");
        }
        assert!(checks("<div></div>", d, d).is_empty());
    }
}
