const HELP: &str = "meta-motion check <프로젝트> [--no-zone] [--strict] [--top 240] [--top-error 120] [--bottom 480] [--bottom-error 320] [--right 120] [--json]";
use anyhow::{Context, Result};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

use crate::dev::HF;
const SKIP: &[&str] = &[
    "node_modules",
    ".hyperframes",
    "out",
    "renders",
    "dist",
    "vendor",
    "_src",
    ".git",
];
const RULES: &[(&str, &str, &str, bool, &str)] = &[
    (
        "math_random",
        r"\bMath\.random\s*\(",
        "error",
        false,
        "Math.random() — 시드 고정 난수(예: mulberry32(seed))로",
    ),
    (
        "date_now",
        r"\bDate\.now\s*\(",
        "error",
        false,
        "Date.now() — 타임라인 시간(tl.time())으로",
    ),
    (
        "new_date",
        r"\bnew\s+Date\s*\(\s*\)",
        "error",
        false,
        "new Date() — 타임라인 시간으로",
    ),
    (
        "performance_now",
        r"\bperformance\.now\s*\(",
        "error",
        false,
        "performance.now() — 타임라인 시간으로",
    ),
    (
        "crypto_random",
        r"\bcrypto\.getRandomValues\s*\(",
        "error",
        false,
        "crypto.getRandomValues() — 시드 고정 난수로",
    ),
    (
        "gsap_random",
        r"\bgsap\.utils\.random\s*\(",
        "error",
        false,
        "gsap.utils.random() — 시드 고정 난수로",
    ),
    (
        "raf",
        r"\brequestAnimationFrame\s*\(",
        "error",
        false,
        "requestAnimationFrame — 벽시계로 돈다. 움직임은 일시정지된 GSAP 타임라인에",
    ),
    (
        "gsap_ticker",
        r"\bgsap\.ticker\b",
        "error",
        true,
        "gsap.ticker — 벽시계로 돈다. seek 하면 상태가 어긋난다",
    ),
    (
        "scramble_text",
        r"\bscrambleText\s*:",
        "error",
        true,
        "scrambleText — 섞는 글자를 Math.random 으로 고른다. 같은 시각이라도 seek 마다 글자가 다르다(글자 순번·프레임으로 만든 해시로 직접)",
    ),
    (
        "gsap_delayed_call",
        r"\bgsap\.delayedCall\s*\(",
        "warning",
        true,
        "gsap.delayedCall — 전역 시계로 돈다. 타임라인의 tl.call(f, null, 초) 로",
    ),
    (
        "timer",
        r"\bset(?:Timeout|Interval)\s*\(",
        "warning",
        true,
        "setTimeout/setInterval — 렌더 seek 와 무관하게 돈다. 서체·이미지 기다리기 같은 준비 코드가 아니면 타임라인으로",
    ),
];
fn rx(pattern: &str) -> Regex {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Regex>>> =
        std::sync::OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    cache
        .entry(pattern.into())
        .or_insert_with(|| Regex::new(pattern).unwrap())
        .clone()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn short(v: &str, n: usize) -> String {
    v.chars().take(n).collect()
}
fn is_html(p: &Path) -> bool {
    p.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|v| ["html", "htm"].contains(&v.to_lowercase().as_str()))
}
fn read(p: &Path) -> Result<String> {
    Ok(String::from_utf8_lossy(&std::fs::read(p)?).into_owned())
}
fn bundle(path: &str) -> bool {
    rx(r"\.(min|iife|bundle|umd)\.m?js$").is_match(path)
}
fn walk(root: &Path) -> Result<Vec<(PathBuf, String, bool)>> {
    fn list(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String, bool)>) -> Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let p = e.path();
            let kind = e.file_type()?;
            if kind.is_dir() {
                if !SKIP.contains(&e.file_name().to_string_lossy().as_ref()) {
                    list(root, &p, out)?;
                }
                continue;
            }
            if !p.is_file() {
                continue;
            }
            let Some(ext) = p.extension().and_then(|v| v.to_str()) else {
                continue;
            };
            if !["html", "htm", "js", "mjs"].contains(&ext.to_lowercase().as_str()) {
                continue;
            }
            let relative = p
                .strip_prefix(root)?
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let packed = bundle(&e.file_name().to_string_lossy())
                || !is_html(&p) && read(&p)?.lines().any(|l| l.chars().count() > 1000);
            out.push((p, relative, packed));
        }
        Ok(())
    }
    let mut out = vec![];
    list(root, root, &mut out)?;
    out.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(out)
}
fn code_part(line: &str) -> &str {
    let mut start = 0;
    while let Some(i) = line[start..].find("//") {
        let at = start + i;
        if at == 0 || ![':', '\'', '"'].contains(&line[..at].chars().next_back().unwrap()) {
            return &line[..at];
        }
        start = at + 2;
    }
    line
}
pub fn scan(proj: &Path) -> Result<Vec<Value>> {
    let rules: Vec<_> = RULES
        .iter()
        .map(|(code, p, severity, in_html, msg)| (*code, rx(p), *severity, *in_html, *msg))
        .collect();
    let mut out = vec![];
    for (p, relative, packed) in walk(proj)? {
        if packed {
            continue;
        }
        let html = is_html(&p);
        for (n, line) in read(&p)?.lines().enumerate() {
            let code = code_part(line);
            for (c, r, sev, in_html, msg) in &rules {
                if (*in_html || !html) && r.is_match(code) {
                    out.push(json!({"file":relative,"line":n+1,"code":c,"severity":sev,"message":msg,"text":short(line.trim(),120)}));
                }
            }
        }
    }
    Ok(out)
}
#[derive(Clone)]
struct Chunk {
    text: String,
    selectors: HashSet<String>,
    nowrap: bool,
}
#[derive(Clone)]
struct Target {
    line: usize,
    linebreak: bool,
    chunks: Vec<Chunk>,
}
#[derive(Clone)]
struct Frame {
    tag: String,
    selectors: HashSet<String>,
    nowrap: bool,
    target: Option<usize>,
}
#[derive(Default)]
struct Html {
    stack: Vec<Frame>,
    targets: Vec<Target>,
    styles: Vec<String>,
    uses_helper: bool,
}
fn html_space(v: &str) -> String {
    rx(r"[\t\n\x0C\r ]+").replace_all(v, " ").into_owned()
}
fn nowrap(v: &str) -> bool {
    rx(r"(?i)(?:^|;)\s*white-space\s*:\s*nowrap\s*(?:!\s*important\s*)?(?:;|$)").is_match(v)
}
fn attrs(v: &str) -> HashMap<String, String> {
    let r = rx(r#"(?s)([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]*)))?"#);
    r.captures_iter(v)
        .map(|c| {
            (
                c[1].to_lowercase(),
                html_escape::decode_html_entities(
                    c.get(2)
                        .or_else(|| c.get(3))
                        .or_else(|| c.get(4))
                        .map(|v| v.as_str())
                        .unwrap_or(""),
                )
                .into_owned(),
            )
        })
        .collect()
}
impl Html {
    fn start(&mut self, tag: &str, a: HashMap<String, String>, line: usize) {
        let value = |key: &str| a.get(key).map(String::as_str).unwrap_or("");
        if tag == "script" && rx(r"(?:^|/)linebreak\.js(?:[?#]|$)").is_match(value("src")) {
            self.uses_helper = true;
        }
        let parent = self.stack.last().cloned();
        let mut target = parent.as_ref().and_then(|p| p.target);
        if [
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ]
        .contains(&tag)
        {
            if tag == "br"
                && let Some(t) = target
            {
                self.targets[t].chunks.push(Chunk {
                    text: "\n".into(),
                    selectors: HashSet::new(),
                    nowrap: false,
                });
            }
            return;
        }
        let mut selectors: HashSet<String> = [tag.to_owned()].into_iter().collect();
        selectors.extend(value("class").split_whitespace().map(|v| format!(".{v}")));
        if !value("id").is_empty() {
            selectors.insert(format!("#{}", value("id")));
        }
        let names = format!("{} {}", value("id"), value("class"));
        if target.is_none_or(|t| !self.targets[t].linebreak) || a.contains_key("data-start") {
            let linebreak = rx("^h[1-6]$").is_match(tag)
                || ["caption", "figcaption"].contains(&tag)
                || selectors.contains(".line")
                || rx(r"(?i)(?:^|[-_\s])(?:title|subtitle|caption|sub)(?:$|[-_\s])")
                    .is_match(&names);
            if linebreak
                || ["p", "li"].contains(&tag)
                || rx(r"(?i)(?:^|[-_\s])body(?:[-_](?:copy|text))?(?:$|\s)").is_match(&names)
            {
                target = Some(self.targets.len());
                self.targets.push(Target {
                    line,
                    linebreak,
                    chunks: vec![],
                });
            }
        }
        let fixed = parent.as_ref().is_some_and(|p| p.nowrap) || nowrap(value("style"));
        if let Some(parent) = parent {
            selectors.extend(parent.selectors);
        }
        self.stack.push(Frame {
            tag: tag.into(),
            selectors,
            nowrap: fixed,
            target,
        });
    }
    fn end(&mut self, tag: &str) {
        if let Some(i) = self.stack.iter().rposition(|f| f.tag == tag) {
            self.stack.truncate(i);
        }
    }
    fn data(&mut self, v: &str) {
        let Some(frame) = self.stack.last() else {
            return;
        };
        if frame.tag == "style" {
            self.styles.push(v.into());
        } else if frame.tag == "script" {
            self.uses_helper |= rx(r"\bKoLineBreak\s*\.\s*(?:apply|lines)\s*\(").is_match(v);
        } else if let Some(t) = frame.target {
            self.targets[t].chunks.push(Chunk {
                text: html_space(&html_escape::decode_html_entities(v)),
                selectors: frame.selectors.clone(),
                nowrap: frame.nowrap,
            });
        }
    }
    fn parse(text: &str) -> Self {
        let mut html = Self::default();
        let bytes = text.as_bytes();
        let mut i = 0;
        let mut line = 1;
        while i < bytes.len() {
            if html
                .stack
                .last()
                .is_some_and(|f| f.tag == "script" || f.tag == "style")
            {
                let tag = &html.stack.last().unwrap().tag;
                let close = rx(&format!(r"(?i)</\s*{tag}\s*>"));
                if let Some(m) = close.find(&text[i..]) {
                    let data = &text[i..i + m.start()];
                    html.data(data);
                    line += data.chars().filter(|c| *c == '\n').count();
                    i += m.start();
                } else {
                    html.data(&text[i..]);
                    break;
                }
            }
            if bytes[i] != b'<' {
                let end = text[i..].find('<').map(|n| i + n).unwrap_or(bytes.len());
                let data = &text[i..end];
                html.data(data);
                line += data.chars().filter(|c| *c == '\n').count();
                i = end;
                continue;
            }
            if i + 1 < bytes.len()
                && !bytes[i + 1].is_ascii_alphabetic()
                && !b"/!?".contains(&bytes[i + 1])
            {
                html.data("<");
                i += 1;
                continue;
            }
            if text[i..].starts_with("<!--") {
                let end = text[i + 4..]
                    .find("-->")
                    .map(|n| i + 4 + n + 3)
                    .unwrap_or(bytes.len());
                line += text[i..end].chars().filter(|c| *c == '\n').count();
                i = end;
                continue;
            }
            let mut end = i + 1;
            let mut quote = 0;
            while end < bytes.len() {
                let c = bytes[end];
                if quote != 0 {
                    if c == quote {
                        quote = 0
                    }
                } else if c == b'\'' || c == b'"' {
                    quote = c
                } else if c == b'>' {
                    break;
                }
                end += 1;
            }
            if end == bytes.len() {
                html.data(&text[i..]);
                break;
            }
            let body = &text[i + 1..end];
            if let Some(body) = body.strip_prefix('/') {
                let tag = body.split_whitespace().next().unwrap_or("").to_lowercase();
                html.end(&tag);
            } else if !body.starts_with(['!', '?']) {
                let n = body
                    .find(|c: char| c.is_whitespace() || c == '/')
                    .unwrap_or(body.len());
                let tag = body[..n].to_lowercase();
                if !tag.is_empty() {
                    html.start(&tag, attrs(&body[n..]), line);
                    if body.trim_end().ends_with('/') {
                        html.end(&tag);
                    }
                }
            }
            line += text[i..=end].chars().filter(|c| *c == '\n').count();
            i = end + 1;
        }
        html
    }
}
// Unicode 14의 LATIN 이름을 가진 문자 범위. 기준 Python 3.11의 글자 수 규칙과 일치합니다.
const LATIN_LETTERS: &[(u32, u32)] = &[
    (0x41, 0x5a),
    (0x61, 0x7a),
    (0xc0, 0xd6),
    (0xd8, 0xf6),
    (0xf8, 0x2af),
    (0x1d00, 0x1d25),
    (0x1d62, 0x1d65),
    (0x1d6b, 0x1d77),
    (0x1d79, 0x1d9a),
    (0x1e00, 0x1eff),
    (0x2071, 0x2071),
    (0x207f, 0x207f),
    (0x2090, 0x209c),
    (0x2184, 0x2184),
    (0x2c2e, 0x2c2e),
    (0x2c5e, 0x2c5e),
    (0x2c60, 0x2c7c),
    (0x2c7e, 0x2c7f),
    (0xa722, 0xa76f),
    (0xa771, 0xa787),
    (0xa78b, 0xa7ca),
    (0xa7d0, 0xa7d1),
    (0xa7d3, 0xa7d3),
    (0xa7d5, 0xa7d9),
    (0xa7f5, 0xa7f7),
    (0xa7fa, 0xa7ff),
    (0xab30, 0xab5a),
    (0xab60, 0xab64),
    (0xab66, 0xab68),
    (0xfb00, 0xfb06),
    (0xff21, 0xff3a),
    (0xff41, 0xff5a),
    (0x1df00, 0x1df1e),
];
fn ko_chars(text: &str) -> f64 {
    use unicode_general_category::{GeneralCategory::*, get_general_category};
    text.nfc()
        .map(|c| {
            let cat = get_general_category(c);
            if ['\r', '\n'].contains(&c)
                || matches!(cat, NonspacingMark | SpacingMark | EnclosingMark | Format)
            {
                return 0.0;
            }
            let half = c.is_whitespace()
                || LATIN_LETTERS
                    .iter()
                    .any(|(a, b)| (*a..=*b).contains(&(c as u32)))
                || matches!(
                    cat,
                    DecimalNumber
                        | LetterNumber
                        | OtherNumber
                        | ConnectorPunctuation
                        | DashPunctuation
                        | OpenPunctuation
                        | ClosePunctuation
                        | InitialPunctuation
                        | FinalPunctuation
                        | OtherPunctuation
                        | SpaceSeparator
                        | LineSeparator
                        | ParagraphSeparator
                );
            if half { 0.5 } else { 1.0 }
        })
        .sum()
}
fn overflow(source: &str, nowrap: bool) -> Option<String> {
    let mut lines: Vec<_> = source
        .split('\n')
        .map(|v| html_space(v).trim_matches(' ').to_owned())
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    if lines.is_empty() {
        return None;
    }
    let widths: Vec<_> = lines.iter().map(|l| ko_chars(l)).collect();
    let total: f64 = widths.iter().sum();
    let max = widths.iter().copied().fold(0.0, f64::max);
    if total > 32.0 {
        Some(format!("{total}자 상당(최대 32자)"))
    } else if lines.len() > 2 {
        Some(format!("명시 줄 {}줄(최대 2줄)", lines.len()))
    } else if (lines.len() == 2 || nowrap) && max > 16.0 {
        Some(format!("한 줄 {max}자 상당(줄당 16자)"))
    } else {
        None
    }
}
pub fn scan_text(proj: &Path) -> Result<(Vec<Value>, Vec<Value>)> {
    let mut linebreaks = vec![];
    let mut budgets = vec![];
    for (path, relative, packed) in walk(proj)? {
        if packed || !is_html(&path) {
            continue;
        }
        let html = Html::parse(&read(&path)?);
        let css = rx(r"(?s)/\*.*?\*/")
            .replace_all(&html.styles.join("\n"), "")
            .into_owned();
        let fixed: HashSet<_> = rx(r"([^{}]+)\{([^{}]*)\}")
            .captures_iter(&css)
            .filter(|c| nowrap(&c[2]))
            .flat_map(|c| {
                c[1].split(',')
                    .map(|s| s.trim().to_owned())
                    .collect::<Vec<_>>()
            })
            .collect();
        for t in html.targets {
            let source = t.chunks.iter().map(|c| c.text.as_str()).collect::<String>();
            let text = source.split_whitespace().collect::<Vec<_>>().join(" ");
            let fixed = t
                .chunks
                .iter()
                .all(|c| c.text.trim().is_empty() || c.nowrap || !c.selectors.is_disjoint(&fixed));
            if let Some(extra) = overflow(&source, fixed) {
                budgets.push(json!({"file":relative,"line":t.line,"code":"text_budget","severity":"warning","message":format!("한 화면 글 예산 초과 — {extra}. 줄을 다시 나누거나 화면을 추가하세요."),"text":short(&text,120)}));
            }
            if !t.linebreak
                || html.uses_helper
                || fixed
                || !text.contains(' ')
                || !text.chars().any(|c| ('가'..='힣').contains(&c))
            {
                continue;
            }
            linebreaks.push(json!({"file":relative,"line":t.line,"code":"auto_linebreak","severity":"warning","message":"제목·자막 줄 나눔 확인 — 의미 단위마다 nowrap 또는 KoLineBreak.apply 사용","text":short(&text,120)}));
        }
    }
    Ok((linebreaks, budgets))
}
pub fn size(proj: &Path) -> Result<Option<(f64, f64)>> {
    let path = proj.join("index.html");
    if !path.exists() {
        return Ok(None);
    }
    let text = read(&path)?;
    Ok(rx(r#"data-width="(\d+)"[^>]*?data-height="(\d+)""#)
        .captures(&text)
        .map(|m| (m[1].parse().unwrap(), m[2].parse().unwrap())))
}
fn fmt(n: f64) -> String {
    format!("{n:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
pub fn seeks(html: &str) -> String {
    let root = rx(r#"<[^>]*data-composition-id="[^"]+"[^>]*>"#);
    let root = root.find(html).map(|m| m.as_str()).unwrap_or("");
    let duration = rx(r#"data-duration="([\d.]+)""#);
    let start = rx(r#"data-start="([\d.]+)""#);
    let mut total = duration
        .captures(root)
        .and_then(|m| m[1].parse::<f64>().ok())
        .unwrap_or(0.0);
    let mut mids = vec![];
    for c in rx(r#"<(\w+)([^>]*\bdata-start="[\d.]+"[^>]*)>"#).captures_iter(html) {
        if ["audio", "video"].contains(&c[1].to_lowercase().as_str())
            || !root.is_empty() && root.contains(&c[2])
        {
            continue;
        }
        if let (Some(st), Some(du)) = (start.captures(&c[2]), duration.captures(&c[2]))
            && let (Ok(st), Ok(du)) = (st[1].parse::<f64>(), du[1].parse::<f64>())
        {
            mids.push(st + du / 2.0);
        }
    }
    if total == 0.0 {
        total = mids.iter().copied().fold(0.0, f64::max) * 2.0;
    }
    let mut fr: Vec<_> = mids
        .into_iter()
        .filter(|m| total != 0.0 && *m >= 0.0 && *m <= total)
        .map(|m| (m / total * 10000.0).round_ties_even() / 10000.0)
        .collect();
    fr.sort_by(f64::total_cmp);
    fr.dedup();
    let out = fr
        .into_iter()
        .take(80)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    if out.is_empty() { "0.5".into() } else { out }
}
#[derive(Clone)]
pub struct Limits {
    pub top: f64,
    pub top_error: f64,
    pub bottom: f64,
    pub bottom_error: f64,
    pub right: f64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            top: 240.0,
            top_error: 120.0,
            bottom: 480.0,
            bottom_error: 320.0,
            right: 120.0,
        }
    }
}
pub fn zones(w: f64, h: f64, limits: &Limits, seek: &str) -> Vec<(&'static str, String)> {
    let mut out = vec![];
    if h <= w {
        return out;
    }
    if limits.top != 0.0 {
        out.push((
            "top",
            format!(
                "x0=0;y0=0;x1=1;y1={};severity=warning;seek={seek}",
                fmt(limits.top / 1920.0)
            ),
        ));
    }
    if limits.bottom != 0.0 {
        out.push((
            "bottom",
            format!(
                "x0=0;y0={};x1=1;y1=1;severity=warning;seek={seek}",
                fmt(1.0 - limits.bottom / 1920.0)
            ),
        ));
    }
    if limits.right != 0.0 {
        out.push((
            "right",
            format!(
                "x0={};y0=0.45;x1=1;y1=0.83;severity=warning;seek={seek}",
                fmt(1.0 - limits.right / 1080.0)
            ),
        ));
    }
    out
}
pub fn classify(side: &str, finding: &Value, w: f64, h: f64, l: &Limits) -> Option<&'static str> {
    let r = &finding["rect"];
    if r.as_object().is_none_or(|o| o.is_empty()) {
        return Some("warning");
    }
    let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
    let sx = w / 1080.0;
    let sy = h / 1920.0;
    match side {
        "top" => {
            if n("top") >= l.top * sy {
                None
            } else if n("top") < l.top_error * sy {
                Some("error")
            } else {
                Some("warning")
            }
        }
        "bottom" => {
            if h - n("bottom") >= l.bottom * sy {
                None
            } else if h - n("bottom") < l.bottom_error * sy {
                Some("error")
            } else {
                Some("warning")
            }
        }
        _ => {
            if n("right") > w - l.right * sx && n("bottom") > 0.45 * h && n("top") < 0.83 * h {
                Some("error")
            } else {
                None
            }
        }
    }
}
fn run_zone(proj: &Path, spec: &str) -> Result<(Vec<Value>, Option<String>)> {
    let (_work, mut npx) = crate::tools::command("npx")?;
    let r = npx
        .args(["--yes", HF, "check"])
        .arg(proj)
        .args(["--json", "--no-contrast", "--caption-zone", spec])
        .output()?;
    let stdout = String::from_utf8_lossy(&r.stdout);
    let text = stdout.find('{').map(|i| &stdout[i..]).unwrap_or("");
    let j: Value = match serde_json::from_str(text) {
        Ok(j) => j,
        Err(_) => {
            let err = if r.stderr.is_empty() {
                stdout.into_owned()
            } else {
                String::from_utf8_lossy(&r.stderr).into_owned()
            };
            let tail = err
                .trim()
                .chars()
                .rev()
                .take(300)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            return Ok((vec![], Some(tail)));
        }
    };
    if j["browserSkipped"] == true {
        return Ok((
            vec![],
            Some(format!(
                "lint 오류로 브라우저 검사를 건너뜀 — 먼저 npx --yes {HF} lint 를 통과시킨다"
            )),
        ));
    }
    Ok((
        j["layout"]["findings"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter(|f| f["code"] == "caption_zone_collision")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
        None,
    ))
}
pub fn run(args: &[String]) -> Result<i32> {
    if args.is_empty() || args[0].starts_with("--") {
        eprintln!("{HELP}");
        return Ok(1);
    }
    let proj = std::path::absolute(&args[0])?;
    let strict = args.iter().any(|a| a == "--strict");
    let (lines, budgets) = scan_text(&proj)?;
    let det = scan(&proj)?;
    let skipped: Vec<_> = walk(&proj)?
        .into_iter()
        .filter(|(_, r, p)| *p && !bundle(r))
        .map(|(_, r, _)| r)
        .collect();
    let all: Vec<_> = det.iter().chain(&lines).chain(&budgets).collect();
    let mut errors = all
        .iter()
        .filter(|f| strict || f["severity"] == "error")
        .count();
    let mut zones_out = serde_json::Map::new();
    let wh = size(&proj)?;
    if !args.iter().any(|a| a == "--no-zone")
        && let Some((w, h)) = wh
    {
        let seek = seeks(&read(&proj.join("index.html"))?);
        let mut l = Limits::default();
        for (i, a) in args.iter().enumerate().skip(1) {
            if let Some(v) = args.get(i + 1) {
                let field = match a.as_str() {
                    "--top" => Some(&mut l.top),
                    "--top-error" => Some(&mut l.top_error),
                    "--bottom" => Some(&mut l.bottom),
                    "--bottom-error" => Some(&mut l.bottom_error),
                    "--right" => Some(&mut l.right),
                    _ => None,
                };
                if let Some(field) = field {
                    *field = v.trim().parse::<i64>()? as f64;
                }
            }
        }
        for (name, spec) in zones(w, h, &l, &seek) {
            let (found, err) = run_zone(&proj, &spec)?;
            let mut kept = vec![];
            for mut f in found.iter().cloned() {
                if let Some(sev) = classify(name, &f, w, h, &l) {
                    f["severity"] = json!(if strict { "error" } else { sev });
                    kept.push(f);
                }
            }
            errors += kept.iter().filter(|f| f["severity"] == "error").count()
                + usize::from(err.as_ref().is_some_and(|v| !v.is_empty()));
            zones_out.insert(name.into(),json!({"spec":spec,"findings":kept,"boxes_only":found.len()-kept.len(),"error":err}));
        }
    }
    let result = json!({"determinism":det,"linebreak":lines,"text_budget":budgets,"skipped":skipped,"zones":zones_out});
    if args.iter().any(|a| a == "--json") {
        println!("{}", crate::pretty(&result, 1));
    } else {
        for f in all {
            println!(
                "{}\t{}:{}\t{}\n\t\t{}",
                s(&f["severity"]),
                s(&f["file"]),
                f["line"],
                s(&f["message"]),
                s(&f["text"])
            );
        }
        if !skipped.is_empty() {
            println!(
                "건너뜀(압축 라이브러리로 봄 — 장면 코드면 줄을 나눠 다시 검사): {}",
                skipped.join(" · ")
            );
        }
        for (name, z) in &zones_out {
            if z["error"].as_str().is_some_and(|v| !v.is_empty()) {
                println!("error\t안전 영역 {name}\t검사 실패: {}", s(&z["error"]));
            }
            for f in z["findings"].as_array().unwrap() {
                let r = &f["rect"];
                let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
                let place = match name.as_str() {
                    "top" => format!("위에서 {:.0}px", n("top")),
                    "bottom" => {
                        format!("아래에서 {:.0}px", wh.context("크기 없음")?.1 - n("bottom"))
                    }
                    _ => format!("오른쪽 끝 x={:.0}", n("right")),
                };
                let time = f
                    .get("time")
                    .map(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string())
                    })
                    .unwrap_or_else(|| "?".into());
                println!(
                    "{}\t안전 영역 {name}\t{time}초 {} 「{}」 {place}",
                    s(&f["severity"]),
                    s(&f["selector"]),
                    short(s(&f["text"]), 30)
                );
            }
        }
        let summaries = zones_out
            .iter()
            .map(|(name, z)| {
                let fs = z["findings"].as_array().unwrap();
                format!(
                    "{name} 오류 {}·경고 {}",
                    fs.iter().filter(|f| f["severity"] == "error").count(),
                    fs.iter().filter(|f| f["severity"] == "warning").count()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let summaries = if summaries.is_empty() {
            if wh.is_some_and(|(w, h)| h <= w) {
                "가로라 안 봄".into()
            } else {
                "안 봄".into()
            }
        } else {
            summaries
        };
        eprintln!(
            "\n비결정 코드 {}건(오류 {}) · 줄 나눔 경고 {}건 · 글 예산 경고 {}건 · 안전 영역 {summaries} · lint·대비·겹침은 npx --yes {HF} check 로 따로",
            det.len(),
            det.iter().filter(|f| f["severity"] == "error").count(),
            lines.len(),
            budgets.len()
        );
    }
    Ok(i32::from(errors > 0))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_budget_and_time() {
        assert_eq!(ko_chars("가a1 !漢𠮷"), 5.0);
        assert_eq!(ko_chars("가"), 1.0);
        assert_eq!(overflow(&"가".repeat(32), false), None);
        assert!(
            overflow(&format!("{}!", "가".repeat(32)), false)
                .unwrap()
                .contains("32.5")
        );
        assert_eq!(code_part("const a = 1; // Math.random()"), "const a = 1; ");
        assert_eq!(code_part("'https://example.com'"), "'https://example.com'");
    }
    #[test]
    fn zones_use_project_scale() {
        let l = Limits::default();
        let z = zones(2160.0, 3840.0, &l, "0.2,0.7");
        assert_eq!(
            z[0].1,
            "x0=0;y0=0;x1=1;y1=0.125;severity=warning;seek=0.2,0.7"
        );
        assert_eq!(
            classify(
                "top",
                &json!({"rect":{"top":300,"bottom":350}}),
                2160.0,
                3840.0,
                &l
            ),
            Some("warning")
        );
        assert_eq!(
            classify(
                "right",
                &json!({"rect":{"right":726,"top":1000,"bottom":1100}}),
                1080.0,
                1920.0,
                &l
            ),
            None
        );
        assert!(zones(1920.0, 1080.0, &l, "0.5").is_empty());
        let no_top = Limits {
            top: 0.0,
            ..l.clone()
        };
        assert_eq!(
            zones(1080.0, 1920.0, &no_top, "0.5")
                .iter()
                .map(|(side, _)| *side)
                .collect::<Vec<_>>(),
            ["bottom", "right"]
        );
        let wider = Limits { right: 180.0, ..l };
        assert!(
            zones(1080.0, 1920.0, &wider, "0.5")[2]
                .1
                .starts_with("x0=0.8333;")
        );
    }
    #[test]
    fn html_targets() {
        let h = Html::parse(
            "<h1>앞 <b>뒤</b></h1><script>const t='<h1>거짓</h1>';</script><!--<p>주석</p>--><p>a<br>b</p>",
        );
        assert_eq!(h.targets.len(), 2);
        assert_eq!(
            h.targets[0]
                .chunks
                .iter()
                .map(|c| c.text.as_str())
                .collect::<String>(),
            "앞 뒤"
        );
        assert_eq!(
            h.targets[1]
                .chunks
                .iter()
                .map(|c| c.text.as_str())
                .collect::<String>(),
            "a\nb"
        );
    }
    #[test]
    fn literal_less_than_and_spaced_script_end() {
        let html = Html::parse("<p>가 < 2 > 3</p><script>fake '<h1>가</h1>'</ script ><p>끝</p>");
        assert_eq!(html.targets.len(), 2);
        assert_eq!(
            html.targets[0]
                .chunks
                .iter()
                .map(|c| c.text.as_str())
                .collect::<String>(),
            "가 < 2 > 3"
        );
    }
    #[test]
    fn seek_each_clip() {
        let html = r#"<div data-composition-id="main" data-start="0" data-duration="10"><div data-start="0" data-duration="4"></div><div data-start="4" data-duration="6"></div><div data-start="0.5" data-duration="3.5"></div><audio data-start="1" data-duration="2"></audio></div>"#;
        assert_eq!(seeks(html), "0.2,0.225,0.7");
    }
}
