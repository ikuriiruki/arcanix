use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
pub const FONT_LIMIT: u64 = 4 << 20;
pub const IMAGE_LIMIT: u64 = 8 << 20;
pub const SVG_LIMIT: u64 = 256 << 10;
pub const THEME_LIMIT: u64 = 1 << 20;
pub const TOTAL_LIMIT: u64 = 32 << 20;
pub const IMAGE_SIDE: u32 = 4096;
#[derive(Clone, Debug)]
pub struct Sourced<T> {
    pub folder: PathBuf,
    pub value: T,
}
#[derive(Default)]
pub struct Budget {
    used: u64,
    package: bool,
    root: Option<(PathBuf, PathBuf)>,
    copy: Option<std::collections::BTreeMap<String, Vec<u8>>>,
}
impl Budget {
    pub(super) fn bind(&mut self, p: &Path) -> Result<(), String> {
        if let Some((source, _)) = &self.root {
            return if source == p {
                Ok(())
            } else {
                Err("Изменилась папка темы".into())
            };
        }
        super::plain(p)?;
        let root = p
            .canonicalize()
            .map_err(|e| format!("Не удалось прочитать папку темы ({e})"))?;
        super::plain(p)?;
        self.root = Some((p.to_owned(), root));
        Ok(())
    }

    /// Each bundled ancestor is checked separately against its own folder budget.
    pub fn capturing_bundle_root() -> Self {
        Self {
            package: true,
            ..Self::capturing()
        }
    }
    pub(super) fn check_folder(&self, folder: &Path) -> Result<u64, String> {
        measure(folder, self.package)
    }
    pub fn capturing() -> Self {
        Self {
            used: 0,
            package: false,
            root: None,
            copy: Some(Default::default()),
        }
    }
    pub fn into_files(self) -> std::collections::BTreeMap<String, Vec<u8>> {
        self.copy.unwrap_or_default()
    }
    pub fn new() -> Self {
        Self::default()
    }
}
pub fn relative(s: &str) -> bool {
    !s.contains(':')
        && !s
            .split(['\\', '/'])
            .any(|x| matches!(x, "" | "." | "..") || x.ends_with([' ', '.']))
}
#[cfg(windows)]
fn final_path(f: &File) -> std::io::Result<PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            h: *mut std::ffi::c_void,
            p: *mut u16,
            n: u32,
            flags: u32,
        ) -> u32;
    }
    let mut buf = vec![0; 32768];
    // The handle remains live and the buffer has space for n UTF-16 units.
    let n = unsafe {
        GetFinalPathNameByHandleW(f.as_raw_handle(), buf.as_mut_ptr(), buf.len() as u32, 0)
    } as usize;
    if n == 0 || n >= buf.len() {
        return Err(std::io::Error::last_os_error());
    }
    Ok(std::ffi::OsString::from_wide(&buf[..n]).into())
}
#[cfg(target_os = "linux")]
fn final_path(f: &File) -> std::io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", f.as_raw_fd()))
}
#[cfg(not(any(windows, target_os = "linux")))]
fn final_path(_: &File) -> std::io::Result<PathBuf> {
    Err(std::io::Error::other(
        "Темы поддерживаются только в Windows и Linux",
    ))
}
#[cfg(unix)]
fn single_link(f: &File) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(f.metadata()?.nlink() == 1)
}
#[cfg(windows)]
fn single_link(f: &File) -> std::io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct Info {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size: [u32; 2],
        links: u32,
        index: [u32; 2],
    }
    unsafe extern "system" {
        fn GetFileInformationByHandle(h: *mut std::ffi::c_void, info: *mut Info) -> i32;
    }
    let mut info = std::mem::MaybeUninit::uninit();
    // The live file handle and BY_HANDLE_FILE_INFORMATION buffer remain valid throughout the call.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // A successful call initialized all fields.
    Ok(unsafe { info.assume_init() }.links == 1)
}
pub fn read_bounded(
    folder: &Path,
    rel: &str,
    limit: u64,
    b: &mut Budget,
) -> Result<Vec<u8>, String> {
    (|| -> std::io::Result<_> {
        if !relative(rel)
            || b.package
                && rel
                    .split(['/', '\\'])
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("parents"))
        {
            return Err(std::io::Error::other("Недопустимый путь"));
        }
        if folder.as_os_str().is_empty() {
            return Err(std::io::Error::other("Сначала сохраните тему"));
        }
        b.bind(folder).map_err(std::io::Error::other)?;
        if let Some(data) = b.copy.as_ref().and_then(|files| files.get(rel)) {
            if data.len() as u64 > limit {
                return Err(std::io::Error::other("Файл превышает допустимый размер"));
            }
            return Ok(data.clone());
        }
        let root = &b.root.as_ref().unwrap().1;
        let mut opts = File::options();
        opts.read(true);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(0o4000); /* O_NONBLOCK prevents waiting on a FIFO. */
        }
        let f = opts.open(root.join(rel))?;
        if !f.metadata()?.is_file() || !single_link(&f)? || !final_path(&f)?.starts_with(root) {
            return Err(std::io::Error::other(
                "Нужен обычный файл внутри папки темы без жёстких ссылок",
            ));
        }
        let max = limit.min(TOTAL_LIMIT - b.used);
        let mut data = vec![];
        f.take(max + 1).read_to_end(&mut data)?;
        if data.len() as u64 > max {
            return Err(std::io::Error::other("Файл превышает допустимый размер"));
        }
        b.used += data.len() as u64;
        if let Some(files) = &mut b.copy {
            files.insert(rel.to_owned(), data.clone());
        }
        Ok(data)
    })()
    .map_err(|e| format!("Не удалось открыть {rel} ({e})"))
}
pub fn folder_budget(root: &Path) -> Result<u64, String> {
    measure(root, false)
}
fn measure(root: &Path, package: bool) -> Result<u64, String> {
    let mut pending = vec![root.to_owned()];
    let mut left = TOTAL_LIMIT;
    while let Some(dir) = pending.pop() {
        for item in
            std::fs::read_dir(&dir).map_err(|e| format!("Не удалось прочитать папку темы ({e})"))?
        {
            let path = item
                .map_err(|e| format!("Не удалось прочитать папку темы ({e})"))?
                .path();
            if package && dir == root && path.file_name() == Some("parents".as_ref()) {
                continue;
            }
            if super::plain(&path).is_err() {
                continue;
            }
            let meta = path
                .symlink_metadata()
                .map_err(|e| format!("Не удалось прочитать папку темы ({e})"))?;
            if meta.is_dir() {
                pending.push(path)
            } else {
                left = left
                    .checked_sub(meta.len())
                    .ok_or("Размер темы превышает 32 МБ")?
            }
        }
    }
    Ok(TOTAL_LIMIT - left)
}
