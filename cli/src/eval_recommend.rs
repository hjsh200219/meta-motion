//! 추천 품질 재기. 기존 공개 대본 집합, 모의 가능한 추천과 외부 심판, 집계 형식을 유지한다.
mod random;
use crate::recommend;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const GUIDE: &str = "너는 {ratio} 정보 영상의 모션 그래픽 감독이다.\n각 장면(scene)마다 후보 모션 카드들이 주어진다. 카드마다 «이 장면을 이 모션으로 그리면 얼마나 알맞은가»를 1~5점으로 매겨라.\n5 = 장면 내용(숫자·목록·인용·제목 등)을 그대로 살려 가장 잘 보여 준다\n4 = 잘 맞는다, 조금 손보면 된다\n3 = 쓸 수는 있지만 장면의 핵심을 살리지 못하거나 어색하다\n2 = 장면과 거리가 멀다(장면에 없는 요소를 억지로 끌어와야 한다)\n1 = 맞지 않는다(전혀 다른 용도·영상과 다른 비율로 크기가 고정돼 못 씀 등)\n앞뒤 장면은 흐름 참고용이다. 점수는 카드끼리 상대 비교가 아니라 절대 기준이다.\n출력은 ```json 블록 하나: [{\"sid\": \"...\", \"scores\": {\"<코드>\": 점수, ...}}, ...] — 모든 장면·모든 코드에 점수를 준다.";
const USAGE: &str = "recommend 품질 재기 — 실제 대본 장면에 recommend 를 돌리고 edb-p(sonnet) 심판이 1~5점을 매겨 지표를 낸다. 심판 점수는 정답이 아니다.\n  meta-motion dev eval_recommend set <instagram 폴더> set.json [--n 10] [--offset 0] [--skip 이전set.json]\n  meta-motion dev eval_recommend run set.json run.json [-h] [--criteria 기준.txt] [--src card,pm,hf] [--no-brand]\n  meta-motion dev eval_recommend judge set.json judge.json run.json [run2.json …] [--criteria 기준.txt]\n  meta-motion dev eval_recommend report judge.json run.json [run2.json …]";
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        _ => v.to_string(),
    }
}
pub fn scene_text(card: &Value) -> String {
    let mut parts: Vec<Value> = ["marker", "headline", "hook", "title", "body"]
        .iter()
        .map(|k| card[*k].clone())
        .collect();
    parts.push(if truthy(&card["value"]) {
        json!(format!(
            "{}{}",
            text(&card["value"]),
            card.get("unit").map(text).unwrap_or_default()
        ))
    } else {
        card["value"].clone()
    });
    parts.push(card["caption"].clone());
    if let Some(items) = card["items"].as_array() {
        parts.extend(items.clone());
    }
    parts.push(card["quote"].clone());
    let joined = parts
        .iter()
        .filter(|p| truthy(p))
        .map(text)
        .collect::<Vec<_>>()
        .join(" / ");
    let br = regex::Regex::new(r"<br\s*/?>")
        .unwrap()
        .replace_all(&joined, " ")
        .into_owned();
    regex::Regex::new(r"\s+")
        .unwrap()
        .replace_all(&br, " ")
        .into_owned()
}
pub fn make_set(
    ig: &Path,
    out: &Path,
    n: isize,
    offset: isize,
    skip: Option<&Path>,
) -> Result<Value> {
    if n == 0 {
        bail!("integer division or modulo by zero");
    }
    let published = crate::read_json(&ig.join("published-instagram.json"))?;
    let done: HashSet<_> = published
        .as_array()
        .context("게시 목록은 배열이어야 합니다")?
        .iter()
        .filter_map(|p| p["slug"].as_str())
        .collect();
    let skipped = skip
        .map(crate::read_json)
        .transpose()?
        .unwrap_or_else(|| json!([]));
    let used: HashSet<_> = skipped
        .as_array()
        .context("건너뛸 목록은 배열이어야 합니다")?
        .iter()
        .filter_map(|p| p["slug"].as_str())
        .collect();
    let mut files = Vec::new();
    for entry in fs::read_dir(ig.join("cards"))? {
        let p = entry?.path();
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if p.extension().and_then(|s| s.to_str()) == Some("json")
            && done.contains(stem)
            && !used.contains(stem)
        {
            files.push(p);
        }
    }
    files.sort();
    let start = if offset < 0 {
        files.len().saturating_sub(offset.unsigned_abs())
    } else {
        offset as usize
    };
    let step = (files.len() as isize).div_euclid(n).max(1) as usize;
    let count = if n < 0 {
        files
            .len()
            .saturating_sub(start)
            .saturating_sub(n.unsigned_abs())
    } else {
        n as usize
    };
    let mut data = Vec::new();
    for file in files.iter().skip(start).step_by(step).take(count) {
        let source = crate::read_json(file)?;
        let scenes: Vec<_> = source["cards"]
            .as_array()
            .context("cards 배열 없음")?
            .iter()
            .map(scene_text)
            .collect();
        data.push(
            json!({"slug":file.file_stem().and_then(|s|s.to_str()).unwrap_or(""),"scenes":scenes}),
        );
    }
    let data = Value::Array(data);
    fs::write(out, crate::pretty(&data, 1))?;
    Ok(data)
}
fn compact_picks(row: &Value) -> Value {
    Value::Array(
        row["picks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| json!({"code":p["code"],"p":p["p"],"fit":p["fit"]}))
            .collect(),
    )
}
fn run_set(
    set: &Path,
    out: &Path,
    ratio: &str,
    criteria: &str,
    srcs: Option<&HashSet<String>>,
    no_brand: bool,
) -> Result<Value> {
    run_set_with(
        set,
        out,
        ratio,
        criteria,
        srcs,
        no_brand,
        |sc, i, pool, ratio, criteria| recommend::recommend_scene(sc, i, pool, 3, ratio, criteria),
    )
}
fn run_set_with<F>(
    set: &Path,
    out: &Path,
    ratio: &str,
    criteria: &str,
    srcs: Option<&HashSet<String>>,
    no_brand: bool,
    recommend: F,
) -> Result<Value>
where
    F: Fn(&[String], usize, &[Value], &str, &str) -> Result<Value> + Sync,
{
    let pool: Vec<_> = recommend::items()
        .into_iter()
        .filter(|it| recommend::fits_ratio(it, ratio) && recommend::pool_ok(it, srcs, no_brand))
        .collect();
    let data = crate::read_json(set)?;
    let mut jobs = Vec::new();
    for s in data.as_array().context("대본 목록은 배열이어야 합니다")? {
        let sc: Vec<_> = s["scenes"]
            .as_array()
            .context("scenes 배열 없음")?
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_owned())
            .collect();
        for i in 0..sc.len() {
            jobs.push((s["slug"].clone(), sc.clone(), i));
        }
    }
    let rows = recommend::parallel(jobs.len(), 6, |j| {
        let (slug, sc, i) = &jobs[j];
        let start = Instant::now();
        let mut result = json!({});
        for _ in 0..3 {
            match recommend(sc, *i, &pool, ratio, criteria) {
                Ok(r) => {
                    result = r;
                    break;
                }
                Err(error) => {
                    result =
                        json!({"error":error.to_string().chars().take(200).collect::<String>()});
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
        let mut row = json!({"slug":slug,"i":i,"picks":compact_picks(&result)});
        if let Some(error) = result.get("error") {
            row["error"] = error.clone();
        }
        row["sec"] = json!(format!("{:.2}", start.elapsed().as_secs_f64()).parse::<f64>()?);
        Ok(row)
    })?;
    let value =
        json!({"ratio":ratio,"pool":pool.len(),"criteria":!criteria.is_empty(),"rows":rows});
    fs::write(out, crate::pretty(&value, 1))?;
    Ok(value)
}
fn command_timeout(command: &mut Command, input: &str) -> Result<std::process::Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().context("심판 stdin 없음")?;
    let mut stdout = child.stdout.take().context("심판 stdout 없음")?;
    let mut stderr = child.stderr.take().context("심판 stderr 없음")?;
    std::thread::scope(|scope| {
        let input = scope.spawn(move || -> Result<()> {
            stdin.write_all(input.as_bytes())?;
            Ok(())
        });
        let out = scope.spawn(move || {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).map(|_| bytes)
        });
        let err = scope.spawn(move || {
            let mut bytes = Vec::new();
            stderr.read_to_end(&mut bytes).map(|_| bytes)
        });
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() >= Duration::from_secs(900) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("심판 실행 시간 초과");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        input
            .join()
            .map_err(|_| anyhow::anyhow!("심판 입력 스레드 실패"))??;
        Ok(std::process::Output {
            status,
            stdout: out
                .join()
                .map_err(|_| anyhow::anyhow!("심판 출력 스레드 실패"))??,
            stderr: err
                .join()
                .map_err(|_| anyhow::anyhow!("심판 오류 스레드 실패"))??,
        })
    })
}
pub fn judge_todo(set: &Value, done: &Value, data: &[Value], ratio: &str) -> Result<Vec<Value>> {
    let items = recommend::items();
    let by: HashMap<_, _> = items
        .iter()
        .map(|it| (it["code"].as_str().unwrap_or(""), it))
        .collect();
    let rows: Vec<_> = data
        .iter()
        .flat_map(|d| d["rows"].as_array().into_iter().flatten())
        .collect();
    let mut todo = Vec::new();
    for s in set.as_array().context("대본 목록은 배열이어야 합니다")? {
        let slug = s["slug"].as_str().unwrap_or("");
        let scenes = s["scenes"].as_array().context("scenes 배열 없음")?;
        for (i, sc) in scenes.iter().enumerate() {
            let sid = format!("{slug}#{i}");
            let existing: HashSet<_> = done[&sid]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k.as_str())
                .collect();
            let cs: BTreeSet<_> = rows
                .iter()
                .filter(|r| r["slug"] == slug && r["i"].as_u64() == Some(i as u64))
                .flat_map(|r| r["picks"].as_array().into_iter().flatten())
                .filter_map(|p| p["code"].as_str())
                .filter(|c| !existing.contains(c))
                .collect();
            if cs.is_empty() {
                continue;
            }
            let mut cs: Vec<_> = cs.into_iter().collect();
            random::shuffle(&sid, &mut cs);
            let candidates: Vec<_> = cs
                .iter()
                .map(|c| -> Result<Value> {
                    let it = by.get(c).with_context(|| format!("없는 코드: {c}"))?;
                    let mut value = Value::Object(
                        ["code", "name", "plain", "when", "cat"]
                            .iter()
                            .map(|k| ((*k).into(), it[*k].clone()))
                            .collect(),
                    );
                    if !recommend::fits_ratio(it, ratio) {
                        value["size"] = json!("영상과 다른 비율로 크기 고정");
                    }
                    Ok(value)
                })
                .collect::<Result<_>>()?;
            todo.push(json!({"sid":sid,"scene":sc,"previous_scene":if i>0{scenes[i-1].clone()}else{json!("")},"next_scene":scenes.get(i+1).cloned().unwrap_or_else(||json!("")),"candidates":candidates}));
        }
    }
    Ok(todo)
}
fn judge(set: &Path, out: &Path, runs: &[PathBuf], criteria: &str) -> Result<usize> {
    judge_with(set, out, runs, criteria, judge_response)
}
fn judge_with<F>(set: &Path, out: &Path, runs: &[PathBuf], criteria: &str, ask: F) -> Result<usize>
where
    F: Fn(&str) -> Result<Value> + Sync,
{
    let source = crate::read_json(set)?;
    let mut done = if out.exists() {
        crate::read_json(out)?
    } else {
        json!({})
    };
    let data: Vec<_> = runs
        .iter()
        .map(|p| crate::read_json(p))
        .collect::<Result<_>>()?;
    let ratio = data
        .first()
        .and_then(|d| d["ratio"].as_str())
        .unwrap_or("세로");
    if data
        .iter()
        .any(|d| d["ratio"].as_str().unwrap_or("세로") != ratio)
    {
        bail!("비율이 다른 실행은 따로 채점한다");
    }
    let mut guide = GUIDE.replace(
        "{ratio}",
        if ratio == "세로" {
            "세로 숏폼(인스타 릴스 4:5·9:16)"
        } else {
            "가로(16:9)"
        },
    );
    if !criteria.is_empty() {
        guide.push_str(&format!("\n판단 기준(점수에 반영):\n{criteria}\n"));
    }
    let todo = judge_todo(&source, &done, &data, ratio)?;
    let batches: Vec<_> = todo.chunks(4).map(|c| c.to_vec()).collect();
    let result = recommend::parallel(batches.len(), 4, |i| {
        let task = format!(
            "{guide}\n<data>\n{}\n</data>",
            meta_common::jev::python_json(&json!(batches[i]))
        );
        ask(&task)
    })?;
    for result in result {
        for x in result.as_array().context("심판 결과는 배열이어야 합니다")? {
            let sid = x["sid"].as_str().context("심판 sid 없음")?;
            if done.get(sid).is_none() {
                done[sid] = json!({});
            }
            for (k, v) in x["scores"].as_object().context("심판 scores 없음")? {
                let score = v
                    .as_i64()
                    .or_else(|| v.as_f64().map(|v| v as i64))
                    .or_else(|| v.as_str().and_then(|v| v.parse().ok()))
                    .context("심판 점수는 정수여야 합니다")?;
                done[sid][k] = json!(score);
            }
        }
    }
    fs::write(out, crate::pretty(&done, 1))?;
    Ok(todo.len())
}
fn judge_response(task: &str) -> Result<Value> {
    let mut stdout = String::new();
    let mut stderr = String::new();
    let json_block = regex::Regex::new(r"(?s)```json\s*(\[.*?\])\s*```").unwrap();
    for _ in 0..2 {
        let (_work, mut model) = crate::tools::command("edb-p")?;
        let response = command_timeout(
            model
                .args([
                    "--model",
                    "sonnet",
                    "--effort",
                    "medium",
                    "--tools",
                    "",
                    "--strict-mcp-config",
                    "--permission-mode",
                    "default",
                    "--setting-sources",
                    "",
                    "--system-prompt",
                    "요청에 그대로 답한다. 한국어로 답한다.",
                ])
                .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
            task,
        )?;
        if response.status.code() == Some(3) {
            bail!("edb 주간 상한 — 리셋 뒤 다시");
        }
        stdout = String::from_utf8_lossy(&response.stdout).into_owned();
        stderr = String::from_utf8_lossy(&response.stderr).into_owned();
        if let Some(c) = json_block.captures(&stdout) {
            return Ok(serde_json::from_str::<Value>(&c[1])?);
        }
    }
    println!(
        "채점 실패: {} {}",
        stdout
            .chars()
            .skip(stdout.chars().count().saturating_sub(200))
            .collect::<String>(),
        stderr
            .chars()
            .skip(stderr.chars().count().saturating_sub(200))
            .collect::<String>()
    );
    Ok(json!([]))
}
pub fn auc(pairs: &[(f64, bool)]) -> f64 {
    let pos: Vec<_> = pairs.iter().filter(|(_, g)| *g).map(|(s, _)| s).collect();
    let neg: Vec<_> = pairs.iter().filter(|(_, g)| !*g).map(|(s, _)| s).collect();
    // Python sum starts at positive zero. f64::sum uses negative zero for
    // an empty iterator, which changes the report from 0.00 to -0.00.
    let mut sum = 0.0;
    for p in &pos {
        for q in &neg {
            sum += if p > q {
                1.0
            } else if p == q {
                0.5
            } else {
                0.0
            };
        }
    }
    sum / (pos.len() * neg.len()).max(1) as f64
}
fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        f64::NAN
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}
fn fixed(n: f64, d: usize) -> String {
    if n.is_nan() {
        "nan".into()
    } else {
        format!("{n:.d$}")
    }
}
pub fn report(judge: &Value, runs: &[(PathBuf, Value)]) -> Result<String> {
    let items = recommend::items();
    let by: HashMap<_, _> = items
        .iter()
        .map(|it| (it["code"].as_str().unwrap_or(""), it))
        .collect();
    let mut out="실행\t장면\t초/장면\t1위 심판평균\t1위 ≥4\t위쪽3 중 ≥4\t가로고정\t확신낮음\t적합도 AUC\t확신낮음 장면 평균 / 나머지\n".to_owned();
    for (path, data) in runs {
        let mut rows: Vec<_> = data["rows"]
            .as_array()
            .context("rows 배열 없음")?
            .iter()
            .filter(|x| x["picks"].as_array().is_some_and(|p| !p.is_empty()))
            .collect();
        rows.sort_by(|a, b| {
            a["slug"]
                .as_str()
                .cmp(&b["slug"].as_str())
                .then_with(|| a["i"].as_u64().cmp(&b["i"].as_u64()))
        });
        let score = |row: &Value, code: &str| {
            judge[format!("{}#{}", row["slug"].as_str().unwrap_or(""), row["i"])][code].as_f64()
        };
        rows.retain(|r| {
            r["picks"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| score(r, p["code"].as_str().unwrap_or("")).is_some())
        });
        if rows.is_empty() {
            out.push_str(&format!("{} 채점된 장면 없음\n", path.display()));
            continue;
        }
        let j1: Vec<_> = rows
            .iter()
            .map(|r| score(r, r["picks"][0]["code"].as_str().unwrap_or("")).unwrap())
            .collect();
        let j3: Vec<_> = rows
            .iter()
            .map(|r| {
                r["picks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|p| score(r, p["code"].as_str().unwrap_or("")))
                    .fold(f64::NEG_INFINITY, f64::max)
            })
            .collect();
        let mut land = 0;
        let mut total = 0;
        for r in &rows {
            for p in r["picks"].as_array().unwrap() {
                let code = p["code"].as_str().unwrap_or("");
                let item = by.get(code).with_context(|| format!("없는 코드: {code}"))?;
                land += usize::from(!recommend::fits_ratio(item, "세로"));
                total += 1;
            }
        }
        let mut lo = Vec::new();
        let mut hi = Vec::new();
        for (r, j) in rows.iter().zip(&j1) {
            if r["picks"][0]["fit"].as_f64().unwrap_or(1.0) < recommend::LOW {
                lo.push(*j);
            } else {
                hi.push(*j);
            }
        }
        let a = if rows[0]["picks"][0].get("fit").is_some() {
            auc(&rows
                .iter()
                .zip(&j1)
                .map(|(r, j)| (r["picks"][0]["fit"].as_f64().unwrap_or(0.0), *j >= 4.0))
                .collect::<Vec<_>>())
        } else {
            f64::NAN
        };
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{:.0}%\t{:.0}%\t{:.0}%\t{}/{}\t{}\t{} / {}\n",
            path.file_name().unwrap_or_default().to_string_lossy(),
            rows.len(),
            fixed(
                mean(
                    &rows
                        .iter()
                        .map(|r| r["sec"].as_f64().unwrap_or(0.0))
                        .collect::<Vec<_>>()
                ),
                1
            ),
            fixed(mean(&j1), 2),
            100.0 * j1.iter().filter(|j| **j >= 4.0).count() as f64 / j1.len() as f64,
            100.0 * j3.iter().filter(|j| **j >= 4.0).count() as f64 / j3.len() as f64,
            100.0 * land as f64 / total as f64,
            lo.len(),
            rows.len(),
            fixed(a, 2),
            fixed(mean(&lo), 2),
            fixed(mean(&hi), 2)
        ));
    }
    Ok(out)
}
pub fn run(args: &[String]) -> Result<i32> {
    let crit = recommend::option(args, "--criteria")
        .filter(|s| !s.is_empty())
        .map(fs::read_to_string)
        .transpose()?
        .unwrap_or_default();
    let crit = crit.trim();
    let excluded = ["--criteria", "--src", "--n", "--offset", "--skip"];
    let pos: Vec<_> = args
        .iter()
        .enumerate()
        .filter(|(k, x)| {
            !x.starts_with('-') && (*k == 0 || !excluded.contains(&args[k - 1].as_str()))
        })
        .map(|(_, x)| x)
        .collect();
    let required = |i: usize| -> Result<&Path> {
        Ok(Path::new(
            pos.get(i).context("필수 인자가 없습니다")?.as_str(),
        ))
    };
    match args.first().map(String::as_str) {
        Some("set") => {
            let n = recommend::option(args, "--n").unwrap_or("10").parse()?;
            let offset = recommend::option(args, "--offset").unwrap_or("0").parse()?;
            let out = required(2)?;
            let data = make_set(
                required(1)?,
                out,
                n,
                offset,
                recommend::option(args, "--skip")
                    .filter(|s| !s.is_empty())
                    .map(Path::new),
            )?;
            let data = data.as_array().unwrap();
            println!(
                "{}편 {}장면 → {}",
                data.len(),
                data.iter()
                    .map(|s| s["scenes"].as_array().unwrap().len())
                    .sum::<usize>(),
                out.display()
            );
        }
        Some("run") => {
            let out = required(2)?;
            let srcs = recommend::option(args, "--src")
                .filter(|s| !s.is_empty())
                .map(|s| s.split(',').map(str::to_owned).collect::<HashSet<_>>());
            let data = run_set(
                required(1)?,
                out,
                if args.iter().any(|a| a == "-h") {
                    "가로"
                } else {
                    "세로"
                },
                crit,
                srcs.as_ref(),
                args.iter().any(|a| a == "--no-brand"),
            )?;
            let rows = data["rows"].as_array().unwrap();
            println!(
                "{}장면 · 오류 {} → {}",
                rows.len(),
                rows.iter().filter(|r| r.get("error").is_some()).count(),
                out.display()
            );
        }
        Some("judge") => {
            let out = required(2)?;
            let runs = pos
                .iter()
                .skip(3)
                .map(|s| PathBuf::from(s.as_str()))
                .collect::<Vec<_>>();
            let count = judge(required(1)?, out, &runs, crit)?;
            println!("채점 {count}장면 → {}", out.display());
        }
        Some("report") => {
            let judge = crate::read_json(required(1)?)?;
            let runs = args
                .iter()
                .skip(2)
                .map(|p| crate::read_json(Path::new(p)).map(|v| (PathBuf::from(p), v)))
                .collect::<Result<Vec<_>>>()?;
            print!("{}", report(&judge, &runs)?);
        }
        _ => {
            eprintln!("{USAGE}");
            return Ok(1);
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_and_auc() {
        assert_eq!(
            scene_text(
                &json!({"marker":"1","headline":"제목<br/>둘","value":30,"unit":"%","items":["첫째","둘째"]})
            ),
            "1 / 제목 둘 / 30% / 첫째 / 둘째"
        );
        assert_eq!(auc(&[(0.8, true), (0.2, false), (0.8, false)]), 0.75);
        assert_eq!(fixed(auc(&[(0.8, true)]), 2), "0.00");
    }
}

#[cfg(test)]
mod differential;
