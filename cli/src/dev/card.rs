use super::*;
pub fn unfinished(todo: &[String], ok: &HashSet<String>) -> Vec<String> {
    todo.iter().filter(|c| !ok.contains(*c)).cloned().collect()
}
pub fn segs(c: &Value) -> Vec<Value> {
    let beats = c["dx"]["beats"].as_array().cloned().unwrap_or_default();
    let timed = beats
        .iter()
        .filter(|b| s(&b["label"]).is_empty() && n(&b["t1"]) > n(&b["t0"]))
        .cloned()
        .collect::<Vec<_>>();
    if !timed.is_empty() {
        timed
    } else {
        beats
            .into_iter()
            .enumerate()
            .map(|(i, mut b)| {
                b["t0"] = json!(i as f64 * 2.5);
                b["t1"] = json!((i + 1) as f64 * 2.5);
                b
            })
            .collect()
    }
}
pub fn spec(c: &Value) -> Value {
    let fields = &c["fields"];
    let vals = fields
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (s(&f["k"]).into(), f["ex"].clone()))
        .collect::<Map<_, _>>();
    let g = json!({"ratio":"","color":"","file":""});
    let resolve =
        |k: &str| crate::motion::resolver(fields, &vals, g.as_object().unwrap(), false, k);
    let dx = &c["dx"];
    let seg = segs(c);
    let untimed = !dx["beats"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .any(|x| s(&x["label"]).is_empty() && n(&x["t1"]) > n(&x["t0"]));
    let kind = match s(&dx["kind"]) {
        "scene" => "장면",
        "overlay" => "영상 위에 얹는 그래픽(자막·라벨 등)",
        "transition" => "장면 전환",
        "loop" => "반복(끝 장면이 첫 장면과 같아 이어짐)",
        x => x,
    };
    json!({"code":c["code"],"name":c["name"],"en":c["en"],"kind":kind,"length_s":seg.iter().reduce(|a,b|if n(&b["t1"])>n(&a["t1"]){b}else{a}).map(|x|x["t1"].clone()).unwrap_or(Value::Null),"segments":seg.iter().map(|x|json!({"t0":x["t0"],"t1":x["t1"],"hold":x["hold"].as_bool().unwrap_or(false),"what":crate::motion::compose(s(&x["s"]),resolve)})).collect::<Vec<_>>(),"rules":dx["beats"].as_array().unwrap_or(&vec![]).iter().filter(|x|!s(&x["label"]).is_empty()&&!untimed).map(|x|format!("{}: {}",s(&x["label"]),crate::motion::compose(s(&x["s"]),resolve))).collect::<Vec<_>>(),"look":crate::motion::compose(s(&dx["look"]),resolve),"wow":crate::motion::compose(s(&dx["wow"]),resolve),"avoid":crate::motion::compose(s(&dx["avoid"]),resolve),"sample_values":fields.as_array().unwrap().iter().map(|f|(s(&f["label"]).into(),f["ex"].clone())).collect::<Map<_,_>>()})
}
pub fn sha(c: &Value) -> String {
    digest(&py(&sorted(&spec(c))))
}
pub fn check(body: &str) -> Vec<String> {
    let mut bad = vec![];
    for (pat, why) in [
        (r"<script", "<script> 금지"),
        (
            r"<(link|iframe|object|embed|video|audio|base|meta)\b",
            "외부·문서 태그 금지",
        ),
        (r"@import", "@import 금지"),
        (r"https?:|//[a-z0-9.-]+\.[a-z]", "외부 주소 금지"),
        (r#"url\((?!\s*["']?data:)"#, "url() 은 data: 만"),
        (r"\bon[a-z]+\s*=", "이벤트 속성 금지"),
        (r"\btransition\s*:", "transition 금지(시각 맞추기가 안 됨)"),
        (r"animation-play-state\s*:\s*running", "running 금지"),
    ] {
        if fancy_regex::Regex::new(&format!("(?i){pat}"))
            .unwrap()
            .is_match(body)
            .unwrap_or(false)
        {
            bad.push(why.into())
        }
    }
    if !body.contains("@keyframes") || !re(r"\banimation(-name)?\s*:").is_match(body) {
        bad.push("@keyframes·animation 없음".into())
    }
    if re(r"\binfinite\b").is_match(body) {
        bad.push("infinite 금지(숫자로)".into())
    }
    let count = body.chars().count();
    if !(801..40000).contains(&count) {
        bad.push(format!("크기 {count}자"))
    }
    bad
}

fn ask(c: &Value, note: &str) -> Result<String> {
    let retry = if note.is_empty() {
        String::new()
    } else {
        format!("\n지난번 결과가 검사에 걸렸다 — 고칠 것: {note}\n")
    };
    let task = format!(
        "{}{retry}\n<data>\n{}\n</data>",
        include_str!("build_card_anim-guide.txt"),
        py(&spec(c)).replace("</data>", "<\\/data>")
    );
    Ok(s(&ask_model(&task, "html", 1200)?).to_string())
}
pub fn run(args: &[String]) -> Result<i32> {
    let out = data().join("anim");
    crate::paths::check_root(&out)?;
    fs::create_dir_all(&out)?;
    let mut idx = read_or(&out.join("index.json"), json!({}))?;
    let cards = crate::read_json(&crate::paths::file(&data(), "motion.json")?)?;
    for card in cards.as_array().context("cards")? {
        let code = crate::paths::component(s(&card["code"]))?;
        crate::paths::output(&out, format!("{code}.html"))?;
    }
    let only = opt(args, "--only").map(|x| x.split(',').collect::<HashSet<_>>());
    let mut todo = cards
        .as_array()
        .context("cards")?
        .iter()
        .filter(|c| {
            let code = s(&c["code"]);
            only.as_ref().is_none_or(|o| o.contains(code))
                && (s(&idx[code]) != sha(c) || !out.join(format!("{code}.html")).exists())
        })
        .collect::<Vec<_>>();
    todo.truncate(limit(args, todo.len())?);
    eprintln!(
        "만들 카드 {}개 / 전체 {}",
        todo.len(),
        cards.as_array().unwrap().len()
    );
    let mut ok = HashSet::new();
    let workers = workers(args, 4)?;
    for (done, (i, result)) in parallel(&todo, workers, |c| make(c, &out))
        .into_iter()
        .enumerate()
    {
        let c = todo[i];
        let code = s(&c["code"]);
        let note = match result {
            Ok(x) => x,
            Err(e) => {
                if is_model_limit(&e) {
                    return Err(e);
                }
                eprintln!("실패: {e}");
                continue;
            }
        };
        if note.is_none() {
            idx[code] = json!(sha(c));
            ok.insert(code.to_string());
        }
        save(&out.join("index.json"), &sorted(&idx), false)?;
        eprintln!(
            "{}/{} {code} {}",
            done + 1,
            todo.len(),
            note.map(|n| format!("실패 {n}")).unwrap_or("ok".into())
        );
    }
    let missing = unfinished(
        &todo
            .iter()
            .map(|c| s(&c["code"]).to_string())
            .collect::<Vec<_>>(),
        &ok,
    );
    eprintln!(
        "끝: 있음 {} · 이번 실패 {} {}",
        idx.as_object().unwrap().len(),
        missing.len(),
        repr(&json!(&missing[..missing.len().min(10)]))
    );
    Ok(if missing.is_empty() { 0 } else { 1 })
}

fn make(c: &Value, out: &Path) -> Result<Option<String>> {
    let mut note = String::new();
    for _ in 0..3 {
        let body = ask(c, &note)?;
        let bad = check(&body);
        if bad.is_empty() {
            let code = s(&c["code"]);
            crate::paths::write(
                out,
                &format!("{code}.html"),
                format!(
                    "{}{}\n</html>\n",
                    include_str!("build_card_anim-harness.txt").replace("{code}", code),
                    body
                ),
            )?;
            return Ok(None);
        }
        note = bad.join(" · ");
    }
    Ok(Some(note))
}
