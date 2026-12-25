use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashSet},
    io::Read,
    path::Path,
};
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn short(v: &str, n: usize) -> String {
    v.chars().take(n).collect()
}
fn round(n: f64) -> f64 {
    (n * 1000.0).round_ties_even() / 1000.0
}
fn py(v: &Value) -> String {
    if v.is_null() {
        "None".into()
    } else if v.is_string() {
        s(v).into()
    } else {
        v.to_string()
    }
}
fn quote(v: &str) -> String {
    if !v.is_empty()
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c))
    {
        v.into()
    } else {
        format!("'{}'", v.replace('\'', "'\"'\"'"))
    }
}
fn slug(v: &str) -> String {
    regex::Regex::new("[^a-z0-9]+")
        .unwrap()
        .replace_all(&v.to_lowercase(), "-")
        .trim_matches('-')
        .chars()
        .take(20)
        .collect::<String>()
        .trim_end_matches('-')
        .into()
}
fn scene_id(i: usize, code: &str, used: &mut HashSet<String>) -> String {
    let part = slug(code);
    let base = short(
        &format!("s{i}-{}", if part.is_empty() { "x" } else { &part }),
        32,
    );
    let mut id = base.clone();
    let mut k = 2;
    while used.contains(&id) {
        id = format!("{}-{k}", short(&base, 29));
        k += 1;
    }
    used.insert(id.clone());
    id
}
fn clip_module(id: &str, name: &str) -> String {
    format!(
        "kit.scene('{id}', {{\n  init(kit) {{\n    kit.stage.append(kit.h('<div class=\"ground\"></div>'));\n    kit.stage.append(kit.video('{name}', {{ start: 0, class: 'clipbox' }}));\n  }},\n  render(t) {{}},\n}});"
    )
}
pub fn base_css(
    pal: &Value,
    title: Option<(&str, &Value)>,
    caption: Option<(&str, &Value)>,
) -> String {
    let face = |v: Option<(&str, &Value)>| v.map(|(f, _)| format!("\"{f}\", ")).unwrap_or_default();
    let tw = title.map(|(_, w)| py(w)).unwrap_or_else(|| "800".into());
    let cw = caption.map(|(_, w)| py(w)).unwrap_or_else(|| "400".into());
    let band = if s(&pal["band"]).is_empty() {
        s(&pal["bg"])
    } else {
        s(&pal["band"])
    };
    format!(
        "#stage {{ --ground:{}; --main:{band}; --second:{}; --accent:{}; color:var(--second); font-family:{}var(--sans, system-ui, sans-serif) }}\n.ground {{ position:absolute; inset:0; background:var(--ground) }}\n.clipbox {{ position:absolute; inset:0; width:100%; height:100%; object-fit:contain }}\n.words {{ position:absolute; margin:0; display:flex; flex-direction:column; gap:24px }} .words > * {{ margin:0 }}\n.line {{ font-family:{}var(--display, var(--sans, system-ui, sans-serif)); font-size:84px; line-height:1.15; font-weight:{tw}; word-break:keep-all }} .sub {{ font-family:{}var(--sans, system-ui, sans-serif); font-size:36px; font-weight:{cw} }}",
        s(&pal["bg"]),
        s(&pal["text"]),
        s(&pal["accent"]),
        face(caption),
        face(title),
        face(caption)
    )
}
struct Builder {
    plan: Vec<Value>,
    start: f64,
}
impl Builder {
    fn add(
        &mut self,
        id: &str,
        name: &str,
        dur: f64,
        desc: &str,
        mode: &str,
        extra: Value,
    ) -> Result<()> {
        if dur < 1.0 {
            bail!("장면 {id} 길이 {}초 — Motion 은 1초 이상", py(&json!(dur)));
        }
        let name = if name.chars().count() > 48 {
            format!("{}…", short(name, 47))
        } else {
            name.into()
        };
        let mut p = json!({"id":id,"name":name,"dur":round(dur),"start":round(self.start),"desc":desc,"mode":mode,"clip":if mode=="clip"{json!(format!("clip-{id}.mp4"))}else{Value::Null}});
        if let Some(extra) = extra.as_object() {
            p.as_object_mut().unwrap().extend(extra.clone());
        }
        self.plan.push(p);
        self.start += dur;
        Ok(())
    }
}
#[derive(Clone)]
pub struct Options<'a> {
    pub template: Option<&'a str>,
    pub ratio: &'a str,
    pub title: &'a str,
    pub intro: f64,
    pub outro: f64,
    pub source: &'a str,
    pub low: Option<f64>,
    pub mix: Option<&'a str>,
}
impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            template: None,
            ratio: "세로",
            title: "검토 필름",
            intro: 2.5,
            outro: 3.0,
            source: "reel.mp4",
            low: None,
            mix: None,
        }
    }
}
pub fn build(rec: &Value, durs: &[f64], opt: Options<'_>) -> Result<Value> {
    let empty = vec![];
    let scenes = rec["scenes"].as_array().unwrap_or(&empty);
    if scenes.len() != durs.len() {
        bail!(
            "--durs 개수({})가 추천 장면 수({})와 다르다",
            durs.len(),
            scenes.len()
        );
    }
    let low = opt.low.or_else(|| rec["low"].as_f64()).unwrap_or(0.5);
    let text = scenes
        .iter()
        .map(|v| s(&v["scene"]))
        .collect::<Vec<_>>()
        .join("\n\n");
    let auto = crate::fonts::default_template(&text);
    let tid = opt.template.filter(|t| !t.is_empty()).unwrap_or(&auto);
    let mut pal = crate::fonts::templates()[tid].clone();
    if pal.is_null() {
        bail!("알 수 없는 템플릿: {tid} (meta-motion fonts list)");
    }
    if let Some(mix) = opt.mix.filter(|m| !m.is_empty()) {
        pal = crate::fonts::apply_mix(tid, mix)?;
    }
    let (w, h) = match opt.ratio {
        "가로" => (1920, 1080),
        "정사각" => (1080, 1080),
        _ => (1080, 1920),
    };
    let mut b = Builder {
        plan: vec![],
        start: 0.0,
    };
    let mut used = HashSet::new();
    if opt.intro != 0.0 {
        b.add(
            "intro",
            "인트로",
            opt.intro,
            "로고·제목으로 연다(규칙 0 — 인트로 카드).",
            "clip",
            json!({}),
        )?;
    }
    for (i, (scene, dur)) in scenes.iter().zip(durs).enumerate() {
        let picks = scene["picks"].as_array().unwrap_or(&empty);
        let top = picks.first();
        let is_low = scene["low"]
            .as_bool()
            .unwrap_or_else(|| top.is_none_or(|p| number(&p["fit"]) < low));
        let text = s(&scene["scene"]);
        let desc = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let desc = if desc.chars().count() > 140 {
            format!("{}…", short(&desc, 139))
        } else {
            desc
        };
        if let Some(top) = top.filter(|_| !is_low) {
            b.add(
                &scene_id(i + 1, s(&top["code"]), &mut used),
                s(&top["name"]),
                *dur,
                &desc,
                "clip",
                json!({"card":top["code"],"fit":top["fit"],"src":top["src"]}),
            )?;
        } else {
            b.add(&scene_id(i+1,"native",&mut used),&format!("장면 {}",i+1),*dur,&desc,"native",json!({"card":null,"fit":top.map(|p|p["fit"].clone()),"candidates":picks.iter().map(|p|json!({"code":p["code"],"name":p["name"],"fit":p["fit"]})).collect::<Vec<_>>(),"brief":text}))?;
        }
    }
    if opt.outro != 0.0 {
        b.add(
            "outro",
            "아웃트로",
            opt.outro,
            "로고를 다시 보여 주고 한 줄로 닫는다(규칙 0 — 아웃트로 카드).",
            "clip",
            json!({}),
        )?;
    }
    let total = b.plan.iter().map(|p| number(&p["dur"])).sum::<f64>();
    if total > 300.0 {
        bail!("합계 {total:.1}초 — Motion 은 300초 이하");
    }
    if b.plan.len() > 24 {
        bail!("장면 {}개 — Motion 은 24개 이하", b.plan.len());
    }
    let clips: Vec<_> = b.plan.iter().filter(|p| p["mode"] == "clip").collect();
    if clips.len() > 96 {
        bail!("자산 96개 초과");
    }
    let stage = if clips.len() == b.plan.len() {
        "final"
    } else {
        "rough"
    };
    let mut script = String::new();
    if stage == "rough" {
        script = std::fs::read_to_string(crate::skill().join("data/linebreak.js"))?;
        script.push('\n');
    }
    script.push_str("window.CUT = kit.scenes();");
    let band = if s(&pal["band"]).is_empty() {
        s(&pal["bg"])
    } else {
        s(&pal["band"])
    };
    let sj = json!({"v":1,"stage":stage,"look":format!("{} — HyperFrames 렌더 클립 검토 필름(템플릿 {tid})",s(&pal["name"])),"palettes":[[s(&pal["bg"]),band,s(&pal["text"]),s(&pal["accent"])]],"theirs":1,"width":w,"height":h,"fps":30,"background":pal["bg"],"scenes":b.plan.iter().map(|p|json!({"id":p["id"],"name":p["name"],"dur":p["dur"],"desc":p["desc"]})).collect::<Vec<_>>()});
    let tf = &crate::fonts::catalog()[s(&pal["font"])];
    let cf = &crate::fonts::catalog()[s(&pal["caption_font"])];
    let files: BTreeSet<_> = [s(&tf["file"]), s(&cf["file"])].into_iter().collect();
    let mut writes = vec![
        json!({"op":"set","collection":"film","doc_id":"meta","data":{"v":1,"title":opt.title,"updatedAt":"<now ISO8601>"}}),
    ];
    for p in &clips {
        writes.push(json!({"op":"set","collection":"assets","doc_id":p["clip"],"data":{"ref":"<upload ref>","mime":"video/mp4","w":w,"h":h}}));
    }
    for file in &files {
        writes.push(json!({"op":"set","collection":"assets","doc_id":file,"data":{"ref":"<upload ref>","mime":if file.ends_with(".otf"){"font/otf"}else{"font/ttf"}}}));
    }
    let title_stem = Path::new(s(&tf["file"]))
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("");
    let cap_stem = Path::new(s(&cf["file"]))
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("");
    writes.extend([json!({"op":"set","collection":"modules","doc_id":"scenes.json","data":{"kind":"json","text":meta_common::jev::python_json(&sj)}}),json!({"op":"set","collection":"modules","doc_id":"base.css","data":{"kind":"css","text":base_css(&pal,Some((title_stem,&tf["weight"])),Some((cap_stem,&cf["weight"])))}}),json!({"op":"set","collection":"film","doc_id":"script","data":{"code":script}})]);
    let ffmpeg:Vec<_>=clips.iter().map(|p|format!("ffmpeg -y -loglevel error -ss {} -t {} -i {} -an -c:v libx264 -crf 23 -pix_fmt yuv420p {}",py(&p["start"]),py(&p["dur"]),quote(opt.source),quote(s(&p["clip"])))).collect();
    let modules: serde_json::Map<_, _> = clips
        .iter()
        .map(|p| {
            (
                format!("scene-{}.js", s(&p["id"])),
                json!(clip_module(s(&p["id"]), s(&p["clip"]))),
            )
        })
        .collect();
    Ok(
        json!({"template":tid,"mix":opt.mix,"ratio":opt.ratio,"size":[w,h],"total":round(total),"stage":stage,"plan":b.plan,"writes":writes,"modules":modules,"ffmpeg":ffmpeg,"fonts":files.iter().map(|f|crate::skill().join("data/fonts").join(f).to_string_lossy().into_owned()).collect::<Vec<_>>(),"low":low}),
    )
}
pub fn plan_md(out: &Value) -> String {
    let mut lines = vec![
        format!(
            "# 검토 필름 계획 — 템플릿 {} · {} {}x{} · 합계 {}초 · stage {}",
            s(&out["template"]),
            s(&out["ratio"]),
            out["size"][0],
            out["size"][1],
            py(&out["total"]),
            s(&out["stage"])
        ),
        String::new(),
    ];
    for p in out["plan"].as_array().unwrap() {
        if p["mode"] == "clip" {
            lines.push(format!(
                "- {}  {}s +{}s  클립  {}{}",
                s(&p["id"]),
                py(&p["start"]),
                py(&p["dur"]),
                s(&p["name"]),
                if !p["card"].is_null() {
                    format!("  [{} 적합도 {}]", s(&p["card"]), py(&p["fit"]))
                } else {
                    String::new()
                }
            ));
        } else {
            let cands = p["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| format!("{}({})", s(&c["code"]), py(&c["fit"])))
                .collect::<Vec<_>>()
                .join(" · ");
            lines.push(format!(
                "- {}  {}s +{}s  **native — 맞는 카드 없음(1위 적합도 {} < {})** · 후보 {}",
                s(&p["id"]),
                py(&p["start"]),
                py(&p["dur"]),
                py(&p["fit"]),
                py(&out["low"]),
                if cands.is_empty() { "없음" } else { &cands }
            ));
            lines.push(format!("  대본: {}", short(s(&p["brief"]), 200)));
        }
    }
    lines.extend([String::new(),"순서: ① ffmpeg 로 클립 자르기 → ② 클립·서체를 자산으로 올리고 writes 의 <upload ref> 를 채워 batch → ③ 장면 모듈을 하나씩 set(clip 은 modules 파일 그대로, native 는 Motion 규칙으로 직접 작성) → ④ 사용자가 페이지에서 긁어 보고 댓글 → ArtifactComments read → 시각을 start 로 장면에 대응".into()]);
    lines.join("\n")
}
pub fn run(args: &[String]) -> Result<i32> {
    if args.is_empty() || args.len() == 1 && ["-h", "--help"].contains(&args[0].as_str()) {
        println!(
            "사용법: meta-motion film <recommend.json|-> --durs 3.2,5.1,… [--template <id>] [--mix <색 조합 id>] [-v|-h] [--title 제목] [--source reel.mp4] [--intro 2.5] [--outro 3] [--out <폴더>]\n  recommend.json = meta-motion recommend 대본.txt --json 결과 · --durs 는 그 장면 순서대로 초(내레이션 길이) · --out 에 batch.json·plan.json·plan.md·scene-*.js 를 쓴다(없으면 JSON 을 stdout)"
        );
        return Ok(0);
    }
    let mut opt = std::collections::HashMap::<&str, &str>::new();
    let mut rest = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "-v" {
            opt.insert("ratio", "세로");
        } else if a == "-h" {
            opt.insert("ratio", "가로");
        } else if let Some(k) = a.strip_prefix("--") {
            opt.insert(k, it.next().map(String::as_str).unwrap_or(""));
        } else {
            rest.push(a);
        }
    }
    let src = rest.first().map(|a| a.as_str()).unwrap_or("-");
    let rec: Value = if src == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        serde_json::from_str(&text)?
    } else {
        crate::read_json(Path::new(src))?
    };
    let durs = opt
        .get("durs")
        .unwrap_or(&"")
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|v| v.trim().parse())
        .collect::<std::result::Result<Vec<f64>, _>>()?;
    let out = build(
        &rec,
        &durs,
        Options {
            template: opt.get("template").copied(),
            mix: opt.get("mix").copied(),
            ratio: opt
                .get("ratio")
                .copied()
                .filter(|v| !v.is_empty())
                .or_else(|| rec["ratio"].as_str())
                .unwrap_or("세로"),
            title: opt.get("title").unwrap_or(&"검토 필름"),
            source: opt.get("source").unwrap_or(&"reel.mp4"),
            intro: opt
                .get("intro")
                .map(|v| if v.is_empty() { "0" } else { v })
                .unwrap_or("2.5")
                .trim()
                .parse()?,
            outro: opt
                .get("outro")
                .map(|v| if v.is_empty() { "0" } else { v })
                .unwrap_or("3")
                .trim()
                .parse()?,
            low: None,
        },
    )?;
    let Some(dest) = opt.get("out").filter(|v| !v.is_empty()) else {
        println!("{}", crate::pretty(&out, 1));
        return Ok(0);
    };
    let dir = Path::new(dest);
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("batch.json"), crate::pretty(&out["writes"], 1))?;
    let mut plan = out.clone();
    plan.as_object_mut().unwrap().shift_remove("writes");
    plan.as_object_mut().unwrap().shift_remove("modules");
    std::fs::write(dir.join("plan.json"), crate::pretty(&plan, 1))?;
    std::fs::write(dir.join("plan.md"), plan_md(&out))?;
    std::fs::write(
        dir.join("split.sh"),
        format!(
            "#!/bin/sh\nset -e\n{}\n",
            out["ffmpeg"]
                .as_array()
                .unwrap()
                .iter()
                .map(s)
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )?;
    for (name, code) in out["modules"].as_object().unwrap() {
        std::fs::write(dir.join(name), s(code))?;
    }
    println!(
        "{}\n\n쓴 곳: {}  (batch.json · plan.json · split.sh · {}개 scene-*.js · 서체 {}개는 plan.json fonts)",
        plan_md(&out),
        dir.display(),
        out["modules"].as_object().unwrap().len(),
        out["fonts"].as_array().unwrap().len()
    );
    Ok(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_quotes_limits() {
        let mut used = HashSet::new();
        assert_eq!(scene_id(1, "T03", &mut used), "s1-t03");
        assert_eq!(scene_id(1, "T03", &mut used), "s1-t03-2");
        assert_eq!(quote("a'b"), "'a'\"'\"'b'");
        let rec = json!({"scenes":[{"scene":"테스트","picks":[]}]});
        for d in [&[][..], &[0.5][..], &[301.0][..]] {
            assert!(build(&rec, d, Options::default()).is_err());
        }
    }
    #[test]
    fn plans_preserve_modes_fonts_and_limits() {
        let rec = json!({"ratio":"세로","low":0.5,"scenes":[
            {"scene":"첫 번째 장면", "picks":[{"code":"T03","name":"가".repeat(70),"fit":0.8,"src":"card"}]},
            {"scene":"긴 대본 ".repeat(40),"picks":[{"code":"F08","name":"요약","fit":0.2,"src":"card"}]}
        ]});
        let out = build(
            &rec,
            &[3.2, 5.0],
            Options {
                template: Some("navy-lime"),
                source: "clips/my reel $(touch unsafe);.mp4",
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(
            out["plan"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| s(&p["id"]))
                .collect::<Vec<_>>(),
            ["intro", "s1-t03", "s2-native", "outro"]
        );
        assert_eq!(out["stage"], "rough");
        assert_eq!(out["plan"][1]["name"].as_str().unwrap().chars().count(), 48);
        assert_eq!(
            out["plan"][2]["desc"].as_str().unwrap().chars().count(),
            140
        );
        let writes = out["writes"].as_array().unwrap();
        assert_eq!(writes.first().unwrap()["doc_id"], "meta");
        assert_eq!(writes.last().unwrap()["doc_id"], "script");
        assert!(s(&writes.last().unwrap()["data"]["code"]).contains("KoLineBreak"));
        let scenes: Value = serde_json::from_str(s(&writes
            .iter()
            .find(|w| w["doc_id"] == "scenes.json")
            .unwrap()["data"]["text"]))
        .unwrap();
        assert!(scenes.get("fonts").is_none());
        assert_eq!(scenes["palettes"][0].as_array().unwrap().len(), 4);
        assert!(s(&out["ffmpeg"][0]).contains("-i 'clips/my reel $(touch unsafe);.mp4'"));
        assert!(
            out["fonts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| Path::new(s(f)).is_file())
        );
        let final_rec = json!({"scenes":[rec["scenes"][0].clone()]});
        let final_out = build(
            &final_rec,
            &[3.0],
            Options {
                template: Some("black-neon"),
                intro: 0.0,
                outro: 0.0,
                ratio: "가로",
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(final_out["stage"], "final");
        assert_eq!(final_out["size"], json!([1920, 1080]));
        assert_eq!(
            final_out["writes"].as_array().unwrap().last().unwrap()["data"]["code"],
            "window.CUT = kit.scenes();"
        );
        assert!(
            build(
                &rec,
                &[3.0, 3.0],
                Options {
                    template: Some("unknown"),
                    ..Options::default()
                }
            )
            .is_err()
        );
        let many = json!({"scenes":vec![rec["scenes"][0].clone();25]});
        assert!(build(&many, &[1.0; 25], Options::default()).is_err());
    }
}
