//! Data maintenance commands. Public catalog files stay in the plugin directory.
use anyhow::{Context, Result, bail};
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
mod card;
mod hf;
mod pm;
#[cfg(test)]
mod tests;
mod thumbs;
#[cfg(test)]
use card::unfinished;

pub use pm::check;
#[cfg(test)]
use pm::{parse_pm, validate_pm};
pub const HF: &str = "hyperframes@0.8.162";
pub(crate) fn data() -> PathBuf {
    crate::skill().join("data")
}
pub(crate) fn cache() -> PathBuf {
    meta_common::jev::home().join(".cache/meta-motion/hyperframes")
}
pub(crate) fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub(crate) fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.)
}
pub(crate) fn re(p: &str) -> Regex {
    use std::sync::{Mutex, OnceLock};
    static PATTERNS: OnceLock<Mutex<std::collections::HashMap<String, Regex>>> = OnceLock::new();
    PATTERNS
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(p.to_owned())
        .or_insert_with(|| Regex::new(p).expect("static regex"))
        .clone()
}
pub(crate) fn cap(p: &str, t: &str) -> String {
    re(p)
        .captures(t)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}
pub(crate) fn unescape(t: &str) -> String {
    html_escape::decode_html_entities(t).into_owned()
}
pub(crate) fn text(t: &str) -> String {
    unescape(&re("<[^>]+>").replace_all(&t.replace("<!-- -->", ""), ""))
        .trim()
        .into()
}
pub(crate) fn py(v: &Value) -> String {
    meta_common::jev::python_json(v)
}
pub(crate) fn digest(t: &str) -> String {
    format!("{:x}", Sha256::digest(t.as_bytes()))[..16].to_string()
}
pub(crate) fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys = m.keys().collect::<Vec<_>>();
            keys.sort();
            let mut out = Map::new();
            for k in keys {
                out.insert(k.clone(), sorted(&m[k]));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        _ => v.clone(),
    }
}
pub(crate) fn save(path: &Path, v: &Value, newline: bool) -> Result<()> {
    let mut t = crate::pretty(v, 1);
    if newline {
        t.push('\n')
    }
    crate::paths::write(
        path.parent().context("자료 폴더 없음")?,
        path.file_name()
            .and_then(|v| v.to_str())
            .context("자료 이름 없음")?,
        t,
    )
}
pub(crate) fn read_or(path: &Path, default: Value) -> Result<Value> {
    if let Some(file) = crate::paths::optional_file(
        path.parent().context("자료 폴더 없음")?,
        path.file_name().context("자료 이름 없음")?,
    )? {
        crate::read_json(&file)
    } else {
        Ok(default)
    }
}
pub(crate) fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
pub(crate) fn limit(args: &[String], length: usize) -> Result<usize> {
    if !args.iter().any(|a| a == "--limit") {
        return Ok(length);
    }
    let amount = opt(args, "--limit")
        .context("--limit 값이 없습니다")?
        .parse::<isize>()?;
    Ok(if amount < 0 {
        length.saturating_sub(amount.unsigned_abs())
    } else {
        length.min(amount as usize)
    })
}
pub(crate) fn get(url: &str, range: bool) -> Result<Vec<u8>> {
    get_with_agent(
        url,
        range,
        if range {
            "meta-motion-plugin/1"
        } else {
            "meta-motion-plugin/1 (internal reference)"
        },
        if range { 20 } else { 30 },
    )
}
fn request(
    url: &str,
    range: bool,
    user_agent: &str,
    timeout: u64,
) -> Result<ureq::http::Response<ureq::Body>> {
    let timeout = Some(Duration::from_secs(timeout));
    let config = ureq::Agent::config_builder()
        .timeout_connect(timeout)
        .timeout_per_read(timeout)
        .timeout_per_write(timeout)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut req = agent
        .get(url)
        .header("User-Agent", user_agent)
        .header("Accept-Encoding", "identity")
        .header("Connection", "close");
    if range {
        req = req.header("Range", "bytes=0-1");
    }
    Ok(req.call()?)
}
pub(crate) fn get_with_agent(
    url: &str,
    range: bool,
    user_agent: &str,
    timeout: u64,
) -> Result<Vec<u8>> {
    Ok(request(url, range, user_agent, timeout)?
        .body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()?)
}
pub(crate) fn alive(url: &str) -> bool {
    request(url, true, "meta-motion-plugin/1", 20)
        .is_ok_and(|r| matches!(r.status().as_u16(), 200 | 206))
}
pub(crate) fn command(program: &str, args: &[&str], timeout: u64) -> Result<std::process::Output> {
    let (_work, mut c) = crate::tools::command(program)?;
    c.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    run_command(c, None, timeout)
}
pub(crate) fn run_command(
    mut c: Command,
    input: Option<&str>,
    timeout: u64,
) -> Result<std::process::Output> {
    if input.is_some() {
        c.stdin(Stdio::piped());
    }
    let mut child = c.spawn()?;
    if let Some(t) = input {
        child
            .stdin
            .take()
            .context("stdin")?
            .write_all(t.as_bytes())?;
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out = thread::spawn(move || {
        use std::io::Read;
        let mut v = Vec::new();
        if let Some(mut x) = stdout {
            x.read_to_end(&mut v).ok();
        }
        v
    });
    let err = thread::spawn(move || {
        use std::io::Read;
        let mut v = Vec::new();
        if let Some(mut x) = stderr {
            x.read_to_end(&mut v).ok();
        }
        v
    });
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if start.elapsed() > Duration::from_secs(timeout) {
            child.kill().ok();
            child.wait().ok();
            bail!("명령 제한 시간 {timeout}초 초과")
        }
        thread::sleep(Duration::from_millis(20));
    };
    Ok(std::process::Output {
        status,
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}
pub(crate) fn checked(program: &str, args: &[&str], timeout: u64) -> Result<String> {
    let o = command(program, args, timeout)?;
    if !o.status.success() {
        bail!("{}", String::from_utf8_lossy(&o.stderr).trim())
    }
    Ok(String::from_utf8(o.stdout)?.trim().into())
}
pub fn categories() -> Vec<String> {
    use std::sync::OnceLock;
    static CATEGORIES: OnceLock<Vec<String>> = OnceLock::new();
    CATEGORIES
        .get_or_init(|| {
            let mut seen = HashSet::new();
            crate::read_json(&data().join("motion.json"))
                .unwrap_or(json!([]))
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .filter_map(|c| {
                    let x = s(&c["cat"]).to_string();
                    seen.insert(x.clone()).then_some(x)
                })
                .collect()
        })
        .clone()
}
pub fn sample(keys: &[&str]) -> Result<Value> {
    let all = crate::read_json(&data().join("motion.json"))?;
    Ok(Value::Array(
        ["T06", "B01"]
            .iter()
            .filter_map(|code| all.as_array()?.iter().find(|c| s(&c["code"]) == *code))
            .map(|c| {
                let mut m = Map::new();
                for k in keys {
                    m.insert((*k).into(), c[*k].clone());
                }
                Value::Object(m)
            })
            .collect(),
    ))
}
#[derive(Debug)]
struct ModelLimit;
impl std::fmt::Display for ModelLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "edb 주간 상한 — 레인에서 처리하거나 리셋 뒤 다시")
    }
}
impl std::error::Error for ModelLimit {}
pub(crate) fn is_model_limit(error: &anyhow::Error) -> bool {
    error.is::<ModelLimit>()
}
pub fn ask_model(task: &str, kind: &str, timeout: u64) -> Result<Value> {
    let (_work, mut c) = crate::tools::command("edb-p")?;
    c.args([
        "--model",
        "sonnet",
        "--effort",
        "medium",
        "--tools",
        "",
        "--strict-mcp-config",
        "--permission-mode",
        "default",
        "--setting-sources",
        "",
        "--system-prompt",
        "요청에 그대로 답한다. 한국어로 답한다.",
    ])
    .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let o = run_command(c, Some(task), timeout)?;
    if o.status.code() == Some(3) {
        return Err(ModelLimit.into());
    }
    let t = String::from_utf8_lossy(&o.stdout);
    let p = if kind == "html" {
        r"```html\s*([\s\S]*?)```"
    } else {
        r"(?s)```json\s*(\[.*?\])\s*```"
    };
    let captures = re(p).captures(&t);
    let tail = if kind == "html" { 200 } else { 300 };
    let label = if kind == "html" { "html" } else { "JSON" };
    if captures.is_none() {
        bail!(
            "{label} 블록 없음 (종료 {}): {}{}",
            o.status.code().unwrap_or(1),
            t.chars()
                .rev()
                .take(tail)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>(),
            String::from_utf8_lossy(&o.stderr)
                .chars()
                .rev()
                .take(tail)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        )
    }
    let x = captures.unwrap().get(1).unwrap().as_str().to_owned();
    if kind == "html" {
        Ok(Value::String(x.trim().into()))
    } else {
        Ok(serde_json::from_str(&x)?)
    }
}
pub fn media_url(url: &str) -> bool {
    re(r"^https://media\.prompt-motion\.com/[\w./-]+$").is_match(url)
}
type CommandHandler = fn(&[String]) -> Result<i32>;
pub fn resolve(name: &str) -> Result<CommandHandler> {
    Ok(match name {
        "build" => |_| pm::build_cards(),
        "build_pm" => |_| pm::build_pm(),
        "build_pm_ko" => pm::build_pm_ko,
        "build_card_anim" => card::run,
        "build_hf" => |_| hf::build(),
        "build_hf_ko" => hf::translate,
        "build_hf_thumbs" => thumbs::run,
        "fetch_posters" => thumbs::fetch_posters,
        "build_herk" => |args| crate::herk::run("build_herk", args),
        "build_herk_ko" => |args| crate::herk::run("build_herk_ko", args),
        "build_cokac" => |_| crate::cokac::build(),
        "animskills" => crate::animskills::run,
        "export_kb" => crate::gallery::export,
        "eval_recommend" => crate::eval_recommend::run,
        "verify" => crate::verify::run,
        "normalize" | "tts-normalize" => crate::normalize::cli,
        _ => bail!("없는 개발 명령: {name}"),
    })
}

fn workers(args: &[String], default: usize) -> Result<usize> {
    let n = opt(args, "--workers")
        .map(str::parse)
        .transpose()?
        .unwrap_or(default);
    anyhow::ensure!(n > 0, "max_workers must be greater than 0");
    Ok(n)
}
fn parallel<T: Sync, R: Send>(
    items: &[T],
    workers: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<(usize, R)> {
    use std::sync::{Mutex, mpsc};
    let next = Mutex::new(0);
    let (tx, rx) = mpsc::channel();
    thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            let next = &next;
            let tx = tx.clone();
            let f = &f;
            scope.spawn(move || {
                loop {
                    let i = {
                        let mut n = next.lock().unwrap();
                        let i = *n;
                        *n += 1;
                        i
                    };
                    let Some(item) = items.get(i) else { break };
                    if tx.send((i, f(item))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        rx.into_iter().collect()
    })
}
fn repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(x) => if *x { "True" } else { "False" }.into(),
        Value::String(t) => {
            let quote = if t.contains('\'') && !t.contains('"') {
                '"'
            } else {
                '\''
            };
            let mut out = quote.to_string();
            for c in t.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c == quote => {
                        out.push('\\');
                        out.push(c)
                    }
                    c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push(quote);
            out
        }
        Value::Array(a) => format!("[{}]", a.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", repr(&json!(k)), repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => v.to_string(),
    }
}
fn pairs_repr(m: &Map<String, Value>, limit: usize) -> String {
    format!(
        "[{}]",
        m.iter()
            .take(limit)
            .map(|(k, v)| format!("({}, {})", repr(&json!(k)), repr(v)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn sort_top(v: &Value) -> Value {
    let mut keys = v.as_object().unwrap().keys().collect::<Vec<_>>();
    keys.sort();
    Value::Object(
        keys.into_iter()
            .map(|k| (k.clone(), v[k].clone()))
            .collect(),
    )
}

fn rounded(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap_or(value)
}
