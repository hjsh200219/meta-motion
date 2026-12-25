use super::*;
#[test]
fn templates_and_fonts_keep_contrast_and_licenses() {
    let ts = templates().as_object().unwrap();
    assert_eq!(ts.len(), 18);
    let mut faces = HashSet::new();
    for (id, t) in ts {
        let under = ["chip", "stroke", "band"]
            .iter()
            .find_map(|k| t[k].as_str())
            .unwrap();
        assert!(contrast(s(&t["text"]), under) >= 7., "{id}");
        assert!(contrast(s(&t["accent"]), under) >= 4.5, "{id}");
        assert!(
            contrast(s(&t["on_accent"]), s(&t["accent_shape"])) >= 3.,
            "{id}"
        );
        if t["photo"] != true {
            assert!(contrast(s(&t["sub"]), s(&t["bg"])) >= 4.5, "{id}")
        } else {
            assert!(t["stroke"].is_string())
        }
        assert!(!["gasoek-one", "black-han-sans", "nanum-brush"].contains(&s(&t["caption_font"])));
        faces.insert(s(&t["font"]));
        assert_eq!(t.as_object().unwrap().len(), 18);
    }
    assert!(faces.len() >= 10);
    for f in catalog().as_object().unwrap().values() {
        let file = s(&f["file"]);
        assert!(font_dir().join(file).exists());
        assert!(
            font_dir()
                .join(format!("OFL-{}.txt", file.split('-').next().unwrap()))
                .exists()
        );
    }
}
#[test]
fn template_priority_and_thresholds() {
    let c = |id, j, p, t, e: &[&str], ser, sim| choose_template(id, j, p, t, e, ser, sim).unwrap();
    assert_eq!(
        c(
            Some("white-red"),
            Some("navy-lime"),
            0.99,
            "info",
            &[],
            None,
            None
        ),
        ("white-red".into(), "user".into())
    );
    assert_eq!(
        c(None, Some("navy-lime"), 0.6, "info", &[], None, None),
        ("navy-lime".into(), "jev".into())
    );
    assert_eq!(
        c(None, Some("navy-lime"), 0.59, "info", &[], None, None),
        ("light-teal".into(), "low-confidence".into())
    );
    assert_eq!(
        c(
            None,
            Some("navy-lime"),
            0.3,
            "info",
            &["light-teal"],
            None,
            None
        ),
        ("navy-lime".into(), "jev".into())
    );
    assert_eq!(
        c(None, None, 0., "casual", &[], None, None),
        ("yellow-black".into(), "tone-default".into())
    );
    assert_eq!(
        c(
            None,
            Some("navy-lime"),
            0.99,
            "info",
            &[],
            Some(("series-1", "black-red")),
            None
        ),
        ("black-red".into(), "series:series-1".into())
    );
    assert_eq!(
        c(
            None,
            Some("navy-lime"),
            0.99,
            "info",
            &[],
            None,
            Some(("past", "white-red", 0.6))
        ),
        ("white-red".into(), "similar:past".into())
    );
    assert_eq!(
        c(
            None,
            Some("navy-lime"),
            0.99,
            "info",
            &[],
            None,
            Some(("past", "white-red", 0.59))
        ),
        ("navy-lime".into(), "jev".into())
    );
    assert_eq!(
        c(
            None,
            Some("navy-lime"),
            0.99,
            "info",
            &["black-red"],
            Some(("a", "black-red")),
            None
        ),
        ("navy-lime".into(), "jev".into())
    );
    let all: Vec<_> = templates()
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert!(choose_template(None, None, 0., "info", &all, None, None).is_err());
}
#[test]
fn keyword_tones_match_nonoverlapping_counts() {
    assert_eq!(judge_tone("신고 절차와 수수료 안내").0, "info");
    assert_eq!(judge_tone("신나 할인 이벤트 축제!").0, "casual");
    assert_eq!(judge_tone("사랑 추억 따뜻 마음").0, "emotional");
    assert_eq!(judge_tone("귀여 친구 강아지 간식").0, "playful");
    assert_eq!(judge_tone("새 문장").0, "info");
    assert_eq!(judge_tone("법 할인").0, "info");
}
#[test]
fn all_color_mixes_keep_contract() {
    let all = mixes().unwrap();
    let ms = all["mixes"].as_array().unwrap();
    assert_eq!(ms.len(), 637);
    assert_eq!(ms.iter().filter(|m| picked(&m["pick"])).count(), 48);
    let usable: Vec<_> = ms.iter().filter(|m| mix_usable(m)).collect();
    assert!(usable.len() > 400);
    assert_eq!(
        usable
            .iter()
            .map(|m| s(&m["mood"]))
            .collect::<HashSet<_>>()
            .len(),
        7
    );
    for m in usable {
        let t = mix_tokens(m);
        assert_eq!(t["bg"], m["colors"][0]);
        assert!(contrast(s(&t["text"]), s(&t["bg"])) >= 7.);
        assert!(contrast(s(&t["accent"]), s(&t["bg"])) >= 4.5);
        assert!(contrast(s(&t["sub"]), s(&t["bg"])) >= 4.5);
        assert!(contrast(s(&t["on_accent"]), s(&t["accent_shape"])) >= 4.5);
    }
}
#[test]
fn resolved_theme_and_mix_priority() {
    let base = resolve_theme("navy-lime", None, None).unwrap();
    let th = resolve_theme("navy-lime", None, Some("mix-deep-042")).unwrap();
    assert_eq!(base["title_font"], th["title_font"]);
    assert!(base.get("mix").is_none());
    assert_eq!(th["tokens"]["bg"], "#0B3B3C");
    assert_eq!(th["tokens"]["accent_shape"], "#FF6A2B");
    assert!(s(&th["color"]).contains("주황"));
    assert_eq!(
        resolve_theme("navy-lime+mix-deep-042", None, None).unwrap(),
        th
    );
    assert_eq!(
        resolve_theme("navy-lime", Some("빨강과 흰색"), Some("mix-deep-042")).unwrap()["color"],
        "빨강과 흰색"
    );
    assert!(resolve_theme("photo-cyan-quiz", None, Some("mix-deep-042")).is_err());
    assert!(resolve_theme("navy-lime", None, Some("mix-없음")).is_err());
}
#[test]
fn history_deduplicates_and_limits() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("history.jsonl");
    assert!(load_history(Some(&path), 200).unwrap().is_empty());
    let opts = history::RecordOptions {
        title: "제목",
        series: Some("daily"),
        font: None,
        caption_font: None,
        published: None,
        path: Some(&path),
        mix: None,
    };
    record("daily-1", "black-red", "오늘   소식\n첫째", &opts).unwrap();
    record("other-1", "white-red", "새 글", &opts).unwrap();
    record("daily-1", "navy-lime", "다시 렌더", &opts).unwrap();
    let h = load_history(Some(&path), 200).unwrap();
    assert_eq!(
        h.iter().map(|h| s(&h["slug"])).collect::<Vec<_>>(),
        ["other-1", "daily-1"]
    );
    assert_eq!(h[1]["template"], "navy-lime");
    assert_eq!(load_history(Some(&path), 1).unwrap().len(), 1);
}
#[test]
fn similar_choices_bound_characters_and_series() {
    let h:Vec<_>=(0..200).map(|i|json!({"slug":format!("s{i}"),"title":format!("제목{i}"),"summary":"가".repeat(400),"series":if i%2==1{Some("recipe")}else{None}})).collect();
    let choices = similar_options(&h, 12000, 160);
    let c = choices.as_object().unwrap();
    assert!(c.values().map(|v| s(v).chars().count()).sum::<usize>() <= 12000);
    assert_eq!(c.keys().next_back().unwrap(), "s199");
    assert!(c.contains_key("s198"));
    assert_eq!(
        c.keys()
            .filter(|k| k[1..].parse::<usize>().unwrap() % 2 == 1)
            .collect::<Vec<_>>(),
        ["s199"]
    );
}
#[test]
fn color_mix_selection_is_deterministic_and_avoids_recent() {
    let a = choose_mixes("ink", "신고 절차와 수수료 안내", &[], 3).unwrap();
    assert_eq!(a.len(), 3);
    assert_eq!(
        a,
        choose_mixes("ink", "신고 절차와 수수료 안내", &[], 3).unwrap()
    );
    let b = choose_mixes("ink", "신고 절차와 수수료 안내", &[json!({"mix":a[0]})], 3).unwrap();
    assert_ne!(a[0], b[0]);
}
#[test]
#[ignore = "requires baseline Git history and Python 3"]
fn font_tokens_differential() {
    let script = r#"import json, subprocess, sys
ns={'__file__':sys.argv[1]}
exec(subprocess.check_output(['git','show','161dcc9:skills/meta-motion/fonts.py']),ns)
ms=ns['load_mixes']()
plain=[ns['resolve_theme'](k) for k in ns['TEMPLATES']]
ids=[k for k,t in ns['TEMPLATES'].items() if not t['photo']]
combo=[ns['resolve_theme'](ids[i%len(ids)],mix=k) for i,k in enumerate(ms)]
tokens=[ns['mix_tokens'](m) for m in ms.values()]
choices={m:ns['choose_mixes'](m,'신고 절차와 수수료 안내',[]) for m in ns['MIX_MOOD']}
print(json.dumps({'plain':plain,'combo':combo,'tokens':tokens,'choices':choices},ensure_ascii=False))
"#;
    let r = std::process::Command::new("python3")
        .args(["-c", script])
        .arg(crate::skill().join("fonts.py"))
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let expected: Value = serde_json::from_slice(&r.stdout).unwrap();
    let plain: Vec<_> = templates()
        .as_object()
        .unwrap()
        .keys()
        .map(|k| resolve_theme(k, None, None).unwrap())
        .collect();
    let ids: Vec<_> = templates()
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, t)| t["photo"] != true)
        .map(|(id, _)| id)
        .collect();
    let ms = mixes().unwrap();
    let ms = ms["mixes"].as_array().unwrap();
    let combo: Vec<_> = ms
        .iter()
        .enumerate()
        .map(|(i, m)| resolve_theme(ids[i % ids.len()], None, Some(s(&m["id"]))).unwrap())
        .collect();
    let tokens: Vec<_> = ms.iter().map(mix_tokens).collect();
    let choices: Map<_, _> = data()["MIX_MOOD"]
        .as_object()
        .unwrap()
        .keys()
        .map(|m| {
            (
                m.clone(),
                json!(choose_mixes(m, "신고 절차와 수수료 안내", &[], 3).unwrap()),
            )
        })
        .collect();
    assert_eq!(json!(plain), expected["plain"]);
    assert_eq!(json!(combo), expected["combo"]);
    assert_eq!(json!(tokens), expected["tokens"]);
    assert_eq!(Value::Object(choices), expected["choices"]);
    println!(
        "fonts differential: 18 plain + 637 combined themes + 637 color token sets + 7 ranked choices, differences 0"
    );
}
#[test]
fn rust_font_subsets_keep_requested_unicode_and_variations() {
    use write_fonts::read::{FontRef, TableProvider};
    let temp = tempfile::tempdir().unwrap();
    let text = "한글 가나다 각낙힣 0123456789.,:;!?()[]-~·•✓%/+& ABC abc";
    let names: BTreeSet<_> = catalog()
        .as_object()
        .unwrap()
        .values()
        .map(|f| s(&f["file"]))
        .collect();
    let mut count = 0;
    for name in names {
        let source = font_dir().join(name);
        if fs::metadata(&source).unwrap().len() <= install::INLINE_LIMIT {
            continue;
        }
        count += 1;
        let dest = temp.path().join(name);
        install::subset_font(&source, &dest, text).unwrap();
        let input = fs::read(source).unwrap();
        let output = fs::read(dest).unwrap();
        let before = FontRef::new(&input).unwrap();
        let after = FontRef::new(&output).unwrap();
        let a = before.cmap().unwrap();
        let a = a.best_subtable().unwrap().2;
        let b = after.cmap().unwrap();
        let b = b.best_subtable().unwrap().2;
        for c in text.chars().chain(install::SUBSET_BASE.chars()) {
            assert_eq!(
                a.map_codepoint(c).is_some(),
                b.map_codepoint(c).is_some(),
                "{name}: {c}"
            );
        }
        assert_eq!(before.fvar().is_ok(), after.fvar().is_ok(), "{name}");
        assert!(output.len() < input.len(), "{name}");
    }
    assert_eq!(count, 11);
}
#[test]
#[ignore = "requires baseline Git history, Python 3, fontTools and hb-shape"]
fn font_subset_differential() {
    let temp = tempfile::tempdir().unwrap();
    let text = "한글 가나다 각낙힣 0123456789.,:;!?()[]-~·•✓%/+& ABC abc";
    let names: BTreeSet<_> = catalog()
        .as_object()
        .unwrap()
        .values()
        .map(|f| s(&f["file"]))
        .collect();
    let mut names_out = vec![];
    for name in names {
        let source = font_dir().join(name);
        if fs::metadata(&source).unwrap().len() <= install::INLINE_LIMIT {
            continue;
        }
        install::subset_font(&source, &temp.path().join(name), text).unwrap();
        names_out.push(name);
    }
    let script = r#"import io,json,pathlib,subprocess,sys
from fontTools.ttLib import TTFont
ns={'__file__':sys.argv[1]};exec(subprocess.check_output(['git','show','161dcc9:skills/meta-motion/fonts.py']),ns)
root=pathlib.Path(sys.argv[2]);names=json.loads(sys.argv[3]);text=sys.argv[4]
def signature(p):
 f=TTFont(p)
 cmap=f.getBestCmap()
 layout={k:sorted(set(r.FeatureTag for r in f[k].table.FeatureList.FeatureRecord)) for k in ['GSUB','GPOS'] if k in f and f[k].table.FeatureList}
 # Glyph names may differ after renumbering. Compare codepoint advances and outline paths.
 from fontTools.pens.recordingPen import DecomposingRecordingPen
 gs=f.getGlyphSet();glyphs={}
 for cp,n in cmap.items():
  pen=DecomposingRecordingPen(gs);gs[n].draw(pen)
  glyphs[cp]=(f['hmtx'][n],pen.value)
 return {'cmap':set(cmap),'layout':layout,'glyphs':glyphs,'axes':[(a.axisTag,a.minValue,a.defaultValue,a.maxValue) for a in f['fvar'].axes] if 'fvar' in f else []}
shape_cases=0
shape_bad=[]
def shape_signature(path,f,word,language,features,variations):
 global shape_cases
 args=['hb-shape','--output-format=json','--no-glyph-names','--language='+language,'--features='+features]
 if variations:args.append('--variations='+variations)
 shaped=json.loads(subprocess.check_output(args+[str(path),word]))
 gs=f.getGlyphSet();out=[]
 from fontTools.pens.recordingPen import DecomposingRecordingPen
 for rec in shaped:
  glyph=f.getGlyphName(rec.pop('g'));pen=DecomposingRecordingPen(gs);gs[glyph].draw(pen)
  out.append((rec,pen.value))
 return out
bad=[];candidate=[]
for name in names:
 old=root/('old-'+name);ns['subset_font'](str(pathlib.Path(ns['FONT_DIR'])/name),str(old),text)
 a,b=signature(old),signature(root/name)
 diff=[k for k in a if a[k]!=b[k]]
 if diff:bad.append((name,diff))
 c=signature(root/name)
 diff=[k for k in a if a[k]!=c[k]]
 if diff:candidate.append({'font':name,'differences':diff,'fontTools':a['layout'],'skera':c['layout']})
 of=TTFont(old);rf=TTFont(root/name)
 tags=sorted(set(tag for values in a['layout'].values() for tag in values))
 modes=['',','.join(tag+'=1' for tag in tags)]+[tag+'=1' for tag in tags]
 variations=['']
 if 'fvar' in of:
  variations.extend(','.join(f'{axis.axisTag}={getattr(axis,attr)}' for axis in of['fvar'].axes) for attr in ['minValue','maxValue'])
 for mode in modes:
  for language in ['ko','ja','en']:
   for variation in variations:
    for word in ['한글 가나다 각낙힣','0123456789.,:;!?()[]-~·•✓%/+&','ABC abc ffi ffl fi fl AV To']:
     shape_cases+=1
     oa=shape_signature(old,of,word,language,mode,variation)
     ra=shape_signature(root/name,rf,word,language,mode,variation)
     if oa!=ra:shape_bad.append({'font':name,'word':word,'language':language,'features':mode,'variations':variation})
print(json.dumps({'inputs':len(names),'differences':bad,'rust_candidate':candidate,'shaping_inputs':shape_cases,'shaping_differences':shape_bad},ensure_ascii=False))
"#;
    let r = std::process::Command::new("python3")
        .args(["-c", script])
        .arg(crate::skill().join("fonts.py"))
        .arg(temp.path())
        .arg(serde_json::to_string(&names_out).unwrap())
        .arg(text)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    println!("{v}");
    assert_eq!(v["differences"], json!([]));
    assert_eq!(v["inputs"], 11);
    assert_eq!(v["rust_candidate"], json!([]));
    assert_eq!(v["shaping_differences"], json!([]));
}
#[test]
fn jev_question_selection_and_mock_answers() {
    let history = vec![
        json!({"slug":"past","series":null,"title":"이전 영상","summary":"내용","template":"white-red"}),
    ];
    for mood in [false, true] {
        let out=judge_jev_with("와인 살롱 이야기",&["black-red"],&history,mood,|state,questions|{assert_eq!(state,"와인 살롱 이야기");assert_eq!(questions["mood"].is_object(),mood);if mood{assert_eq!(questions["mood"]["criteria"].as_object().unwrap().len(),7)}assert!(questions["template"]["criteria"].get("black-red").is_none());assert!(questions["similar"]["criteria"].get("past").is_some());assert!(questions["similar"]["criteria"].get("none").is_some());Ok(json!({"tone":{"type":"choice","choice":"info","confidence":0.9},"template":{"type":"choice","choice":"navy-lime","confidence":0.8},"mood":{"type":"choice","choice":"deep","confidence":0.7},"similar":{"type":"choice","choice":"past","confidence":0.6}}))}).unwrap();
        assert_eq!(out["tone"], json!(["info", 0.9]));
        assert_eq!(out["template"], json!(["navy-lime", 0.8]));
        assert_eq!(out["similar"], json!(["past", 0.6]));
    }
}
#[test]
#[ignore = "exhaustive Hangul coverage across all fonts over the inline size limit"]
fn font_subset_all_hangul_syllables() {
    use write_fonts::read::{FontRef, TableProvider};
    let text: String = (0xac00..=0xd7a3)
        .filter_map(char::from_u32)
        .chain(install::SUBSET_BASE.chars())
        .collect();
    let temp = tempfile::tempdir().unwrap();
    let names: BTreeSet<_> = catalog()
        .as_object()
        .unwrap()
        .values()
        .map(|f| s(&f["file"]))
        .collect();
    let mut fonts = 0;
    let mut checked = 0;
    for name in names {
        let source = font_dir().join(name);
        if fs::metadata(&source).unwrap().len() <= install::INLINE_LIMIT {
            continue;
        }
        fonts += 1;
        let dest = temp.path().join(name);
        install::subset_font(&source, &dest, &text).unwrap();
        let a = fs::read(source).unwrap();
        let b = fs::read(dest).unwrap();
        let a = FontRef::new(&a).unwrap();
        let b = FontRef::new(&b).unwrap();
        let ac = a.cmap().unwrap();
        let bc = b.cmap().unwrap();
        let ac = ac.best_subtable().unwrap().2;
        let bc = bc.best_subtable().unwrap().2;
        for c in text.chars() {
            assert_eq!(
                ac.map_codepoint(c).is_some(),
                bc.map_codepoint(c).is_some(),
                "{name}: {c}"
            );
            checked += 1;
        }
    }
    assert_eq!(fonts, 11);
    println!(
        "font subset coverage: {fonts} fonts, 11172 Hangul syllables plus base characters each, {checked} mappings, differences 0"
    );
}

#[test]
fn too_few_jev_options_fail_without_network_or_panic() {
    let ids: Vec<_> = templates()
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let result = judge_jev_with("글", &ids, &[], false, |_, _| panic!("외부 호출 금지"));
    assert!(
        result
            .unwrap_err()
            .to_string()
            .starts_with("choice criteria")
    );
}
