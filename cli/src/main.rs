use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[cfg(test)]
fn skill() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("skills/meta-motion")
}

#[cfg(not(test))]
fn skill() -> PathBuf {
    // Launchers pass the install root. Only a binary in the local Cargo tree
    // can infer it. Never treat an unrelated working directory as a plugin.
    static SKILL: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    SKILL
        .get_or_init(|| {
            meta_common::process::plugin_root("META_MOTION_ROOT")
                .map(|root| root.join("skills/meta-motion"))
                .unwrap_or_default()
        })
        .clone()
}
fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(path)?)
}
fn read_json(path: &Path) -> Result<Value> {
    let bytes =
        fs::read(path).with_context(|| format!("{} 파일을 읽지 못했습니다", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("{} JSON 오류", path.display()))
}
fn pretty(value: &Value, indent: usize) -> String {
    let spaces = vec![b' '; indent];
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(&spaces);
    value
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut out, formatter,
        ))
        .expect("JSON");
    String::from_utf8(out).expect("UTF-8")
}

mod animskills;
mod catalog;
mod cdp;
mod check;
mod cokac;
mod dev;
mod eval_recommend;
mod film;
mod fonts;
mod gallery;
#[cfg(test)]
#[path = "../tests/support/guidance.rs"]
mod guidance;
mod herk;
mod hf;
mod motion;
mod narrate;
mod normalize;
mod official;
mod paths;
mod recommend;
mod tools;
mod verify;

fn opt<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.windows(2).find(|p| p[0] == key).map(|p| p[1].as_str())
}
fn words<'a>(args: &'a [String], key: &str) -> Vec<&'a str> {
    args.iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[*i - 1] != key))
        .map(|(_, a)| a.as_str())
        .collect()
}
fn require_data() -> Result<()> {
    let root = skill();
    anyhow::ensure!(
        !root.as_os_str().is_empty() && root.join("data").is_dir(),
        "자료 폴더를 찾을 수 없습니다. 플러그인의 bin/meta-motion으로 실행하거나 META_MOTION_ROOT를 플러그인 루트로 지정하세요."
    );
    Ok(())
}
fn run(args: &[String]) -> Result<i32> {
    if let [first, tail @ ..] = args {
        match first.as_str() {
            "fonts" => {
                require_data()?;
                return fonts::run(tail);
            }
            "dev" => {
                let (name, args) = tail
                    .split_first()
                    .context("사용법: meta-motion dev <이름>")?;
                let command = dev::resolve(name)?;
                if !matches!(name.as_str(), "verify" | "normalize" | "tts-normalize") {
                    require_data()?;
                }
                return command(args);
            }
            _ => {}
        }
    }
    let (flags, rest): (Vec<_>, Vec<_>) = args
        .iter()
        .cloned()
        .partition(|arg| matches!(arg.as_str(), "-h" | "-v"));
    let (cmd, tail) = match rest.split_first() {
        Some((name, args)) if !name.starts_with("--") => (name.as_str(), args),
        _ => ("", rest.as_slice()),
    };
    let mut params = tail.to_vec();
    if matches!(
        cmd,
        "" | "list"
            | "show"
            | "fields"
            | "examples"
            | "example"
            | "order"
            | "search"
            | "theme"
            | "mixes"
            | "recommend"
            | "film"
            | "technique"
            | "registry"
            | "add"
            | "registry-add"
    ) || tail.iter().any(|a| a == "--template")
    {
        require_data()?;
    }
    if matches!(
        cmd,
        "list"
            | "show"
            | "fields"
            | "examples"
            | "example"
            | "order"
            | "search"
            | "theme"
            | "mixes"
    ) {
        params.extend(flags);
        return motion::run(cmd, &params);
    }
    motion::validate_template(tail)?;
    match cmd {
        "" => gallery::run(tail),
        "check" => check::run(tail),
        "setup" => meta_common::setup::run_code("meta-motion", tail),
        "recommend" | "film" => {
            params.extend(flags);
            if cmd == "film" {
                film::run(&params)
            } else {
                recommend::run(&params)
            }
        }
        "narrate" => narrate::run(tail),
        "verify" => {
            if let Some(flag) = flags.last()
                && !tail.iter().any(|v| v == "--size")
            {
                params.push("--size".into());
                params.push(
                    if flag == "-v" {
                        "1080x1920"
                    } else {
                        "1920x1080"
                    }
                    .into(),
                );
            }
            verify::run(&params)
        }
        "official" => official::run(tail),
        "technique" => cokac::run(tail),
        "registry" => hf::search(tail),
        "add" | "registry-add" => hf::add(tail),
        _ => {
            print!("{}", include_str!("contracts/help.txt"));
            Ok(0)
        }
    }
}
fn main() {
    #[allow(deprecated)] // meta-common과 같은 ring 공급자를 사용한다.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let result = run(&env::args().skip(1).collect::<Vec<_>>());
    std::process::exit(result.unwrap_or_else(|err| {
        eprintln!("{err:#}");
        1
    }))
}

#[cfg(test)]
mod docs {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn documented_commands_are_dispatched() -> Result<()> {
        let invocation = regex::Regex::new(
            r#"(?:bin/meta-motion"?|"\$M") +(dev +)?([a-z][a-z0-9_-]*)(?:\s|[`"|)]|$)"#,
        )?;
        let legacy = regex::Regex::new(r"(?i)\b(?:python3?|py)\s+[^\n`]*\.py\b")?;
        let mut cases = BTreeSet::new();
        for file in [
            "README.md",
            "commands/setup.md",
            "docs/rust-port.md",
            "skills/meta-motion/SKILL.md",
            "skills/meta-motion/references/art-director.md",
            "skills/meta-motion/references/kit-rules.md",
        ] {
            let text = fs::read_to_string(Path::new("..").join(file))?;
            assert!(!legacy.is_match(&text), "{file}");
            for c in invocation.captures_iter(&text) {
                cases.insert((c.get(1).is_some(), c[2].to_owned()));
            }
        }
        assert!(cases.len() >= 25, "{cases:?}");
        for (is_dev, cmd) in cases {
            if is_dev {
                let _handler = dev::resolve(&cmd)?;
                continue;
            }
            // CLI에서 인자 없이 실행하면 사용법만 출력하는 명령과 로컬 조회만 실행한다.
            let example = match cmd.as_str() {
                "show" | "fields" => vec!["I02"],
                "order" => vec!["I02", "T01"],
                "search" => vec!["자막"],
                "list" => vec!["--cards"],
                "setup" => vec!["--only", "invalid"],
                "fonts" => vec!["templates"],
                "recommend" => vec!["__no_such_script__.txt"],
                "narrate" | "check" | "official" | "verify" | "film" | "add" | "registry-add" => {
                    vec![]
                }
                "registry" => vec!["karaoke"],
                "mixes" | "theme" | "technique" | "examples" | "example" | "help" => vec![],
                _ => panic!("문서의 명령을 확인하세요. {cmd}"),
            };
            let mut args = vec![cmd.clone()];
            args.extend(example.into_iter().map(str::to_string));
            let status = run(&args);
            if matches!(
                cmd.as_str(),
                "list"
                    | "show"
                    | "fields"
                    | "order"
                    | "search"
                    | "theme"
                    | "mixes"
                    | "registry"
                    | "fonts"
                    | "help"
            ) {
                assert_eq!(status?, 0, "{cmd}");
            }
        }
        Ok(())
    }
}
