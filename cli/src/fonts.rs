//! Motion font installation, template selection, and rendering tokens.
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};
mod history;
mod install;
#[cfg(test)]
mod tests;
pub use history::{load_history, record, similar_options};
pub use install::{copy_font, ensure_installed, subset_font, user_font_dir};
fn picked(v: &Value) -> bool {
    v.as_bool().unwrap_or(v.as_i64().is_some_and(|n| n != 0))
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        crate::read_json(&crate::skill().join("data/font-catalog.json")).expect("font-catalog.json")
    })
}
pub fn templates() -> &'static Value {
    &data()["TEMPLATES"]
}
pub fn catalog() -> &'static Value {
    &data()["CATALOG"]
}
pub fn tone_templates() -> &'static Value {
    &data()["TONE_TEMPLATE"]
}
pub fn font_dir() -> PathBuf {
    crate::skill().join("data/fonts")
}
pub fn judge_tone(text: &str) -> (String, Value) {
    let mut scores = Map::new();
    let mut best = 0;
    let mut winner = "info";
    for (tone, words) in data()["KEYWORDS"].as_object().unwrap() {
        let score: usize = words
            .as_array()
            .unwrap()
            .iter()
            .map(|w| text.matches(s(w)).count())
            .sum();
        if score > best {
            best = score;
            winner = tone;
        }
        scores.insert(tone.clone(), json!(score));
    }
    (winner.to_owned(), Value::Object(scores))
}
pub fn default_template(text: &str) -> String {
    s(&tone_templates()[judge_tone(text).0]).to_owned()
}
pub fn resolve_theme(id: &str, color: Option<&str>, mix: Option<&str>) -> Result<Value> {
    let mix = mix.filter(|m| !m.is_empty());
    let (id, mix) = if mix.is_none() {
        id.split_once('+').map_or((id, None), |(a, b)| (a, Some(b)))
    } else {
        (id, mix)
    };
    let t = if let Some(m) = mix {
        apply_mix(id, m)?
    } else {
        templates()
            .get(id)
            .with_context(|| {
                format!(
                    "알 수 없는 템플릿: {id} (meta-motion search 템플릿 또는 meta-motion fonts list)"
                )
            })?
            .clone()
    };
    let face = |id: &str| {
        let f = &catalog()[id];
        json!({"id":id,"name":f["name"],"family":f["family"],"file":f["file"],"weight":f["weight"]})
    };
    let mut tokens = Map::new();
    for k in [
        "band",
        "bg",
        "text",
        "sub",
        "accent",
        "accent_shape",
        "on_accent",
        "stroke",
        "chip",
        "title_scale",
        "photo",
    ] {
        tokens.insert(k.to_owned(), t[k].clone());
    }
    let mut out = json!({"template":id,"name":t["name"],"tone":t["tone"],"color":color.filter(|c|!c.is_empty()).map_or_else(||t["color"].clone(),|c|json!(c)),"color_how":if color.is_some_and(|c|!c.is_empty()){"user"}else if mix.is_some(){"mix"}else{"template"}});
    if let Some(m) = mix {
        out["mix"] = json!(m);
    }
    let o = out.as_object_mut().unwrap();
    o.insert("tokens".into(), Value::Object(tokens));
    o.insert("title_font".into(), face(s(&t["font"])));
    o.insert("caption_font".into(), face(s(&t["caption_font"])));
    Ok(out)
}
pub fn mixes() -> Result<Value> {
    crate::read_json(&crate::skill().join("data/color_mixes.json"))
}
fn lum(h: &str) -> f64 {
    let mut c = [0.; 3];
    for (i, p) in [1, 3, 5].iter().enumerate() {
        let n = u8::from_str_radix(&h[*p..*p + 2], 16).unwrap() as f64 / 255.;
        c[i] = if n <= 0.03928 {
            n / 12.92
        } else {
            ((n + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn blend(a: &str, b: &str, t: f64) -> String {
    let mut out = String::from("#");
    for p in [1, 3, 5] {
        let a = u8::from_str_radix(&a[p..p + 2], 16).unwrap() as f64;
        let b = u8::from_str_radix(&b[p..p + 2], 16).unwrap() as f64;
        out.push_str(&format!(
            "{:02X}",
            (a * (1. - t) + b * t).round_ties_even() as u8
        ));
    }
    out
}
fn toward(c: &str, bg: &str, need: f64) -> String {
    let end = if contrast("#000000", bg) >= contrast("#FFFFFF", bg) {
        "#000000"
    } else {
        "#FFFFFF"
    };
    (0..21)
        .map(|i| blend(c, end, i as f64 / 20.))
        .find(|m| contrast(m, bg) >= need)
        .unwrap_or_else(|| end.into())
}
pub fn mix_tokens(m: &Value) -> Value {
    let cs = m["colors"].as_array().unwrap();
    let bg = s(&cs[0]);
    let sub = s(&cs[1]);
    let acc = cs.get(2).map_or(sub, s);
    let text = [sub, "#FFFFFF", "#111111"]
        .into_iter()
        .find(|c| contrast(c, bg) >= 7.)
        .unwrap_or_else(|| {
            if contrast("#FFFFFF", bg) >= contrast("#000000", bg) {
                "#FFFFFF"
            } else {
                "#000000"
            }
        });
    json!({"band":bg,"bg":bg,"text":text,"sub":toward(&blend(text,bg,0.25),bg,4.5),"accent":toward(acc,bg,4.5),"accent_shape":acc,"on_accent":([bg,"#FFFFFF","#111111"].into_iter().find(|c|contrast(c,acc)>=4.5).unwrap_or("#000000")),"stroke":null,"chip":null})
}
pub fn mix_usable(m: &Value) -> bool {
    contrast(s(&mix_tokens(m)["text"]), s(&m["colors"][0])) >= 7.
}
pub fn apply_mix(id: &str, mix: &str) -> Result<Value> {
    let mut t = templates()
        .get(id)
        .with_context(|| format!("알 수 없는 템플릿: {id}"))?
        .clone();
    let all = mixes()?;
    let m = all["mixes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| s(&m["id"]) == mix)
        .with_context(|| format!("알 수 없는 색 조합: {mix} (meta-motion mixes)"))?;
    if t["photo"] == true {
        bail!("{id} 은 사진 위 글자 템플릿이라 색 조합을 얹지 않는다")
    }
    for (k, v) in mix_tokens(m).as_object().unwrap() {
        t[k] = v.clone();
    }
    t["name"] = json!(format!("{} 서체 + {}", s(&t["name"]), s(&m["name"])));
    t["color"] = json!(s(&m["name"]).replace(" · ", ", "));
    Ok(t)
}
pub fn choose_mixes(mood: &str, text: &str, history: &[Value], n: usize) -> Result<Vec<String>> {
    let all = mixes()?;
    let pool: Vec<_> = all["mixes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| s(&m["mood"]) == mood && mix_usable(m))
        .collect();
    let recent: HashSet<_> = history
        .iter()
        .rev()
        .take(30)
        .filter_map(|h| h["mix"].as_str())
        .collect();
    let mut fresh: Vec<_> = pool
        .iter()
        .copied()
        .filter(|m| !recent.contains(s(&m["id"])))
        .collect();
    if fresh.is_empty() {
        fresh = pool;
    }
    fresh.sort_by_key(|m| {
        (
            !picked(&m["pick"]),
            format!("{:x}", Sha256::digest(format!("{}{}", text, s(&m["id"])))),
        )
    });
    Ok(fresh.iter().take(n).map(|m| s(&m["id"]).into()).collect())
}
#[derive(Default)]
pub struct PickOptions<'a> {
    pub tone: Option<&'a str>,
    pub font: Option<&'a str>,
    pub template: Option<&'a str>,
    pub exclude: Vec<&'a str>,
    pub series: Option<&'a str>,
    pub history: Option<&'a Path>,
    pub mix: Option<&'a str>,
    pub keyword: bool,
    pub copy_to: Option<&'a Path>,
}
pub fn choose_template(
    id: Option<&str>,
    jev: Option<&str>,
    conf: f64,
    tone: &str,
    exclude: &[&str],
    series: Option<(&str, &str)>,
    similar: Option<(&str, &str, f64)>,
) -> Result<(String, String)> {
    if let Some(id) = id {
        return Ok((id.into(), "user".into()));
    }
    if let Some((slug, t)) = series.filter(|(_, t)| !exclude.contains(t)) {
        return Ok((t.into(), format!("series:{slug}")));
    }
    if let Some((slug, t, _)) = similar.filter(|(_, t, c)| *c >= 0.6 && !exclude.contains(t)) {
        return Ok((t.into(), format!("similar:{slug}")));
    }
    let mut fallback = s(&tone_templates()[tone]);
    if exclude.contains(&fallback) {
        if let Some(t) = jev {
            return Ok((t.into(), "jev".into()));
        }
        let rest: Vec<_> = templates()
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| !exclude.contains(&k.as_str()))
            .collect();
        if rest.is_empty() {
            bail!("모든 템플릿이 --exclude 로 빠졌다 — 하나 이상 남긴다")
        }
        fallback = rest
            .iter()
            .find(|(_, t)| s(&t["tone"]) == tone)
            .unwrap_or(&rest[0])
            .0;
    }
    Ok(if let Some(t) = jev {
        if conf >= 0.6 {
            (t.into(), "jev".into())
        } else {
            (fallback.into(), "low-confidence".into())
        }
    } else {
        (fallback.into(), "tone-default".into())
    })
}
fn judge_jev(text: &str, exclude: &[&str], history: &[Value], mood: bool) -> Result<Value> {
    judge_jev_with(text, exclude, history, mood, |state, questions| {
        meta_common::jev::ask_for("meta-motion", state, questions, 60)
    })
}
fn judge_jev_with(
    text: &str,
    exclude: &[&str],
    history: &[Value],
    mood: bool,
    ask: impl FnOnce(&Value, &Value) -> Result<Value>,
) -> Result<Value> {
    use meta_common::jev;
    let opts: Map<_, _> = templates()
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| !exclude.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v["criteria"].clone()))
        .collect();
    if opts.len() < 2 {
        bail!("choice criteria 는 옵션 2개 이상의 dict {{이름: 설명}}")
    }
    let mut qs = json!({"tone":jev::choice("이 영상 대본(장면 제목과 내레이션)의 전달 분위기를 하나만 고른다. 대본 내용과 말투로 판단한다.",data()["TONE_CRITERIA"].clone()),"template":jev::choice("이 영상 대본의 주제·장르와 가장 잘 맞는 쇼츠 화면 스타일을 하나만 고른다. 대본이 다루는 분야와 전달 방식으로 판단한다.",Value::Object(opts.clone()))});
    if mood {
        qs["mood"] = jev::choice(
            "이 영상 대본의 분야와 분위기에 가장 맞는 배색을 하나만 고른다.",
            data()["MIX_MOOD"].clone(),
        );
    }
    if !history.is_empty() {
        let mut past = similar_options(history, 12000, 160);
        past["none"] = json!("비슷한 이전 콘텐츠 없음 — 주제·시리즈·형식이 다른 새 콘텐츠");
        qs["similar"] = jev::choice(
            "이 영상 대본과 주제·시리즈·형식이 같은 이전 영상이 있으면 그 영상을, 없으면 none 을 고른다. 단어 몇 개가 겹치는 정도로는 같다고 보지 않는다.",
            past,
        );
    }
    let a = ask(&json!(text), &qs)?;
    let tone = jev::choice_of(&a, "tone");
    let tpl = jev::choice_of(&a, "template");
    let sim = jev::choice_of(&a, "similar");
    if data()["FONTS"]
        .get(tone.0.as_deref().unwrap_or(""))
        .is_none()
    {
        return Ok(Value::Null);
    }
    Ok(
        json!({"tone":tone,"template":if opts.contains_key(tpl.0.as_deref().unwrap_or("")){tpl}else{(None,0.)},"similar":if history.iter().any(|h|Some(s(&h["slug"]))==sim.0.as_deref()){sim}else{(None,sim.1)},"mood":jev::choice_of(&a,"mood").0}),
    )
}
pub fn pick(text: &str, o: &PickOptions<'_>) -> Result<Value> {
    for (id, dict, label) in [
        (o.template, templates(), "템플릿"),
        (o.font, catalog(), "서체"),
    ] {
        if let Some(id) = id
            && dict.get(id).is_none()
        {
            bail!("알 수 없는 {label}: {id} (meta-motion fonts list 로 확인)")
        }
    }
    if let Some(t) = o.tone
        && data()["FONTS"].get(t).is_none()
    {
        bail!("알 수 없는 분위기: {t} (info | casual | emotional | playful)")
    }
    let history = load_history(o.history, 200)?;
    let sh = if o.template.is_none() {
        history
            .iter()
            .rev()
            .find(|h| o.series.is_some() && h["series"].as_str() == o.series)
    } else {
        None
    };
    let by_series = sh.is_some_and(|h| !o.exclude.contains(&s(&h["template"])));
    let j = if !o.keyword && o.tone.is_none() && o.template.is_none() && !by_series {
        match judge_jev(
            text,
            &o.exclude,
            if sh.is_none() { &history } else { &[] },
            o.mix == Some("auto"),
        ) {
            Ok(v) => v,
            Err(error) => {
                let kind = if error.to_string().starts_with("choice criteria") {
                    "ValueError"
                } else {
                    "JevError"
                };
                eprintln!("fonts.py: Jev 판정 실패, 키워드 판정으로 대체 ({kind})");
                Value::Null
            }
        }
    } else {
        Value::Null
    };
    let (mut auto, scores) = judge_tone(text);
    let mut confidence = Value::Null;
    let mut tpl_conf = Value::Null;
    let mut scores = scores;
    let mut jev_tpl = None;
    let mut similar = None;
    if !j.is_null() {
        auto = s(&j["tone"][0]).into();
        confidence = j["tone"][1].clone();
        tpl_conf = j["template"][1].clone();
        jev_tpl = j["template"][0].as_str();
        scores = json!({});
        if let Some(slug) = j["similar"][0].as_str()
            && let Some(h) = history.iter().find(|h| s(&h["slug"]) == slug)
        {
            similar = Some((
                slug,
                s(&h["template"]),
                j["similar"][1].as_f64().unwrap_or(0.),
            ));
        }
    }
    let chosen = o
        .tone
        .or_else(|| o.font.map(|f| s(&catalog()[f]["tone"])))
        .unwrap_or(&auto);
    let (tid, how) = choose_template(
        o.template,
        jev_tpl,
        tpl_conf.as_f64().unwrap_or(0.),
        chosen,
        &o.exclude,
        sh.map(|h| (s(&h["slug"]), s(&h["template"]))),
        similar,
    )?;
    let mut palette = templates()[&tid].clone();
    let mut picked = json!({});
    if o.mix == Some("auto") && palette["photo"] != true {
        if let Some(h) = history
            .iter()
            .rev()
            .find(|h| o.series.is_some() && h["series"].as_str() == o.series)
        {
            if let Some(m) = h["mix"].as_str() {
                picked = json!({"mix":m,"mix_how":format!("series:{}",s(&h["slug"])),"mix_candidates":[m]});
            }
        } else {
            let mood = j["mood"]
                .as_str()
                .filter(|m| data()["MIX_MOOD"].get(m).is_some());
            let ids = choose_mixes(
                mood.unwrap_or(s(&data()["TONE_MOOD"][chosen])),
                text,
                &history,
                3,
            )?;
            picked = json!({"mix":ids.first().context("색 조합 없음")?,"mix_how":if mood.is_some(){"jev"}else{"tone"},"mix_candidates":ids});
        }
    } else if let Some(m) = o.mix.filter(|m| *m != "auto" && !m.is_empty()) {
        picked = json!({"mix":m,"mix_how":"user","mix_candidates":[m]});
    }
    if let Some(m) = picked["mix"].as_str() {
        palette = apply_mix(&tid, m)?;
    }
    let font = &catalog()[o.font.unwrap_or(s(&palette["font"]))];
    let cap = &catalog()[o.font.unwrap_or(s(&palette["caption_font"]))];
    let _src = install::font_src(font)?;
    let files = BTreeSet::from([s(&font["file"]).to_owned(), s(&cap["file"]).to_owned()]);
    let installed = ensure_installed(Some(&files.into_iter().collect::<Vec<_>>()))?;
    let mut out = json!({"tone":chosen,"auto_tone":auto,"judge":if j.is_null(){"keyword"}else{"jev"},"confidence":confidence,"template":tid,"template_confidence":tpl_conf,"template_how":how,"jev_template":jev_tpl,"similar":similar.map(|(slug,t,c)|json!({"slug":slug,"template":t,"confidence":c})),"installed_now":installed,"scores":scores});
    for (k, v) in picked.as_object().unwrap() {
        out[k] = v.clone();
    }
    for (k, v) in font.as_object().unwrap() {
        out[k] = v.clone();
    }
    out["src"] = json!(install::font_src(font)?);
    out["palette"] = palette;
    out["caption_font"] = cap.clone();
    out["caption_font"]["src"] = json!(install::font_src(cap)?);
    if let Some(dst) = o.copy_to {
        out["file_path"] = json!(copy_font(font, text, dst)?);
        out["caption_font"]["file_path"] = json!(copy_font(cap, text, dst)?);
    }
    Ok(out)
}
fn option<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
pub fn run(args: &[String]) -> Result<i32> {
    let cmd = args.first().map_or("", String::as_str);
    match cmd {
        "subset" => {
            if args.len() != 4 {
                bail!("사용법: meta-motion fonts subset <src> <dst> <대본파일 또는 ->")
            }
            let mut text = String::new();
            if args[3] == "-" {
                std::io::stdin().read_to_string(&mut text)?;
            } else {
                text = fs::read_to_string(&args[3])?;
            }
            println!(
                "{}",
                subset_font(Path::new(&args[1]), Path::new(&args[2]), &text)?
            );
            return Ok(0);
        }
        "install" => {
            let done = ensure_installed(None)?;
            println!(
                "{}",
                meta_common::jev::python_json(
                    &json!({"dir":user_font_dir(),"installed":done,"total":catalog().as_object().unwrap().len()})
                )
            );
            return Ok(0);
        }
        "templates" => {
            let mut cat = catalog().clone();
            for f in cat.as_object_mut().unwrap().values_mut() {
                f["src"] = json!(font_dir().join(s(&f["file"])));
            }
            println!(
                "{}",
                meta_common::jev::python_json(
                    &json!({"templates":templates(),"tone_template":tone_templates(),"min_conf":0.6,"catalog":cat})
                )
            );
            return Ok(0);
        }
        "list" => {
            println!("분위기 기본 서체·템플릿:");
            for (t, f) in data()["FONTS"].as_object().unwrap() {
                println!(
                    "  {t:10} {} · 템플릿 {}",
                    s(&f["name"]),
                    s(&tone_templates()[t])
                );
            }
            println!("색·서체 템플릿 (--template 로 지정):");
            for (id, t) in templates().as_object().unwrap() {
                println!(
                    "  {id:20} [{}] {} · 띠 {} · 글자 {} · 강조 {} · 서체 {}",
                    s(&t["tone"]),
                    s(&t["name"]),
                    t["band"].as_str().unwrap_or("사진"),
                    s(&t["text"]),
                    s(&t["accent"]),
                    s(&t["font"])
                );
            }
            println!("카탈로그 (--font 로 지정):");
            for (id, f) in catalog().as_object().unwrap() {
                println!("  {id:15} [{}] {}", s(&f["tone"]), s(&f["name"]));
            }
            return Ok(0);
        }
        "mixes" => {
            let mood = args.get(1).map(String::as_str);
            if mood.is_some_and(|m| data()["MIX_MOOD"].get(m).is_none()) {
                bail!(
                    "없는 분위기: {} ({})",
                    mood.unwrap(),
                    data()["MIX_MOOD"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · ")
                )
            }
            let all = mixes()?;
            let ms = all["mixes"].as_array().unwrap();
            if mood.is_none() {
                println!(
                    "색 조합 {}종(자동으로 고르는 것 {}종) — mixes <분위기> 로 본다",
                    ms.len(),
                    ms.iter().filter(|m| mix_usable(m)).count()
                );
                for (k, why) in data()["MIX_MOOD"].as_object().unwrap() {
                    println!(
                        "  {k:6} {} {}종 · {}",
                        s(&all["moods"][k]),
                        ms.iter().filter(|m| s(&m["mood"]) == k).count(),
                        s(why)
                    );
                }
            }
            for m in ms.iter().filter(|m| m["mood"].as_str() == mood) {
                println!(
                    "{}  {}  {}{}{}",
                    s(&m["id"]),
                    m["colors"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(s)
                        .collect::<Vec<_>>()
                        .join(" "),
                    s(&m["name"]),
                    if picked(&m["pick"]) {
                        "  [골라 둔 것]"
                    } else {
                        ""
                    },
                    if mix_usable(m) {
                        ""
                    } else {
                        "  [글자 대비 7 미만 — 지정해야만 씀]"
                    }
                );
            }
            return Ok(0);
        }
        "pick" | "record" | "history" => {}
        _ => {
            println!("{}", s(&data()["HELP"]));
            return Ok(2);
        }
    }
    let flags = [
        "--tone",
        "--font",
        "--template",
        "--exclude",
        "--series",
        "--history",
        "--slug",
        "--title",
        "--published",
        "--caption-font",
        "--copy-to",
        "--mix",
    ];
    let positional: Vec<_> = args
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(i, a)| {
            !flags.contains(&a.as_str())
                && a.as_str() != "--keyword"
                && !flags.contains(&args[i - 1].as_str())
        })
        .map(|(_, a)| a.as_str())
        .collect();
    let hist = option(args, "--history").map(Path::new);
    if cmd == "history" {
        let n = positional
            .first()
            .map(|n| n.parse())
            .transpose()?
            .unwrap_or(200);
        let rows = load_history(hist, n)?;
        for r in &rows {
            println!(
                "{}  {:20} {}{}  {}",
                s(&r["date"]),
                s(&r["template"]),
                s(&r["slug"]),
                r["series"]
                    .as_str()
                    .filter(|x| !x.is_empty())
                    .map_or(String::new(), |x| format!("  [{x}]")),
                s(&r["title"])
            );
        }
        println!("({}건 · {})", rows.len(), history::path(hist).display());
        return Ok(0);
    }
    let src = positional.first().copied().unwrap_or("-");
    let text = if src == "-" {
        let mut t = String::new();
        std::io::stdin().read_to_string(&mut t)?;
        t
    } else {
        fs::read_to_string(src)?
    };
    if cmd == "record" {
        let slug = option(args, "--slug").context("record 는 --slug 와 --template 이 필요하다")?;
        let tpl =
            option(args, "--template").context("record 는 --slug 와 --template 이 필요하다")?;
        let row = record(
            slug,
            tpl,
            &text,
            &history::RecordOptions {
                title: option(args, "--title").unwrap_or(""),
                series: option(args, "--series"),
                font: option(args, "--font"),
                caption_font: option(args, "--caption-font"),
                published: option(args, "--published"),
                path: hist,
                mix: option(args, "--mix"),
            },
        )?;
        println!("{}", meta_common::jev::python_json(&row));
        return Ok(0);
    }
    let opts = PickOptions {
        tone: option(args, "--tone"),
        font: option(args, "--font"),
        template: option(args, "--template"),
        exclude: option(args, "--exclude").map_or(vec![], |s| s.split(',').collect()),
        series: option(args, "--series"),
        history: hist,
        mix: option(args, "--mix"),
        keyword: args.iter().any(|a| a == "--keyword"),
        copy_to: option(args, "--copy-to").map(Path::new),
    };
    println!("{}", crate::pretty(&pick(&text, &opts)?, 2));
    Ok(0)
}
