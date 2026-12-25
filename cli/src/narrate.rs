//! Fish 장면 합성. 문장 MP3 캐시와 ffmpeg 필터는 기존 내레이션의 파일 계약이다.
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

const ENDPOINT: &str = "https://api.fish.audio/v1/tts";
const REFERENCE: &str = "4e118bfbb83e401c84699c09b5f08257";
const MODEL: &str = "s2.1-pro";
const MIN_BYTES: usize = 10 * 1024;
const USAGE: &str = "장면별 내레이션 — `meta-motion narrate <대본.txt> --out <폴더> [--dry-run] [--force] [--tempo 1.21]`.\n\nsetup 저장소(또는 환경변수·workspace .env)에서 Fish Audio 키를 꺼내 합성한다(키는 찍지 않는다).\n장면은 recommend 와 같은 규칙(빈 줄로 나눈 문단, 빈 줄이 없으면 줄마다). 결과 track.wav · seg-NN.wav · segments.json · `--durs` 한 줄.\n필요: ffmpeg·ffprobe. 키가 없으면 `meta-motion setup --only fish`.\n";

fn js_number(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < (i64::MAX as f64) {
        json!(n as i64)
    } else {
        json!(n)
    }
}
fn number_text(n: f64) -> String {
    js_number(n).to_string()
}
fn js_fixed(n: f64, digits: usize) -> String {
    // Number.toFixed rounds an exact binary midpoint upward. Rust formatting
    // uses ties-to-even, so 1.125 seconds must be formatted explicitly as 1.13.
    if !n.is_finite() || n.abs() >= 1e21 {
        return number_text(n);
    }
    let bits = n.abs().to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let mantissa = (bits & ((1_u64 << 52) - 1)) | if exponent == 0 { 0 } else { 1_u64 << 52 };
    let power = if exponent == 0 {
        -1074
    } else {
        exponent - 1075
    };
    let scaled = mantissa as u128 * 10_u128.pow(digits as u32);
    let integer = if power >= 0 {
        scaled << power
    } else {
        let shift = (-power) as u32;
        if shift >= 128 {
            0
        } else {
            let quotient = scaled >> shift;
            let remainder = scaled & ((1_u128 << shift) - 1);
            quotient + u128::from(remainder >= (1_u128 << (shift - 1)))
        }
    };
    let sign = if n < 0.0 { "-" } else { "" };
    if digits == 0 {
        return format!("{sign}{integer}");
    }
    let scale = 10_u128.pow(digits as u32);
    format!("{sign}{}.{:0digits$}", integer / scale, integer % scale)
}
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}
fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}
fn scene_texts(text: &str) -> Vec<String> {
    let paragraphs = regex::Regex::new(r"\n[\t\n\x0B\x0C\r \u{00A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]*\n").unwrap();
    let mut scenes: Vec<_> = paragraphs
        .split(text.trim_matches(js_space))
        .map(|s| s.trim_matches(js_space))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if scenes.len() == 1 {
        scenes = scenes[0]
            .split('\n')
            .map(|s| s.trim_matches(js_space))
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
    }
    scenes
        .into_iter()
        .map(|s| {
            regex::Regex::new(r"\n+")
                .unwrap()
                .replace_all(&s, " ")
                .into_owned()
        })
        .collect()
}
pub fn cache_key(text: &str) -> String {
    let request = json!({"text":text,"v":crate::normalize::NORMALIZER_VERSION,"provider":"fish","referenceId":REFERENCE,"model":MODEL,"prosody":{"speed":1}});
    format!("{:x}", Sha256::digest(request.to_string().as_bytes()))[..32].into()
}
fn voice() -> Value {
    json!({"referenceId":REFERENCE,"model":MODEL,"prosody":{"speed":1},"format":"mp3"})
}
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<_> = text.char_indices().collect();
    for (i, (offset, c)) in chars.iter().enumerate() {
        if js_space(*c) && i > 0 && matches!(chars[i - 1].1, '.' | '!' | '?') {
            let part = text[start..*offset].trim_matches(js_space);
            if !part.is_empty() {
                out.push(part.into());
            }
            start = *offset;
        }
    }
    let part = text[start..].trim_matches(js_space);
    if !part.is_empty() {
        out.push(part.into());
    }
    out
}
fn probe(file: &Path) -> Result<f64> {
    let (_work, mut cmd) = crate::tools::command("ffprobe")?;
    let output = cmd
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()?;
    if !output.status.success() {
        bail!("ffprobe 실패: {}", String::from_utf8_lossy(&output.stderr));
    }
    Ok(String::from_utf8(output.stdout)?.trim().parse()?)
}
fn ffmpeg(args: &[String]) -> Result<()> {
    let (_work, mut cmd) = crate::tools::command("ffmpeg")?;
    let status = cmd
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if !status.success() {
        bail!("ffmpeg 실패 ({})", status.code().unwrap_or(1));
    }
    Ok(())
}
fn synth(text: &str, file: &Path, key: &str, endpoint: &str) -> Result<()> {
    let body = json!({"text":text,"reference_id":REFERENCE,"format":"mp3","prosody":{"speed":1}})
        .to_string();
    #[allow(deprecated)]
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .build();
    let config = ureq::config::Config::builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(900)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .post(endpoint)
        .header("Authorization", &format!("Bearer {key}"))
        .header("Content-Type", "application/json")
        .header("model", MODEL)
        .send(body.as_bytes())
        .map_err(|error| anyhow::anyhow!("{}", meta_common::jev::scrub(&error.to_string(), key)))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let text = response.body_mut().read_to_string().unwrap_or_default();
        bail!(
            "Fish Audio {status}: {}",
            meta_common::jev::scrub(&text.chars().take(200).collect::<String>(), key)
        );
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()?;
    if bytes.len() < MIN_BYTES {
        bail!("오디오가 너무 작다 ({}B) — 빈 응답 의심", bytes.len());
    }
    fs::write(file, bytes)?;
    Ok(())
}

pub fn execute(
    args: &[String],
    key: Option<&str>,
    endpoint: &str,
    log: &mut impl Write,
) -> Result<i32> {
    let valued = ["--out", "--tempo", "--lead", "--gap", "--sent-gap"];
    let script = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || !valued.contains(&args[i - 1].as_str())))
        .map(|(_, a)| PathBuf::from(a));
    let Some(script) = script.filter(|s| s.exists()) else {
        eprintln!("사용: meta-motion narrate <대본.txt> --out <폴더> [--dry-run] [--force]");
        return Ok(2);
    };
    let out = PathBuf::from(crate::recommend::option(args, "--out").unwrap_or("narration"));
    let out = if out.is_absolute() {
        out
    } else {
        std::env::current_dir()?.join(out)
    };
    let mut clean = PathBuf::new();
    for component in out.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                clean.pop();
            }
            _ => clean.push(component.as_os_str()),
        }
    }
    let out = clean;
    let parse = |name, default: &str| -> Result<f64> {
        Ok(crate::recommend::option(args, name)
            .unwrap_or(default)
            .parse()?)
    };
    let tempo = parse("--tempo", "1.21")?;
    let lead = parse("--lead", "0.8")?;
    let gap = parse("--gap", "0.6")?;
    let sent_gap = parse("--sent-gap", "0.35")?;
    let dry = args.iter().any(|a| a == "--dry-run");
    let force = args.iter().any(|a| a == "--force");
    let sc = scene_texts(&fs::read_to_string(script)?);
    if sc.is_empty() {
        eprintln!("장면 0개");
        return Ok(1);
    }
    let cache = out.join("cache");
    fs::create_dir_all(&cache)?;
    writeln!(
        log,
        "장면 {}개 · fish {MODEL} · prosody 1 × atempo {}",
        sc.len(),
        number_text(tempo)
    )?;
    let mut billed = 0;
    let mut hits = 0;
    let mut parts = Vec::new();
    for (i, scene) in sc.iter().enumerate() {
        let normalized = crate::normalize::normalize(scene);
        let text = normalized["text"].as_str().unwrap_or("");
        let changes = normalized["changes"].as_array().unwrap();
        writeln!(
            log,
            "[{}/{}] {}자 → {}자 · 읽기 치환 {}건",
            i + 1,
            sc.len(),
            utf16_len(scene),
            utf16_len(text),
            changes.len()
        )?;
        for c in changes {
            writeln!(log, "    {} → {}", c["from"], c["to"])?;
        }
        if dry {
            billed += utf16_len(text);
            continue;
        }
        let mut mp3s = Vec::new();
        for sentence in sentences(text) {
            let mp3 = cache.join(format!("{}.mp3", cache_key(&sentence)));
            if !force && mp3.exists() {
                hits += 1;
            } else {
                let key = key.context(
                    "FISH_AUDIO_API_KEY 없음 — meta-motion setup 으로 Fish Audio 키를 저장하세요",
                )?;
                synth(&sentence, &mp3, key, endpoint)?;
                billed += utf16_len(&sentence);
            }
            mp3s.push(mp3);
        }
        parts.push((i, text.to_owned(), mp3s));
    }
    if dry {
        writeln!(log, "[dry-run] 예상 과금 {billed}자 · 호출 없음")?;
        return Ok(0);
    }
    let mut wavs = Vec::new();
    for (i, _, mp3s) in &parts {
        let wav = out.join(format!("seg-{:02}.wav", i + 1));
        let n = mp3s.len();
        let sents = mp3s
            .iter()
            .enumerate()
            .map(|(k, _)| {
                format!(
                    "[{k}:a]aresample=44100,aformat=channel_layouts=mono{}{}[s{k}]",
                    if tempo != 1.0 {
                        format!(",atempo={}", number_text(tempo))
                    } else {
                        String::new()
                    },
                    if k < n - 1 && sent_gap > 0.0 {
                        format!(",apad=pad_dur={}", number_text(sent_gap))
                    } else {
                        String::new()
                    }
                )
            })
            .collect::<Vec<_>>();
        let mut tail = Vec::new();
        if *i == 0 && lead > 0.0 {
            tail.push(format!("adelay={}:all=1", (lead * 1000.0 + 0.5).floor()));
        }
        if gap > 0.0 && *i < parts.len() - 1 {
            tail.push(format!("apad=pad_dur={}", number_text(gap)));
        }
        let graph = format!(
            "{};{}concat=n={n}:v=0:a=1{}[out]",
            sents.join(";"),
            (0..n).map(|k| format!("[s{k}]")).collect::<String>(),
            if tail.is_empty() {
                String::new()
            } else {
                format!(",{}", tail.join(","))
            }
        );
        let mut args = vec!["-y".into()];
        for m in mp3s {
            args.extend(["-i".into(), m.to_string_lossy().into_owned()]);
        }
        args.extend([
            "-filter_complex".into(),
            graph,
            "-map".into(),
            "[out]".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            "-ar".into(),
            "44100".into(),
            "-ac".into(),
            "1".into(),
            wav.to_string_lossy().into_owned(),
        ]);
        ffmpeg(&args)?;
        wavs.push(wav);
    }
    let durs: Vec<_> = wavs.iter().map(|w| probe(w)).collect::<Result<_>>()?;
    let list = out.join("concat.txt");
    fs::write(
        &list,
        wavs.iter()
            .map(|w| {
                format!(
                    "file '{}'\n",
                    w.to_string_lossy()
                        .replace('\\', "/")
                        .replace('\'', "'\\''")
                )
            })
            .collect::<String>(),
    )?;
    let track = out.join("track.wav");
    ffmpeg(&[
        "-y".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        list.to_string_lossy().into_owned(),
        "-c".into(),
        "copy".into(),
        track.to_string_lossy().into_owned(),
    ])?;
    let segments:Vec<_>=parts.iter().enumerate().map(|(k,(i,text,_))|json!({"scene":i+1,"text":sc[*i],"spoken":text,"file":wavs[k],"dur":js_number(js_fixed(durs[k],3).parse().unwrap_or(durs[k]))})).collect();
    let total = probe(&track)?;
    let result = json!({"voice":voice(),"tempo":js_number(tempo),"lead":js_number(lead),"gap":js_number(gap),"track":track,"total":js_number(total),"segments":segments});
    fs::write(out.join("segments.json"), crate::pretty(&result, 1))?;
    writeln!(
        log,
        "과금 {billed}자 · 캐시 적중 {hits} · 트랙 {} ({}s)",
        track.display(),
        js_fixed(total, 2)
    )?;
    writeln!(
        log,
        "--durs {}",
        durs.iter()
            .map(|d| js_fixed(*d, 2))
            .collect::<Vec<_>>()
            .join(",")
    )?;
    Ok(0)
}

pub fn run(args: &[String]) -> Result<i32> {
    if !args.iter().any(|a| !a.starts_with("--")) {
        println!("{USAGE}");
        return Ok(2);
    }
    let missing: Vec<_> = ["ffmpeg", "ffprobe"]
        .into_iter()
        .filter(|b| !crate::tools::available(b))
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "✗ 필요한 프로그램이 없습니다: {} — ffmpeg 를 설치하세요",
            missing.join(", ")
        );
        return Ok(1);
    }
    let dry = args.iter().any(|a| a == "--dry-run");
    let key = if dry {
        None
    } else {
        let (key, _) = meta_common::jev::Store::default().load_secret(
            "fish-audio",
            "FISH_AUDIO_API_KEY",
            "FISH_AUDIO_API_KEY",
        )?;
        if key.is_none() {
            eprintln!("✗ Fish Audio 키가 없습니다 — meta-motion setup --only fish");
            return Ok(1);
        }
        key
    };
    execute(
        args,
        key.as_deref(),
        ENDPOINT,
        &mut std::io::stdout().lock(),
    )
}

#[cfg(test)]
pub(crate) mod test_http;
#[cfg(test)]
mod tests;
