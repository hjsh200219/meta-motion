use super::*;
#[test]
#[ignore = "Python 기준판으로 자료 집합·심판 요청·지표를 대조하는 시험"]
fn dataset_judging_and_report_match() {
    let dir = tempfile::tempdir().unwrap();
    crate::recommend::differential::baseline(dir.path());
    let source = Command::new("git")
        .args(["show", "161dcc9:skills/meta-motion/eval_recommend.py"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(source.status.success());
    fs::write(dir.path().join("eval_recommend.py"), source.stdout).unwrap();
    let ig = dir.path().join("instagram");
    fs::create_dir_all(ig.join("cards")).unwrap();
    let mut published = Vec::new();
    for i in 0..12 {
        let slug = format!("demo-{i:02}");
        published.push(json!({"slug":slug}));
        let cards = json!({"cards":[{"marker":"시작","headline":format!("주제 {i}<br>소개"),"value":30,"unit":"%","items":["첫째","둘째"]},{"title":"마무리","caption":"다음 편"}]});
        fs::write(
            ig.join("cards").join(format!("{slug}.json")),
            serde_json::to_vec(&cards).unwrap(),
        )
        .unwrap();
    }
    fs::write(
        ig.join("published-instagram.json"),
        serde_json::to_vec(&published).unwrap(),
    )
    .unwrap();
    let set_path = dir.path().join("set.json");
    let judge_path = dir.path().join("judge.json");
    let run_path = dir.path().join("run.json");
    let rows = json!({"ratio":"세로","pool":100,"criteria":true,"rows":[{"slug":"demo-01","i":0,"sec":1.25,"picks":[{"code":"T03","fit":0.4,"p":0.5},{"code":"caption-pill-karaoke","fit":0.8,"p":0.3},{"code":"I02","fit":0.2,"p":0.1}]},{"slug":"demo-01","i":1,"sec":2.75,"picks":[{"code":"I02","fit":0.9,"p":0.5},{"code":"T03","fit":0.8,"p":0.3}]},{"slug":"demo-04","i":0,"sec":1.0,"picks":[]},{"slug":"demo-07","i":0,"sec":1.0,"picks":[{"code":"T03","fit":0.5,"p":0.5}]}]});
    fs::write(&run_path, crate::pretty(&rows, 1)).unwrap();
    fs::write(dir.path().join("driver.py"),r#"import json,sys,io,contextlib,re,types
from pathlib import Path
import eval_recommend as e
root=Path(sys.argv[1]);tasks=[]
e.make_set(root/'instagram',root/'set.json',4,1)
(root/'judge.json').write_text(json.dumps({'demo-01#0':{'I02':3}}))
def fake(args,input,**kwargs):
 tasks.append(input)
 batch=json.loads(input.split('<data>\n')[1].split('\n</data>')[0])
 return types.SimpleNamespace(returncode=0,stderr='',stdout='```json\n'+json.dumps([{'sid':s['sid'],'scores':{c['code']:4 for c in s['candidates']}} for s in batch])+'\n```')
e.subprocess.run=fake
e.judge(root/'set.json',root/'judge.json',[root/'run.json'],'핵심을 순서대로 {유지}')
f=io.StringIO()
with contextlib.redirect_stdout(f):e.report(root/'judge.json',[root/'run.json'])
(root/'report.txt').write_text(f.getvalue())
(root/'tasks.json').write_text(json.dumps(tasks,ensure_ascii=False))
e.recommend.recommend_scene=lambda sc,i,pool,top,ratio,criteria:{'scene':sc[i],'picks':[{'code':'T03','p':0.6,'fit':0.8}]}
e.run(root/'set.json',root/'generated-run.json',criteria='기준',srcs={'card','pm'},no_brand=True)
"#).unwrap();
    let old = Command::new("python3")
        .arg(dir.path().join("driver.py"))
        .arg(dir.path())
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    assert!(
        old.status.success(),
        "{}",
        String::from_utf8_lossy(&old.stderr)
    );
    let expected_set = fs::read(&set_path).unwrap();
    let expected_judge = fs::read(&judge_path).unwrap();
    let expected_report = fs::read_to_string(dir.path().join("report.txt")).unwrap();
    let expected_tasks: Vec<String> = crate::read_json(&dir.path().join("tasks.json"))
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().into())
        .collect();
    make_set(&ig, &set_path, 4, 1, None).unwrap();
    assert_eq!(fs::read(&set_path).unwrap(), expected_set);
    fs::write(&judge_path, r#"{"demo-01#0":{"I02":3}}"#).unwrap();
    let tasks = std::sync::Mutex::new(Vec::new());
    let count=judge_with(&set_path,&judge_path,std::slice::from_ref(&run_path),"핵심을 순서대로 {유지}",|task|{
        tasks.lock().unwrap().push(task.to_owned());let body=task.split("<data>\n").nth(1).unwrap().split("\n</data>").next().unwrap();let batch:Value=serde_json::from_str(body).unwrap();Ok(json!(batch.as_array().unwrap().iter().map(|s|json!({"sid":s["sid"],"scores":s["candidates"].as_array().unwrap().iter().map(|c|(c["code"].as_str().unwrap().to_owned(),json!(4))).collect::<serde_json::Map<_,_>>()})).collect::<Vec<_>>()))
    }).unwrap();
    assert_eq!(fs::read(&judge_path).unwrap(), expected_judge);
    assert_eq!(*tasks.lock().unwrap(), expected_tasks);
    assert_eq!(
        report(&crate::read_json(&judge_path).unwrap(), &[(run_path, rows)]).unwrap(),
        expected_report
    );
    let generated_path = dir.path().join("generated-run.json");
    let mut expected_run = crate::read_json(&generated_path).unwrap();
    let mut actual_run = run_set_with(
        &set_path,
        &generated_path,
        "세로",
        "기준",
        Some(&HashSet::from(["card".into(), "pm".into()])),
        true,
        |sc, i, pool, ratio, criteria| {
            assert!(!sc[i].is_empty());
            assert_eq!(ratio, "세로");
            assert_eq!(criteria, "기준");
            assert!(pool.iter().all(|p| p["src"] == "card" || p["src"] == "pm"));
            Ok(json!({"scene":sc[i],"picks":[{"code":"T03","p":0.6,"fit":0.8}]}))
        },
    )
    .unwrap();
    for run in [&mut expected_run, &mut actual_run] {
        for row in run["rows"].as_array_mut().unwrap() {
            row.as_object_mut().unwrap().remove("sec");
        }
    }
    assert_eq!(
        crate::pretty(&actual_run, 1),
        crate::pretty(&expected_run, 1)
    );
    eprintln!("추천 평가 차등 4편 8장면 · 심판 {count}장면 · 집합/요청/점수/지표 차이 0");
}
