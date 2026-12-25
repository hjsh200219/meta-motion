use crate::{motion::s, read_json, skill};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn cache(name: &str) -> PathBuf {
    meta_common::jev::home()
        .join(".cache/meta-motion")
        .join(name)
}
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    crate::tools::git(Some(dir), args)
}
pub fn sync(dir: &Path, repo: &str, commit: Option<&str>) -> Result<String> {
    crate::paths::prepare_cache(dir.parent().context("캐시 폴더 없음")?)?;
    crate::paths::check_root(dir)?;
    if fs::symlink_metadata(dir.join(".git")).is_ok() {
        crate::paths::directory(dir, ".git")?;
    }
    let name = dir
        .file_name()
        .context("캐시 이름 없음")?
        .to_str()
        .context("캐시 경로 오류")?;
    if !dir.join(".git").exists() {
        crate::tools::git(
            None,
            &[
                "clone",
                "-q",
                "--depth",
                "1",
                "--",
                repo,
                &std::path::absolute(dir)?.to_string_lossy(),
            ],
        )?;
    }
    let head = || git(dir, &["rev-parse", "HEAD"]);
    if let Some(rev) = commit {
        ensure!(
            rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()),
            "잘못된 커밋"
        );
        if head()? == rev {
            return Ok(rev.into());
        }
    }
    if let Err(e) = git(
        dir,
        &[
            "fetch",
            "-q",
            "--depth",
            "1",
            "origin",
            commit.unwrap_or("main"),
        ],
    ) {
        let Some(rev) = commit else { return Err(e) };
        bail!(
            "{name} 고정 커밋 {} 을 받지 못해 멈춤 — 원본 저장소가 바뀌었으면 목록을 다시 만들고(cokacmotion 은 meta-motion dev build_cokac · 애니메이션 스킬은 data/anim_skills.json 의 commit) 바뀐 내용을 검토한 뒤 커밋한다",
            &rev[..7]
        );
    }
    git(dir, &["reset", "-q", "--hard", "FETCH_HEAD"])?;
    let rev = head()?;
    if let Some(pin) = commit
        && rev != pin
    {
        bail!(
            "{name} 캐시 HEAD {} 가 고정 커밋 {} 과 달라 멈춤",
            &rev[..7],
            &pin[..7]
        )
    }
    Ok(rev)
}
fn convert(src: &Value, commit: &str, date: &str, min: usize) -> Result<Value> {
    let mut rows = Vec::new();
    for demo in src["demos"].as_array().context("데모 목록 없음")? {
        let mut d = json!({});
        for key in [
            "id",
            "number",
            "title",
            "tech",
            "group",
            "scene",
            "points",
            "libraries",
            "cautions",
        ] {
            d[key] = demo.get(key).cloned().unwrap_or_else(|| {
                if matches!(key, "points" | "libraries" | "cautions") {
                    json!([])
                } else {
                    json!("")
                }
            });
        }
        rows.push(d);
    }
    ensure!(
        rows.len() >= min,
        "데모 {}개 — {min}개 미만이라 중단(색인 형식 확인)",
        rows.len()
    );
    rows.sort_by_key(|v| v["number"].as_u64());
    let groups = src["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| g.as_str().unwrap_or(s(&g["name"])))
        .collect::<Vec<_>>();
    Ok(
        json!({"source":"https://github.com/kstost/cokacmotion/tree/main/skills/aimotion","license":"MIT © 2026 kstost","commit":commit,"fetched":date,"rule":s(&src["principle"]),"groups":groups,"items":rows}),
    )
}
const REPO: &str = "https://github.com/kstost/cokacmotion.git";
fn data() -> PathBuf {
    skill().join("data/cokac.json")
}
pub fn build() -> Result<i32> {
    let dir = cache("cokacmotion");
    let commit = sync(&dir, REPO, None)?;
    let src = read_json(&crate::paths::file(&dir, "skills/aimotion/index.json")?)?;
    let out = convert(
        &src,
        &commit,
        &chrono::Local::now().date_naive().to_string(),
        150,
    )?;
    fs::write(
        crate::paths::output(&skill().join("data"), "cokac.json")?,
        crate::pretty(&out, 1) + "\n",
    )?;
    println!(
        "cokac.json: {}개 · 커밋 {commit} · 분류 {}개",
        array(&out["items"]).len(),
        array(&out["groups"]).len()
    );
    Ok(0)
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn join(v: &Value, sep: &str) -> String {
    array(v).iter().map(s).collect::<Vec<_>>().join(sep)
}
fn pick<'a>(idx: &'a Value, id: &str) -> Option<&'a Value> {
    array(&idx["items"]).iter().find(|d| {
        d["id"] == id
            || (!id.is_empty()
                && id.bytes().all(|c| c.is_ascii_digit())
                && d["number"].as_u64() == id.parse().ok())
    })
}
fn find<'a>(idx: &'a Value, words: &[&str], group: &str) -> Vec<&'a Value> {
    array(&idx["items"])
        .iter()
        .filter(|d| {
            let hay = ["id", "title", "tech", "group", "scene"]
                .map(|k| s(&d[k]))
                .join(" ")
                + " "
                + &join(&d["points"], " ")
                + " "
                + &join(&d["libraries"], " ");
            let hay = hay.to_lowercase();
            s(&d["group"]).contains(group) && words.iter().all(|w| hay.contains(&w.to_lowercase()))
        })
        .collect()
}
fn paths(dir: &Path, ext: &[&str]) -> Result<Vec<String>> {
    let mut files = Vec::new();
    crate::paths::check_root(dir)?;
    if dir.exists() {
        for item in fs::read_dir(dir)? {
            let item = item?;
            ensure!(
                !item.file_type()?.is_symlink(),
                "기법 캐시의 링크는 읽지 않습니다: {}",
                item.path().display()
            );
            let file = item.path();
            if file
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|e| ext.contains(&e))
            {
                files.push(
                    crate::paths::file(dir, item.file_name())?
                        .display()
                        .to_string(),
                );
            }
        }
    }
    files.sort();
    Ok(files)
}
fn notes(idx: &Value, d: &Value, dir: &Path) -> Result<String> {
    let id = s(&d["id"]);
    crate::paths::component(id)?;
    crate::paths::check_root(dir)?;
    let demo = dir.join("skills/aimotion/demos").join(id);
    crate::paths::check_root(&demo)?;
    let mut note = None;
    for name in ["NOTES.md", "notes.md"] {
        if let Some(path) = crate::paths::optional_file(&demo, name)? {
            note = Some(path);
            break;
        }
    }
    let body = if let Some(file) = note {
        fs::read_to_string(file)?.replace("\r\n", "\n")
    } else {
        format!(
            "# {:02} · {} — {}\n(노트 없음)",
            d["number"].as_u64().unwrap_or_default(),
            s(&d["title"]),
            s(&d["tech"])
        )
    };
    let mut out = format!(
        "⛔ {}\n\n{body}\n\n소스: {}\n",
        s(&idx["rule"]),
        paths(&demo, &["js", "html", "css"])?.join(" · ")
    );
    let pics = paths(&demo.join("out"), &["jpg"])?;
    if !pics.is_empty() {
        out += &format!("그림: {}\n", pics.join(" · "));
    }
    if !array(&d["libraries"]).is_empty() {
        out += &format!(
            "라이브러리: {} — HyperFrames 런타임은 GSAP 본체만 부른다. 없는 라이브러리는 원리만 가져와 Canvas 2D·SVG·WebGL 로 직접 쓴다\n",
            join(&d["libraries"], ", ")
        );
    }
    for c in array(&d["cautions"]) {
        out += &format!("주의: {}\n", s(c));
    }
    out += &format!(
        "출처: {}/demos/{id} ({}, 커밋 {:.7}) — 코드 덩어리를 거의 그대로 옮기면 저작권 고지를 함께 둔다\n",
        s(&idx["source"]),
        s(&idx["license"]),
        s(&idx["commit"])
    );
    Ok(out)
}
pub fn render(id: &str) -> Result<String> {
    let idx = read_json(&data())?;
    let d = pick(&idx, id).context("기법 없음")?;
    let dir = cache("cokacmotion");
    sync(&dir, REPO, Some(s(&idx["commit"])))?;
    notes(&idx, d, &dir)
}
pub fn run(args: &[String]) -> Result<i32> {
    let idx = read_json(&data())?;
    let group = crate::opt(args, "--group").unwrap_or("");
    let words = crate::words(args, "--group");
    if let [id] = words.as_slice()
        && pick(&idx, id).is_some()
    {
        print!("{}", render(id)?);
        return Ok(0);
    }
    let rows = array(&idx["items"]);
    let n = rows.len();
    if words.is_empty() && group.is_empty() {
        let mut count = indexmap::IndexMap::new();
        for d in rows {
            *count.entry(s(&d["group"])).or_insert(0) += 1;
        }
        for (g, n) in count {
            println!("{g}\t{n}개");
        }
        eprintln!(
            "\n({n}개 · {} · 찾기: technique <단어…> · 보기: technique <번호>)",
            s(&idx["license"])
        );
        return Ok(0);
    }
    let hit = find(&idx, &words, group);
    for d in &hit {
        let lib = join(&d["libraries"], ", ");
        let lib = if lib.is_empty() {
            lib
        } else {
            format!("\t[{lib}]")
        };
        println!(
            "{:>3}\t{}\t{}\t{}\t{}{lib}",
            d["number"].as_u64().unwrap_or_default(),
            s(&d["id"]),
            s(&d["title"]),
            s(&d["group"]),
            s(&d["tech"])
        );
    }
    if hit.is_empty() {
        println!("찾은 기법 없음 — 분류: {}", join(&idx["groups"], " · "));
    }
    eprintln!(
        "\n({}/{n}개 · 보기: meta-motion technique <번호> · ⛔ 기술만 가져간다)",
        hit.len()
    );
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn cached_demo_notes_and_sources_reject_links() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let demo = dir.path().join("skills/aimotion/demos/demo");
        fs::create_dir_all(&demo).unwrap();
        let outside = dir.path().join("outside.md");
        fs::write(&outside, "outside content").unwrap();
        symlink(&outside, demo.join("NOTES.md")).unwrap();
        let index = json!({"rule":"rule","source":"https://example.invalid","license":"MIT","commit":"1234567"});
        let item = json!({"id":"demo","number":1,"title":"제목","tech":"기법","libraries":[],"cautions":[]});
        assert!(notes(&index, &item, dir.path()).is_err());
        fs::remove_file(demo.join("NOTES.md")).unwrap();
        symlink(&outside, demo.join("main.js")).unwrap();
        assert!(notes(&index, &item, dir.path()).is_err());
        assert!(notes(&index, &json!({"id":"../escape"}), dir.path()).is_err());
    }
    #[test]
    fn convert_search_and_notes() -> Result<()> {
        let src = json!({"principle":"기술만 가져간다.","groups":["웹 그래픽",{"name":"GSAP"}],"demos":[
 {"id":"01-svg-ink","number":1,"title":"먹 한 방울","tech":"SVG","group":"웹 그래픽 기법","points":["젖은 먹"],"poster":true},
 {"id":"61-gsap-flip","number":61,"tech":"GSAP Flip","libraries":["GSAP"]},
 {"id":"04-sketch","number":4,"tech":"손그림","libraries":["rough.js"],"group":"웹 그래픽 기법"}]});
        assert!(
            convert(&src, "x", "x", 150)
                .unwrap_err()
                .to_string()
                .contains("150")
        );
        let idx = convert(
            &src,
            "c417b16c6020c25949845051f00f1c964d7e6d54",
            "2026-11-11",
            3,
        )?;
        assert_eq!(idx["items"][1]["id"], "04-sketch");
        assert_eq!(idx["items"][0].as_object().unwrap().len(), 9);
        assert_eq!(idx["groups"], json!(["웹 그래픽", "GSAP"]));
        assert_eq!(find(&idx, &["먹"], "").len(), 1);
        assert_eq!(find(&idx, &["손그림", "rough"], "")[0]["number"], 4);
        assert_eq!(find(&idx, &["gsap"], "")[0]["number"], 61);
        assert_eq!(find(&idx, &[], "웹 그래픽").len(), 2);
        assert!(find(&idx, &["없는말"], "").is_empty());
        assert_eq!(pick(&idx, "61").unwrap()["id"], "61-gsap-flip");
        assert_eq!(pick(&idx, "04-sketch").unwrap()["number"], 4);
        assert!(pick(&idx, "9").is_none());
        let t = tempfile::tempdir()?;
        let demo = t.path().join("skills/aimotion/demos").join("01-svg-ink");
        fs::create_dir_all(&demo)?;
        fs::write(
            demo.join("NOTES.md"),
            "# 01 · 먹 한 방울\n## 기법과 원리\n- feTurbulence",
        )?;
        fs::write(demo.join("main.js"), "// x")?;
        let out = notes(&idx, &idx["items"][0], t.path())?;
        assert!(
            out.starts_with("⛔ 기술만 가져간다.\n\n# 01")
                && out.contains("## 기법과 원리")
                && out.contains(demo.join("main.js").to_str().unwrap())
                && out.contains("MIT")
                && out.contains("c417b16")
        );
        Ok(())
    }
    #[test]
    fn pinned_revisions_never_fall_back() -> Result<()> {
        let t = tempfile::tempdir()?;
        let src = t.path().join("src");
        fs::create_dir(&src)?;
        git(&src, &["init", "-q", "-b", "main"])?;
        // A cached repository must not be able to run a local hook.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::os::unix::fs::symlink("a.txt", src.join("link"))?;
            git(&src, &["add", "link"])?;
            assert!(git(&src, &["ls-files", "-s", "link"])?.starts_with("120000 "));
            let hooks = src.join("project-hooks");
            fs::create_dir(&hooks)?;
            let hook = hooks.join("pre-commit");
            fs::write(&hook, "#!/bin/sh\necho unexpected > hook-ran\nexit 1\n")?;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))?;
            git(&src, &["config", "core.hooksPath", "project-hooks"])?;
        }
        for (key, value) in [
            ("user.name", "fixture"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("uploadpack.allowAnySHA1InWant", "true"),
        ] {
            git(&src, &["config", key, value])?;
        }
        let make = |v: &str| -> Result<String> {
            fs::write(src.join("a.txt"), v)?;
            git(&src, &["add", "a.txt"])?;
            git(&src, &["commit", "-qm", v])?;
            git(&src, &["rev-parse", "HEAD"])
        };
        let first = make("1")?;
        let second = make("2")?;
        assert!(!src.join("hook-ran").exists());
        let url = url::Url::from_directory_path(&src).unwrap();
        let parent = t.path().join("cache");
        fs::create_dir(&parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o755))?;
        }
        let dst = parent.join("kit");
        assert_eq!(sync(&dst, url.as_str(), Some(&first))?, first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&parent)?.permissions().mode() & 0o777, 0o700);
            assert!(!dst.join("link").is_symlink());
            assert_eq!(fs::read_to_string(dst.join("link"))?, "a.txt");
        }
        assert_eq!(sync(&dst, url.as_str(), None)?, second);
        assert!(
            sync(&dst, url.as_str(), Some(&"0".repeat(40)))
                .unwrap_err()
                .to_string()
                .contains("0000000")
        );
        assert_eq!(git(&dst, &["rev-parse", "HEAD"])?, second);
        Ok(())
    }
}
