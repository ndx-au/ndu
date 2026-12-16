//! Check the version needs of the staged ELF, without executing it.
use std::{fs, path::Path};

type Version = [u32; 3];

fn parse_version(value: &str) -> Option<Version> {
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    parts.next().is_none().then_some([major, minor, patch])
}

fn format_version([major, minor, patch]: Version) -> String {
    if patch == 0 {
        format!("{major}.{minor}")
    } else {
        format!("{major}.{minor}.{patch}")
    }
}

#[cfg(target_env = "gnu")]
fn host_glibc() -> Option<Version> {
    unsafe extern "C" {
        fn gnu_get_libc_version() -> *const libc::c_char;
    }
    // glibc returns a pointer to its static, NUL-terminated version string.
    let value = unsafe { std::ffi::CStr::from_ptr(gnu_get_libc_version()) };
    parse_version(value.to_str().ok()?)
}

#[cfg(not(target_env = "gnu"))]
fn host_glibc() -> Option<Version> {
    None
}

fn uint<const N: usize>(data: &[u8], start: usize) -> Option<[u8; N]> {
    data.get(start..start.checked_add(N)?)?.try_into().ok()
}

fn word(data: &[u8], start: usize) -> Option<usize> {
    Some(u32::from_le_bytes(uint(data, start)?) as usize)
}

fn half(data: &[u8], start: usize) -> Option<usize> {
    Some(u16::from_le_bytes(uint(data, start)?) as usize)
}

fn address(data: &[u8], start: usize) -> Option<usize> {
    u64::from_le_bytes(uint(data, start)?).try_into().ok()
}

fn section_data<'a>(image: &'a [u8], header: &[u8]) -> Option<&'a [u8]> {
    let start = address(header, 24)?;
    let size = address(header, 32)?;
    image.get(start..start.checked_add(size)?)
}

fn glibc_needed(image: &[u8]) -> Option<Option<Version>> {
    const SHT_GNU_VERNEED: usize = 0x6fff_fffe;
    // Both supported Linux targets use 64-bit little-endian ELF.
    if !image.starts_with(b"\x7fELF\x02\x01") {
        return None;
    }
    let sections = address(image, 40)?;
    let stride = half(image, 58)?;
    let count = half(image, 60)?;
    if stride < 64 || count == 0 {
        return None;
    }
    let header = |index: usize| {
        if index >= count {
            return None;
        }
        let start = sections.checked_add(index.checked_mul(stride)?)?;
        image.get(start..start.checked_add(stride)?)
    };

    let mut maximum = None;
    for index in 0..count {
        let verneed = header(index)?;
        if word(verneed, 4)? != SHT_GNU_VERNEED {
            continue;
        }
        let strings = section_data(image, header(word(verneed, 40)?)?)?;
        let records = section_data(image, verneed)?;
        let mut offset = 0usize;
        // Elf64_Verneed and Elf64_Vernaux records use forward-relative offsets.
        // The section header's sh_info carries the number of Verneed records.
        for _ in 0..word(verneed, 44)? {
            let record = records.get(offset..)?;
            let mut aux = offset.checked_add(word(record, 8)?)?;
            for _ in 0..half(record, 2)? {
                let version = records.get(aux..)?;
                let name = strings
                    .get(word(version, 8)?..)?
                    .split(|b| *b == 0)
                    .next()?;
                if let Ok(name) = std::str::from_utf8(name)
                    && let Some(number) = name.strip_prefix("GLIBC_").and_then(parse_version)
                {
                    maximum = maximum.max(Some(number));
                }
                aux = aux.checked_add(word(version, 12)?)?;
            }
            offset = offset.checked_add(word(record, 12)?)?;
        }
    }
    Some(maximum)
}

pub(super) fn check(path: &Path) -> Result<(), String> {
    let image = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    check_image(path, &image, host_glibc())
}

fn check_image(path: &Path, image: &[u8], installed: Option<Version>) -> Result<(), String> {
    let Some(required) = glibc_needed(image) else {
        return Err(format!(
            "Cannot verify Linux ELF compatibility for {}",
            path.display()
        ));
    };
    if let Some(required) = required
        && installed.is_none_or(|version| version < required)
    {
        let found = installed
            .map(format_version)
            .unwrap_or_else(|| "no glibc".into());
        return Err(format!(
            "{} requires glibc {} or newer (found {found}). Use a distribution with a supported glibc version.",
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy(),
            format_version(required)
        ));
    }
    Ok(())
}

#[cfg(all(test, target_env = "gnu"))]
mod tests {
    use super::*;

    #[test]
    fn finds_required_glibc_from_elf_version_records() {
        let executable = std::env::current_exe().unwrap();
        let image = fs::read(&executable).unwrap();
        let required = glibc_needed(&image).unwrap().unwrap();
        assert!(required <= host_glibc().unwrap());
        assert_eq!(glibc_needed(b"#!/bin/sh"), None);
        assert_eq!(glibc_needed(&image[..64]), None);
        check(&executable).unwrap();
        let error = check_image(&executable, &image, Some([1, 0, 0])).unwrap_err();
        assert!(error.contains("found 1.0"), "{error}");
    }
}
