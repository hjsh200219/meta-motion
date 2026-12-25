use crate::{
    cokac::{cache, sync},
    dev::checked,
    motion::{animations, s},
};
use anyhow::{Context, Result, bail};
use regex::Regex;
use serde_json::Value;
use std::{fs, path::Path};
const ORDER: [&str; 6] = [
    "as-3d-cartoon",
    "as-stick-figure",
    "as-line-art",
    "as-map-route",
    "as-breakdown",
    "as-graph",
];
fn sync_kit(name: &str) -> Result<String> {
    crate::paths::component(name)?;
    let kit = animations()["kits"].get(name).context("알 수 없는 키트")?;
    sync(
        &cache(name),
        &format!("{}.git", s(&kit["source"])),
        Some(s(&kit["commit"])),
    )
}
fn path(p: &Path) -> Result<&str> {
    p.to_str().context("UTF-8 경로가 아닙니다")
}
fn image(src: &Path, dest: &Path, filter: &str) -> Result<()> {
    let source = crate::paths::file(
        src.parent().context("그림 원본 폴더 없음")?,
        src.file_name().context("그림 원본 이름 없음")?,
    )?;
    let destination = crate::paths::output(
        dest.parent().context("그림 출력 폴더 없음")?,
        dest.file_name().context("그림 출력 이름 없음")?,
    )?;
    let src = source.as_path();
    let dest = destination.as_path();
    let src_path = path(src)?;
    let mut params = vec!["-v", "error", "-y"];
    let seek;
    if matches!(
        src.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str(),
        "mp4" | "webm" | "mov" | "gif"
    ) {
        let duration = checked(
            "ffprobe",
            &[
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
                src_path,
            ],
            60,
        )?;
        seek = format!("{:.2}", duration.trim().parse::<f64>().unwrap_or(1.) * 0.6);
        params.extend(["-ss", &seek]);
    }
    params.extend(["-i", src_path]);
    if !filter.starts_with("crop=") {
        params.extend(["-frames:v", "1"]);
    }
    params.extend(["-vf", filter, "-q:v", "4", path(dest)?]);
    checked("ffmpeg", &params, 300)?;
    Ok(())
}
fn render(c: &Value, root: &Path, out: &Path) -> Result<()> {
    let mut src =
        fs::read_to_string(crate::paths::file(root, s(&c["path"]))?)?.replace("\r\n", "\n");
    for f in c["fields"].as_array().context("칸 목록 없음")? {
        let slot = regex::escape(&s(&f["k"]).replace('_', "-"));
        let re = Regex::new(&format!(r#"(data-slot="{slot}"[^>]*>)[^<]*"#))?;
        src = re
            .replace(&src, |cap: &regex::Captures| {
                format!("{}{}", &cap[1], s(&f["ex"]))
            })
            .into_owned();
    }
    let cid = &Regex::new(r#"data-composition-id="([^"]+)""#)?
        .captures(&src)
        .context("컴포지션 ID 없음")?[1];
    let (w, h, dur) = (&c["size"][0], &c["size"][1], &c["dx"]["base"]);
    let work = tempfile::Builder::new().prefix("as-thumb-").tempdir()?;
    let d = work.path();
    fs::create_dir(d.join("compositions"))?;
    fs::write(d.join("compositions/frag.html"), &src)?;
    fs::write(
        d.join("index.html"),
        format!(
            r#"<!doctype html><html lang="ko"><head><meta charset="UTF-8"><meta name="viewport" content="width={w}, height={h}"><script src="https://cdn.jsdelivr.net/npm/gsap@3.14.2/dist/gsap.min.js"></script><style>html,body{{margin:0;width:{w}px;height:{h}px;overflow:hidden;background:#000}}</style></head><body><div id="root" data-composition-id="root" data-width="{w}" data-height="{h}" data-start="0" data-duration="{dur}"><div id="{cid}" class="clip" data-composition-id="{cid}" data-composition-src="compositions/frag.html" data-start="0" data-duration="{dur}" data-track-index="0" data-width="{w}" data-height="{h}"></div></div><script>window.__timelines=window.__timelines||{{}};window.__timelines["root"]=gsap.timeline({{paused:true}});</script></body></html>"#
        ),
    )?;
    let snap = d.join("snap");
    let at = format!(
        "{:.2}",
        (dur.as_f64().context("길이 없음")? - 0.35).max(0.1)
    );
    checked(
        "npx",
        &[
            "-y",
            crate::dev::HF,
            "snapshot",
            path(d)?,
            "--at",
            &at,
            "--no-end",
            "-o",
            path(&snap)?,
        ],
        300,
    )?;
    crate::paths::directory(d, "snap")?;
    let png = fs::read_dir(&snap)?
        .flatten()
        .map(|entry| entry.path())
        .find(|p| p.extension().is_some_and(|x| x == "png"))
        .context("렌더 결과 없음")?;
    let png = crate::paths::file(&snap, png.file_name().context("렌더 결과 이름 없음")?)?;
    image(&png, out, "scale=480:-2")
}
fn thumbs(codes: &[String]) -> Result<()> {
    let items = animations()["items"]
        .as_object()
        .context("키트 목록 없음")?;
    let out = crate::skill().join("data/as_thumb");
    crate::paths::check_root(&out)?;
    fs::create_dir_all(&out)?;
    let all: Vec<_> = if codes.is_empty() {
        items.keys().collect()
    } else {
        codes.iter().collect()
    };
    let mut todo = Vec::new();
    for code in all {
        crate::paths::component(code)?;
        let c = items.get(code).context("없는 애니메이션 코드")?;
        if !s(&c["thumb"]).is_empty() {
            todo.push(code.as_str());
        }
    }
    let kit = "claude-animation-skills";
    if todo.iter().any(|code| items[*code]["kit"] == kit) {
        sync_kit(kit)?;
        for (i, id) in ORDER.iter().enumerate() {
            if todo.contains(id) {
                image(
                    &crate::paths::file(&cache(kit), "docs/skills.jpg")?,
                    &crate::paths::output(&out, format!("{id}.jpg"))?,
                    &format!("crop=360:640:{}:16", 16 + 376 * i),
                )?;
            }
        }
    }
    for &id in &todo {
        let c = &items[id];
        let name = s(&c["kit"]);
        crate::paths::component(name)?;
        let src = s(&c["thumb"]);
        if name == kit || (src == "render" && name != "reelforge") {
            continue;
        }
        let root = cache(name);
        crate::paths::check_root(&root)?;
        if !root.join(".git").exists() {
            sync_kit(name)?;
        }
        let dest = crate::paths::output(&out, format!("{id}.jpg"))?;
        if src == "render" {
            render(c, &root, &dest)?;
            println!("{id}");
        } else {
            let size = &c["size"];
            let w = if size[0].as_u64() > size[1].as_u64() {
                480
            } else {
                360
            };
            image(
                &crate::paths::file(&root, src)?,
                &dest,
                &format!("scale={w}:-2"),
            )?;
        }
    }
    println!("{}장 → {}", todo.len(), out.display());
    Ok(())
}
pub fn run(args: &[String]) -> Result<i32> {
    match args.first().map(String::as_str) {
        Some("thumbs") => thumbs(&args[1..])?,
        Some("sync") => {
            let kits = animations()["kits"].as_object().context("키트 목록 없음")?;
            let names = if let Some(kit) = args.get(1) {
                vec![kit]
            } else {
                kits.iter()
                    .filter(|(_, k)| k["cache"] == true)
                    .map(|(n, _)| n)
                    .collect()
            };
            let mut rows = Vec::new();
            for name in names {
                rows.push(format!("'{name}': '{}'", sync_kit(name)?));
            }
            println!("{{{}}}", rows.join(", "));
        }
        _ => bail!("{}", include_str!("contracts/animskills.txt").trim_end()),
    }
    Ok(0)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn render_does_not_read_a_linked_card() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("kit");
        fs::create_dir(&root).unwrap();
        fs::write(dir.path().join("outside.html"), "outside content").unwrap();
        symlink(dir.path().join("outside.html"), root.join("card.html")).unwrap();
        let error = render(
            &serde_json::json!({"path":"card.html"}),
            &root,
            &dir.path().join("out.jpg"),
        )
        .unwrap_err();
        assert!(
            !error.to_string().contains("칸 목록"),
            "source must be rejected before HTML parsing: {error}"
        );
    }
}
