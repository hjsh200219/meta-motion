//! Child processes must not resolve executables, configuration or modules in the caller's project.
use anyhow::{Context, Result, ensure};
use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

pub fn search_path() -> Vec<PathBuf> {
    meta_common::process::search_path()
        .into_iter()
        .filter(|dir| {
            !dir.components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case("node_modules"))
        })
        .collect()
}

fn resolve(program: &str, dirs: &[PathBuf]) -> Result<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{program}.{}", if program == "npx" { "cmd" } else { "exe" })
    } else {
        program.to_owned()
    };
    dirs.iter()
        .map(|dir| dir.join(&exe))
        .find(|file| {
            let Ok(metadata) = file.metadata() else {
                return false;
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o111 == 0 {
                    return false;
                }
            }
            metadata.is_file()
        })
        .with_context(|| format!("{program} 실행 파일을 찾을 수 없습니다"))
}

pub fn available(program: &str) -> bool {
    resolve(program, &search_path()).is_ok()
}

/// Keep the returned directory alive until the child exits, including on timeout.
pub fn command(program: &str) -> Result<(TempDir, Command)> {
    let dirs = search_path();
    let path = env::join_paths(&dirs)?;
    let exe = if program == "edb-p" {
        let home = meta_common::jev::home();
        ensure!(home.is_absolute(), "홈 폴더를 찾지 못했습니다");
        home.join(".local/bin/edb-p")
    } else {
        resolve(program, &dirs)?
    };
    let work = tempfile::Builder::new()
        .prefix("meta-motion-tool-")
        .tempdir()?;
    let mut child = Command::new(exe);
    child
        .current_dir(work.path())
        .env("PATH", path)
        .env_remove("BASH_ENV")
        .env_remove("ENV");
    match program {
        "npx" | "node" | "edb-p" => {
            for key in [
                "NODE_OPTIONS",
                "NODE_PATH",
                "INIT_CWD",
                "npm_execpath",
                "npm_node_execpath",
                "GEMINI_API_KEY",
            ] {
                child.env_remove(key);
            }
            if program == "npx" {
                // A private package boundary stops npm from discovering a project above TMPDIR.
                fs::write(work.path().join("package.json"), r#"{"private":true}"#)?;
                for (name, _) in env::vars_os() {
                    if matches!(
                        name.to_string_lossy().to_ascii_lowercase().as_str(),
                        "npm_config_prefix"
                            | "npm_config_local_prefix"
                            | "npm_config_globalconfig"
                            | "npm_config_userconfig"
                            | "npm_config_node_options"
                            | "npm_config_script_shell"
                            | "npm_config_workspace"
                            | "npm_config_workspaces"
                    ) {
                        child.env_remove(name);
                    }
                }
                child
                    .env("npm_config_userconfig", work.path().join("user.npmrc"))
                    .env("npm_config_globalconfig", work.path().join("global.npmrc"));
            }
        }
        "git" => {
            for (name, _) in env::vars_os() {
                if name.to_string_lossy().starts_with("GIT_") {
                    child.env_remove(name);
                }
            }
            let mut hooks = OsString::from("core.hooksPath=");
            hooks.push(work.path().join("no-hooks"));
            child
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", work.path().join("global.gitconfig"))
                .env(
                    "GIT_CEILING_DIRECTORIES",
                    work.path().parent().context("임시 폴더 상위 경로 없음")?,
                )
                .env("GIT_TERMINAL_PROMPT", "0")
                .arg("-c")
                .arg(hooks)
                .args(["-c", "core.fsmonitor=false", "-c", "core.symlinks=false"]);
        }
        _ => {}
    }
    Ok((work, child))
}

/// Only cache operations may enter a repository. Clones use an absolute destination.
pub fn git(dir: Option<&Path>, args: &[&str]) -> Result<String> {
    let (_work, mut cmd) = command("git")?;
    if let Some(path) = dir {
        let dir = std::path::absolute(path)?;
        if let Some(parent) = dir.parent() {
            cmd.env("GIT_CEILING_DIRECTORIES", parent);
        }
        cmd.arg("-C").arg(dir);
    }
    let result = cmd.args(args).output()?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}
