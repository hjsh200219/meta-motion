const HELP: &str = "렌더 뒤 검사 — 다 만든 영상 파일(mp4)을 ffmpeg 로 재서 눈으로 놓치기 쉬운 것을 알린다. 렌더 전 검사(check.py)·미술감독 채점(art-director.md)과 짝.\n기준은 2026-11-22 쇼츠 «10 GitHub Repos That Level Up HyperFrames Videos» 의 키트들에서 가져와 실측으로 맞췄다(코드는 옮기지 않음):\n  blank·frozen   reelforge gallery-verify.mjs(Apache-2.0) — 거의 모든 프레임이 검정/흰색이면, 처음부터 끝까지 움직임이 없으면 오류\n  dead_time      design-engineering launch-video-review(MIT)·product-launch-motion(MIT) — 중간에 2초 넘게 멈춘 구간, 마지막 정지 3초 초과는 경고\n  black_edge     huashu-design verify-video.sh(MIT) — 처음·끝 0.3초가 통째로 검으면 경고(페이드 인·아웃이면 무시해도 된다)\n  size·duration  huashu-design verify-video.sh — 기대한 크기와 다르면, 길이가 ±max(2%, 0.2초) 밖이면 오류\n  no_audio       사용자 기본값 1(음성은 기본으로 붙인다) — 소리 트랙이 없으면 경고(--no-audio 면 정상)\n  loudness       쇼츠 납품 기준 -14 LUFS(saas-motion-kit deliver.sh·herk-edit-kit·product-launch-motion master.sh) — 통합 음량이 -18~-10 밖이면,\n                 true peak 가 -1 dBTP 를 넘으면 경고(huashu verify-video.sh 의 경고 구간)\n종료 코드 1 = 오류(--strict 면 경고도) · 파일이 없거나 못 읽으면 1.\n실행: meta-motion verify <영상.mp4> [--size 1080x1920] [--dur 32.5] [--no-audio] [--strict] [--json]";
use anyhow::{Context, Result, anyhow, bail};
use regex::Regex;
use serde_json::{Value, json};

fn captures(pattern: &str, text: &str) -> Vec<Vec<String>> {
    Regex::new(pattern)
        .unwrap()
        .captures_iter(text)
        .map(|c| {
            c.iter()
                .skip(1)
                .map(|m| m.unwrap().as_str().to_string())
                .collect()
        })
        .collect()
}
fn ff(args: &[&str]) -> Result<String> {
    let (_work, mut cmd) = crate::tools::command("ffmpeg")?;
    let r = cmd
        .args(["-hide_banner", "-nostats"])
        .args(args)
        .args(["-f", "null", "-"])
        .output()?;
    Ok(String::from_utf8_lossy(&r.stderr).into_owned())
}
fn numbers(pattern: &str, text: &str) -> Vec<f64> {
    captures(pattern, text)
        .into_iter()
        .filter_map(|c| c[0].parse().ok())
        .collect()
}
pub fn probe(path: &str) -> Result<Value> {
    let (_work, mut cmd) = crate::tools::command("ffprobe")?;
    let r = cmd
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,width,height,avg_frame_rate:format=duration",
            "-of",
            "json",
            path,
        ])
        .output()?;
    if !r.status.success() {
        bail!("{}", String::from_utf8_lossy(&r.stderr).trim());
    }
    let j: Value = serde_json::from_slice(&r.stdout)?;
    let streams = j["streams"].as_array().context("영상 트랙 없음")?;
    let v = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .context("영상 트랙 없음")?;
    let rate: Vec<_> = v["avg_frame_rate"]
        .as_str()
        .unwrap_or("0/1")
        .split('/')
        .collect();
    let n = rate[0].parse::<f64>()?;
    let d = rate.get(1).unwrap_or(&"1").parse::<f64>()?;
    Ok(
        json!({"width": v["width"], "height": v["height"], "fps": if d == 0.0 {0.0} else {(n / d * 100.0).round_ties_even()/100.0}, "duration":j["format"]["duration"].as_str().unwrap_or("0").parse::<f64>()?, "audio":streams.iter().any(|s| s["codec_type"] == "audio")}),
    )
}
pub fn inspect(
    path: &str,
    size: Option<(u64, u64)>,
    duration: Option<f64>,
    audio: bool,
) -> Result<Value> {
    let original = path;
    let input = std::path::absolute(path)?;
    let path = input.to_str().context("영상 경로가 UTF-8이 아닙니다")?;
    let mut info = probe(path)?;
    let d = info["duration"].as_f64().unwrap();
    let mut findings = Vec::new();
    let mut add = |code: &str, sev: &str, message: String| {
        findings.push(json!({"code":code, "severity":sev, "message":message}))
    };
    if let Some((w, h)) = size
        && (info["width"].as_u64(), info["height"].as_u64()) != (Some(w), Some(h))
    {
        add(
            "size",
            "error",
            format!("크기 {}x{} — 기대 {w}x{h}", info["width"], info["height"]),
        );
    }
    if let Some(want) = duration.filter(|v| *v != 0.0)
        && (d - want).abs() > (want * 0.02).max(0.2)
    {
        add(
            "duration",
            "error",
            format!(
                "길이 {d:.2}초 — 기대 {}초(±{:.2})",
                float_str(want),
                (want * 0.02).max(0.2)
            ),
        );
    }
    let ys = numbers(
        r"lavfi\.signalstats\.YAVG=([\d.]+)",
        &ff(&[
            "-i",
            path,
            "-vf",
            "fps=4,scale=160:90:out_range=full,format=yuvj420p,signalstats,metadata=print:key=lavfi.signalstats.YAVG",
            "-an",
        ])?,
    );
    if !ys.is_empty()
        && ys.iter().filter(|v| !(3.0..=252.0).contains(*v)).count() as f64 / ys.len() as f64 > 0.8
    {
        add(
            "blank",
            "error",
            format!(
                "빈 화면 — 프레임 {}장 중 80% 넘게 거의 검정·흰색(평균 밝기 3 미만·252 초과). 글·그림이 안 그려졌거나 배경만 렌더됨",
                ys.len()
            ),
        );
    }
    let changes = numbers(
        r"lavfi\.signalstats\.YMAX=(\d+)",
        &ff(&[
            "-i",
            path,
            "-vf",
            "fps=10,scale=480:-2:out_range=full,format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YMAX",
            "-an",
        ])?,
    );
    let mut freezes = Vec::new();
    let mut j = 0;
    while j < changes.len() {
        if changes[j] > 5.0 {
            j += 1;
            continue;
        }
        let mut k = j;
        while k + 1 < changes.len() && changes[k + 1] <= 5.0 {
            k += 1;
        }
        freezes.push((
            j as f64 / 10.0,
            if k == changes.len() - 1 {
                None
            } else {
                Some((k + 1) as f64 / 10.0)
            },
        ));
        j = k + 1;
    }
    if freezes
        .iter()
        .any(|(s, e)| *s <= 0.05 && e.is_none_or(|e| e >= d - 0.1))
    {
        add("frozen","error","처음부터 끝까지 움직임 없음 — 타임라인이 등록·재생되지 않았거나(window.__timelines) 시작 화면만 찍힘".into());
    } else {
        for (s, e) in freezes {
            if e.is_none_or(|e| e >= d - 0.1) {
                if d - s > 3.0 {
                    add(
                        "dead_time",
                        "warning",
                        format!(
                            "마지막 {:.1}초가 멈춰 있음({s:.1}초부터) — 마지막 정지는 3초 이내로",
                            d - s
                        ),
                    );
                }
            } else if let Some(e) = e
                && e - s >= 2.0
            {
                add(
                    "dead_time",
                    "warning",
                    format!(
                        "{s:.1}~{e:.1}초({:.1}초) 화면이 멈춤 — 배경이 숨 쉬듯 조금이라도 움직이거나 장면을 줄인다",
                        e - s
                    ),
                );
            }
        }
    }
    for c in captures(
        r"black_start:([\d.]+) black_end:([\d.]+)",
        &ff(&["-i", path, "-vf", "blackdetect=d=0.1:pic_th=0.98", "-an"])?,
    ) {
        let a = c[0].parse::<f64>()?;
        let b = c[1].parse::<f64>()?;
        if a <= 0.05 && b >= 0.3 {
            add(
                "black_edge",
                "warning",
                format!(
                    "첫 {b:.1}초가 검은 화면 — 첫 프레임이 썸네일·첫인상이다(의도한 페이드 인이면 무시)"
                ),
            );
        } else if b >= d - 0.05 && d - a >= 0.3 {
            add(
                "black_edge",
                "warning",
                format!(
                    "마지막 {:.1}초가 검은 화면(의도한 페이드 아웃이면 무시)",
                    d - a
                ),
            );
        }
    }
    info["lufs"] = Value::Null;
    info["true_peak"] = Value::Null;
    if !info["audio"].as_bool().unwrap_or(false) {
        if audio {
            add("no_audio","warning","소리 트랙 없음 — 음성은 기본으로 붙인다(무음 영상이면 --no-audio). <audio> 를 넣었는데 없으면 렌더 로그·lint(media_missing_id)를 본다".into());
        }
    } else {
        let err = ff(&["-i", path, "-vn", "-af", "ebur128=peak=true"])?;
        let tail = err.rsplit_once("Summary:").map(|(_, t)| t).unwrap_or("");
        let l = numbers(r"I:\s+(-?[\d.]+) LUFS", tail).first().copied();
        let p = numbers(r"Peak:\s+(-?[\d.]+) dBFS", tail).first().copied();
        info["lufs"] = json!(l);
        info["true_peak"] = json!(p);
        if l.is_none_or(|l| !(-18.0..=-10.0).contains(&l)) {
            let level = l
                .map(|l| format!("{l:.1} LUFS"))
                .unwrap_or_else(|| "측정 불가(무음)".into());
            add(
                "loudness",
                "warning",
                format!(
                    "통합 음량 {level} — 쇼츠 납품 기준 -14 LUFS(허용 -18~-10). ffmpeg -af loudnorm=I=-14:TP=-1.5:LRA=11 로 맞춘다"
                ),
            );
        }
        if let Some(p) = p
            && p > -1.0
        {
            add(
                "loudness",
                "warning",
                format!(
                    "최고 레벨 {p:.1} dBTP — -1 dBTP 이하로(재생기·업로드 재인코딩에서 찌그러진다)"
                ),
            );
        }
    }
    Ok(json!({"file":original,"info":info,"findings":findings}))
}
fn float_str(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{n:.1}")
    } else {
        n.to_string()
    }
}
pub fn run(args: &[String]) -> Result<i32> {
    let val = |key: &str| {
        args.iter()
            .position(|a| a == key)
            .and_then(|i| args.get(i + 1))
    };
    let files: Vec<_> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            !a.starts_with("--")
                && (*i == 0 || !["--size", "--dur"].contains(&args[i - 1].as_str()))
        })
        .map(|(_, a)| a)
        .collect();
    if files.len() != 1 {
        eprintln!("{HELP}");
        return Ok(1);
    }
    let size = val("--size")
        .map(|s| -> Result<_> {
            let (w, h) = s
                .split_once('x')
                .or_else(|| s.split_once('X'))
                .ok_or_else(|| anyhow!("잘못된 크기"))?;
            Ok((w.trim().parse()?, h.trim().parse()?))
        })
        .transpose()?;
    let dur = val("--dur").map(|s| s.trim().parse::<f64>()).transpose()?;
    let r = match inspect(files[0], size, dur, !args.iter().any(|a| a == "--no-audio")) {
        Ok(r) => r,
        Err(e) => {
            println!("검사 실패: {} — {e}", files[0]);
            return Ok(1);
        }
    };
    if args.iter().any(|a| a == "--json") {
        println!("{}", crate::pretty(&r, 1));
    } else {
        let i = &r["info"];
        let fps = float_str(i["fps"].as_f64().unwrap_or(0.0));
        print!(
            "{} — {}x{} · {fps}fps · {:.2}초 · 소리 {}",
            files[0],
            i["width"],
            i["height"],
            i["duration"].as_f64().unwrap_or(0.0),
            if i["audio"] == true {
                "있음"
            } else {
                "없음"
            }
        );
        if let Some(l) = i["lufs"].as_f64() {
            print!(" · {l:.1} LUFS");
        }
        if let Some(p) = i["true_peak"].as_f64() {
            print!(" · 최고 {p:.1} dBTP");
        }
        println!();
        for f in r["findings"].as_array().unwrap() {
            println!(
                "{} {}: {}",
                if f["severity"] == "error" {
                    "✗"
                } else {
                    "⚠"
                },
                f["code"].as_str().unwrap(),
                f["message"].as_str().unwrap()
            );
        }
        if r["findings"].as_array().unwrap().is_empty() {
            println!("문제 없음");
        }
    }
    Ok(i32::from(r["findings"].as_array().unwrap().iter().any(
        |f| f["severity"] == "error" || args.iter().any(|a| a == "--strict"),
    )))
}
