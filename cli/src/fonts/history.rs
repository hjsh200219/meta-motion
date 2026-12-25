use super::*;
pub fn path(p: Option<&Path>) -> PathBuf {
    p.map(Path::to_path_buf)
        .or_else(|| std::env::var_os("META_MOTION_HISTORY").map(PathBuf::from))
        .unwrap_or_else(|| {
            meta_common::jev::home().join(".local/share/meta-motion/template-history.jsonl")
        })
}
pub fn load_history(p: Option<&Path>, limit: usize) -> Result<Vec<Value>> {
    let p = path(p);
    if !p.exists() {
        return Ok(vec![]);
    }
    let mut rows = Map::new();
    for line in fs::read_to_string(p)?
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let r: Value = serde_json::from_str(line)?;
        let slug = s(&r["slug"]).to_owned();
        rows.shift_remove(&slug);
        rows.insert(slug, r);
    }
    let n = if limit == 0 {
        0
    } else {
        rows.len().saturating_sub(limit)
    };
    Ok(rows.into_iter().skip(n).map(|(_, r)| r).collect())
}
pub struct RecordOptions<'a> {
    pub title: &'a str,
    pub series: Option<&'a str>,
    pub font: Option<&'a str>,
    pub caption_font: Option<&'a str>,
    pub published: Option<&'a str>,
    pub path: Option<&'a Path>,
    pub mix: Option<&'a str>,
}
pub fn record(slug: &str, template: &str, text: &str, o: &RecordOptions<'_>) -> Result<Value> {
    let t = templates()
        .get(template)
        .with_context(|| format!("알 수 없는 템플릿: {template}"))?;
    let p = path(o.path);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let summary: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect();
    let mut row = json!({"date":chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),"slug":slug,"title":o.title,"series":o.series,"summary":summary,"template":template,"font":o.font.unwrap_or(s(&t["font"])),"caption_font":o.caption_font.unwrap_or(s(&t["caption_font"])),"published":o.published});
    if let Some(m) = o.mix.filter(|m| !m.is_empty()) {
        row["mix"] = json!(m);
    }
    let mut f = fs::OpenOptions::new().append(true).create(true).open(p)?;
    writeln!(f, "{}", meta_common::jev::python_json(&row))?;
    Ok(row)
}
pub fn similar_options(history: &[Value], budget: usize, n: usize) -> Value {
    let mut seen = HashSet::new();
    let mut rows = vec![];
    let mut used = 0;
    for h in history.iter().rev() {
        let key = h["series"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(s(&h["slug"]));
        if !seen.insert(key) {
            continue;
        }
        let label: String = format!("{} — {}", s(&h["title"]), s(&h["summary"]))
            .chars()
            .take(n)
            .collect();
        let len = label.chars().count();
        if used + len > budget {
            break;
        }
        used += len;
        rows.push((s(&h["slug"]).to_owned(), json!(label)));
    }
    Value::Object(rows.into_iter().rev().collect())
}
