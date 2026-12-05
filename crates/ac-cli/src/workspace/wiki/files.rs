use super::{Result, generated::File};
use crate::storage;
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

pub struct Observation {
    pub state: File,
    pub content: Option<String>,
}

pub fn observe(root: &Path, relative: &str, digest: &str) -> Result<Observation> {
    if !parents_are_directories(root, relative)? {
        return Ok(Observation {
            state: File::Different,
            content: None,
        });
    }
    let path = root.join(relative);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Ok(Observation {
                state: File::Missing,
                content: None,
            });
        }
        Err(e) => return Err(e.into()),
    };
    if !metadata.file_type().is_file() || metadata.len() > 256 * 1024 {
        return Ok(Observation {
            state: File::Different,
            content: None,
        });
    }
    let bytes = fs::read(&path)?;
    if storage::digest(&bytes) != digest {
        return Ok(Observation {
            state: File::Different,
            content: None,
        });
    }
    Ok(Observation {
        state: File::Matching,
        content: Some(String::from_utf8(bytes)?),
    })
}

pub fn create(root: &Path, relative: &str, content: &str) -> Result<()> {
    if !parents_are_directories(root, relative)? {
        return Err(
            "A publication directory is a symlink or a non-directory; it was preserved".into(),
        );
    }
    let path = root.join(relative);
    let parent = path.parent().ok_or("Publication directory is missing")?;
    storage::create_directory(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(content.as_bytes())?;
    file.as_file().sync_all()?;
    match fs::hard_link(file.path(), &path) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

pub fn sync(root: &Path, relative: &str) -> Result<()> {
    let path = root.join(relative);
    fs::File::open(&path)?.sync_all()?;
    for directory in path
        .parent()
        .ok_or("Publication directory is missing")?
        .ancestors()
    {
        fs::File::open(directory)?.sync_all()?;
        if directory == root {
            break;
        }
    }
    Ok(())
}

fn parents_are_directories(root: &Path, relative: &str) -> Result<bool> {
    let mut path = root.to_path_buf();
    let relative = Path::new(relative);
    for part in relative
        .parent()
        .ok_or("Missing publication parent")?
        .components()
    {
        let std::path::Component::Normal(part) = part else {
            return Err("Publication paths must remain within their store".into());
        };
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.file_type().is_dir() => return Ok(false),
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
    }
    Ok(true)
}
