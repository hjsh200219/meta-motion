use anyhow::{Context, Result, bail};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
macro_rules! cached_regex {
    ($pattern:expr $(,)?) => {{
        static REGEX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        REGEX.get_or_init(|| Regex::new($pattern).expect("고정 정규식"))
    }};
}
mod html;
mod ko;
mod values;
pub use values::vals_of;
const REPO: &str = "https://github.com/nateherkai/herk-edit-kit";
const COMMIT: &str = "10511e5af86fc47756ea89803b397422e2d89284";
const HAND: &str = "pastel-pink-mint";
const OUT: [(&str, &str); 2] = [
    ("vox-explainer", "anim_herk_paper.json"),
    ("kallaway", "anim_herk_glow2.json"),
];
fn read_text(path: impl AsRef<Path>) -> Result<String> {
    Ok(fs::read_to_string(path)?
        .replace("\r\n", "\n")
        .replace('\r', "\n"))
}
fn write_text(path: impl AsRef<Path>, text: &str) -> Result<()> {
    #[cfg(windows)]
    let text = text.replace('\n', "\r\n");
    fs::write(path, text)?;
    Ok(())
}
fn st(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn text(v: &Value) -> String {
    v.as_str().map(str::to_owned).unwrap_or_else(|| {
        if v.is_null() {
            "None".into()
        } else {
            v.to_string()
        }
    })
}
fn cache() -> PathBuf {
    meta_common::jev::home().join(".cache/meta-motion/herk-edit-kit")
}
fn lib() -> PathBuf {
    cache().join("style-library")
}
fn style(s: &str) -> (&str, &str) {
    if s == "vox-explainer" {
        ("paper", "beige-terracotta")
    } else {
        ("glow", "charcoal-orange")
    }
}
fn git(args: &[&str], dir: Option<&Path>) -> Result<String> {
    crate::tools::git(dir, args)
}
fn sync() -> Result<String> {
    let c = cache();
    crate::paths::prepare_cache(c.parent().context("캐시 폴더 없음")?)?;
    crate::paths::check_root(&c)?;
    if fs::symlink_metadata(c.join(".git")).is_ok() {
        crate::paths::directory(&c, ".git")?;
    }
    if !c.join(".git").exists() {
        git(
            &[
                "clone",
                "-q",
                "--filter=blob:none",
                "--no-checkout",
                "--depth",
                "1",
                &format!("{REPO}.git"),
                &c.to_string_lossy(),
            ],
            None,
        )?;
        git(
            &["sparse-checkout", "set", "style-library", "licenses"],
            Some(&c),
        )?;
    }
    if git(&["rev-parse", "HEAD"], Some(&c))? != COMMIT || !lib().exists() {
        if git(
            &[
                "fetch",
                "-q",
                "--depth",
                "1",
                "--filter=blob:none",
                "origin",
                COMMIT,
            ],
            Some(&c),
        )
        .is_err()
        {
            bail!(
                "herk-edit-kit 고정 커밋 10511e5 을 받지 못해 멈춤 — 원본이 바뀌었으면 카드를 다시 검토하고 COMMIT 을 고친다"
            )
        };
        git(&["checkout", "-q", "--force", COMMIT], Some(&c))?;
    }
    let head = git(&["rev-parse", "HEAD"], Some(&c))?;
    if head != COMMIT {
        bail!(
            "herk-edit-kit 캐시 HEAD {} 가 고정 커밋 10511e5 과 달라 멈춤",
            &head[..7]
        )
    }
    Ok(head)
}
fn registry() -> Result<&'static Value> {
    static REGISTRY: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let path = crate::paths::file(&cache(), "style-library/registry.json")?;
    if let Some(v) = REGISTRY.get() {
        return Ok(v);
    }
    let value = crate::read_json(&path)?;
    let _ = REGISTRY.set(value);
    Ok(REGISTRY.get().unwrap())
}
fn registry_folder(s: &str) -> Result<String> {
    Ok(registry()?["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| st(&v["id"]) == s)
        .context("스타일 없음")?["folder"]
        .as_str()
        .unwrap()
        .into())
}
pub fn code_of(c: &Value) -> String {
    let p: Vec<_> = st(&c["id"]).split('.').collect();
    format!("hk-{}-{}", style(p[0]).0, p[1..].join("-"))
        .to_lowercase()
        .replace('_', "-")
}
pub fn cards() -> Result<Vec<Value>> {
    Ok(registry()?["styles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["cards"].as_array().unwrap())
        .filter(|c| {
            !matches!(
                st(&c["id"]),
                "kallaway.t2.lower-third.brandbar" | "kallaway.t2.lower-third.coordbar"
            )
        })
        .cloned()
        .collect())
}
fn source(c: &Value) -> Result<String> {
    source_in(&lib(), c)
}
fn source_in(root: &Path, c: &Value) -> Result<String> {
    read_text(crate::paths::file(root, st(&c["file"]))?)
}
fn theme(template: &str) -> Result<Value> {
    crate::fonts::resolve_theme(template, None, None)
}
fn font_face(f: &Value, fam: &str) -> String {
    let name = Path::new(st(&f["file"]))
        .file_name()
        .unwrap()
        .to_string_lossy();
    let fmt = match Path::new(&*name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "otf" => "opentype",
        "woff2" => "woff2",
        "woff" => "woff",
        _ => "truetype",
    };
    format!(
        "@font-face{{font-family:'{fam}';src:url('fonts/{name}') format('{fmt}');font-display:block}}"
    )
}
fn rgb(h: &str) -> Result<Vec<u8>> {
    let s = h.trim_start_matches('#');
    Ok((0..3)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16))
        .collect::<std::result::Result<Vec<_>, _>>()?)
}
fn debrand(src: &str, template: &str) -> Result<String> {
    let t = theme(template)?;
    let accent = st(&t["tokens"]["accent"]);
    let a = rgb(accent)?;
    let bg = rgb(st(&t["tokens"]["bg"]))?
        .into_iter()
        .map(|v| (f64::from(v) * 0.4) as u8)
        .collect::<Vec<_>>();
    let ah = format!("#{}", accent.trim_start_matches('#').to_uppercase());
    let ar = a.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    let bh = format!("#{:02X}{:02X}{:02X}", bg[0], bg[1], bg[2]);
    let br = bg.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    let s = cached_regex!(r"(?i)#37BDF8\b|\b55\s*,\s*189\s*,\s*248\b").replace_all(
        src,
        |m: &regex::Captures| {
            if m[0].starts_with('#') {
                ah.clone()
            } else {
                ar.clone()
            }
        },
    );
    Ok(cached_regex!(r"(?i)#07121C\b|\b7\s*,\s*18\s*,\s*28\b")
        .replace_all(&s, |m: &regex::Captures| {
            if m[0].starts_with('#') {
                bh.clone()
            } else {
                br.clone()
            }
        })
        .into_owned())
}
fn tokens(s: &str, template: &str) -> Result<(String, Value)> {
    let t = theme(template)?;
    let hand = theme(HAND)?["title_font"].clone();
    let relative = PathBuf::from(registry_folder(s)?).join("tokens.css");
    let src = read_text(crate::paths::file(&lib(), relative)?)?;
    let src = cached_regex!(r"@import\s+url\([^)]*\)\s*;").replace_all(&src, "");
    let src = debrand(&src, template)?;
    let title = st(&t["title_font"]["family"]);
    let cap = st(&t["caption_font"]["family"]);
    let hf = st(&hand["family"]);
    let head = format!(
        "{}{}{}",
        font_face(&t["title_font"], title),
        if cap == title {
            String::new()
        } else {
            font_face(&t["caption_font"], cap)
        },
        font_face(&hand, hf)
    );
    let disp = if s == "kallaway" { cap } else { title };
    Ok((
        format!(
            "{head}\n{src}\n:root{{--font-display:'{disp}',sans-serif;--font-label:'{cap}',sans-serif;--font-body:'{cap}',sans-serif;--font-hand:'{hf}',cursive;--font-mono:'{cap}',ui-monospace,monospace}}[data-slot]{{word-break:keep-all}}"
        ),
        t,
    ))
}
pub fn knobs(c: &Value) -> Result<Value> {
    let src = source(c)?;
    let h = html::Html::parse(&src);
    let js = cached_regex!(r"(?is)<script\b[^>]*>(.*?)</script>")
        .captures_iter(&src)
        .map(|c| c[1].to_owned())
        .collect::<Vec<_>>()
        .join(" ");
    let skip = [
        "data-slot",
        "data-composition-id",
        "data-start",
        "data-width",
        "data-height",
        "data-duration",
        "data-track-index",
        "data-composition-src",
    ];
    let attrs: BTreeSet<_> = h
        .elements
        .iter()
        .flat_map(|e| e.attrs.keys())
        .filter(|k| k.starts_with("data-") && !skip.contains(&k.as_str()))
        .collect();
    let mut out = vec![];
    for a in attrs {
        if !js.contains(a) && !js.contains(&a[5..]) {
            continue;
        }
        let els: Vec<_> = h
            .elements
            .iter()
            .filter(|e| e.attrs.contains_key(a))
            .collect();
        let base = format!("n_{}", cached_regex!(r"\W").replace_all(&a[5..], "_"));
        for (i, e) in els.iter().enumerate() {
            out.push(json!([
                if els.len() == 1 {
                    base.clone()
                } else {
                    format!("{base}_{}", i + 1)
                },
                a,
                if els.len() == 1 {
                    Value::Null
                } else {
                    json!(i)
                },
                e.attrs[a]
            ]));
        }
    }
    Ok(json!(out))
}
fn gloss() -> Result<&'static Value> {
    static GLOSS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    if let Some(v) = GLOSS.get() {
        return Ok(v);
    }
    let v = crate::read_json(&crate::skill().join("data/herk/gloss.json"))?;
    let _ = GLOSS.set(v);
    Ok(GLOSS.get().unwrap())
}
pub fn fixed_text(c: &Value, raw: bool) -> Result<Vec<String>> {
    let h = html::Html::parse(&source(c)?);
    let mut out = vec![];
    if let Some(i) = h.elements.iter().position(|e| e.name == "body") {
        h.text_nodes(i, &mut out)
    }
    let re = cached_regex!(r"[A-Za-z]{2,}");
    let gloss = gloss()?;
    out.retain(|s| re.is_match(s) && (raw || gloss.get(s).is_none()));
    Ok(out)
}
fn text_slot_kinds(c: &Value) -> Result<Value> {
    let h = html::Html::parse(&source(c)?);
    let mut out = Map::new();
    for (i, e) in h.elements.iter().enumerate() {
        if let Some(s) = e.attrs.get("data-slot").filter(|s| !s.trim().is_empty()) {
            out.insert(
                s.clone(),
                json!(
                    matches!(
                        e.name.as_str(),
                        "span"
                            | "p"
                            | "em"
                            | "strong"
                            | "b"
                            | "i"
                            | "h1"
                            | "h2"
                            | "h3"
                            | "h4"
                            | "h5"
                            | "h6"
                            | "li"
                            | "small"
                            | "label"
                    ) && !h.descendant(i, "img")
                ),
            );
        }
    }
    Ok(Value::Object(out))
}
pub fn locked(c: &Value) -> Result<bool> {
    let d: Vec<String> = serde_json::from_value(crate::read_json(
        &crate::skill().join("data/herk/data-locked.json"),
    )?)?;
    let ft = fixed_text(c, true)?;
    Ok(d.iter().any(|s| s == st(&c["id"]))
        || ft.len() >= 3
        || ft.iter().any(|s| s.chars().count() >= 20))
}
fn fixed_fields(c: &Value, fields: &Value) -> Result<Vec<Value>> {
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    let g = gloss()?;
    let name = fields
        .as_array()
        .unwrap()
        .iter()
        .find(|f| matches!(st(&f["k"]), "name" | "title"))
        .map(|f| text(&f["ex"]))
        .unwrap_or_default();
    for s in fixed_text(c, true)? {
        let Some(v) = g.get(&s) else { continue };
        if !seen.insert(s.clone()) {
            continue;
        }
        let lab = st(&v[0]);
        let ex = v[1].as_str();
        let k = format!("fx{}", out.len() + 1);
        if let Some(ex) = ex.filter(|s| s.contains('{') || s.starts_with('=')) {
            out.push(json!({"k":k,"tmpl":ex.trim_start_matches('='),"fixed":s}));
            continue;
        }
        let need = s.chars().any(|c| c.is_numeric());
        let name = name.replace(' ', "");
        let initial: String = name
            .chars()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let mut f = json!({"k":k,"label":if need{lab.to_owned()}else{format!("{lab}(선택)")},"opt":!need,"ex":ex.map(str::to_owned).unwrap_or_else(||if initial.is_empty(){"★".into()}else{initial}),"fixed":s});
        if ex.is_none() {
            f["auto"] = json!("initial")
        }
        out.push(f);
    }
    Ok(out)
}
pub fn items_all() -> Result<Value> {
    let mut out = Map::new();
    for (_, f) in OUT {
        let p = crate::skill().join("data").join(f);
        if p.exists()
            && let Some(d) = crate::read_json(&p)?["items"].as_object()
        {
            out.extend(d.clone())
        }
    }
    Ok(Value::Object(out))
}
fn pyrepr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(v) => {
            if *v {
                "True".into()
            } else {
                "False".into()
            }
        }
        Value::String(s) => {
            let q = if s.contains('\'') && !s.contains('"') {
                '"'
            } else {
                '\''
            };
            let mut out = String::new();
            out.push(q);
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c == q => {
                        out.push('\\');
                        out.push(c)
                    }
                    _ => out.push(c),
                }
            }
            out.push(q);
            out
        }
        Value::Array(a) => format!("[{}]", a.iter().map(pyrepr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", pyrepr(&json!(k)), pyrepr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => v.to_string(),
    }
}
fn python_json(v: &Value) -> String {
    meta_common::jev::python_json(v)
}
pub fn prepare(c: &Value, vals: &Value, template: Option<&str>) -> Result<(String, Value)> {
    let template = template.unwrap_or_else(|| style(st(&c["style"])).1);
    let (css, t) = tokens(st(&c["style"]), template)?;
    let h = source(c)?;
    let h = cached_regex!(r"<link[^>]+tokens\.css[^>]*>")
        .replacen(&h, 1, |_: &regex::Captures| format!("<style>{css}</style>"));
    let h = cached_regex!(r"<link[^>]+fonts\.googleapis\.com[^>]*>").replace_all(&h, "");
    let mut h = debrand(&h, template)?;
    let ks = knobs(c)?;
    let mut v = Map::new();
    for (k, x) in vals.as_object().context("칸 값은 객체여야 합니다")? {
        if k == "__fixed" {
            continue;
        }
        let key = if let Some(knob) = ks.as_array().unwrap().iter().find(|kn| st(&kn[0]) == k) {
            format!(
                "@{}{}",
                st(&knob[1]),
                knob[2]
                    .as_u64()
                    .map(|i| format!("#{i}"))
                    .unwrap_or_default()
            )
        } else {
            k.clone()
        };
        v.insert(key, x.clone());
    }
    let mut js = include_str!("herk/build_herk_slot_js.txt").replacen(
        "%s",
        &python_json(&Value::Object(v)).replace("</", "<\\/"),
        1,
    );
    if vals["__fixed"].as_object().is_some_and(|v| !v.is_empty()) {
        js = format!(
            "{}{js}",
            include_str!("herk/build_herk_fixed_js.txt").replacen(
                "%s",
                &python_json(&vals["__fixed"]).replace("</", "<\\/"),
                1
            )
        );
    }
    if let Some(i) = h
        .find("window.__timelines")
        .and_then(|i| h[..i].rfind("<script"))
    {
        h.insert_str(i, &js)
    } else {
        h = h.replacen("</body>", &format!("{js}</body>"), 1)
    }
    Ok((h, t))
}
fn write(
    c: &Value,
    vals: &Value,
    out: &Path,
    template: Option<&str>,
    name: Option<&str>,
) -> Result<(PathBuf, String)> {
    crate::paths::check_root(out)?;
    crate::paths::check_root(&out.join("compositions"))?;
    crate::paths::check_root(&out.join("fonts"))?;
    fs::create_dir_all(out.join("compositions"))?;
    fs::create_dir_all(out.join("fonts"))?;
    let (h, t) = prepare(c, vals, template)?;
    let hand = theme(HAND)?;
    let mut fonts = BTreeSet::new();
    for f in [&t["title_font"], &t["caption_font"], &hand["title_font"]] {
        fonts.insert(st(&f["file"]));
    }
    for f in fonts {
        let filename = crate::paths::component(f)?;
        fs::copy(
            crate::paths::file(&crate::skill().join("data/fonts"), filename)?,
            crate::paths::output(&out.join("fonts"), filename)?,
        )?;
    }
    let h = h.replace("url('fonts/", "url('../fonts/");
    let name = name.map(str::to_owned).unwrap_or_else(|| code_of(c));
    crate::paths::component(&name)?;
    let p = crate::paths::output(&out.join("compositions"), format!("{name}.html"))?;
    write_text(&p, &h)?;
    let cid = cached_regex!(r#"data-composition-id="([^"]+)""#)
        .captures(&h)
        .context("composition id 없음")?[1]
        .to_owned();
    Ok((p, cid))
}
fn host(out: &Path, clips: &[(String, String, f64, f64)], w: u32, h: u32) -> Result<()> {
    let total = clips.iter().map(|(_, _, s, d)| s + d).fold(0., f64::max);
    let float = |n: f64| {
        if n.fract() == 0. {
            format!("{n:.1}")
        } else {
            n.to_string()
        }
    };
    let divs=clips.iter().map(|(rel,cid,s,d)|format!(r#"<div id="{cid}" class="clip" data-composition-id="{cid}" data-composition-src="{rel}" data-start="{}" data-duration="{}" data-track-index="0" data-width="{w}" data-height="{h}"></div>"#,float(*s),float(*d))).collect::<String>();
    write_text(
        crate::paths::output(out, "index.html")?,
        &format!(
            r#"<!doctype html><html lang="ko"><head><meta charset="UTF-8"><meta name="viewport" content="width={w}, height={h}"><script src="https://cdn.jsdelivr.net/npm/gsap@3.14.2/dist/gsap.min.js"></script><style>html,body{{margin:0;width:{w}px;height:{h}px;overflow:hidden;background:#000}}</style></head><body><div id="root" data-composition-id="root" data-width="{w}" data-height="{h}" data-start="0" data-duration="{}">{divs}</div><script>window.__timelines=window.__timelines||{{}};window.__timelines["root"]=gsap.timeline({{paused:true}});</script></body></html>"#,
            float(total)
        ),
    )?;
    Ok(())
}
pub fn dump_lines(d: &Value) -> String {
    let mut rest = d.as_object().unwrap().clone();
    rest.shift_remove("items");
    let mut head = serde_json::to_string(&rest).unwrap();
    head.pop();
    if !rest.is_empty() {
        head.push(',')
    }
    let rows = d["items"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            format!(
                "{}:{}",
                serde_json::to_string(k).unwrap(),
                serde_json::to_string(v).unwrap()
            )
        })
        .collect::<Vec<_>>()
        .join(",\n");
    format!("{head}\"items\":{{\n{rows}\n}}}}\n")
}
fn opt<'a>(a: &'a [String], k: &str) -> Option<&'a str> {
    a.iter()
        .position(|s| s == k)
        .and_then(|i| a.get(i + 1))
        .map(String::as_str)
}
pub fn run(name: &str, a: &[String]) -> Result<i32> {
    if name == "build_herk_ko" {
        return ko::run(a);
    }
    match a.first().map(String::as_str).unwrap_or("") {
        "sync" => println!("{}", sync()?),
        "list" => {
            for c in cards()? {
                println!(
                    "{}\t{}\t{}\t{}",
                    code_of(&c),
                    st(&c["purpose"]),
                    st(&c["tier"]),
                    c["slots"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(st)
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
        }
        "card" if a.len() > 1 => {
            let c = cards()?
                .into_iter()
                .find(|c| code_of(c) == a[1])
                .with_context(|| format!("없는 카드: {}", a[1]))?;
            let out = opt(a, "--out").context("--out <폴더> 가 필요하다")?;
            let mut vals = Map::new();
            for s in &a[2..] {
                if !s.starts_with("--")
                    && let Some((k, v)) = s.split_once('=')
                {
                    vals.insert(k.into(), json!(v));
                }
            }
            let items = items_all()?;
            if let Some(it) = items.get(&a[1]) {
                if !vals.is_empty() {
                    let missing = it["fields"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|f| {
                            f["opt"].as_bool() != Some(true) && !vals.contains_key(st(&f["k"]))
                        })
                        .map(|f| format!("{}({})", st(&f["k"]), st(&f["label"])))
                        .collect::<Vec<_>>();
                    if !missing.is_empty() {
                        bail!("필수 칸이 빠졌다: {}", missing.join(", "))
                    }
                }
                vals = vals_of(it, &Value::Object(vals))
                    .as_object()
                    .unwrap()
                    .clone();
            }
            let template = opt(a, "--template");
            let mixed = opt(a, "--mix").map(|m| {
                format!(
                    "{}+{m}",
                    template.unwrap_or_else(|| style(st(&c["style"])).1)
                )
            });
            let (p, cid) = write(
                &c,
                &Value::Object(vals),
                Path::new(out),
                mixed.as_deref().or(template),
                None,
            )?;
            println!(
                "{}\n host 에: <div id=\"{cid}\" class=\"clip\" data-composition-id=\"{cid}\" data-composition-src=\"compositions/{}\" data-start=\"0\" data-duration=\"<초>\" data-track-index=\"0\" data-width=\"1920\" data-height=\"1080\"></div>",
                p.display(),
                p.file_name().unwrap().to_string_lossy()
            );
        }
        "thumbs" => thumbs(&a[1..])?,
        "export" if a.len() > 1 => {
            let generated = crate::read_json(Path::new(&a[1]))?;
            let drops = opt(a, "--drop")
                .map(|s| s.split(',').map(str::to_owned).collect::<Vec<_>>())
                .unwrap_or_default();
            println!("{}", python_json(&export(&generated, &drops)?));
        }
        "verify" if a.len() > 1 => {
            println!(
                "{}",
                crate::pretty(&verify(&crate::read_json(Path::new(&a[1]))?)?, 1)
            );
        }
        "probe" => {
            let items = a[1..]
                .iter()
                .map(|k| (k.clone(), json!({})))
                .collect::<Vec<_>>();
            println!("{}", crate::pretty(&probe(&items)?, 1));
        }
        _ => bail!("{}", include_str!("herk/usage.txt")),
    }
    Ok(0)
}
fn probe(items: &[(String, Value)]) -> Result<Value> {
    let by: BTreeMap<_, _> = cards()?.into_iter().map(|c| (code_of(&c), c)).collect();
    let dir = tempfile::Builder::new().prefix("herk-probe-").tempdir()?;
    let mut browser = crate::cdp::Browser::launch(1920, 1080)?;
    browser.call("Page.addScriptToEvaluateOnNewDocument",json!({"source":"window.__metaErrors=[];window.addEventListener('error',e=>window.__metaErrors.push(String(e.message).slice(0,200)))"}))?;
    let mut out = Map::new();
    for (code, vals) in items {
        let (p, cid) = write(&by[code], vals, dir.path(), None, Some(code))?;
        let result = (|| -> Result<Value> {
            browser.navigate(&p)?;
            std::thread::sleep(std::time::Duration::from_millis(300));
            let mut r = browser.evaluate(&format!(
                "({})({})",
                include_str!("herk/build_herk_probe_js.txt"),
                json!([cid, -1, null])
            ))?;
            let errors = browser
                .evaluate("Array.from(new Set(window.__metaErrors||[])).sort().slice(0,5)")?;
            r["errors"] = errors;
            Ok(r)
        })();
        out.insert(
            code.clone(),
            result.unwrap_or_else(
                |e| json!({"err":e.to_string().chars().take(200).collect::<String>(),"errors":[]}),
            ),
        );
    }
    Ok(Value::Object(out))
}
fn thumbs(codes: &[String]) -> Result<()> {
    let by: BTreeMap<_, _> = cards()?.into_iter().map(|c| (code_of(&c), c)).collect();
    let items = items_all()?;
    let items = items.as_object().unwrap();
    let todo: Vec<_> = if codes.is_empty() {
        items.keys().cloned().collect()
    } else {
        codes
            .iter()
            .filter(|k| items.contains_key(*k))
            .cloned()
            .collect()
    };
    let out = crate::skill().join("data/as_thumb");
    crate::paths::check_root(&out)?;
    fs::create_dir_all(&out)?;
    for (s, _) in OUT {
        let ks: Vec<_> = todo.iter().filter(|k| st(&by[*k]["style"]) == s).collect();
        for (i, grp) in ks.chunks(10).enumerate() {
            let dir = tempfile::Builder::new().prefix("herk-thumb-").tempdir()?;
            let mut clips = vec![];
            let mut t = 0.;
            let mut ats = vec![];
            for k in grp {
                let (p, cid) = write(
                    &by[*k],
                    &vals_of(&items[*k], &json!({})),
                    dir.path(),
                    None,
                    Some(k),
                )?;
                let b = items[*k]["dx"]["base"].as_f64().unwrap();
                clips.push((
                    format!("compositions/{}", p.file_name().unwrap().to_string_lossy()),
                    cid,
                    t,
                    b,
                ));
                ats.push(
                    format!("{:.2}", t + f64::max(0.1, b - 0.4))
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned(),
                );
                t += b;
            }
            host(dir.path(), &clips, 1920, 1080)?;
            let (_work, mut cmd) = crate::tools::command("npx")?;
            cmd.args(["-y", crate::dev::HF, "snapshot"])
                .arg(dir.path())
                .args(["--at", &ats.join(","), "--no-end", "-o"])
                .arg(dir.path().join("snap"));
            for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("GEMINI_")) {
                cmd.env_remove(k);
            }
            let o = crate::dev::run_command(cmd, None, 900)?;
            if !o.status.success() {
                bail!("{}", String::from_utf8_lossy(&o.stderr))
            }
            let snapshots = crate::paths::directory(dir.path(), "snap")?;
            let mut pngs = fs::read_dir(&snapshots)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("frame-")
                        && p.extension().and_then(|s| s.to_str()) == Some("png")
                })
                .collect::<Vec<_>>();
            pngs.sort();
            for (k, png) in grp.iter().zip(pngs) {
                let (_ffdir, mut ffmpeg) = crate::tools::command("ffmpeg")?;
                let o = ffmpeg
                    .args(["-v", "error", "-y", "-i"])
                    .arg(crate::paths::file(
                        &snapshots,
                        png.file_name().context("그림 파일 이름 없음")?,
                    )?)
                    .args(["-vf", "scale=480:-2", "-q:v", "4"])
                    .arg(crate::paths::output(
                        &out,
                        format!("{}.jpg", crate::paths::component(k)?),
                    )?)
                    .output()?;
                if !o.status.success() {
                    bail!("{}", String::from_utf8_lossy(&o.stderr))
                }
            }
            println!("{s} {}/{}", i * 10 + grp.len(), ks.len());
        }
    }
    Ok(())
}

fn build_export(generated: &Value, drop: &[String]) -> Result<Value> {
    let by: BTreeMap<_, _> = cards()?.into_iter().map(|c| (code_of(&c), c)).collect();
    let kit = crate::read_json(&crate::skill().join("data/herk/kit.json"))?;
    let mut outs: BTreeMap<String, Value> = OUT
        .iter()
        .map(|(_, f)| {
            (
                f.to_string(),
                json!({"kits":{"herk-edit-kit":kit},"items":{}}),
            )
        })
        .collect();
    let mut keys = generated
        .as_object()
        .context("생성 카드 객체가 필요합니다")?
        .keys()
        .collect::<Vec<_>>();
    keys.sort();
    for code in keys {
        let mut g = generated[code].clone();
        let c = by.get(code).context("없는 원본 카드")?;
        if drop.contains(code) || st(&g["tpl"]).is_empty() || locked(c)? {
            continue;
        }
        let ft = fixed_text(c, false)?;
        let (fields, derive) = values::polish(&g["fields"], Some(c))?;
        let fx = fixed_fields(c, &fields)?;
        let mut fields = fields.as_array().unwrap().clone();
        fields.extend(fx.iter().filter(|f| f.get("tmpl").is_none()).cloned());
        g["fields"] = json!(fields);
        let ftmpl: Map<String, Value> = fx
            .iter()
            .filter(|f| f.get("tmpl").is_some())
            .map(|f| (text(&f["fixed"]), f["tmpl"].clone()))
            .collect();
        let tpl = style(st(&c["style"])).1;
        let mut notes=vec![format!("원본 스타일의 색·서체 자리에 템플릿을 넣는다(기본 {tpl} — --template 로 바꾼다). 원본 AIS 브랜드 파랑·남색은 템플릿 강조색·배경으로 바꿔 넣는다(LICENSE 「Note on brand assets」)"),"1920x1080 고정 · 원본은 스스로 「렌더 QA 를 다 거치지 않은 초안」이라고 밝힌 키트다 — 쓰기 전에 snapshot 으로 한 번 본다".into()];
        if !ft.is_empty() {
            let mut seen = BTreeSet::new();
            let s = ft
                .into_iter()
                .filter(|s| seen.insert(s.clone()))
                .collect::<Vec<_>>()
                .join(" · ")
                .chars()
                .take(160)
                .collect::<String>();
            notes.push(format!(
                "칸 밖에 박힌 영어 글이 있다(사본에서 직접 바꾼다): {s}"
            ));
        }
        let fields = g["fields"].as_array().unwrap();
        let kn = fields
            .iter()
            .filter(|f| st(&f["k"]).starts_with("n_"))
            .map(|f| text(&f["k"]))
            .collect::<Vec<_>>();
        let num = kn
            .iter()
            .filter(|k| {
                cached_regex!(r"^-?\d+(\.\d+)?$").is_match(
                    text(&fields.iter().find(|f| st(&f["k"]) == **k).unwrap()["ex"]).trim(),
                )
            })
            .cloned()
            .collect::<Vec<_>>();
        if !num.is_empty() {
            notes.push(format!("n_ 칸({})은 화면 글이 아니라 스크립트가 읽는 숫자(채움 비율·목표값 등) — 숫자만 넣는다",num.join(", ")));
        }
        let other = kn
            .iter()
            .filter(|k| !num.contains(k))
            .cloned()
            .collect::<Vec<_>>();
        if !other.is_empty() {
            notes.push(format!("n_ 칸({})은 스크립트가 읽는 값 — 칸 설명대로(부호·단위 포함 가능, 비워도 되는 칸은 비움)",other.join(", ")));
        }
        if !derive.as_object().unwrap().is_empty() {
            let mut seen = BTreeSet::new();
            let sources = derive
                .as_object()
                .unwrap()
                .values()
                .map(|v| text(&v[0]))
                .filter(|s| seen.insert(s.clone()))
                .collect::<Vec<_>>();
            notes.push(format!(
                "그래픽 손잡이({})는 따로 받지 않고 {} 칸의 숫자에서 계산한다(build_herk card)",
                derive
                    .as_object()
                    .unwrap()
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                sources.join(", ")
            ));
        }
        if matches!(st(&c["purpose"]), "lower-third" | "label") {
            notes.push("배경이 비어 있는 얹는 카드 — 영상 위 트랙에 둔다".into());
        }
        let idparts = st(&c["id"]).split('.').skip(1).collect::<Vec<_>>();
        let mut tpltext = values::tpl_of(&g) + &values::derive_note(&derive);
        if fields.iter().any(|f| f.get("fixed").is_some()) {
            tpltext.push_str(" 꼬리표·배지·머리말 같은 작은 고정 글은 위 칸에 준 값을 쓰고, 안 준 칸은 기본 글을 쓴다(장면 설명에 적힌 원래 글보다 우선).")
        }
        if fields.iter().any(|f| st(&f["auto"]) == "initial") {
            tpltext.push_str(
                " 배지 이니셜 칸을 비우면 인물 이름 끝 두 글자로 만든다(기본 글보다 우선).",
            )
        }
        let mut item = json!({"kit":"herk-edit-kit","path":format!("style-library/{}",st(&c["file"])),"size":[1920,1080],"thumb":"render","en":idparts.join(" "),"template":tpl,"cat":g["cat"],"name":g["name"],"plain":g["plain"],"when":g["when"],"len":g["len"],"inds":[],"fields":g["fields"],"tpl":tpltext,"dx":g["dx"],"notes":notes});
        if !derive.as_object().unwrap().is_empty() {
            item["derive"] = derive
        }
        if !ftmpl.is_empty() {
            item["fixed_tmpl"] = Value::Object(ftmpl)
        }
        let f = OUT.iter().find(|(s, _)| *s == st(&c["style"])).unwrap().1;
        outs.get_mut(f).unwrap()["items"][code] = item;
    }
    Ok(json!(outs))
}
fn export(generated: &Value, drop: &[String]) -> Result<Value> {
    let outs = build_export(generated, drop)?;
    let mut result = Map::new();
    for (_, f) in OUT {
        let d = &outs[f];
        write_text(
            crate::paths::output(&crate::skill().join("data"), f)?,
            &dump_lines(d),
        )?;
        result.insert(f.into(), json!(d["items"].as_object().unwrap().len()));
    }
    Ok(Value::Object(result))
}
fn verify(generated: &Value) -> Result<Value> {
    let items = generated
        .as_object()
        .context("생성 카드 객체가 필요합니다")?;
    let base = probe(
        &items
            .keys()
            .map(|k| (k.clone(), json!({})))
            .collect::<Vec<_>>(),
    )?;
    let got = probe(
        &items
            .iter()
            .map(|(k, v)| (k.clone(), vals_of(v, &json!({}))))
            .collect::<Vec<_>>(),
    )?;
    let mut bad = Map::new();
    for (k, v) in items {
        let r = &got[k];
        let r0 = &base[k];
        let mut b = vec![];
        if r["err"].as_str().is_some_and(|s| !s.is_empty())
            || r["errors"].as_array().is_some_and(|a| !a.is_empty())
        {
            b.push(format!("오류 {} {}", st(&r["err"]), pyrepr(&r["errors"])))
        }
        for f in v["fields"].as_array().unwrap() {
            let key = st(&f["k"]);
            if key.starts_with("n_") || text(&f["ex"]).trim().is_empty() {
                continue;
            }
            let slot = f.get("slot").and_then(Value::as_str).unwrap_or(key);
            let s = &r["slots"][slot];
            let want = cached_regex!(r"\s+")
                .replace_all(&text(&f["ex"]).replace('*', "").replace('\n', " "), " ")
                .trim()
                .to_owned();
            if s.is_null() {
                b.push(format!("칸 없음 {key}"));
                continue;
            }
            let re = cached_regex!(r"[\s,·]");
            let want2 = re.replace_all(&want, "");
            let got2 = re.replace_all(st(&s["text"]), "");
            let digits = cached_regex!(r"\D");
            let num = digits.replace_all(&want, "");
            if !got2.contains(&*want2)
                && (num.is_empty() || !digits.replace_all(st(&s["text"]), "").contains(&*num))
            {
                b.push(format!(
                    "칸 글이 바뀜 {key}: «{want}» → «{}»",
                    st(&s["text"]).chars().take(40).collect::<String>()
                ));
            }
            let o = &r0["slots"][slot];
            if (s["out"].as_bool() == Some(true) && o["out"].as_bool() != Some(true))
                || (s["over"].as_bool() == Some(true) && o["over"].as_bool() != Some(true))
            {
                b.push(format!("화면 밖·넘침 {key}"));
            }
        }
        if !b.is_empty() {
            bad.insert(k.clone(), json!(b));
        }
    }
    Ok(Value::Object(bad))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    #[cfg(unix)]
    #[test]
    fn cached_card_sources_reject_file_and_directory_links() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        let root = dir.path().join("style-library");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(outside.join("card.html"), "outside content").unwrap();
        symlink(outside.join("card.html"), root.join("file.html")).unwrap();
        symlink(&outside, root.join("folder")).unwrap();
        for file in ["file.html", "folder/card.html", "../outside/card.html"] {
            assert!(source_in(&root, &json!({"file":file})).is_err(), "{file}");
        }
        fs::write(root.join("regular.html"), "regular content").unwrap();
        assert_eq!(
            source_in(&root, &json!({"file":"regular.html"})).unwrap(),
            "regular content"
        );
    }
    fn same_bytes(got: &str, want: &str, label: &str) {
        let at = got
            .bytes()
            .zip(want.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(want.len()));
        let lo = at.saturating_sub(60);
        let end = at + 100;
        assert!(
            got == want,
            "{label}: byte {at}, lengths {} / {}, got {:?}, want {:?}",
            got.len(),
            want.len(),
            String::from_utf8_lossy(&got.as_bytes()[lo.min(got.len())..end.min(got.len())]),
            String::from_utf8_lossy(&want.as_bytes()[lo.min(want.len())..end.min(want.len())])
        );
    }
    #[test]
    fn implementation_data_is_loaded_from_plugin_files() {
        let data = crate::skill().join("data/herk");
        let kit = crate::read_json(&data.join("kit.json")).unwrap();
        assert_eq!(kit["commit"], COMMIT);
        assert_eq!(gloss().unwrap()["noun"], json!(["품사 표시", "명사"]));
        let locked = crate::read_json(&data.join("data-locked.json")).unwrap();
        assert!(
            locked
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "kallaway.t1.stat.rank")
        );
    }
    #[test]
    fn derived_values_preserve_scale_sign_and_optional_text() {
        let a = items_all().unwrap();
        assert_eq!(
            vals_of(&a["hk-paper-t1-stat-arc-gauge"], &json!({"stat":"45%"}))["n_pct"],
            "45"
        );
        assert_eq!(
            vals_of(&a["hk-paper-t1-stat-bar"], &json!({"stat":"30%"}))["n_fill"],
            "0.3"
        );
        let m = vals_of(&a["hk-glow-t1-stat-money"], &json!({"stat":"$1.5M"}));
        assert_eq!(
            (
                &m["n_value"],
                &m["n_prefix"],
                &m["n_suffix"],
                &m["n_decimals"]
            ),
            (&json!("1500000"), &json!("$"), &json!("M"), &json!("1"))
        );
        assert_eq!(
            vals_of(&a["hk-glow-t1-stat-delta"], &json!({"stat":"-12%"}))["n_dir"],
            "down"
        );
        assert_eq!(
            vals_of(
                &a["hk-paper-t1-stat-linear-meter"],
                &json!({"stat":"100","minLabel":"0","maxLabel":"200"})
            )["n_pct"],
            "50"
        );
        assert_eq!(
            vals_of(
                &a["hk-paper-t1-stat-timeline-point"],
                &json!({"stat":"2023","axisStart":"2015","axisEnd":"2035"})
            )["n_pos"],
            "0.4"
        );
        assert_eq!(
            vals_of(&a["hk-paper-t1-stat-spotlight"], &json!({"stat":"7조원"}))["stat-blur"],
            "7조원"
        );
        assert_eq!(
            vals_of(
                &a["hk-glow-t2-lower-third-geopin"],
                &json!({"place":"제주 성산"})
            )["coords"],
            "__clear__"
        );
        assert_eq!(
            vals_of(
                &a["hk-glow-t2-lower-third-badgecard"],
                &json!({"name":"가나다"})
            )["__fixed"],
            json!({"JL":"나다"})
        );
        assert_eq!(
            vals_of(
                &a["hk-glow-t1-stat-isotype"],
                &json!({"stat":"20명 중 6명"})
            )["n_lit"],
            "3"
        );
        assert_eq!(
            vals_of(&a["hk-glow-t1-stat-isotype"], &json!({}))["n_lit"],
            "6"
        );
    }
    #[test]
    fn serialized_catalogs_preserve_card_per_line() {
        for (_, f) in OUT {
            let s = read_text(crate::skill().join("data").join(f)).unwrap();
            let d: Value = serde_json::from_str(&s).unwrap();
            assert_eq!(dump_lines(&d), s);
            assert_eq!(
                s.matches('\n').count(),
                d["items"].as_object().unwrap().len() + 2
            );
        }
    }
    #[test]
    fn parser_ignores_script_markup_and_preserves_entities() {
        let h = html::Html::parse(
            "<body><b data-slot='a'>A &amp; B</b><span>noun</span><script>const x='<span>fake</span>';</script></body>",
        );
        let mut nodes = vec![];
        h.text_nodes(1, &mut nodes);
        assert_eq!(nodes, vec!["noun"]);
        assert_eq!(h.text(2), "A & B");
    }
    #[test]
    #[ignore = "기준 Git 이력, Python bs4, herk 원본 캐시가 필요한 전체 차등 시험"]
    fn complete_baseline_differential() {
        assert!(
            lib().join("registry.json").exists(),
            "herk 원본 캐시가 필요합니다"
        );
        let tmp = tempfile::tempdir().unwrap();
        for name in [
            "build_herk.py",
            "build_herk_ko.py",
            "build_pm_ko.py",
            "fonts.py",
        ] {
            let o = Command::new("git")
                .args(["show", &format!("161dcc9:skills/meta-motion/{name}")])
                .current_dir(crate::skill())
                .output()
                .unwrap();
            assert!(o.status.success());
            fs::write(tmp.path().join(name), o.stdout).unwrap();
        }
        crate::guidance::restore_inputs(&crate::skill(), tmp.path());
        let script = r#"import build_herk as h,build_herk_ko as ko,json,sys,pathlib
h.CACHE=pathlib.Path(sys.argv[1]);h.LIB=h.CACHE/'style-library'
out=pathlib.Path(sys.argv[2]); rows={}
for c in h.cards():
 k=h.code_of(c);rows[k]={'knobs':h.knobs(c),'fixed':h.fixed_text(c,True),'locked':h.locked(c),'kinds':h.text_slot_kinds(c),'slots':ko.slots_of(c,{}),'header':ko.header(c),'timeline':ko.timeline(c)}
 for t in ('beige-terracotta','charcoal-orange','navy-lime'):
  (out/(k+'--'+t+'.html')).write_text(h.prepare(c,{},t)[0],encoding='utf-8')
items=h.items_all()
for k,it in items.items():
 rows[k]['vals']=h.vals_of(it);rows[k]['vals_user']=h.vals_of(it,{'stat':'45%','name':'가나다'});rows[k]['polish']=h.polish(it['fields'],next(c for c in h.cards() if h.code_of(c)==k))
(out/'rows.json').write_text(json.dumps(rows,ensure_ascii=False),encoding='utf-8')
h.HERE=out/'export';(h.HERE/'data').mkdir(parents=True)
h.export(items)
"#;
        fs::write(tmp.path().join("baseline.py"), script).unwrap();
        let output =
            Command::new(std::env::var("META_MOTION_BASELINE_PYTHON").unwrap_or("python3".into()))
                .arg(tmp.path().join("baseline.py"))
                .arg(cache())
                .arg(tmp.path())
                .env("HOME", tmp.path())
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .current_dir(tmp.path())
                .output()
                .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let rows = crate::read_json(&tmp.path().join("rows.json")).unwrap();
        let cards = cards().unwrap();
        assert_eq!(cards.len(), 404);
        let mut count = 0;
        for c in &cards {
            let k = code_of(c);
            assert_eq!(knobs(c).unwrap(), rows[&k]["knobs"], "knobs {k}");
            assert_eq!(
                json!(fixed_text(c, true).unwrap()),
                rows[&k]["fixed"],
                "fixed {k}"
            );
            assert_eq!(json!(locked(c).unwrap()), rows[&k]["locked"], "locked {k}");
            assert_eq!(text_slot_kinds(c).unwrap(), rows[&k]["kinds"], "kinds {k}");
            ko::compare_baseline(c, &rows[&k]);
            for t in ["beige-terracotta", "charcoal-orange", "navy-lime"] {
                let got = prepare(c, &json!({}), Some(t)).unwrap().0;
                let want = read_text(tmp.path().join(format!("{k}--{t}.html"))).unwrap();
                same_bytes(&got, &want, &format!("HTML {k} {t}"));
                count += 1;
            }
        }
        let items = items_all().unwrap();
        assert_eq!(items.as_object().unwrap().len(), 326);
        for (k, it) in items.as_object().unwrap() {
            assert_eq!(vals_of(it, &json!({})), rows[k]["vals"], "vals {k}");
            assert_eq!(
                vals_of(it, &json!({"stat":"45%","name":"가나다"})),
                rows[k]["vals_user"],
                "vals_user {k}"
            );
            let c = cards.iter().find(|c| code_of(c) == *k).unwrap();
            let (f, d) = values::polish(&it["fields"], Some(c)).unwrap();
            assert_eq!(json!([f, d]), rows[k]["polish"], "polish {k}");
        }
        let exported = build_export(&items, &[]).unwrap();
        for (_, file) in OUT {
            let want = read_text(tmp.path().join("export/data").join(file)).unwrap();
            same_bytes(
                &dump_lines(&exported[file]),
                &crate::guidance::update(file, &want),
                &format!("export {file}"),
            );
        }
        eprintln!(
            "herk HTML {count}개 · 카드 {}개 · 값 {}개 · export 2개 차이 0",
            cards.len(),
            items.as_object().unwrap().len() * 2
        );
    }
}
