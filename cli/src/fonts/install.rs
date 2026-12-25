use super::*;
pub const INLINE_LIMIT: u64 = 2 * 1024 * 1024;
pub const SUBSET_BASE: &str =
    "0123456789.,:;!?()[]-~·•✓%/+& ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
pub fn user_font_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| meta_common::jev::home().join("AppData/Local"))
            .join("Microsoft/Windows/Fonts")
    } else if cfg!(target_os = "macos") {
        meta_common::jev::home().join("Library/Fonts")
    } else {
        meta_common::jev::home().join(".local/share/fonts")
    }
}
pub fn font_src(font: &Value) -> Result<PathBuf> {
    let p = font_dir().join(s(&font["file"]));
    if !p.exists() {
        bail!("글꼴 파일이 없습니다: {}", p.display())
    }
    Ok(p)
}
pub fn ensure_installed(files: Option<&[String]>) -> Result<Vec<String>> {
    install_to(files, &user_font_dir(), register)
}
fn install_to(
    files: Option<&[String]>,
    dst: &Path,
    register: impl Fn(&Path) -> Result<()>,
) -> Result<Vec<String>> {
    let all: BTreeSet<_> = catalog()
        .as_object()
        .unwrap()
        .values()
        .chain(data()["FONTS"].as_object().unwrap().values())
        .map(|f| s(&f["file"]).to_owned())
        .collect();
    let all: Vec<_> = all.into_iter().collect();
    let files = files.filter(|f| !f.is_empty()).unwrap_or(&all);
    fs::create_dir_all(dst)?;
    let mut installed = vec![];
    for name in files {
        let src = font_dir().join(name);
        let dst = dst.join(name);
        if !src.exists() {
            bail!("글꼴 원본이 없습니다: {}", src.display())
        }
        if fs::metadata(&dst).map_or(true, |m| {
            m.len() != fs::metadata(&src).map_or(0, |m| m.len())
        }) {
            fs::copy(&src, &dst)?;
            installed.push(name.clone());
        }
        register(&dst)?;
    }
    Ok(installed)
}
#[cfg(not(windows))]
fn register(_path: &Path) -> Result<()> {
    Ok(())
}
#[cfg(windows)]
fn register(path: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegCloseKey, RegCreateKeyW, RegSetValueExW},
    };
    let suffix = if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("otf"))
    {
        " (OpenType)"
    } else {
        " (TrueType)"
    };
    let name = format!("{}{suffix}", path.file_stem().unwrap().to_string_lossy());
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let data: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let len = u32::try_from(data.len() * 2).context("Windows 서체 경로가 너무 깁니다")?;
    let subkey: Vec<u16> = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut key = std::ptr::null_mut();
    // All buffers stay alive until the Windows API has copied them.
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, subkey.as_ptr(), &mut key) };
    if status != ERROR_SUCCESS {
        bail!("Windows 사용자 서체 레지스트리를 열지 못했습니다({status})")
    }
    let status =
        unsafe { RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), len) };
    // The key is owned by this call, including when RegSetValueExW fails.
    unsafe { RegCloseKey(key) };
    if status != ERROR_SUCCESS {
        bail!("Windows 사용자 서체 등록 실패({status})")
    }
    Ok(())
}
pub fn copy_font(font: &Value, text: &str, out: &Path) -> Result<PathBuf> {
    let src = font_src(font)?;
    fs::create_dir_all(out)?;
    let dst = out.join(s(&font["file"]));
    fs::copy(&src, &dst)?;
    if fs::metadata(&dst)?.len() > INLINE_LIMIT {
        let stem = dst.file_stem().unwrap().to_string_lossy();
        let ext = dst.extension().unwrap().to_string_lossy();
        let sub = out.join(format!("{stem}-subset.{ext}"));
        subset_font(&src, &sub, text)?;
        let size = fs::metadata(&sub)?.len();
        if size > INLINE_LIMIT {
            bail!(
                "부분 글꼴도 2MB 를 넘습니다({size} bytes): {}",
                sub.display()
            )
        }
        fs::remove_file(dst)?;
        Ok(sub)
    } else {
        Ok(dst)
    }
}
pub fn subset_font(src: &Path, dst: &Path, text: &str) -> Result<u64> {
    let bytes = fs::read(src)?;
    let font = write_fonts::read::FontRef::new(&bytes)?;
    let unicodes = text
        .chars()
        .chain(SUBSET_BASE.chars())
        .map(u32::from)
        .collect();
    let all_tags = skera::parse_tag_list("*")?;
    let name_ids = skera::parse_name_ids("*")?;
    let name_languages = skera::parse_name_languages("*")?;
    let plan = skera::Plan::new(
        &Default::default(),
        &unicodes,
        &font,
        skera::SubsetFlags::SUBSET_FLAGS_NOTDEF_OUTLINE,
        &skera::DEFAULT_DROP_TABLES.iter().copied().collect(),
        &all_tags,
        &all_tags,
        &name_ids,
        &name_languages,
    );
    let out = skera::subset_font(&font, &plan)?;
    fs::write(dst, &out)?;
    Ok(out.len() as u64)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_install_copies_and_skips_and_registers_existing() {
        let d = tempfile::tempdir().unwrap();
        let n = vec![s(&catalog()["jua"]["file"]).to_owned()];
        let count = std::cell::Cell::new(0);
        let reg = |_: &Path| {
            count.set(count.get() + 1);
            Ok(())
        };
        assert_eq!(install_to(Some(&n), d.path(), reg).unwrap(), n);
        assert!(install_to(Some(&n), d.path(), reg).unwrap().is_empty());
        assert_eq!(count.get(), 2);
        let dst = d.path().join(&n[0]);
        fs::write(&dst, b"bad").unwrap();
        assert_eq!(install_to(Some(&n), d.path(), reg).unwrap(), n);
        assert_eq!(
            fs::read(dst).unwrap(),
            fs::read(font_dir().join(&n[0])).unwrap()
        );
    }
}
