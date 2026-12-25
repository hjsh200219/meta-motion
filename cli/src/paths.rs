//! Paths from a downloaded catalog are relative to a single trusted directory.
//! Check every component, including dangling links and Windows junctions.
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Component, Path, PathBuf},
};

pub fn component(name: &str) -> Result<&str> {
    ensure!(
        !name.is_empty()
            && !name.contains(['/', '\\', ':', '\0'])
            && !matches!(name, "." | "..")
            && !name.ends_with([' ', '.']),
        "허용되지 않은 파일 이름: {name}"
    );
    Ok(name)
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(e)
                .with_context(|| format!("경로를 확인할 수 없습니다: {}", path.display()));
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            meta.file_attributes() & 0x400 == 0,
            "링크 경로는 사용할 수 없습니다: {}",
            path.display()
        );
    }
    ensure!(
        !meta.is_symlink(),
        "심볼릭 링크는 사용할 수 없습니다: {}",
        path.display()
    );
    Ok(Some(meta))
}

pub fn check_root(root: &Path) -> Result<()> {
    ensure!(!root.as_os_str().is_empty(), "빈 폴더 경로");
    let mut dir = PathBuf::new();
    for part in std::path::absolute(root)?.components() {
        dir.push(part);
        if matches!(part, Component::Prefix(_) | Component::RootDir) {
            continue;
        }
        // macOS exposes system temp directories through these system-owned aliases.
        #[cfg(target_os = "macos")]
        if (dir == Path::new("/tmp") || dir == Path::new("/var"))
            && dir
                .read_link()
                .is_ok_and(|p| p == Path::new("private").join(dir.file_name().unwrap()))
        {
            continue;
        }
        if let Some(meta) = metadata(&dir)? {
            ensure!(meta.is_dir(), "폴더가 아닌 경로: {}", dir.display());
        }
    }
    Ok(())
}

/// Only call for the plugin's private cache, never a user-selected output directory.
pub fn prepare_cache(dir: &Path) -> Result<()> {
    check_root(dir)?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn join(root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut path = root.to_owned();
    let mut count = 0;
    for part in relative.components() {
        match part {
            Component::Normal(p) => {
                component(p.to_str().context("파일 이름이 UTF-8이 아닙니다")?)?;
                path.push(p);
                count += 1;
            }
            Component::CurDir => {}
            _ => bail!("폴더 밖의 경로: {}", relative.display()),
        }
    }
    ensure!(count != 0, "비어 있는 항목 경로");
    Ok(path)
}
pub fn directory(root: &Path, relative: impl AsRef<Path>) -> Result<PathBuf> {
    let path = join(root, relative.as_ref())?;
    check_root(&path)?;
    ensure!(path.try_exists()?, "없는 폴더: {}", path.display());
    Ok(path)
}
pub fn output(root: &Path, relative: impl AsRef<Path>) -> Result<PathBuf> {
    let path = join(root, relative.as_ref())?;
    check_root(path.parent().context("상위 폴더가 없습니다")?)?;
    if let Some(meta) = metadata(&path)? {
        ensure!(meta.is_file(), "일반 파일이 아닙니다: {}", path.display());
    }
    Ok(path)
}
pub fn optional_file(root: &Path, relative: impl AsRef<Path>) -> Result<Option<PathBuf>> {
    let path = output(root, relative)?;
    Ok(path.try_exists()?.then_some(path))
}
pub fn file(root: &Path, relative: impl AsRef<Path>) -> Result<PathBuf> {
    let relative = relative.as_ref();
    optional_file(root, relative)?
        .with_context(|| format!("파일이 없습니다: {}", root.join(relative).display()))
}
pub fn write(root: &Path, name: &str, bytes: impl AsRef<[u8]>) -> Result<()> {
    let dest = output(root, name)?;
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    tmp.write_all(bytes.as_ref())?;
    tmp.persist(dest)?;
    Ok(())
}

pub fn copy_tree(
    src: &Path,
    dst: &Path,
    skip: impl Fn(&std::ffi::OsStr) -> bool + Copy,
) -> Result<()> {
    check_root(src)?;
    check_root(dst)?;
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip(&name) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&entry.path(), &dst.join(name), skip)?;
        } else {
            ensure!(
                kind.is_file(),
                "일반 파일이 아닌 항목: {}",
                entry.path().display()
            );
            fs::copy(file(src, &name)?, output(dst, &name)?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_traversal_devices_and_absolute_paths() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for p in [
            "",
            ".",
            "../file",
            "part/../../file",
            "/file",
            r"C:\folder\file",
            "part:stream",
            r"..\file",
        ] {
            assert!(output(dir.path(), p).is_err(), "{p}");
        }
        fs::create_dir(dir.path().join("nested"))?;
        assert!(file(dir.path(), "nested").is_err());
        assert!(optional_file(dir.path(), "nested/new").unwrap().is_none());
        write(dir.path(), "한글.txt", "ok")?;
        assert_eq!(fs::read_to_string(file(dir.path(), "한글.txt")?)?, "ok");
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn links_including_dangling_links_are_rejected() -> Result<()> {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("repo");
        fs::create_dir(&root)?;
        let dest = dir.path().join("outside");
        fs::write(&dest, "safe")?;
        symlink(&dest, root.join("file"))?;
        symlink(dir.path(), root.join("dir"))?;
        symlink(root.join("missing"), root.join("dangling"))?;
        for path in ["file", "dir/outside", "dangling"] {
            assert!(optional_file(&root, path).is_err());
            assert!(write(&root, path, "bad").is_err());
        }
        assert_eq!(fs::read_to_string(dest)?, "safe");
        Ok(())
    }
}
