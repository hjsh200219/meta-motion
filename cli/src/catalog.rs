use crate::motion::{self, s};
use serde_json::{Value, json};
use std::sync::OnceLock;
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn text(parts: Vec<&str>) -> String {
    parts
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
pub fn all() -> &'static [Value] {
    static V: OnceLock<Vec<Value>> = OnceLock::new();
    V.get_or_init(|| {
        let mut out=Vec::new();
        for c in motion::everything(){let id=s(&c["code"]);let src=c["src"].as_str().unwrap_or("card");let mut prov=json!({"source":"card","url":"https://nondev-thinking.web.app/motion/","creator":"한국경영교육연구소 AI ACADEMY","license":""});let mut size=Value::Null;let mut brand=false;let mut actions=json!(["show","fields","order","recommend"]);
            match src {
                "pm"=>{let e=motion::examples().iter().find(|e|s(&e["id"])==id).expect("example source");prov=json!({"source":"prompt-motion","url":e["url"],"creator":e["creator"],"license":"만든 사람 소유 — 참고만"});},
                "hf"=>{let it=array(&motion::registry()["items"]).iter().find(|e|s(&e["name"])==id).expect("registry source");prov=json!({"source":"hyperframes","url":format!("{}/{id}",s(&motion::registry()["source"])),"creator":"HeyGen","license":crate::hf::license_of(id)});if it["dimensions"].is_object(){size=json!([it["dimensions"]["width"],it["dimensions"]["height"]]);}brand=crate::hf::brand_of(id);actions.as_array_mut().unwrap().push(json!("add"));},
                "as"=>{let kit=&motion::animations()["kits"][s(&c["kit"])];prov=json!({"source":"animation-skills","url":motion::animation_url(id),"creator":kit["creator"],"license":kit["license"],"commit":kit["commit"]});size=c["size"].clone();},_=>{}
            }
            let mut parts=vec![id,s(&c["name"]),s(&c["en"]),s(&c["plain"]),s(&c["when"]),s(&c["cat"])];parts.extend(array(&c["inds"]).iter().map(s));parts.push(s(&prov["creator"]));let search=text(parts);
            out.push(json!({"id":id,"aliases":[],"kind":"motion","title":c["name"],"summary":c["plain"],"when":c["when"],"tags":c.get("inds").filter(|v|v.is_array()).cloned().unwrap_or(json!([])),"category":c["cat"],"actions":actions,"provenance":prov,"brand":brand,"size":size,"search":search,"src":src}));
        }
        let idx=crate::read_json(&crate::skill().join("data/cokac.json")).expect("technique catalog");
        for d in array(&idx["items"]){let mut parts=vec![s(&d["id"]),s(&d["title"]),s(&d["tech"]),s(&d["group"]),s(&d["scene"])];parts.extend(array(&d["points"]).iter().map(s));parts.extend(array(&d["libraries"]).iter().map(s));parts.push("기법");out.push(json!({"id":d["id"],"aliases":[d["number"].to_string()],"kind":"technique","title":d["title"],"summary":d["tech"],"when":d["scene"],"tags":d["libraries"],"category":d["group"],"actions":["show"],"brand":false,"size":null,"provenance":{"source":"cokacmotion","url":format!("{}/demos/{}",s(&idx["source"]),s(&d["id"])),"creator":"kstost","license":idx["license"],"commit":idx["commit"]},"search":text(parts)}));}
        if let Some(templates)=crate::fonts::templates().as_object(){for (id,t) in templates{out.push(json!({"id":id,"aliases":[],"kind":"theme","title":t["name"],"summary":t["color"],"when":t["criteria"],"tags":[t["tone"]],"category":t["tone"],"actions":["show","theme"],"brand":false,"size":null,"provenance":{"source":"templates","url":"","creator":"meta-motion","license":"","basis":t["source"]},"search":text(vec![id,s(&t["name"]),s(&t["color"]),s(&t["tone"]),s(&t["criteria"]),"템플릿 색 서체"])}));}}
        let mut seen=std::collections::HashSet::new();for i in &out{for key in std::iter::once(&i["id"]).chain(array(&i["aliases"])){assert!(seen.insert(s(key).to_owned()),"카탈로그 id 겹침: {}",s(key));}}
        out
    })
}
pub fn items(kind: Option<&str>) -> Vec<&'static Value> {
    all()
        .iter()
        .filter(|i| kind.is_none_or(|k| s(&i["kind"]) == k))
        .collect()
}
pub fn search(words: &[String], kind: Option<&str>) -> Vec<&'static Value> {
    let qs: Vec<_> = words.iter().map(|w| w.to_lowercase()).collect();
    items(kind)
        .into_iter()
        .filter(|i| qs.iter().all(|q| s(&i["search"]).contains(q)))
        .collect()
}
pub fn find(key: &str) -> Option<&'static Value> {
    all()
        .iter()
        .find(|i| s(&i["id"]) == key || array(&i["aliases"]).iter().any(|k| s(k) == key))
}
pub fn label(i: &Value) -> String {
    let p = &i["provenance"];
    let kind = match s(&i["kind"]) {
        "motion" => "모션",
        "technique" => "기법",
        "theme" => "템플릿",
        _ => "",
    };
    let source = match s(&p["source"]) {
        "card" => "요청 카드",
        "prompt-motion" => "실전 예시",
        "hyperframes" => "레지스트리",
        "animation-skills" => "애니메이션 스킬",
        "cokacmotion" => "기법",
        "templates" => "템플릿",
        _ => "",
    };
    let tail = match s(&p["source"]) {
        "prompt-motion" => format!(" · {}", s(&p["creator"])),
        "hyperframes" => format!(" · {}", s(&p["license"])),
        "animation-skills" => format!(" · {}", s(&p["license"]).split(' ').next().unwrap_or("")),
        _ => String::new(),
    };
    format!(
        "[{kind} · {source}{tail}{}]",
        if i["brand"] == json!(true) {
            " · ⚠브랜드 흉내"
        } else {
            ""
        }
    )
}
pub fn line(i: &Value) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}",
        s(&i["id"]),
        s(&i["title"]),
        s(&i["category"]),
        s(&i["summary"]).chars().take(70).collect::<String>(),
        label(i)
    )
}
