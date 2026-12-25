use super::*;
const NUM: &str = r"-?\d+(?:\.\d+)?";
const CLEAR: &str = "__clear__";
const KINDS: [&str; 7] = ["num", "ratio", "mag", "pre", "suf", "dec", "sign"];
fn round(x: f64, d: i32) -> f64 {
    format!("{x:.precision$}", precision = d as usize)
        .parse()
        .unwrap_or(x)
}
fn pyfloat(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x.is_sign_negative() {
            "-inf".into()
        } else {
            "inf".into()
        };
    }
    let a = x.abs();
    if a != 0.0 && !(1e-4..1e16).contains(&a) {
        let raw = format!("{x:e}");
        let (m, e) = raw.split_once('e').unwrap();
        let e = e.parse::<i32>().unwrap();
        return format!("{m}e{e:+03}");
    }
    if x.fract() == 0.0 {
        format!("{x:.1}")
    } else {
        x.to_string()
    }
}
fn norm(v: &Value) -> String {
    let s = text(v).trim().replace(',', "");
    s.parse::<f64>().map(pyfloat).unwrap_or(s)
}
pub fn derived(
    text: &str,
    i: usize,
    kind: &str,
    lo: Option<&str>,
    hi: Option<&str>,
) -> Option<String> {
    let s = text.replace(',', "");
    let re = cached_regex!(NUM);
    let ms: Vec<_> = re.find_iter(&s).collect();
    let m = ms.get(i)?;
    let x = m.as_str().parse::<f64>().ok()?;
    Some(match kind {
        "num" => pyfloat(x),
        "of10" => {
            let d = if i >= 1 {
                ms[i - 1].as_str().parse::<f64>().ok()?
            } else {
                0.
            };
            if d == 0. {
                return None;
            }
            pyfloat((x / d * 10.).round_ties_even())
        }
        "ratio" => pyfloat(round(x / 100., 6)),
        "mag" => {
            let u = s[m.end()..].chars().next()?.to_ascii_uppercase();
            let mul = match u {
                'K' => 1e3,
                'M' => 1e6,
                'B' => 1e9,
                _ => return None,
            };
            pyfloat((x * mul).round_ties_even())
        }
        "pre" => s[..m.start()].trim().chars().last()?.to_string(),
        "suf" => {
            let ch = s[m.end()..].chars().next()?;
            if !ch.is_alphabetic() {
                return None;
            }
            ch.to_string()
        }
        "dec" => pyfloat(
            m.as_str()
                .split_once('.')
                .map(|(_, d)| d.len())
                .unwrap_or(0) as f64,
        ),
        "span100" | "span1" => {
            let a = lo?.replace(',', "");
            let z = hi?.replace(',', "");
            let a = re.find(&a)?.as_str().parse::<f64>().ok()?;
            let z = re.find(&z)?.as_str().parse::<f64>().ok()?;
            if z == a {
                return None;
            }
            pyfloat(round(
                (x - a) / (z - a) * if kind == "span100" { 100. } else { 1. },
                6,
            ))
        }
        "sign" => {
            if m.as_str().starts_with('-') {
                "down".into()
            } else if s[..m.start()].trim().ends_with('+') || x > 0. {
                "up".into()
            } else {
                return None;
            }
        }
        _ => return None,
    })
}
fn image_slot(s: &str) -> bool {
    cached_regex!("(?i)img|image|photo|pic|scrap|frame|thumb|avatar|logo|subject|cutout|portrait")
        .is_match(s)
}
fn comma(s: &str) -> String {
    let mut out = String::new();
    let n = s.len();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(c)
    }
    out
}
pub fn vals_of(item: &Value, over: &Value) -> Value {
    let empty = Map::new();
    let over = over.as_object().unwrap_or(&empty);
    let fields = item["fields"].as_array().unwrap();
    let user = !over.is_empty();
    let mut out = Map::new();
    let nm = fields
        .iter()
        .find(|f| matches!(st(&f["k"]), "name" | "title"))
        .map(|f| text(over.get(st(&f["k"])).unwrap_or(&f["ex"])))
        .unwrap_or_default();
    let mut ex = Map::new();
    for f in fields {
        let k = st(&f["k"]);
        let slot = f.get("slot").and_then(Value::as_str).unwrap_or(k);
        let mut v = over
            .get(k)
            .cloned()
            .unwrap_or_else(|| f.get("ex").cloned().unwrap_or(json!("")));
        ex.insert(k.into(), v.clone());
        if st(&f["auto"]) == "initial" && !over.contains_key(k) {
            let nm = nm.replace(' ', "");
            let suffix: String = nm
                .chars()
                .rev()
                .take(2)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            if !suffix.is_empty() {
                v = json!(suffix)
            }
        } else if user
            && f["opt"].as_bool() == Some(true)
            && !over.contains_key(k)
            && f.get("fixed").is_none()
        {
            v = json!(
                if k.starts_with("n_") || st(&f["label"]).contains("그림") || image_slot(slot) {
                    ""
                } else {
                    CLEAR
                }
            );
        }
        if let Some(fixed) = f.get("fixed").and_then(Value::as_str) {
            out.entry("__fixed")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .unwrap()
                .insert(fixed.into(), v);
        } else {
            out.insert(if k.starts_with("n_") { k } else { slot }.into(), v);
        }
    }
    if let Some(derive) = item["derive"].as_object() {
        for (knob, d) in derive {
            let src = st(&d[0]);
            let i = d[1].as_u64().unwrap_or(0) as usize;
            let kind = st(&d[2]);
            if over.contains_key(knob) && kind != "copy" {
                out.insert(knob.clone(), over[knob].clone());
                continue;
            }
            if kind == "copy" {
                out.insert(
                    d.get(3).and_then(Value::as_str).unwrap_or(knob).into(),
                    json!(text(over.get(knob).unwrap_or(&ex[src]))),
                );
                continue;
            }
            let lo = d.get(3).and_then(Value::as_str).map(|s| text(&ex[s]));
            let hi = d.get(4).and_then(Value::as_str).map(|s| text(&ex[s]));
            if let Some(v) = derived(&text(&ex[src]), i, kind, lo.as_deref(), hi.as_deref()) {
                out.insert(knob.clone(), json!(v.strip_suffix(".0").unwrap_or(&v)));
            }
        }
    }
    let mut ctx = ex;
    for (k, v) in &out {
        if k.starts_with("n_") {
            let v = text(v);
            ctx.insert(
                k.clone(),
                json!(if cached_regex!(r"^\d{4,}$").is_match(&v) {
                    comma(&v)
                } else {
                    v
                }),
            );
        }
    }
    if let Some(fixed) = item["fixed_tmpl"].as_object() {
        for (k, v) in fixed {
            let v = cached_regex!(r"\{(\w+)\}")
                .replace_all(st(v), |c: &regex::Captures| text(&ctx[&c[1]]))
                .into_owned();
            out.entry("__fixed")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .unwrap()
                .insert(k.clone(), json!(v));
        }
    }
    Value::Object(out)
}
fn required(f: &mut Value) {
    f["opt"] = json!(false);
    f["label"] = json!(
        cached_regex!(r"\s*\(선택\)\s*$")
            .replace(st(&f["label"]), "")
            .into_owned()
    );
}
fn append_label(s: &str, added: &str) -> String {
    cached_regex!(r"(\s*\((?:선택|필수)\))?$")
        .replacen(s, 1, |c: &regex::Captures| {
            format!("{}{}", added, c.get(1).map(|m| m.as_str()).unwrap_or(""))
        })
        .into_owned()
}
pub fn polish(fields: &Value, card: Option<&Value>) -> Result<(Value, Value)> {
    let kinds = if let Some(c) = card {
        text_slot_kinds(c)?
    } else {
        json!({})
    };
    let mut out: Vec<Value> = vec![];
    for f in fields.as_array().unwrap() {
        let k = st(&f["k"]);
        let slot = f.get("slot").and_then(Value::as_str).unwrap_or(k);
        if st(&f["label"]).contains("그림")
            && text(&f["ex"]).trim().is_empty()
            && (kinds[slot].as_bool() == Some(true) || !image_slot(slot))
        {
            continue;
        }
        if let Some(g) = out.iter_mut().find(|g| st(&g["k"]) == k) {
            if !st(&g["label"]).contains("같은 값") {
                g["label"] = json!(append_label(
                    st(&g["label"]),
                    " — 같은 이름의 칸 모두 같은 값"
                ));
            }
            continue;
        }
        let mut f = f.clone();
        if cached_regex!(r"^row\d+[a-z]?$").is_match(k) && f["opt"].as_bool() == Some(true) {
            required(&mut f)
        }
        out.push(f);
    }
    let mut counts = std::collections::BTreeMap::new();
    for f in &out {
        *counts.entry(text(&f["label"])).or_insert(0usize) += 1
    }
    let mut ix = std::collections::BTreeMap::new();
    for f in &mut out {
        let lab = text(&f["label"]);
        if counts[&lab] > 1 {
            let i = ix.entry(lab.clone()).or_insert(0);
            *i += 1;
            f["label"] = json!(append_label(&lab, &format!(" {i}")));
        }
    }
    let mut derive = Map::new();
    for f in &out {
        let k = st(&f["k"]);
        if k.starts_with("n_") || text(&f["ex"]).trim().is_empty() {
            continue;
        }
        if let Some(src) = out.iter().find(|x| {
            st(&x["k"]) != k
                && !st(&x["k"]).starts_with("n_")
                && text(&x["ex"]) == text(&f["ex"])
                && k.starts_with(st(&x["k"]))
        }) {
            derive.insert(
                k.into(),
                json!([src["k"], 0, "copy", f.get("slot").unwrap_or(&f["k"])]),
            );
        }
    }
    let mut rng = None;
    for (lo, hi) in [
        ("minLabel", "maxLabel"),
        ("axisStart", "axisEnd"),
        ("min", "max"),
    ] {
        if out.iter().any(|f| st(&f["k"]) == lo) && out.iter().any(|f| st(&f["k"]) == hi) {
            rng = Some((lo, hi));
        }
    }
    if let Some((lo, hi)) = rng {
        for f in &mut out {
            if [lo, hi].contains(&st(&f["k"])) && f["opt"].as_bool() == Some(true) {
                required(f)
            }
        }
    }
    let mut texts: Vec<_> = out
        .iter()
        .filter(|f| {
            !st(&f["k"]).starts_with("n_") && cached_regex!(r"\d").is_match(&text(&f["ex"]))
        })
        .collect();
    texts.sort_by_key(|f| !st(&f["k"]).starts_with("stat"));
    for f in &out {
        let k = st(&f["k"]);
        if !k.starts_with("n_") {
            continue;
        }
        if let Some((lo, hi)) = rng {
            let get = |k: &str| {
                out.iter()
                    .find(|f| st(&f["k"]) == k)
                    .map(|f| text(&f["ex"]))
                    .unwrap_or_default()
            };
            for kind in ["span100", "span1"] {
                if derived(&get("stat"), 0, kind, Some(&get(lo)), Some(&get(hi)))
                    == Some(norm(&f["ex"]))
                {
                    derive.insert(k.into(), json!(["stat", 0, kind, lo, hi]));
                    break;
                }
            }
            if derive.contains_key(k) {
                continue;
            }
        }
        'search: for x in &texts {
            let s = text(&x["ex"]).replace(',', "");
            for i in 0..cached_regex!(NUM).find_iter(&s).count() {
                for kind in KINDS {
                    if derived(&text(&x["ex"]), i, kind, None, None) == Some(norm(&f["ex"])) {
                        let kind = if kind == "num"
                            && i == 1
                            && derived(&text(&x["ex"]), 0, "num", None, None) == Some("10.0".into())
                        {
                            "of10"
                        } else {
                            kind
                        };
                        derive.insert(k.into(), json!([x["k"], i, kind]));
                        break 'search;
                    }
                }
            }
        }
    }
    for f in &mut out {
        if st(&f["k"]).starts_with("n_")
            && !derive.contains_key(st(&f["k"]))
            && f["opt"].as_bool() == Some(true)
            && !text(&f["ex"]).trim().is_empty()
        {
            required(f)
        }
    }
    out.retain(|f| !derive.contains_key(st(&f["k"])));
    Ok((json!(out), Value::Object(derive)))
}
pub fn tpl_of(g: &Value) -> String {
    let fields = g["fields"].as_array().unwrap();
    let one = |f: &Value| {
        let lab = cached_regex!(r"\s*\((?:선택|필수)\)\s*$")
            .replace(st(&f["label"]), "")
            .trim()
            .to_owned();
        format!(
            "{lab}: {}{{{}}}{}.",
            if st(&f["k"]).starts_with("n_") {
                ""
            } else {
                "「"
            },
            st(&f["k"]),
            if st(&f["k"]).starts_with("n_") {
                ""
            } else {
                "」"
            }
        )
    };
    let req = fields
        .iter()
        .filter(|f| f["opt"].as_bool() != Some(true))
        .map(one)
        .collect::<Vec<_>>()
        .join(" ");
    let opt = fields
        .iter()
        .filter(|f| f["opt"].as_bool() == Some(true))
        .map(|f| format!("[[ {}]]", one(f)))
        .collect::<String>();
    let em = if fields.iter().any(|f| text(&f["ex"]).contains('*')) {
        " 「」 안의 *별표* 로 감싼 말은 강조색으로."
    } else {
        ""
    };
    format!("{} 만들어줘. {req}{opt}{em}", st(&g["name"]))
}
pub fn derive_note(d: &Value) -> String {
    let kinds: Vec<_> = d.as_object().unwrap().values().map(|v| st(&v[2])).collect();
    let mut s = String::new();
    if kinds.iter().any(|k| ["span100", "span1"].contains(k)) {
        s.push_str(" 그래픽의 채움·위치는 위 숫자를 양 끝값 사이 비율로.")
    }
    if kinds
        .iter()
        .any(|k| !["span100", "span1", "copy"].contains(k))
    {
        s.push_str(" 그래픽의 채움·목표 숫자는 위 숫자 그대로.")
    }
    if kinds.contains(&"copy") {
        s.push_str(" 흐린 복제 숫자는 위 숫자와 같게.")
    }
    s
}
