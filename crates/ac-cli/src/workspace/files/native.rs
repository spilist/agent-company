use super::types::{Error, Result};
use std::{fs::File, path::Path};

#[cfg(target_os = "linux")]
pub fn open(root: &File, path: &str) -> Result<File> {
    use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};
    openat2(
        root,
        if path.is_empty() { "." } else { path },
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
    .map(File::from)
    .map_err(|e| {
        if matches!(e, rustix::io::Errno::LOOP | rustix::io::Errno::XDEV) {
            Error::denied()
        } else {
            Error::io(e.into())
        }
    })
}

#[cfg(not(target_os = "linux"))]
pub fn open(_root: &File, _path: &str) -> Result<File> {
    Err(Error::unavailable())
}

#[cfg(target_os = "linux")]
pub fn alias(file: &File) -> std::path::PathBuf {
    use std::os::fd::AsRawFd;
    std::path::PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}
#[cfg(not(target_os = "linux"))]
pub fn alias(_file: &File) -> std::path::PathBuf {
    std::path::PathBuf::new()
}

pub fn data(file: &File) -> Result<File> {
    let metadata = file.metadata().map_err(Error::io)?;
    if !metadata.is_file() && !metadata.is_dir() {
        return Err(Error::unsupported());
    }
    File::open(alias(file)).map_err(Error::io)
}

pub fn valid_path(path: &str) -> bool {
    !path.contains(['\\', '\0'])
        && !path.starts_with('/')
        && (path.is_empty()
            || path
                .split('/')
                .all(|p| !p.is_empty() && !p.starts_with('.')))
}

pub fn anchor(path: &Path) -> Result<File> {
    let file = File::open(path).map_err(Error::io)?;
    if !file.metadata().map_err(Error::io)?.is_dir() {
        return Err(Error::denied());
    }
    open(&file, "")
}

#[cfg(unix)]
pub fn stamp(metadata: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{}",
        metadata.dev(),
        metadata.ino(),
        metadata.mode(),
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
        metadata.ctime(),
        metadata.ctime_nsec()
    )
}
#[cfg(not(unix))]
pub fn stamp(_metadata: &std::fs::Metadata) -> String {
    String::new()
}

#[cfg(target_os = "linux")]
pub struct Directory(rustix::fs::Dir);
#[cfg(target_os = "linux")]
impl Directory {
    pub fn new(file: &File) -> Result<Self> {
        rustix::fs::Dir::new(std::os::fd::OwnedFd::from(data(file)?))
            .map(Self)
            .map_err(|e| Error::io(e.into()))
    }
    pub fn next(&mut self) -> Result<Option<Option<String>>> {
        self.0
            .next()
            .map(|r| {
                r.map(|e| e.file_name().to_str().ok().map(str::to_owned))
                    .map_err(|e| Error::io(e.into()))
            })
            .transpose()
    }
}
#[cfg(not(target_os = "linux"))]
pub struct Directory;
#[cfg(not(target_os = "linux"))]
impl Directory {
    pub fn new(_file: &File) -> Result<Self> {
        Err(Error::unavailable())
    }
    pub fn next(&mut self) -> Result<Option<Option<String>>> {
        Err(Error::unavailable())
    }
}
