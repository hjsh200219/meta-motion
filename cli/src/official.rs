const HELP: &str = "공식 안내 이미지 받기 — `meta-motion official <페이지 URL> --out <폴더> [--screens-only]`.\n\n사용법 안내 영상에 실제 앱 화면이 필요할 때 미러링·화면 녹화·기기 조작 대신 그 서비스 회사의 공식 지원 문서\n(support.apple.com 등)에 실린 화면 이미지를 쓴다(2026-11-07 사용자 지시). 페이지의 <img> 를 alt 문구와 함께 받아\n`official.json`(페이지·받은 날·이미지마다 url·alt·kind·file)에 남긴다. alt 는 그 화면이 무엇인지 공식 문서가 적은 설명이라\n장면 배치와 보고의 출처로 쓴다. 표준 라이브러리만 쓴다.\n";
use anyhow::{Result, anyhow, bail};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    path::Path,
    time::Duration,
};
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};
use url::Url;

const OFFICIAL: &[&str] = &[
    "support.apple.com",
    "developer.apple.com",
    "apple.com",
    "support.google.com",
    "developers.google.com",
    "cs.kakao.com",
    "help.naver.com",
    "help.instagram.com",
    "faq.whatsapp.com",
    "support.microsoft.com",
    "learn.microsoft.com",
    "help.netflix.com",
    "support.samsung.com",
    "samsung.com",
];
const MAX_BYTES: usize = 20 * 1024 * 1024;
pub fn is_official(url: &str) -> bool {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_lowercase))
        .is_some_and(|h| {
            OFFICIAL
                .iter()
                .any(|d| h == *d || h.ends_with(&format!(".{d}")))
        })
}
pub fn parse_images(html: &str, page: &str) -> Vec<Value> {
    let Ok(base) = Url::parse(page) else {
        return vec![];
    };
    let strip = fancy_regex::Regex::new(r"(?is)<(script|style|noscript)\b.*?</\1\s*>").unwrap();
    let body = strip.replace_all(html, "");
    let image = Regex::new(r"(?is)<img\b[^>]*>").unwrap();
    let attrs = Regex::new(r#"(?s)([\w-]+)\s*=\s*("([^"]*)"|'([^']*)')"#).unwrap();
    let ext = Regex::new(r"\.(png|jpe?g|webp|gif|svg)$").unwrap();
    let mut seen = HashSet::new();
    let mut out = vec![];
    for tag in image.find_iter(&body) {
        let a: std::collections::HashMap<_, _> = attrs
            .captures_iter(tag.as_str())
            .map(|c| {
                (
                    c[1].to_lowercase(),
                    html_escape::decode_html_entities(
                        c.get(3).or_else(|| c.get(4)).unwrap().as_str(),
                    )
                    .into_owned(),
                )
            })
            .collect();
        let src = a
            .get("src")
            .filter(|v| !v.is_empty())
            .or_else(|| a.get("data-src"))
            .map(String::as_str)
            .unwrap_or("");
        if src.is_empty() || src.starts_with("data:") {
            continue;
        }
        let Ok(url) = base.join(src) else { continue };
        if !["http", "https"].contains(&url.scheme()) {
            continue;
        }
        let path = url.path().to_lowercase();
        let name = path.rsplit('/').next().unwrap_or("");
        if seen.contains(url.as_str())
            || name.contains("beacon")
            || name.contains("pixel")
            || !ext.is_match(&path)
        {
            continue;
        }
        seen.insert(url.to_string());
        out.push(json!({"url":url.as_str(),"alt":a.get("alt").map(|v|v.trim()).unwrap_or(""),"kind":if path.contains("icon"){"icon"}else{"screen"}}));
    }
    out
}
fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(n);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
pub fn file_names(images: &[Value]) -> Vec<String> {
    images
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let u = Url::parse(m["url"].as_str().unwrap()).unwrap();
            format!(
                "{:02}-{}",
                i + 1,
                unquote(u.path().rsplit('/').next().unwrap_or(""))
            )
        })
        .collect()
}
fn v4_global(ip: std::net::Ipv4Addr) -> bool {
    let n = u32::from(ip);
    ![
        (0x00000000, 8),
        (0x0a000000, 8),
        (0x7f000000, 8),
        (0xa9fe0000, 16),
        (0xac100000, 12),
        (0xc0000000, 29),
        (0xc00000aa, 31),
        (0xc0000200, 24),
        (0xc0a80000, 16),
        (0xc6120000, 15),
        (0xc6336400, 24),
        (0xcb007100, 24),
        (0xf0000000, 4),
        (0x64400000, 10),
    ]
    .iter()
    .any(|(base, bits)| n >> (32 - bits) == base >> (32 - bits))
}
pub fn is_global(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => v4_global(ip),
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return v4_global(v4);
            }
            let n = u128::from(ip);
            ![
                (1, 128),
                (0, 128),
                (0x100_u128 << 112, 64),
                (0x2001_u128 << 112, 23),
                (0x20010db8_u128 << 96, 32),
                (0xfc_u128 << 120, 7),
                (0xfe80_u128 << 112, 10),
            ]
            .iter()
            .any(|(base, bits)| {
                if *bits == 128 {
                    n == *base
                } else {
                    n >> (128 - bits) == base >> (128 - bits)
                }
            })
        }
    }
}
pub fn safe_url_with(url: &str, resolve: impl Fn(&str) -> Vec<IpAddr>) -> bool {
    let Ok(u) = Url::parse(url) else { return false };
    if !["http", "https"].contains(&u.scheme()) {
        return false;
    }
    let Some(host) = u.host_str() else {
        return false;
    };
    let h = host.trim_matches(['[', ']']);
    let addresses = h
        .parse::<IpAddr>()
        .map(|ip| vec![ip])
        .unwrap_or_else(|_| resolve(h));
    !addresses.is_empty() && addresses.iter().copied().all(is_global)
}
#[derive(Debug)]
struct PublicResolver;
impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let addrs = DefaultResolver::default().resolve(uri, config, timeout)?;
        if !addrs.iter().all(|a| is_global(a.ip())) {
            return Err(std::io::Error::other("공인 주소가 아닌 상대에 접속됨").into());
        }
        Ok(addrs)
    }
}
fn read_capped(mut r: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    r.by_ref().take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        bail!("응답이 {limit}바이트를 넘음");
    }
    Ok(bytes)
}
fn get(url: &str) -> Result<Vec<u8>> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), PublicResolver);
    let mut current = Url::parse(url)?;
    for _ in 0..11 {
        if !safe_url_with(current.as_str(), |host| {
            (host, 0)
                .to_socket_addrs()
                .map(|a| a.map(|a| a.ip()).collect())
                .unwrap_or_default()
        }) {
            bail!("받지 않음(공인 http(s) 주소 아님): {current}");
        }
        let mut r = agent
            .get(current.as_str())
            .header(
                "User-Agent",
                "Mozilla/5.0 (Macintosh) meta-motion-official/1",
            )
            .call()?;
        if r.status().is_redirection() {
            let location = r
                .headers()
                .get("location")
                .ok_or_else(|| anyhow!("리다이렉트 주소 없음"))?
                .to_str()?;
            current = current.join(location)?;
            continue;
        }
        if !r.status().is_success() {
            bail!(
                "HTTP Error {}: {}",
                r.status().as_u16(),
                r.status().canonical_reason().unwrap_or("")
            );
        }
        return read_capped(r.body_mut().as_reader(), MAX_BYTES);
    }
    bail!("리다이렉트 횟수 초과")
}
pub fn save_with(
    page: &str,
    html: &str,
    out: &Path,
    today: &str,
    screens: bool,
    mut get: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Value> {
    let mut images = parse_images(html, page);
    if screens {
        images.retain(|m| m["kind"] == "screen");
    }
    crate::paths::output(out, "official.json")?;
    std::fs::create_dir_all(out)?;
    let names = file_names(&images);
    for name in &names {
        if name.contains(['/', '\\']) {
            bail!("이미지 파일 이름에 경로 문자가 있음: {name}");
        }
        crate::paths::output(out, name)?;
    }
    for (m, name) in images.iter_mut().zip(names) {
        crate::paths::write(out, &name, get(m["url"].as_str().unwrap())?)?;
        m["file"] = json!(name);
    }
    let rec = json!({"page":page,"official":is_official(page),"fetched":today,"images":images});
    crate::paths::write(out, "official.json", crate::pretty(&rec, 2))?;
    Ok(rec)
}
pub fn run(args: &[String]) -> Result<i32> {
    if args.is_empty() || ["-h", "--help", "help"].contains(&args[0].as_str()) {
        println!("{}", HELP.trim());
        return Ok(0);
    }
    let page = &args[0];
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
        .unwrap_or("official");
    if !is_official(page) {
        eprintln!("경고: 공식 지원 도메인이 아님 — {page} (그 회사가 운영하는 페이지인지 확인)");
    }
    let bytes = get(page)?;
    let html = String::from_utf8_lossy(&bytes);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let rec = save_with(
        page,
        &html,
        Path::new(out),
        &today,
        args.iter().any(|a| a == "--screens-only"),
        get,
    )?;
    for m in rec["images"].as_array().unwrap() {
        println!(
            "{}\t{}\t{}",
            m["file"].as_str().unwrap(),
            m["kind"].as_str().unwrap(),
            m["alt"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("(alt 없음)")
        );
    }
    println!(
        "이미지 {}장 → {out}/official.json",
        rec["images"].as_array().unwrap().len()
    );
    Ok(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn reject_linked_downloads() -> Result<()> {
        for name in ["official.json", "01-screen.png"] {
            let tmp = tempfile::tempdir()?;
            let outside = tmp.path().join("outside");
            let out = tmp.path().join("out");
            std::fs::create_dir(&out)?;
            std::fs::write(&outside, "safe")?;
            std::os::unix::fs::symlink(&outside, out.join(name))?;
            assert!(
                save_with(
                    "https://support.apple.com/",
                    r#"<img src="/screen.png">"#,
                    &out,
                    "2026-11-07",
                    false,
                    |_| Ok(vec![0])
                )
                .is_err()
            );
            assert_eq!(std::fs::read_to_string(outside)?, "safe");
        }
        Ok(())
    }
    #[test]
    fn safe_sources_and_caps() {
        for url in [
            "http://127.0.0.1/a.png",
            "http://[::1]/a.png",
            "file:///etc/passwd",
            "http://169.254.169.254/latest",
            "http://100.64.1.1/a.png",
        ] {
            assert!(!safe_url_with(url, |_| vec![]));
        }
        assert!(safe_url_with("https://cdn.example/a.png", |_| vec![
            "17.253.1.1".parse().unwrap()
        ]));
        assert!(!safe_url_with("https://cdn.example/a.png", |_| vec![
            "17.253.1.1".parse().unwrap(),
            "10.0.0.5".parse().unwrap()
        ]));
        assert!(read_capped(&b"0123456789"[..], 10).is_ok());
        assert!(read_capped(&b"01234567890"[..], 10).is_err());
        assert!(is_official("https://support.apple.com/a"));
        assert!(!is_official("https://support.apple.com.evil.example/a"));
    }
    #[test]
    fn parse_and_save() {
        let html = r#"<img src="/beacon.png"><img src="/icon.png"><img src="/screen.jpg?a=1" alt="&#x27;코드 사용&#x27;"><img src="/screen.jpg?a=1" alt="중복"><img data-src="//cdn.example/two.webp"><script>let x='<img src="/x.png">'</script><img src="file:///etc/a.png"><img src="data:a.png">"#;
        let images = parse_images(html, "https://support.apple.com/a");
        assert_eq!(images.len(), 3);
        assert_eq!(images[1]["alt"], "'코드 사용'");
        assert_eq!(
            file_names(&images),
            ["01-icon.png", "02-screen.jpg", "03-two.webp"]
        );
        for screens in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut calls = vec![];
            let rec = save_with(
                "https://support.apple.com/a",
                html,
                dir.path(),
                "2026-11-07",
                screens,
                |u| {
                    calls.push(u.to_owned());
                    Ok(b"fake".to_vec())
                },
            )
            .unwrap();
            assert_eq!(calls.len(), if screens { 2 } else { 3 });
            assert_eq!(
                rec,
                crate::read_json(&dir.path().join("official.json")).unwrap()
            );
        }
    }
    #[test]
    fn encoded_paths_cannot_escape_output() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("01-")).unwrap();
        let err = save_with(
            "https://support.apple.com/a",
            r#"<img src="https://cdn.example/%2F..%2F..%2Fa.png">"#,
            dir.path(),
            "2026-11-07",
            false,
            |_| Ok(b"fake".to_vec()),
        )
        .unwrap_err();
        assert!(err.to_string().contains("경로"));
    }
    #[test]
    fn rebinding_is_blocked_before_loopback_connect() {
        let cfg = ureq::Agent::config_builder().proxy(None).build();
        let agent = ureq::Agent::with_parts(cfg, DefaultConnector::default(), PublicResolver);
        let err = agent
            .get("http://127.0.0.1:9/")
            .call()
            .unwrap_err()
            .to_string();
        assert!(err.contains("공인"), "{err}");
    }
}

#[cfg(test)]
mod differential {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};
    #[test]
    #[ignore = "차등 시험은 Python 필요"]
    fn all_saved_html_images_and_records_match_baseline() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("official.py");
        let source = Command::new("git")
            .args(["show", "161dcc9:skills/meta-motion/official.py"])
            .current_dir(root)
            .output()
            .unwrap();
        assert!(source.status.success());
        std::fs::write(&old, source.stdout).unwrap();
        fn htmls(dir: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let p = entry.unwrap().path();
                if p.is_dir() {
                    htmls(&p, out)
                } else if p.extension().is_some_and(|e| e == "html") {
                    out.push(std::fs::read_to_string(p).unwrap());
                }
            }
        }
        let mut pages=vec![r#"<img src="/beacon.png"><img src="/icon.png"><img src="/screen.jpg?a=1" alt="&#x27;코드 사용&#x27;"><img src="/screen.jpg?a=1" alt="중복"><img data-src="//cdn.example/two.webp"><script>let x='<img src="/x.png">'</script><img src="file:///etc/a.png"><img src="data:a.png">"#.to_owned()];
        htmls(&root.join("skills/meta-motion/data"), &mut pages);
        assert_eq!(pages.len(), 153);
        let script = r#"import json,sys,official
pages=json.load(sys.stdin)
out=[]
for page in pages:
 imgs=official.parse_images(page,'https://support.apple.com/a')
 out.append([imgs,official.file_names(imgs)])
print(json.dumps(out,ensure_ascii=False))
"#;
        let mut process = Command::new("python3")
            .args(["-c", script])
            .current_dir(temp.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = serde_json::to_vec(&pages).unwrap();
        let mut stdin = process.stdin.take().unwrap();
        let writer = std::thread::spawn(move || {
            stdin.write_all(&input).unwrap();
        });
        let result = process.wait_with_output().unwrap();
        writer.join().unwrap();
        assert!(result.status.success());
        let old: Value = serde_json::from_slice(&result.stdout).unwrap();
        for (i, page) in pages.iter().enumerate() {
            let images = parse_images(page, "https://support.apple.com/a");
            assert_eq!(json!(images), old[i][0], "HTML {i}");
            assert_eq!(json!(file_names(&images)), old[i][1], "HTML {i} names");
        }
        let old_dir = temp.path().join("old");
        let new_dir = temp.path().join("new");
        let fixture = temp.path().join("fixture.html");
        std::fs::write(&fixture, &pages[0]).unwrap();
        let script = "import official,pathlib,sys; official.save('https://support.apple.com/a',pathlib.Path(sys.argv[1]).read_text(),sys.argv[2],get=lambda u:b'fake',today='2026-11-07')";
        let result = Command::new("python3")
            .args(["-c", script])
            .arg(&fixture)
            .arg(&old_dir)
            .current_dir(temp.path())
            .output()
            .unwrap();
        assert!(result.status.success());
        save_with(
            "https://support.apple.com/a",
            &pages[0],
            &new_dir,
            "2026-11-07",
            false,
            |_| Ok(b"fake".to_vec()),
        )
        .unwrap();
        for entry in std::fs::read_dir(old_dir).unwrap() {
            let entry = entry.unwrap();
            assert_eq!(
                std::fs::read(entry.path()).unwrap(),
                std::fs::read(new_dir.join(entry.file_name())).unwrap()
            );
        }
        eprintln!(
            "official differential {} HTML image lists and names, 1 generated tree, 0 differences",
            pages.len()
        );
    }
}
