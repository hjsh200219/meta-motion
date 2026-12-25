use super::*;
use std::{fs, process::Command};
pub(crate) fn baseline(dir: &Path) {
    for name in ["recommend", "motion", "hf", "animskills", "jev"] {
        let output = Command::new("git")
            .args(["show", &format!("161dcc9:skills/meta-motion/{name}.py")])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(output.status.success());
        fs::write(dir.join(format!("{name}.py")), output.stdout).unwrap();
    }
    fs::create_dir(dir.join("data")).unwrap();
    for name in [
        "motion.json",
        "prompt_motion.json",
        "hf_registry.json",
        "prompt_motion_ko.json",
        "hf_registry_ko.json",
        "anim_skills.json",
        "anim_herk_paper.json",
        "anim_herk_glow2.json",
    ] {
        fs::copy(
            crate::skill().join("data").join(name),
            dir.join("data").join(name),
        )
        .unwrap();
    }
}
#[test]
fn original_catalog_invariants() {
    let all = items();
    let count = |s: &str| all.iter().filter(|it| it["src"] == s).count();
    assert_eq!(
        (count("card"), count("pm"), count("hf"), count("as")),
        (152, 233, 444, 419)
    );
    let codes: HashSet<_> = all.iter().map(|it| it["code"].as_str().unwrap()).collect();
    assert_eq!(codes.len(), all.len());
    assert!(
        all.iter()
            .all(|it| it["how"] == format!("show {}", it["code"].as_str().unwrap()))
    );
    for ratio in ["세로", "가로"] {
        let pool: Vec<_> = all.iter().filter(|it| fits_ratio(it, ratio)).collect();
        assert!(pool.len() < all.len());
        assert_eq!(pool.iter().filter(|it| it["src"] == "card").count(), 152);
        assert_eq!(pool.iter().filter(|it| it["src"] == "pm").count(), 233);
    }
    let caption = all
        .iter()
        .find(|it| it["code"] == "caption-pill-karaoke")
        .unwrap();
    assert!(!fits_ratio(caption, "세로"));
    assert!(fits_ratio(caption, "가로"));
    let branded = all
        .iter()
        .find(|it| it["code"] == "instagram-follow")
        .unwrap();
    assert_eq!(branded["brand"], true);
    assert!(!pool_ok(branded, None, true));
    assert!(pool_ok(branded, None, false));
    let srcs = HashSet::from(["card".to_owned(), "hf".to_owned(), "pm".to_owned()]);
    assert!(
        all.iter()
            .filter(|it| it["src"] == "as")
            .all(|it| !pool_ok(it, Some(&srcs), true))
    );
    for it in all.iter().filter(|it| it["src"] == "as") {
        let card = crate::motion::everything()
            .iter()
            .find(|c| c["code"] == it["code"])
            .unwrap();
        let size = card["size"].as_array();
        let portrait = size.is_none_or(|s| s[0].as_u64().unwrap() <= s[1].as_u64().unwrap());
        let landscape = size.is_none_or(|s| s[0].as_u64().unwrap() >= s[1].as_u64().unwrap());
        assert_eq!(fits_ratio(it, "세로"), portrait, "{}", it["code"]);
        assert_eq!(fits_ratio(it, "가로"), landscape, "{}", it["code"]);
        assert!(fits_ratio(it, ""));
    }
    let sources: Vec<_> = (0..100)
        .map(|_| "card")
        .chain((0..300).map(|_| "hf"))
        .collect();
    assert!(
        chunks(&sources, MAX_OPTIONS)
            .iter()
            .all(|g| g.contains(&"card") && g.contains(&"hf"))
    );
}
#[test]
#[ignore = "Python 기준판과 로컬 HTTP 서버를 사용하는 차등 시험"]
fn jev_http_requests_and_recommendations_match() {
    let server = crate::narrate::test_http::Mock::new(|r| {
        let body: Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(r.headers["authorization"], "Bearer test-key-0123456789");
        assert_eq!(r.headers["user-agent"], jev::USER_AGENT);
        let mut answers = Map::new();
        for (k, q) in body["questions"].as_object().unwrap() {
            if q["type"] == "choice" {
                let mut keys: Vec<_> = q["criteria"].as_object().unwrap().keys().collect();
                keys.sort();
                answers.insert(k.clone(),json!({"type":"choice","probabilities":keys.iter().enumerate().map(|(i,c)|((*c).clone(),json!(1.0/(i+2)as f64))).collect::<Map<_,_>>()}));
            } else {
                answers.insert(
                    k.clone(),
                    json!({"type":"noul","noul":if k=="f1"{0.95}else{0.2}}),
                );
            }
        }
        (
            200,
            serde_json::to_vec(&json!({"answers":answers})).unwrap(),
        )
    });
    let dir = tempfile::tempdir().unwrap();
    baseline(dir.path());
    fs::write(
        dir.path().join("driver.py"),
        r#"import json,sys,io,contextlib
import recommend,jev
jev.API_URL=sys.argv[1]
oldask=jev.ask
jev.ask=lambda state,qs:oldask(state,qs,api_key='test-key-0123456789')
all=recommend.items()
sc=['인사','숫자 38%','끝']
corpus=[]
for ratio,crit in [('세로',''),('가로','항목은 하나씩 차례로 {keep}')]:
 pool=[it for it in all if recommend.fits_ratio(it,ratio)]
 row=recommend.recommend_scene(sc,1,pool,3,ratio,crit)
 recommend.run=lambda *args,**kwargs:[row]
 opts=['-']+(['-h'] if ratio=='가로' else [])
 sys.stdin=io.StringIO('대본')
 stdout=io.StringIO()
 with contextlib.redirect_stdout(stdout):recommend.main(opts)
 sys.stdin=io.StringIO('대본')
 jsonout=io.StringIO()
 with contextlib.redirect_stdout(jsonout):recommend.main(opts+['--json'])
 corpus.append({'ratio':ratio,'criteria':crit,'row':row,'stdout':stdout.getvalue(),'json':jsonout.getvalue()})
print(json.dumps(corpus,ensure_ascii=False))
"#,
    )
    .unwrap();
    let old = Command::new("python3")
        .arg(dir.path().join("driver.py"))
        .arg(&server.endpoint)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    assert!(
        old.status.success(),
        "{}",
        String::from_utf8_lossy(&old.stderr)
    );
    let expected: Vec<Value> = serde_json::from_slice(&old.stdout).unwrap();
    let old_requests = server.requests.lock().unwrap().clone();
    server.requests.lock().unwrap().clear();
    for case in &expected {
        let ratio = case["ratio"].as_str().unwrap();
        let pool: Vec<_> = items()
            .into_iter()
            .filter(|it| fits_ratio(it, ratio))
            .collect();
        let mut options = jev::AskOptions::new("test-key-0123456789", 10);
        options.endpoint = &server.endpoint;
        let result = recommend_scene_with(
            &["인사".into(), "숫자 38%".into(), "끝".into()],
            1,
            &pool,
            3,
            ratio,
            case["criteria"].as_str().unwrap(),
            |state, qs| Ok(jev::ask_with(state, qs, &options)?.answers),
        )
        .unwrap();
        assert_eq!(result, case["row"]);
        assert_eq!(
            render(std::slice::from_ref(&result), ratio),
            case["stdout"]
                .as_str()
                .unwrap()
                .replace("python3 motion.py ", "meta-motion ")
        );
        assert_eq!(
            format!("{}\n", crate::pretty(&json_result(&[result], ratio), 1)),
            case["json"].as_str().unwrap()
        );
    }
    let new_requests = server.requests.lock().unwrap();
    assert_eq!(old_requests.len(), new_requests.len());
    for (i, (old, new)) in old_requests.iter().zip(new_requests.iter()).enumerate() {
        assert_eq!(old.body, new.body, "요청 {i}");
    }
    eprintln!(
        "추천 차등 {}입력 · HTTP 요청 {}개 · 차이 0",
        expected.len(),
        new_requests.len()
    );
}
