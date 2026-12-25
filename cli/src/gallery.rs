use crate::{read_json, skill};
use anyhow::{Context, Result, ensure};
use meta_common::server::{self, Config, HttpResponse};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const HEAD: &str = r#"<!doctype html>
<html lang="ko">
<meta charset="utf-8">
<!-- 생성 파일 — 정본은 meta-motion repo skills/meta-motion/preview.html, export_kb.py 로 다시 만든다 -->
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<link rel="icon" href="/static/icon.png">
<link rel="icon" type="image/svg+xml" href="/static/favicon.svg">
<script>window.MOTION_MEDIA = 'origin'</script>
"#;
const BACK: &str = "<a href=\"/\" style=\"color:inherit;opacity:.7;font-size:13px;text-decoration:none\">← PillDocKb</a>\n    <h1>";
fn strip(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.retain(|key, _| {
                !matches!(
                    key.as_str(),
                    "src_sha"
                        | "cat_src"
                        | "cat_p"
                        | "hold_checked"
                        | "commit"
                        | "variables"
                        | "sync"
                )
            });
            for child in map.values_mut() {
                strip(child);
            }
        }
        Value::Array(rows) => rows.iter_mut().for_each(strip),
        _ => {}
    }
}
fn catalog(path: &Path, herk: bool) -> Result<String> {
    let mut data = read_json(path)?;
    if let Some(kits) = data.get_mut("kits").and_then(Value::as_object_mut) {
        for kit in kits.values_mut() {
            kit["ref"] = Value::String(
                kit["commit"]
                    .as_str()
                    .context("키트에 커밋이 없습니다")?
                    .chars()
                    .take(7)
                    .collect(),
            );
        }
    }
    strip(&mut data);
    if !herk {
        return Ok(data.to_string());
    }
    Ok(crate::herk::dump_lines(&data))
}
fn copy_tree(src: &Path, dest: &Path, skip_herk: bool) -> Result<()> {
    crate::paths::copy_tree(src, dest, |name| {
        name == "index.json" || (skip_herk && name.to_string_lossy().starts_with("hk-"))
    })
}
fn build(out: &Path, back: bool, base_only: bool) -> Result<()> {
    let src =
        fs::read_to_string(crate::paths::file(&skill(), "preview.html")?)?.replace("\r\n", "\n");
    let body = src
        .strip_prefix("<meta charset=\"utf-8\">\n")
        .filter(|_| src.matches("<h1>").count() == 1)
        .context("preview.html 머리 모양이 바뀜 — 이 스크립트를 맞출 것")?;
    let html = if back {
        HEAD.to_owned() + &body.replacen("<h1>", BACK, 1)
    } else {
        HEAD.split('\n')
            .filter(|l| !l.contains("/static/"))
            .collect::<Vec<_>>()
            .join("\n")
            + body
    };
    crate::paths::check_root(out)?;
    fs::create_dir_all(out)?;
    let data = skill().join("data");
    // 내보내는 폴더를 원본 자료에 겹치면 그림 폴더를 갱신할 때 원본까지 지워진다.
    ensure!(
        out.canonicalize()? != data.canonicalize()?,
        "원본 자료 폴더에는 내보낼 수 없습니다"
    );
    crate::paths::write(out, "index.html", html + "\n</html>\n")?;
    for file in ["motion.json", "prompt_motion.json", "prompt_motion_ko.json"] {
        crate::paths::write(out, file, fs::read(crate::paths::file(&data, file)?)?)?;
    }
    for file in [
        "hf_registry.json",
        "hf_registry_ko.json",
        "anim_skills.json",
        "anim_herk_paper.json",
        "anim_herk_glow2.json",
    ] {
        let path = crate::paths::output(&data, file)?;
        let herk = file.starts_with("anim_herk_");
        if herk && (base_only || !path.exists()) {
            continue;
        }
        crate::paths::write(out, file, catalog(&path, herk)?)?;
    }
    for name in ["anim", "hf_thumb", "as_thumb"] {
        let dest = out.join(name);
        crate::paths::check_root(&dest)?;
        if dest.try_exists()? {
            fs::remove_dir_all(&dest)?;
        }
        copy_tree(&data.join(name), &dest, base_only && name == "as_thumb")?;
    }
    Ok(())
}
pub fn export(args: &[String]) -> Result<i32> {
    let paths: Vec<_> = args.iter().filter(|s| *s != "--base-only").collect();
    ensure!(
        paths.len() == 1 && !paths[0].starts_with('-'),
        "{}",
        include_str!("contracts/export_kb.txt").trim_end()
    );
    build(Path::new(paths[0]), true, args.len() != paths.len())?;
    eprintln!("내보냄 → {}", paths[0]);
    Ok(0)
}
pub fn run(args: &[String]) -> Result<i32> {
    let home = server::home()?;
    let root = if let Some(path) = crate::opt(args, "--out") {
        PathBuf::from(path)
    } else {
        let cache = home.join(".cache/meta-motion");
        crate::paths::prepare_cache(&cache)?;
        cache.join("kb")
    };
    build(&root.join("motion"), false, false)?;
    let mut config = Config::new(
        "meta-motion",
        root.clone(),
        crate::opt(args, "--port").unwrap_or("8765").parse()?,
    );
    config.url_path = "/motion/".into();
    config.label = "KB 모션 메뉴".into();
    config.local = args.iter().any(|a| a == "--local");
    config.open = !args.iter().any(|a| a == "--no-open");
    config.browser_pairing =
        Some(home.join("workspace/_vault/skills/bizmonitor/local-browser.json"));
    server::run(
        config,
        Arc::new(move |target| match server::path_parts(target) {
            Ok(parts) => server::static_file(&root, &parts, target),
            Err(_) => HttpResponse::error(403, "Invalid local path"),
        }),
    )?;
    Ok(0)
}
