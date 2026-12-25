use super::*;
use crate::paths;
fn duration(text: &str, it: &Value) -> f64 {
    let mut d = cap(
        r#"data-composition-id="[^"]+"[^>]*?data-duration="([\d.]+)""#,
        text,
    );
    if d.is_empty() {
        d = cap(r#"data-(?:composition-)?duration="([\d.]+)""#, text)
    }
    d.parse().unwrap_or_else(|_| {
        if n(&it["duration"]) != 0. {
            n(&it["duration"])
        } else {
            3.
        }
    })
}
fn contrast(path: &Path) -> Result<i64> {
    let o = command(
        "ffmpeg",
        &[
            "-v",
            "error",
            "-i",
            path.to_str().context("image path")?,
            "-vf",
            "signalstats,metadata=print:file=-",
            "-f",
            "null",
            "-",
        ],
        u64::MAX,
    )?;
    let t = String::from_utf8_lossy(&o.stdout);
    let mut min = 0;
    let mut max = 0;
    for c in re(r"lavfi\.signalstats\.(YMIN|YMAX)=(\d+)").captures_iter(&t) {
        let v = c[2].parse()?;
        if &c[1] == "YMIN" { min = v } else { max = v }
    }
    Ok(max - min)
}
fn to_jpg(src: &Path, dst: &Path) -> Result<i64> {
    checked(
        "ffmpeg",
        &[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=0xD9DEE6:s=16x16",
            "-i",
            src.to_str().context("image path")?,
            "-filter_complex",
            "[0][1]scale2ref[b][f];[b][f]overlay=format=auto,scale=480:-2",
            "-frames:v",
            "1",
            "-q:v",
            "5",
            dst.to_str().context("image path")?,
        ],
        u64::MAX,
    )?;
    contrast(dst)
}
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    paths::copy_tree(src, dst, |_| false)
}
fn official(it: &Value, out: &Path) -> Result<i64> {
    let url = s(&it["preview"]["poster"]);
    if url.is_empty() {
        return Ok(0);
    }
    let bytes = match get_with_agent(url, false, "meta-motion-plugin/1", 30) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{}: 공식 포스터 못 받음 {e}", s(&it["name"]));
            return Ok(0);
        }
    };
    let suffix = url
        .rsplit('.')
        .next()
        .unwrap_or("img")
        .split('?')
        .next()
        .unwrap_or("img");
    let suffix = if suffix.len() <= 10 && suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
        suffix
    } else {
        "img"
    };
    let mut tmp = tempfile::Builder::new()
        .suffix(&format!(".{suffix}"))
        .tempfile()?;
    tmp.write_all(&bytes)?;
    to_jpg(tmp.path(), out)
}
fn shoot(proj: &Path, t: f64, dir: &Path) -> Option<PathBuf> {
    if dir.exists() {
        fs::remove_dir_all(dir).ok()?;
    }
    let o = command(
        "npx",
        &[
            "--yes",
            HF,
            "snapshot",
            proj.to_str()?,
            "--at",
            &format!("{t:.2}"),
            "--no-end",
            "--keep",
            "-o",
            dir.to_str()?,
        ],
        180,
    )
    .ok()?;
    if !o.status.success() {
        return None;
    }
    paths::check_root(dir).ok()?;
    let mut pngs = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect::<Vec<_>>();
    pngs.sort();
    paths::file(dir, pngs.first()?.file_name()?).ok()
}
fn attempts(it: &Value, d: &Path, f: &Path) -> Result<Vec<String>> {
    let mut html = vec![fs::read_to_string(paths::file(d, f.strip_prefix(d)?)?)?];
    let main = format!("{}.html", paths::component(s(&it["name"]))?);
    let raw = paths::optional_file(d, &main)?
        .map(fs::read_to_string)
        .transpose()?
        .unwrap_or_default();
    let cid = cap(r#"data-composition-id="([^"]+)""#, &raw);
    let meta = crate::read_json(&paths::file(d, "registry-item.json")?)?;
    let target = meta["files"]
        .as_array()
        .and_then(|a| a.iter().find(|x| s(&x["path"]) == main))
        .map(|x| s(&x["target"]))
        .unwrap_or("");
    if !cid.is_empty() && !target.is_empty() {
        paths::output(d, target)?;
        let w = it["dimensions"]["width"].as_u64().unwrap_or(1920);
        let h = it["dimensions"]["height"].as_u64().unwrap_or(1080);
        let dur = duration(&raw, it);
        let d = if dur.fract() == 0. {
            format!("{dur:.1}")
        } else {
            dur.to_string()
        };
        html.push(format!("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"UTF-8\"><meta name=\"viewport\" content=\"width={w}, height={h}\">\n<script src=\"https://cdn.jsdelivr.net/npm/gsap@3.14.2/dist/gsap.min.js\"></script>\n<style>html,body{{margin:0;width:{w}px;height:{h}px;overflow:hidden;background:#D9DEE6}}</style></head><body>\n<div id=\"root\" data-composition-id=\"thumb-host\" data-start=\"0\" data-duration=\"{d}\" data-width=\"{w}\" data-height=\"{h}\">\n<div id=\"item\" class=\"clip\" data-composition-id=\"{cid}\" data-composition-src=\"{target}\" data-start=\"0\" data-duration=\"{d}\" data-track-index=\"0\" data-width=\"{w}\" data-height=\"{h}\"></div>\n</div>\n<script>window.__timelines = window.__timelines || {{}}; window.__timelines[\"thumb-host\"] = gsap.timeline({{ paused: true }});</script>\n</body></html>\n"));
    }
    Ok(html)
}
fn thumb(it: &Value, out: &Path) -> Result<String> {
    let d = hf::item_dir(it)?;
    let main = paths::optional_file(&d, format!("{}.html", s(&it["name"])))?;
    let Some(f) = paths::optional_file(&d, "demo.html")?.or(main) else {
        return Ok("no-html".into());
    };
    let tmp = tempfile::tempdir()?;
    let proj = tmp.path().join("p");
    copy_tree(&d, &proj)?;
    let meta = crate::read_json(&paths::file(&d, "registry-item.json")?)?;
    for x in meta["files"].as_array().unwrap_or(&vec![]) {
        let src = paths::file(&d, s(&x["path"]))?;
        let dst = paths::output(&proj, s(&x["target"]))?;
        fs::create_dir_all(dst.parent().unwrap())?;
        fs::copy(src, dst)?;
    }
    let mut best = 0;
    let mut found = false;
    for html in attempts(it, &d, &f)? {
        fs::write(proj.join("index.html"), &html)?;
        let dur = duration(&html, it);
        for frac in [0.6, 0.3, 0.9] {
            let Some(png) = shoot(&proj, dur * frac, &tmp.path().join("snap")) else {
                continue;
            };
            let size = to_jpg(&png, &tmp.path().join("cand.jpg"))?;
            if size > best {
                fs::copy(tmp.path().join("cand.jpg"), tmp.path().join("best.jpg"))?;
                best = size;
                found = true
            }
            if size >= 80 {
                break;
            }
        }
        if best >= 80 {
            break;
        }
    }
    if best < 80 && official(it, &tmp.path().join("official.jpg"))? > best {
        fs::copy(tmp.path().join("official.jpg"), out)?;
        return Ok("ok-official".into());
    }
    if best >= 16 {
        fs::copy(tmp.path().join("best.jpg"), out)?;
        return Ok("ok".into());
    }
    if found {
        fs::copy(tmp.path().join("best.jpg"), out)?;
        return Ok("blank".into());
    }
    Ok("snapshot-failed".into())
}
pub fn run(args: &[String]) -> Result<i32> {
    paths::check_root(&cache().join("registry"))?;
    anyhow::ensure!(
        cache().join("registry").exists(),
        "캐시 클론이 없다 — build_hf.py 를 먼저 실행"
    );
    let reg = crate::read_json(&data().join("hf_registry.json"))?;
    let items = reg["items"].as_array().context("items")?;
    let out = data().join("hf_thumb");
    paths::check_root(&out)?;
    for it in items {
        let name = paths::component(s(&it["name"]))?;
        paths::output(&out, format!("{name}.jpg"))?;
    }
    fs::create_dir_all(&out)?;
    let only = opt(args, "--only").map(|x| x.split(',').collect::<HashSet<_>>());
    let force = args.iter().any(|x| x == "--force");
    let todo = items
        .iter()
        .filter(|it| {
            only.as_ref().is_none_or(|o| o.contains(s(&it["name"])))
                && (force || !out.join(format!("{}.jpg", s(&it["name"]))).exists())
        })
        .collect::<Vec<_>>();
    eprintln!("렌더 {}개 / 전체 {}", todo.len(), items.len());
    let mut res = Map::new();
    let workers = workers(args, 4)?;
    let mut results = parallel(&todo, workers, |it| {
        thumb(it, &out.join(format!("{}.jpg", s(&it["name"]))))
    });
    results.sort_by_key(|(i, _)| *i);
    for (i, result) in results {
        let name = s(&todo[i]["name"]);
        let st = result?;
        if st != "ok" || (i + 1) % 25 == 0 {
            eprintln!("[{}/{}] {name}: {st}", i + 1, todo.len())
        }
        res.insert(name.into(), json!(st));
    }
    let names = items
        .iter()
        .map(|it| s(&it["name"]))
        .collect::<HashSet<_>>();
    for e in fs::read_dir(&out)? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "jpg")
            && !names.contains(p.file_stem().unwrap().to_str().unwrap_or(""))
        {
            fs::remove_file(p)?;
        }
    }
    let bad = res
        .iter()
        .filter(|(_, v)| !s(v).starts_with("ok"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<Map<_, _>>();
    eprintln!(
        "끝: ok {} · 문제 {} {}",
        res.len() - bad.len(),
        bad.len(),
        repr(&json!(bad))
    );
    Ok(if bad.is_empty() { 0 } else { 1 })
}
fn clip(e: &Value, dir: &Path) -> Result<Option<String>> {
    let id = paths::component(s(&e["id"]))?;
    let video = s(&e["video"]);
    if !media_url(video) {
        return Ok(Some(format!("{id}: 영상 주소 아님")));
    }
    let f = paths::output(dir, format!("{id}.mp4"))?;
    if f.exists() {
        return Ok(None);
    }
    let tmp = tempfile::Builder::new()
        .suffix(".part.mp4")
        .tempfile_in(dir)?
        .into_temp_path();
    let o = command(
        "ffmpeg",
        &[
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-protocol_whitelist",
            "https,tls,tcp",
            "-i",
            video,
            "-vf",
            "scale='if(gte(iw,ih),min(540,iw),-2)':'if(gte(iw,ih),-2,min(540,ih))'",
            "-c:v",
            "libx264",
            "-preset",
            "slow",
            "-crf",
            "30",
            "-maxrate",
            "220k",
            "-bufsize",
            "440k",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "32k",
            "-ac",
            "1",
            "-movflags",
            "+faststart",
            tmp.to_str().context("clip path")?,
        ],
        1800,
    )?;
    if !o.status.success() {
        let tail = String::from_utf8_lossy(&o.stderr)
            .chars()
            .rev()
            .take(200)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        return Ok(Some(format!("{id}: {tail}")));
    }
    tmp.persist(f)?;
    Ok(None)
}
pub fn fetch_posters(args: &[String]) -> Result<i32> {
    let source = crate::read_json(&data().join("prompt_motion.json"))?;
    let items = source.as_array().context("items")?;
    let clips = args.iter().any(|x| x == "--clips");
    let out = data().join(if clips { "clips" } else { "posters" });
    paths::check_root(&out)?;
    fs::create_dir_all(&out)?;
    let mut got = 0;
    let mut bad = 0;
    if clips {
        let mut results = parallel(items, 4, |e| clip(e, &out));
        results.sort_by_key(|(i, _)| *i);
        for (_, result) in results {
            if let Some(err) = result? {
                eprintln!("{err}");
                bad += 1
            }
        }
        got = fs::read_dir(&out)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path().extension().is_some_and(|x| x == "mp4")
                    && !e.file_name().to_string_lossy().ends_with(".part.mp4")
            })
            .count();
    } else {
        for e in items {
            let url = s(&e["poster"]);
            if !url.starts_with("https://") {
                continue;
            }
            let id = paths::component(s(&e["id"]))?;
            let suffix = paths::component(url.rsplit('.').next().unwrap_or(""))?;
            let name = format!("{id}.{suffix}");
            let file = paths::output(&out, &name)?;
            if file.exists() {
                continue;
            }
            match get(url, false).and_then(|b| {
                paths::write(&out, &name, b)?;
                Ok(())
            }) {
                Ok(()) => got += 1,
                Err(err) => {
                    bad += 1;
                    eprintln!("{}: {err}", s(&e["id"]))
                }
            }
            thread::sleep(Duration::from_millis(300));
        }
    }
    eprintln!(
        "받음 {got} · 실패 {bad} · 대상 {} → {}",
        items.len(),
        out.display()
    );
    Ok(if bad > 0 { 1 } else { 0 })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn registry_copy_rejects_linked_entries() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let item = tmp.path().join("registry/blocks/sample");
        fs::create_dir_all(item.join("assets"))?;
        let outside = tmp.path().join("private.txt");
        fs::write(&outside, "outside")?;
        symlink(&outside, item.join("assets/linked.txt"))?;
        let dest = tmp.path().join("copy");
        assert!(copy_tree(&item, &dest).is_err(), "linked asset was copied");
        assert!(!dest.join("assets/linked.txt").exists());
        fs::remove_file(item.join("assets/linked.txt"))?;
        symlink(tmp.path(), item.join("assets/parent"))?;
        assert!(copy_tree(&item, &dest).is_err());
        Ok(())
    }

    #[test]
    fn registry_attempts_reject_unsafe_inputs() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let d = tmp.path().join("item");
        fs::create_dir(&d)?;
        let it = json!({"name":"sample"});
        let outside = tmp.path().join("private.html");
        fs::write(&outside, "<div>outside</div>")?;
        let demo = d.join("demo.html");
        let main = d.join("sample.html");
        let meta = d.join("registry-item.json");
        fs::write(&meta, r#"{"files":[]}"#)?;
        symlink(&outside, &demo)?;
        assert!(attempts(&it, &d, &demo).is_err(), "linked demo was read");
        fs::remove_file(&demo)?;
        fs::write(&demo, "<div>normal</div>")?;
        assert!(attempts(&it, &d, &outside).is_err());
        symlink(&outside, &main)?;
        assert!(attempts(&it, &d, &demo).is_err());
        fs::remove_file(&main)?;
        fs::remove_file(&meta)?;
        let outside_json = tmp.path().join("private.json");
        fs::write(&outside_json, "{}")?;
        symlink(&outside_json, &meta)?;
        assert!(attempts(&it, &d, &demo).is_err());
        fs::remove_file(&meta)?;
        fs::write(&meta, "{}")?;
        assert_eq!(attempts(&it, &d, &demo)?, ["<div>normal</div>"]);
        Ok(())
    }
}
