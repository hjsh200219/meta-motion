use super::*;
use crate::guidance;

#[test]
fn optional_fallback_and_comparison_inputs() {
    assert_eq!(compose("[[막대 {c}||회색]]", |_| None), "회색");
    assert_eq!(num(-0.0), "0");
    assert_eq!(num(0.000001), "1e-06");
    let mix_args = ["-v".into(), "--color".into(), "민트".into(), "deep".into()];
    let parsed = parse_args(&mix_args);
    assert_eq!(parsed.args, vec!["deep"]);
    assert_eq!(parsed.opt["ratio"], "세로");
    assert!(
        render("show", &["F07".into()])
            .unwrap()
            .contains("· 1~1.7초:")
    );
    assert!(
        render("show", &["imthatcarlos-e04bfe".into()])
            .unwrap()
            .contains("· 0:54~1:00:")
    );
    assert_eq!(
        compose("[[막대 {c}||회색]]", |_| Some("빨강".into())),
        "막대 빨강"
    );
    let c = card("ml-stat-duel").unwrap();
    let vals =
        serde_json::from_value::<Map<String, Value>>(json!({"leftValue":".5", "rightValue":"1"}))
            .unwrap();
    assert_eq!(
        card_resolver(c, &vals, &Map::new(), "operator"),
        Some("<".into())
    );
    assert!(
        render("show", &["tg-handwriting".into(), "dur=1초".into()])
            .unwrap()
            .contains("최소 길이로 잡음")
    );
}

#[test]
fn catalog_contracts_and_animation_metadata() {
    let items = crate::catalog::all();
    assert_eq!(everything().len(), 1248);
    assert_eq!(animations()["items"].as_object().unwrap().len(), 419);
    assert_eq!(animations()["kits"].as_object().unwrap().len(), 9);
    assert_eq!(items.len(), 1248 + 166 + 18);
    for key in [
        "id",
        "aliases",
        "kind",
        "title",
        "summary",
        "when",
        "tags",
        "category",
        "actions",
        "provenance",
        "brand",
        "size",
        "search",
    ] {
        assert!(items.iter().all(|i| i.get(key).is_some()), "{key}");
    }
    assert_eq!(
        crate::catalog::find("12").unwrap()["id"],
        "12-stable-fluids"
    );
    assert_eq!(
        crate::catalog::find("caret-swap").unwrap()["provenance"]["license"],
        "MIT AND OFL-1.1"
    );
    assert_eq!(
        crate::catalog::find("instagram-follow").unwrap()["brand"],
        true
    );
    assert_eq!(
        crate::catalog::find("caption-pill-karaoke").unwrap()["brand"],
        false
    );
    assert!(credit(card("caret-swap").unwrap()).contains("MIT AND OFL-1.1"));
    assert!(credit(card("instagram-follow").unwrap()).contains("브랜드 흉내"));
    assert!(location(card("instagram-follow").unwrap()).contains("브랜드 흉내"));
    assert_eq!(
        crate::catalog::search(&["남색".into(), "라임".into()], Some("theme"))
            .iter()
            .map(|i| s(&i["id"]))
            .collect::<Vec<_>>(),
        vec!["navy-lime"]
    );
    for (code, c) in animations()["items"].as_object().unwrap() {
        let item = crate::catalog::find(code).unwrap();
        let kit = &animations()["kits"][s(&c["kit"])];
        assert_eq!(item["provenance"]["commit"], kit["commit"]);
        assert_eq!(item["provenance"]["license"], kit["license"]);
        assert_eq!(item["size"], c["size"]);
        assert!(animation_url(code).starts_with(s(&kit["source"])));
        assert!(animation_url(code).contains(&s(&kit["commit"])[..7]));
        assert!(card(code).is_ok());
    }
}

#[test]
#[ignore = "requires baseline Git history and Python"]
fn baseline_all_card_outputs() {
    use std::{fs, process::Command};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    std::fs::create_dir_all(root.join(".port")).unwrap();
    let temp = tempfile::tempdir_in(root.join(".port")).unwrap();
    let old = temp.path().join("skills/meta-motion");
    fs::create_dir_all(&old).unwrap();
    let list = Command::new("git")
        .args(["ls-tree", "--name-only", "161dcc9:skills/meta-motion"])
        .current_dir(root)
        .output()
        .unwrap();
    for name in String::from_utf8(list.stdout)
        .unwrap()
        .lines()
        .filter(|n| n.ends_with(".py") && !n.starts_with("test_"))
    {
        let output = Command::new("git")
            .args(["show", &format!("161dcc9:skills/meta-motion/{name}")])
            .current_dir(root)
            .output()
            .unwrap();
        assert!(output.status.success());
        fs::write(old.join(name), output.stdout).unwrap();
    }
    guidance::restore_inputs(&crate::skill(), &old);
    let py = r#"
import contextlib,io,json,sys
sys.path.insert(0,sys.argv[1])
import motion,catalog
cases=[]
for c in motion.everything():
 for cmd,extra in [('show',[]),('show',['--simple']),('fields',[])]: cases.append([cmd,c['code'],*extra])
 # Exercise optional omission, multiline preservation, duration scaling, and explicit global values.
 vals=[f['k']+'=' for f in c['fields'] if f['opt']]
 cases.append(['show',c['code'],*vals,'-v','--color','민트와 흰색'])
 cases.append(['show',c['code'],*[f['k']+'='+str(f['ex']) for f in c['fields']],'--tool','codex'])
for e in motion.EXAMPLES:cases.append(['example',e['id']])
for tid in __import__('fonts').TEMPLATES:
 cases.extend([['show',tid],['theme',tid],['show','I02','--template',tid],['show','I02','--template',tid,'--color','사용자 색'],['show',tid,'--mix','mix-deep-042']])
for cmd,rest in [('list',[]),('list',['--cards']),('list',['자막']),('search',['잉크']),('search',['남색','라임']),('search',['--kind','theme','라임']),('search',['--cards','로고']),('search',['zz-unknown']),('examples',[]),('examples',['chart']),('examples',['zz-unknown']),('order',['T01','I02','-v','--file','a.mp4']),('theme',[])]:cases.append([cmd,*rest])
for rest in [['tg-handwriting','dur=1초'],['tg-handwriting','dur=20초'],['tg-handwriting','--simple','text=오늘도 감사합니다'],['ml-stat-duel','leftValue=.5','rightValue=1'],['ml-stat-duel','leftValue=80','rightValue=90','operator=>'],['ml-line-chart-draw','labels=1월','values=3'],['ml-line-chart-draw','labels=1월,2월','values=120,미정'],['ml-bar-chart-grow','labels=가,나,다,라,마'],['dg-code-walkthrough','code=    들여쓴 첫 줄\n둘째 줄']]:cases.append(['show',*rest])
rows=[]
for args in cases:
 out,err=io.StringIO(),io.StringIO();code=0
 with contextlib.redirect_stdout(out),contextlib.redirect_stderr(err):
  try:motion.main(args)
  except SystemExit as e:code=e.code if isinstance(e.code,int) else 1;err.write(str(e.code)+'\n' if not isinstance(e.code,int) else '')
 rows.append([args,code,out.getvalue(),err.getvalue()])
print(json.dumps({'rows':rows,'catalog':catalog.items()},ensure_ascii=False))
"#;
    let python = std::env::var("META_MOTION_BASELINE_PYTHON").unwrap_or_else(|_| "python3".into());
    let output = Command::new(python)
        .args(["-c", py, &old.to_string_lossy()])
        .current_dir(root)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let baseline: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(baseline["rows"].as_array().unwrap().len(), 6585);
    let mut differences = Vec::new();
    let normalize = |v: &str| {
        v.replace("python3 motion.py ", "meta-motion ")
            .replace("python3 animskills.py ", "meta-motion dev animskills ")
            .replace("python3 build_herk.py ", "meta-motion dev build_herk ")
            .replace(
                old.to_string_lossy().as_ref(),
                crate::skill().to_string_lossy().as_ref(),
            )
    };
    for row in baseline["rows"].as_array().unwrap() {
        let args: Vec<String> = row[0]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| s(a).to_owned())
            .collect();
        let got = render(&args[0], &args[1..]);
        match got {
            Ok(got) => {
                if row[1] != 0 || got != normalize(s(&row[2])) {
                    differences.push(format!(
                        "{args:?}\n{}",
                        first_difference(&normalize(s(&row[2])), &got)
                    ));
                }
            }
            Err(err) => {
                let stderr = format!("{err}\n");
                if row[1] != 1 || !s(&row[2]).is_empty() || stderr != normalize(s(&row[3])) {
                    differences.push(format!(
                        "{args:?}: exit 1, stderr {stderr:?}, baseline exit {}, stderr {:?}",
                        row[1],
                        s(&row[3])
                    ));
                }
            }
        }
    }
    let old_catalog = baseline["catalog"].as_array().unwrap();
    assert_eq!(crate::catalog::all().len(), old_catalog.len());
    for (actual, expected) in crate::catalog::all().iter().zip(old_catalog) {
        assert_eq!(actual, expected, "catalog {}", s(&expected["id"]));
    }
    let count = baseline["rows"].as_array().unwrap().len();
    eprintln!(
        "motion differential {count} inputs, {} differences",
        differences.len()
    );
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
fn first_difference(expected: &str, actual: &str) -> String {
    let index = expected
        .chars()
        .zip(actual.chars())
        .position(|(a, b)| a != b)
        .unwrap_or(expected.chars().count().min(actual.chars().count()));
    format!(
        "char {index}, expected {:?}, got {:?}",
        expected
            .chars()
            .skip(index.saturating_sub(30))
            .take(120)
            .collect::<String>(),
        actual
            .chars()
            .skip(index.saturating_sub(30))
            .take(120)
            .collect::<String>()
    )
}

#[test]
fn animation_card_invariants() {
    let cats: std::collections::HashSet<_> = cards().iter().map(|c| s(&c["cat"])).collect();
    let prefixes = [
        ("herk-edit-kit", "hk-"),
        ("claude-animation-skills", "as-"),
        ("reelforge", "rf-"),
        ("hyperframes-motion-library", "ml-"),
        ("tegaki", "tg-"),
        ("animated-diagrams-skill", "dg-"),
        ("saas-motion-kit", "tr-"),
        ("huashu-design", "hs-"),
        ("product-launch-motion", "pl-"),
    ];
    let names = re("(?i)netflix|apple|zach|zack|vox|kallaway|cheerful");
    let key = re("^[A-Za-z][A-Za-z0-9_]*$");
    for (name, k) in animations()["kits"].as_object().unwrap() {
        assert!(s(&k["source"]).starts_with("https://github.com/"), "{name}");
        assert_eq!(s(&k["commit"]).len(), 40, "{name}");
        assert!(
            s(&k["license"]).starts_with("MIT") || s(&k["license"]).starts_with("Apache-2.0"),
            "{name}"
        );
        assert!(!s(&k["creator"]).is_empty());
    }
    for (code, c) in animations()["items"].as_object().unwrap() {
        let prefix = prefixes
            .iter()
            .find(|(kit, _)| *kit == s(&c["kit"]))
            .unwrap()
            .1;
        assert!(code.starts_with(prefix), "{code}");
        assert!(cats.contains(s(&c["cat"])), "{code}");
        for field in ["tpl", "fields", "plain", "when", "len", "path"] {
            assert!(truth(&c[field]), "{code}.{field}");
        }
        assert!(!array(&c["dx"]["beats"]).is_empty(), "{code}");
        if !c["size"].is_null() {
            assert_eq!(array(&c["size"]).len(), 2);
            assert!(array(&c["size"]).iter().all(|v| v.is_i64()));
        }
        for f in array(&c["fields"]) {
            assert!(key.is_match(s(&f["k"])));
            assert!(!["ratio", "color", "file", "tool"].contains(&s(&f["k"])));
        }
        assert_eq!(
            crate::skill()
                .join(format!("data/as_thumb/{code}.jpg"))
                .exists(),
            truth(&c["thumb"]),
            "{code}"
        );
        assert!(!names.is_match(s(&c["name"])), "{code}");
        let base = c["dx"]["base"].as_f64().unwrap_or(0.0);
        if base != 0.0 {
            for b in array(&c["dx"]["beats"]) {
                let t0 = b["t0"].as_f64().unwrap();
                let t1 = b["t1"].as_f64().unwrap();
                assert!(t0 < 0.0 || (t0 <= t1 && t1 <= base + 0.01), "{code}");
                assert_eq!(t0 < 0.0, truth(&b["label"]), "{code}");
            }
        }
        if !code.starts_with("hk-") && truth(&c["dx"]["look"]) {
            for f in array(&c["fields"]) {
                if ["accent_color", "background", "palette", "scheme"].contains(&s(&f["k"])) {
                    assert!(s(&c["dx"]["look"]).contains(&format!("{{{}}}", s(&f["k"]))));
                    assert!(!truth(&f["opt"]));
                }
            }
        }
        assert!(!code.starts_with("oa-"));
    }
    let hw = &animations()["items"]["tg-handwriting"];
    assert_eq!(auto_len(hw, &Map::new()), Some(7.7));
    let vals = serde_json::from_value(json!({"text":"오늘도 감사합니다"})).unwrap();
    assert_eq!(auto_len(hw, &vals), Some(9.1));
    assert!(hw["dx"]["auto"]["t"].as_object().unwrap().len() > 700);
    let originals = [
        "as-graph",
        "as-map-route",
        "as-breakdown",
        "as-line-art",
        "as-stick-figure",
        "as-3d-cartoon",
    ];
    for code in originals {
        let c = &animations()["items"][code];
        assert_eq!(c["kit"], "claude-animation-skills");
        assert_eq!(c["size"], json!([1080, 1920]));
        assert!(credit(card(code).unwrap()).contains("[원본 스킬]"));
    }
    assert!(!credit(card("as-stick-figure").unwrap()).is_empty());
    assert!(
        !detail(
            "",
            card("as-stick-figure").unwrap(),
            &Map::new(),
            &Map::new()
        )
        .contains("내레이션·음악·효과음 없음")
    );
    assert!(
        detail("", card("as-graph").unwrap(), &Map::new(), &Map::new())
            .contains("내레이션·음악·효과음 없음")
    );
}
