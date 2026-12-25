//! 장면 후보, 결승 선택과 절대 적합도. API 경계는 모의 응답으로 같은 요청을 검증한다.
use anyhow::{Result, bail};
use meta_common::jev;
use serde_json::{Map, Value, json};
use std::{collections::HashSet, io::Read, path::Path};

pub const MAX_OPTIONS: usize = 255;
pub const FINALISTS: usize = 8;
pub const LOW: f64 = 0.5;
const KB: &str = "https://kb.pilldoc.co.kr/motion/#";
const PICK_Q: &str = "scene 의 내용을 화면으로 보여 주기에 가장 알맞은 모션은 무엇인가. position·앞뒤 장면은 흐름을 보려는 참고다.";
const FIT_Q: &str = " 영상의 이 장면(`scene`)을 아래 모션으로 그리면 장면 내용을 잃지 않고 잘 보여 주는가. 장면에 없는 요소(지도·가게·인물·로고 등)를 억지로 끌어와야 하면 아니다.";

pub fn items() -> Vec<Value> {
    crate::motion::everything().iter().map(|c| {
        let code = c["code"].as_str().unwrap_or("");
        let src = c.get("src").and_then(Value::as_str).unwrap_or("card");
        json!({"code":code,"name":c["name"],"plain":c["plain"],"when":c["when"],"cat":c["cat"],"src":src,"how":format!("show {code}"),"brand":src == "hf" && crate::hf::brand_of(code)})
    }).collect()
}

pub fn fits_ratio(it: &Value, ratio: &str) -> bool {
    let code = it["code"].as_str().unwrap_or("");
    let dims = match it["src"].as_str().unwrap_or("") {
        "hf" => crate::hf::items()
            .get(code)
            .and_then(|i| i.get("dimensions"))
            .and_then(|d| Some((d["width"].as_f64()?, d["height"].as_f64()?))),
        "as" => crate::motion::everything()
            .iter()
            .find(|c| c["code"] == code)
            .and_then(|c| c["size"].as_array())
            .and_then(|s| Some((s.first()?.as_f64()?, s.get(1)?.as_f64()?))),
        _ => None,
    };
    match dims {
        Some((w, h)) if !ratio.is_empty() => {
            if ratio == "세로" {
                w <= h
            } else {
                w >= h
            }
        }
        _ => true,
    }
}

pub fn pool_ok(it: &Value, srcs: Option<&HashSet<String>>, no_brand: bool) -> bool {
    srcs.is_none_or(|s| s.is_empty() || s.contains(it["src"].as_str().unwrap_or("")))
        && !(no_brand && it["brand"].as_bool().unwrap_or(false))
}

pub fn chunks<T: Clone>(cand: &[T], size: usize) -> Vec<Vec<T>> {
    let count = cand.len().div_ceil(size);
    (0..count)
        .map(|i| cand.iter().skip(i).step_by(count).cloned().collect())
        .collect()
}

pub fn scenes(text: &str) -> Vec<String> {
    let py_space = |c: char| c.is_whitespace() || matches!(c, '\x1c'..='\x1f');
    let paragraphs = regex::Regex::new(r"\n[\s\x1c-\x1f]*\n").unwrap();
    let mut parts: Vec<String> = paragraphs
        .split(text.trim_matches(py_space))
        .map(|s| s.trim_matches(py_space))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if parts.len() == 1 {
        let lines =
            regex::Regex::new(r"\r\n|[\n\r\x0B\x0C\x1C-\x1E\x{0085}\x{2028}\x{2029}]").unwrap();
        parts = lines
            .split(&parts[0])
            .map(|s| s.trim_matches(py_space))
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
    }
    parts
}

pub fn describe(it: &Value) -> String {
    format!(
        "{} — {} 쓸 때: {}",
        it["name"].as_str().unwrap_or(""),
        it["plain"].as_str().unwrap_or(""),
        it["when"].as_str().unwrap_or("")
    )
    .chars()
    .take(300)
    .collect()
}

fn rounded(n: f64, digits: usize) -> f64 {
    format!("{n:.digits$}").parse().unwrap_or(n)
}
fn ranked(answer: &Value) -> Vec<(String, f64)> {
    let mut out: Vec<_> = answer["card"]["probabilities"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(c, p)| p.as_f64().map(|p| (c.clone(), p)))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}
fn ask_choice<F>(
    state: &Value,
    pick: &str,
    options: &[Value],
    ask: &mut F,
) -> Result<Vec<(String, f64)>>
where
    F: FnMut(&Value, &Value) -> Result<Value>,
{
    let criteria: Map<String, Value> = options
        .iter()
        .map(|it| {
            (
                it["code"].as_str().unwrap_or("").into(),
                Value::String(describe(it)),
            )
        })
        .collect();
    Ok(ranked(&ask(
        state,
        &json!({"card":jev::choice(pick,Value::Object(criteria))}),
    )?))
}

pub fn recommend_scene_with<F>(
    sc: &[String],
    i: usize,
    pool: &[Value],
    top: isize,
    ratio: &str,
    criteria: &str,
    mut ask: F,
) -> Result<Value>
where
    F: FnMut(&Value, &Value) -> Result<Value>,
{
    let pick = format!(
        "{PICK_Q}{}",
        if criteria.is_empty() {
            String::new()
        } else {
            format!("\n판단 기준:\n{criteria}")
        }
    );
    let fit = format!(
        "{ratio}{FIT_Q}{}",
        if criteria.is_empty() {
            " ".into()
        } else {
            format!("\n판단 기준:\n{criteria}\n ")
        }
    );
    let position = format!(
        "전체 {}장면 중 {}번째{}",
        sc.len(),
        i + 1,
        if i == 0 {
            " (첫 장면)"
        } else if i + 1 == sc.len() {
            " (마지막 장면)"
        } else {
            ""
        }
    );
    let state = json!({"scene":sc[i],"position":position,"previous_scene":if i>0 { sc[i-1].as_str() } else { "" },"next_scene":sc.get(i+1).map_or("",String::as_str)});
    let by: std::collections::HashMap<_, _> = pool
        .iter()
        .map(|it| (it["code"].as_str().unwrap_or(""), it))
        .collect();
    let mut cand = pool.to_vec();
    if cand.len() > MAX_OPTIONS {
        let mut finalists = Vec::new();
        for group in chunks(&cand, MAX_OPTIONS) {
            for (code, _) in ask_choice(&state, &pick, &group, &mut ask)?
                .into_iter()
                .take(FINALISTS)
            {
                if let Some(it) = by.get(code.as_str()) {
                    finalists.push((*it).clone());
                }
            }
        }
        cand = finalists;
    }
    if !(2..=MAX_OPTIONS).contains(&cand.len()) {
        bail!(
            "후보 {}개 — Jev choice 범위(2~{MAX_OPTIONS}) 밖",
            cand.len()
        );
    }
    let mut head: Vec<_> = ask_choice(&state, &pick, &cand, &mut ask)?
        .into_iter()
        .filter_map(|(c, p)| by.get(c.as_str()).map(|it| ((*it).clone(), p)))
        .collect();
    let count = if top < 0 {
        head.len().saturating_sub(top.unsigned_abs())
    } else {
        top as usize
    };
    head.truncate(count);
    let questions: Map<String, Value> = head
        .iter()
        .enumerate()
        .map(|(j, (it, _))| {
            (
                format!("f{j}"),
                jev::noul(&format!("{fit}모션: {}", describe(it))),
            )
        })
        .collect();
    let answers = ask(&state, &Value::Object(questions))?;
    let picks: Vec<Value> = head
        .into_iter()
        .enumerate()
        .map(|(j, (mut it, p))| {
            it["p"] = json!(rounded(p, 3));
            it["fit"] = json!(rounded(
                jev::noul_of(&answers, &format!("f{j}")).unwrap_or(0.0),
                3
            ));
            it
        })
        .collect();
    Ok(json!({"scene":sc[i],"picks":picks}))
}

pub fn recommend_scene(
    sc: &[String],
    i: usize,
    pool: &[Value],
    top: isize,
    ratio: &str,
    criteria: &str,
) -> Result<Value> {
    recommend_scene_with(sc, i, pool, top, ratio, criteria, |state, qs| {
        jev::ask_for("meta-motion", state, qs, 60)
    })
}

pub fn run_text(
    text: &str,
    top: isize,
    ratio: &str,
    workers: usize,
    srcs: Option<&HashSet<String>>,
    no_brand: bool,
    criteria: &str,
) -> Result<Vec<Value>> {
    let sc = scenes(text);
    if sc.is_empty() {
        bail!("스크립트가 비어 있습니다");
    }
    let pool: Vec<_> = items()
        .into_iter()
        .filter(|it| fits_ratio(it, ratio) && pool_ok(it, srcs, no_brand))
        .collect();
    parallel(sc.len(), workers, |i| {
        recommend_scene(&sc, i, &pool, top, ratio, criteria)
    })
}

pub fn parallel<T, F>(count: usize, workers: usize, job: F) -> Result<Vec<T>>
where
    T: Send,
    F: Fn(usize) -> Result<T> + Sync,
{
    let workers = workers.max(1).min(count.max(1));
    let mut rows = std::thread::scope(|scope| {
        let job = &job;
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    (worker..count)
                        .step_by(workers)
                        .map(|i| job(i).map(|value| (i, value)))
                        .collect::<Result<Vec<_>>>()
                })
            })
            .collect();
        let mut all = Vec::with_capacity(count);
        for handle in handles {
            all.extend(
                handle
                    .join()
                    .map_err(|_| anyhow::anyhow!("장면 처리 스레드 실패"))??,
            );
        }
        Ok::<_, anyhow::Error>(all)
    })?;
    rows.sort_by_key(|(i, _)| *i);
    Ok(rows.into_iter().map(|(_, v)| v).collect())
}

pub fn json_result(rows: &[Value], ratio: &str) -> Value {
    let keep = ["code", "name", "cat", "src", "fit", "p", "brand"];
    json!({"ratio":ratio,"low":LOW,"scenes":rows.iter().map(|r| {
        let picks: Vec<Value> = r["picks"].as_array().unwrap().iter().map(|it| Value::Object(keep.iter().map(|k| ((*k).into(),it[*k].clone())).collect())).collect();
        json!({"scene":r["scene"],"low":picks.first().is_none_or(|p| p["fit"].as_f64().unwrap_or(0.0)<LOW),"picks":picks})
    }).collect::<Vec<_>>()})
}

pub fn render(rows: &[Value], ratio: &str) -> String {
    let mut out = format!(
        "비율 {ratio} · 순서 = Jev 가 후보 전체에서 고른 순 · 적합도 = «이 장면을 이 모션으로 잘 보여 주나»에 Jev 가 답한 예 확률(0~1, 후보 수와 무관) · 1위 적합도 {LOW} 미만이면 확신 낮음\n"
    );
    for (i, r) in rows.iter().enumerate() {
        let scene = r["scene"].as_str().unwrap_or("");
        let picks = r["picks"].as_array().unwrap();
        out.push_str(&format!(
            "\n## 장면 {}: {}{}\n",
            i + 1,
            scene.chars().take(80).collect::<String>(),
            if scene.chars().count() > 80 {
                "…"
            } else {
                ""
            }
        ));
        if picks
            .first()
            .is_none_or(|p| p["fit"].as_f64().unwrap_or(0.0) < LOW)
        {
            out.push_str("   ⚠ 확신 낮음 — 딱 맞는 카드가 없을 수 있다: 직접 고르거나 search 로 찾기, 맞는 게 없으면 이 장면은 건너뛴다\n");
        }
        for it in picks {
            let src = match it["src"].as_str().unwrap_or("") {
                "card" => "요청 카드",
                "pm" => "실전 예시",
                "hf" => "레지스트리",
                _ => "애니메이션 스킬",
            };
            let code = it["code"].as_str().unwrap_or("");
            let add = if it["src"] == "hf" {
                format!("\n         넣기 meta-motion add {code} --dir <프로젝트>")
            } else {
                String::new()
            };
            out.push_str(&format!("   적합도 {:.2}  {code}\t{}\t[{} · {src}]\n         자세히 meta-motion {}{}\n         보기 {KB}{code}{add}\n",it["fit"].as_f64().unwrap_or(0.0),it["name"].as_str().unwrap_or(""),it["cat"].as_str().unwrap_or(""),it["how"].as_str().unwrap_or(""),if ratio=="가로" {" -h"} else {" -v"}));
        }
    }
    out
}

pub fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
pub fn run(args: &[String]) -> Result<i32> {
    let top = option(args, "--top").unwrap_or("3").parse::<isize>()?;
    let ratio = if args.iter().any(|a| a == "-h") || option(args, "--ratio") == Some("가로") {
        "가로"
    } else {
        "세로"
    };
    let srcs =
        option(args, "--src").map(|s| s.split(',').map(str::to_owned).collect::<HashSet<_>>());
    let criteria = option(args, "--criteria")
        .map(std::fs::read_to_string)
        .transpose()?
        .unwrap_or_default();
    let opts = ["--top", "--ratio", "--src", "--criteria"];
    let rest: Vec<_> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            !opts.contains(&a.as_str())
                && !["-v", "-h", "--json", "--no-brand"].contains(&a.as_str())
                && (*i == 0 || !opts.contains(&args[i - 1].as_str()))
        })
        .map(|(_, a)| a)
        .collect();
    let src = rest.first().map_or("-", |s| s.as_str());
    let text = if src == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        text
    } else {
        std::fs::read_to_string(Path::new(src))?
    };
    let rows = run_text(
        &text,
        top,
        ratio,
        4,
        srcs.as_ref(),
        args.iter().any(|a| a == "--no-brand"),
        criteria.trim(),
    )?;
    if args.iter().any(|a| a == "--json") {
        println!("{}", crate::pretty(&json_result(&rows, ratio), 1));
    } else {
        print!("{}", render(&rows, ratio));
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_boundaries_and_chunks() {
        assert_eq!(scenes("가\n\n나\n다\n\n\n라"), ["가", "나\n다", "라"]);
        assert_eq!(scenes("첫 줄\n둘째 줄\n"), ["첫 줄", "둘째 줄"]);
        assert!(scenes(" \n\n ").is_empty());
        for n in [256, 517, 1248] {
            let input: Vec<_> = (0..n).collect();
            let groups = chunks(&input, MAX_OPTIONS);
            assert!(groups.iter().all(|g| g.len() <= MAX_OPTIONS));
            assert!(groups.len() * FINALISTS <= MAX_OPTIONS);
            let mut flat: Vec<_> = groups.concat();
            flat.sort();
            assert_eq!(flat, input);
        }
    }
    #[test]
    fn tournament_order_and_criteria() {
        let pool:Vec<_>=(0..600).map(|i|json!({"code":format!("c{i:03}"),"name":format!("name{i}"),"plain":"설명","when":"언제","src":"card","cat":"분류"})).collect();
        let mut calls = (0, 0);
        let rows=recommend_scene_with(&["인사".into(),"숫자 38%".into(),"끝".into()],1,&pool,3,"세로","항목은 하나씩 차례로",|state,qs| {
            assert_eq!(state["position"],"전체 3장면 중 2번째");
            let mut out=Map::new();
            for (key,q) in qs.as_object().unwrap() {
                assert!(q["instructions"].as_str().unwrap().contains("항목은 하나씩 차례로"));
                if q["type"]=="choice" {
                    calls.0+=1;
                    let mut codes:Vec<_>=q["criteria"].as_object().unwrap().keys().collect();codes.sort();
                    assert!((2..=MAX_OPTIONS).contains(&codes.len()));
                    out.insert(key.clone(),json!({"probabilities":codes.iter().enumerate().map(|(j,c)|((*c).clone(),json!(1.0/(j+2) as f64))).collect::<Map<_,_>>()}));
                } else {calls.1+=1;out.insert(key.clone(),json!({"type":"noul","noul":if key=="f1"{0.95}else{0.2}}));}
            }
            Ok(Value::Object(out))
        }).unwrap();
        assert_eq!(calls, (chunks(&pool, MAX_OPTIONS).len() + 1, 3));
        assert_eq!(rows["picks"][0]["code"], "c000");
        assert_eq!(rows["picks"][1]["fit"], 0.95);
        assert_eq!(rows["picks"][2]["fit"], 0.2);
    }
}

#[cfg(test)]
#[path = "recommend/differential.rs"]
pub(crate) mod differential;
